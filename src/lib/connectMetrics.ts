import type { ComponentStylePlan, FigNode, MetricKey, MetricValues, TypographyKey } from "../types/index.ts";
import type { StyleEvidence } from "./connectColor.ts";

export const textKeys = ["fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing"] as const;
export const paddingKeys = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"] as const;
export const radiusKeys = ["borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius"] as const;
export const metricLabels: Record<MetricKey, string> = {
  fontFamily: "Família", fontSize: "Tamanho da fonte", fontWeight: "Peso da fonte",
  lineHeight: "Altura de linha", letterSpacing: "Espaço entre letras",
  rowGap: "Distância vertical", columnGap: "Distância horizontal",
  paddingTop: "Padding superior", paddingRight: "Padding direito",
  paddingBottom: "Padding inferior", paddingLeft: "Padding esquerdo",
  borderTopLeftRadius: "Raio superior esquerdo", borderTopRightRadius: "Raio superior direito",
  borderBottomRightRadius: "Raio inferior direito", borderBottomLeftRadius: "Raio inferior esquerdo",
};

export function readMetrics(raw: unknown): MetricValues | null {
  if (!raw || typeof raw !== "object") return null;
  const values: MetricValues = {};
  for (const key of Object.keys(metricLabels) as MetricKey[]) {
    const value = (raw as MetricValues)[key];
    if (value === undefined) continue;
    const format = key === "fontFamily" ? /^[\p{L}0-9 _-]{1,100}$/u
      : key === "fontWeight" ? /^\d+(?:\.\d+)?$/ : /^-?\d+(?:\.\d+)?px$/;
    values[key] = typeof value === "string" && format.test(value) ? value : null;
  }
  return values;
}

// Browsers round fractional line heights and em units to layout subpixels.
export function sameValue(left: string, right: string) {
  if (left.endsWith("px") && right.endsWith("px")) return Math.abs(parseFloat(left) - parseFloat(right)) < 0.02;
  return left.trim().toLowerCase() === right.trim().toLowerCase();
}

function px(value?: number | null) {
  return typeof value === "number" && Number.isFinite(value) ? Number(value.toFixed(3)) + "px" : null;
}

export function figmaMetrics(node: FigNode) {
  const values: MetricValues = {};
  const bindings: Partial<Record<MetricKey, string>> = {};
  function binding(layer: FigNode, ...fields: string[]) {
    const normalize = (value: string) => value.replace(/_/g, "").toLowerCase();
    const names = fields.map(normalize);
    return Object.entries(layer.boundVariables ?? {}).find(([key]) => names.includes(normalize(key)))?.[1];
  }
  if (!node.visible || node.opacity === 0) return { values, bindings };
  if (node.nodeType !== "TEXT") {
    radiusKeys.forEach((key, i) => {
      const radius = node.cornerRadii?.[i] ?? node.cornerRadius;
      if (radius != null) values[key] = px(radius);
      bindings[key] = binding(node, key.replace("border", "rectangle").replace("Radius", "CornerRadius"), "cornerRadius");
    });
  }
  const layout = node.autoLayout;
  if (layout && ["HORIZONTAL", "VERTICAL"].includes(layout.mode)) {
    const fields = ["stackVerticalPadding", "stackPaddingRight", "stackPaddingBottom", "stackHorizontalPadding"];
    paddingKeys.forEach((key, i) => {
      values[key] = px(layout[key]);
      bindings[key] = binding(node, key, fields[i]);
    });
    if (node.children.filter((child) => child.visible && child.layoutPositioning !== "ABSOLUTE").length >= 2 &&
        layout.primaryAlign !== "SPACE_BETWEEN" && layout.spacing >= 0) {
      const key = layout.mode === "HORIZONTAL" ? "columnGap" : "rowGap";
      values[key] = px(layout.spacing);
      bindings[key] = binding(node, "stackSpacing", "itemSpacing", "gap");
    }
  }

  const seen = new Set<TypographyKey>();
  function visit(layer: FigNode) {
    if (!layer.visible || layer.opacity === 0) return;
    const t = layer.text;
    if (layer.nodeType === "TEXT" && t?.characters?.trim()) {
      const add = (key: TypographyKey, value: string | null) => {
        const variable = binding(layer, key);
        if (!seen.has(key)) {
          values[key] = value;
          bindings[key] = variable;
          seen.add(key);
        } else {
          if (values[key] !== value) values[key] = null;
          if (bindings[key] !== variable) bindings[key] = undefined;
        }
      };
      add("fontFamily", t.fontFamily?.trim() || null);
      add("fontWeight", t.fontWeight > 0 ? String(t.fontWeight) : null);
      add("fontSize", t.fontSize > 0 ? px(t.fontSize) : null);
      add("lineHeight", px(t.lineHeightRatio != null ? t.fontSize * t.lineHeightRatio : t.lineHeight));
      add("letterSpacing", px(t.letterSpacingRatio != null ? t.fontSize * t.letterSpacingRatio : t.letterSpacing ?? 0));
      for (const part of t.styledSegments ?? []) {
        if (part.fontFamily) add("fontFamily", part.fontFamily);
        if (part.fontWeight != null) add("fontWeight", String(part.fontWeight));
        if (part.fontSize != null) {
          add("fontSize", px(part.fontSize));
          if (t.lineHeightRatio != null) add("lineHeight", px(t.lineHeightRatio * part.fontSize));
          if (t.letterSpacingRatio != null) add("letterSpacing", px(t.letterSpacingRatio * part.fontSize));
        }
      }
    }
    for (const child of layer.children) visit(child);
  }
  visit(node);
  return { values, bindings };
}

export function metricSuggestions(plan: ComponentStylePlan, evidence: StyleEvidence, key: MetricKey,
  targets: MetricValues, preferred?: string | null) {
  const target = targets[key];
  if (plan.revision !== evidence.revision || !target) return null;
  const kind = key.startsWith("border") ? "radius" : key.startsWith("padding") || key.endsWith("Gap") ? "spacing" : key;
  const options = Object.entries(plan.metricTokens ?? {}).filter(([name, type]) =>
    type === kind && evidence.metrics[name] && sameValue(evidence.metrics[name], target)).map(([name]) => name);
  const indexes = evidence.matches.filter((idx) => plan.edits[idx]?.metric?.affects.includes(key));
  const slot = indexes.length === 1 ? plan.edits[indexes[0]].metric : null;
  // Shorthand replacements must preserve every other side or corner sharing the same literal.
  const conflict = slot?.affects.some((other) =>
    !(other.endsWith("Gap") && targets[other] === undefined) && (!targets[other] || !sameValue(targets[other], target)));
  const overlap = slot?.affects.some((other) => evidence.matches.some((idx) =>
    idx !== indexes[0] && plan.edits[idx]?.metric?.affects.includes(other)));
  const linked = preferred?.replace(/^var\((--[\w-]+)\)$/, "$1");
  return {
    options, conflict, edit: slot && !conflict && !overlap ? indexes[0] : null,
    suggested: linked && options.includes(linked) ? linked : options.length === 1 ? options[0] : "",
  };
}
