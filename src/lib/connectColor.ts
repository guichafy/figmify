import type { ComponentStylePlan, DesignToken, FigNode, RepoTokenEntry } from "../types/index.ts";
import { paintToHex } from "./figmaGeometry.ts";

export function solidBackground(node?: FigNode) {
  const paints = node?.fills.filter((fill) => fill.visible && fill.opacity > 0) ?? [];
  const fill = paints[0];
  if (paints.length !== 1 || node?.opacity !== 1 || fill.paintType !== "SOLID" ||
    fill.opacity !== 1 || fill.color?.a !== 1) return null;
  return { hex: paintToHex(fill)!, variable: fill.boundVariable || node.boundVariables?.fills };
}

export function matchingColorToken(tokens: DesignToken[], hex: string, variable?: string | null) {
  const matches = tokens.filter((token) => {
    if (token.tokenType !== "color") return false;
    if (variable) return [token.id, token.name, token.cssVar].includes(variable);
    return [token.value, ...Object.values(token.modeValues ?? {})].some((value) =>
      value.toUpperCase() === hex);
  });
  return matches.length === 1 ? matches[0] : null;
}

// CSS aliases are only comparable when every link resolves unambiguously in the chosen mode.
export function resolveRepoColor(entry: RepoTokenEntry, colors: RepoTokenEntry[]) {
  const seen = new Set<string>();
  let current = entry;
  while (!seen.has(current.name)) {
    seen.add(current.name);
    const value = current.value.trim();
    const alias = /^var\(\s*(--[\w-]+)\s*\)$/.exec(value);
    if (!alias) return value;
    const matches = colors.filter((item) => item.name === alias[1] && item.mode === entry.mode);
    if (matches.length !== 1) return null;
    current = matches[0];
  }
  return null;
}

export type ComponentColors = Record<"background" | "text" | "border", string | null>;

export function figmaColors(node: FigNode): ComponentColors {
  const textColors = new Set<string | null>();
  const plain = (layer: FigNode) => layer.visible && layer.opacity === 1 &&
    (!layer.blendMode || ["NORMAL", "PASS_THROUGH"].includes(layer.blendMode));
  function visit(layer: FigNode, opaque: boolean) {
    if (!layer.visible || layer.opacity === 0) return;
    if (layer.nodeType === "TEXT") {
      const fill = solidBackground(layer);
      textColors.add(opaque && plain(layer) ? fill?.hex ?? null : null);
      for (const { color } of layer.text?.styledSegments ?? []) {
        if (color) textColors.add(color.a === 1 ? paintToHex({ ...layer.fills[0], color }) : null);
      }
    }
    for (const child of layer.children) visit(child, opaque && plain(layer));
  }
  visit(node, true);
  return {
    background: !plain(node) || node.nodeType === "TEXT" ? null : solidBackground(node)?.hex ?? null,
    text: textColors.size === 1 ? [...textColors][0] : null,
    border: plain(node) && node.strokeWeight > 0 ? solidBackground({ ...node, fills: node.strokes })?.hex ?? null : null,
  };
}

export function readInspectorColors(value: unknown): ComponentColors | null {
  if (!value || typeof value !== "object") return null;
  function parse(color: unknown) {
    return typeof color === "string" && /^#[\da-f]{6}$/i.test(color) ? color.toUpperCase() : null;
  }
  const raw = value as Record<string, unknown>;
  return { background: parse(raw.background), text: parse(raw.text), border: parse(raw.border) };
}

export interface StyleEvidence {
  revision: string;
  variables: Record<string, string>;
  metrics: Record<string, string>;
  fontRelative: string[];
  matches: number[];
}

export function readEvidence(input: unknown): StyleEvidence | null {
  if (!input || typeof input !== "object") return null;
  const { revision, variables, metrics, fontRelative, matches } = input as Partial<StyleEvidence>;
  if (typeof revision !== "string" || !variables || typeof variables !== "object" || !Array.isArray(matches)) return null;
  return {
    revision,
    variables: Object.fromEntries(Object.entries(variables).filter(([name, value]) =>
      /^--[\w-]{1,128}$/.test(name) && typeof value === "string" && /^#[A-F0-9]{6}$/.test(value))),
    metrics: Object.fromEntries(Object.entries(metrics ?? {}).filter(([name, value]) =>
      /^--[\w-]{1,128}$/.test(name) && typeof value === "string" && /^[\p{L}0-9 _.\-]{1,100}$/u.test(value))),
    fontRelative: Array.isArray(fontRelative) ? fontRelative.filter((name) =>
      typeof name === "string" && /^--[\w-]{1,128}$/.test(name)) : [],
    matches: matches.filter((index) => Number.isSafeInteger(index) && index >= 0),
  };
}

export function colorSuggestions(
  plan: ComponentStylePlan, evidence: StyleEvidence, channel: keyof ComponentColors,
  target: string, preferred?: string | null,
) {
  if (plan.revision !== evidence.revision) return null;
  const matches = evidence.matches.filter((index) => plan.edits[index]?.channel === channel);
  const options = plan.tokens.filter((name) => evidence.variables[name] === target);
  const linked = preferred?.replace(/^var\((--[\w-]+)\)$/, "$1");
  return {
    options,
    edit: matches.length === 1 ? matches[0] : null,
    suggested: linked && options.includes(linked) ? linked : options.length === 1 ? options[0] : "",
  };
}

export function replacementFor(edit: ComponentStylePlan["edits"][number], token: string) {
  if (edit.metric) return edit.metric.template.replace("--token", token);
  if (edit.property !== "className") return `var(${token})`;
  const prefix = edit.channel === "background" ? "bg" : edit.channel === "border" ? "border" : "text";
  return `${prefix}-[color:var(${token})]`;
}
