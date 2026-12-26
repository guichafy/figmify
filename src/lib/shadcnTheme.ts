import { swatchCss, type Swatches, type ThemeLiterals } from "./themeStudio.ts";
import type { ShadcnThemeInput, ShadcnThemePreview, ThemeContext, ThemeImportResult } from "../types/index.ts";

export interface ShadcnStyleOption {
  id: string;
  label: string;
  description: string;
  lockedRadius?: string;
}

export interface ShadcnColorSwatch {
  id: string;
  label: string;
  hex: string;
}

export const SHADCN_STYLE_OPTIONS: readonly ShadcnStyleOption[] = [
  { id: "vega", label: "Vega", description: "36 px · Cartão com raio de 12 px" },
  { id: "nova", label: "Nova", description: "32 px · Espaço reduzido" },
  { id: "maia", label: "Maia", description: "40 px · Cantos amplos" },
  { id: "lyra", label: "Lyra", description: "34 px · Reto e monoespaçado", lockedRadius: "0rem" },
  { id: "mira", label: "Mira", description: "28 px · O mais compacto" },
  { id: "luma", label: "Luma", description: "38 px · Mais espaço entre itens" },
  { id: "sera", label: "Sera", description: "36 px · Raio de 6 px" },
  { id: "rhea", label: "Rhea", description: "36 px · Raio de 10 px" },
];

export const SHADCN_BASE_COLORS: readonly ShadcnColorSwatch[] = [
  { id: "neutral", label: "Neutro", hex: "#737373" },
  { id: "zinc", label: "Zinco", hex: "#71717A" },
  { id: "slate", label: "Ardósia", hex: "#64748B" },
  { id: "stone", label: "Pedra", hex: "#78716C" },
  { id: "gray", label: "Cinza", hex: "#6B7280" },
];

export const SHADCN_ACCENT_THEMES: readonly ShadcnColorSwatch[] = [
  { id: "default", label: "Padrão", hex: "#18181B" },
  { id: "blue", label: "Azul", hex: "#2563EB" },
  { id: "violet", label: "Violeta", hex: "#7C3AED" },
  { id: "green", label: "Verde", hex: "#16A34A" },
  { id: "emerald", label: "Esmeralda", hex: "#059669" },
  { id: "orange", label: "Laranja", hex: "#EA580C" },
  { id: "amber", label: "Âmbar", hex: "#D97706" },
  { id: "red", label: "Vermelho", hex: "#DC2626" },
  { id: "rose", label: "Rosa", hex: "#E11D48" },
  { id: "yellow", label: "Amarelo", hex: "#CA8A04" },
];

export const SHADCN_RADIUS_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "0rem", label: "0" },
  { value: "0.3rem", label: "0.3rem" },
  { value: "0.5rem", label: "0.5rem" },
  { value: "0.625rem", label: "0.625rem" },
  { value: "0.75rem", label: "0.75rem" },
  { value: "1rem", label: "1rem" },
];

export const SHADCN_ICON_LIBRARIES: readonly { id: string; label: string }[] = [
  { id: "lucide", label: "Lucide" },
  { id: "tabler", label: "Tabler" },
  { id: "hugeicons", label: "HugeIcons" },
  { id: "phosphor", label: "Phosphor" },
  { id: "remixicon", label: "Remix Icon" },
];

export interface ShadcnThemeDraft {
  saved?: ShadcnThemeInput["saved"];
  metricOverrides?: ShadcnThemeInput["metricOverrides"];
  font?: string;
  shadow?: number;
  swatches?: Swatches;
  literals?: ThemeLiterals;
  // Keep the underlying OKLCH adjustments and imported literals available for undo.
  contrastFixes?: ThemeLiterals;
  // A suggested text color belongs to its accent. Manual and imported edits take priority.
  accentOverrides?: ThemeLiterals;
  replace?: boolean;
  // A matching style can still change another frame or the project configuration.
  explicitStyle?: boolean;
  style: string;
  baseColor: string;
  accentTheme: string;
  radius: string;
  radiusSource: NonNullable<ShadcnThemeInput["radiusSource"]>;
  iconLibrary: string;
  base: "radix" | "base";
  source: ThemeContext;
  previewMode: "dark" | "light";
  activeColorMode?: "dark" | "light";
  siteMode?: "dark" | "light";
  syncToCode: boolean;
}

export function draftFromContext(context: ThemeContext): ShadcnThemeDraft {
  return {
    source: context,
    style: context.style.toLowerCase(),
    previewMode: context.colorMode === "light" ? "light" : "dark",
    baseColor: "custom",
    accentTheme: "custom",
    radius: context.radius,
    radiusSource: "current",
    base: context.base,
    iconLibrary: context.detectedShadcn?.iconLibrary || "lucide",
    syncToCode: false,
  };
}

export type ThemeImportStrategy = "merge" | "replace";

export function mergeThemeImport(
  draft: ShadcnThemeDraft,
  result: ThemeImportResult,
  strategy: ThemeImportStrategy,
): ShadcnThemeDraft {
  const next: ShadcnThemeDraft = strategy === "merge" ? { ...draft } : {
    ...draftFromContext(draft.source),
    replace: true,
    explicitStyle: true,
    style: "vega",
    baseColor: "zinc",
    accentTheme: "default",
    radiusSource: "style",
    font: "style",
    iconLibrary: "lucide",
    previewMode: draft.previewMode,
    activeColorMode: draft.activeColorMode,
    siteMode: draft.siteMode,
    syncToCode: draft.syncToCode,
  };
  for (const field of ["style", "accentTheme", "baseColor", "iconLibrary", "font"] as const) {
    if (result[field]) next[field] = result[field];
  }
  if (result.style) next.explicitStyle = true;
  if (result.accentTheme && result.accentTheme !== draft.accentTheme) next.accentOverrides = undefined;
  if (result.radiusSource === "style") next.radiusSource = "style";
  if (result.radius) {
    next.radius = result.radius;
    next.radiusSource = "custom";
  }
  for (const mode of ["light", "dark"] as const) {
    const values = mode === "light" ? result.lightCss : result.darkCss;
    const colors = { ...next.swatches?.[mode] };
    const fixes = { ...next.contrastFixes?.[mode] };
    for (const name of Object.keys(values)) {
      delete colors[name];
      delete fixes[name];
    }
    next.contrastFixes = { ...next.contrastFixes, [mode]: fixes };
    next.swatches = { ...next.swatches, [mode]: colors };
    next.literals = { ...next.literals, [mode]: { ...next.literals?.[mode], ...values } };
  }
  return next;
}

export function buildThemeInput(draft: ShadcnThemeDraft): ShadcnThemeInput {
  const styleLower = draft.style.trim().toLowerCase();
  const radiusSource = draft.radiusSource ?? "custom";
  const effectiveRadius = styleLower === "lyra" ? "0rem" : radiusSource === "custom" ? draft.radius : undefined;
  const trimmedCss = swatchCss(draft.swatches, {
    light: { ...draft.accentOverrides?.light, ...draft.literals?.light },
    dark: { ...draft.accentOverrides?.dark, ...draft.literals?.dark },
  }, draft.contrastFixes);

  const metrics = Object.keys(draft.metricOverrides ?? {}).length > 0;
  const source = draft.source;
  const edits: string[] = [];
  if (source) {
    const initial = draftFromContext(source);
    if (draft.explicitStyle || draft.style !== initial.style) edits.push("style");
    for (const field of ["baseColor", "accentTheme", "font", "shadow", "iconLibrary", "activeColorMode"] as const) {
      if (draft[field] !== initial[field]) edits.push(field);
    }
    if (radiusSource !== "current") edits.push("radius");
    if (metrics) edits.push("metricOverrides");
    if (trimmedCss) edits.push("css");
    if (draft.saved) edits.push("saved");
    if (draft.replace || draft.saved) edits.push("replace");
    if (draft.syncToCode && draft.siteMode) edits.push("siteMode");
  }

  return {
    ...(draft.saved && { saved: draft.saved }),
    ...(metrics && { metricOverrides: draft.metricOverrides }),
    ...(source && { sourceRevision: source.sourceRevision, docId: source.docId, frameId: source.frameId, edits }),
    ...(draft.syncToCode && draft.siteMode && { siteMode: draft.siteMode }),
    style: draft.style,
    baseColor: draft.baseColor,
    accentTheme: draft.accentTheme,
    radiusSource,
    ...(effectiveRadius && { radius: effectiveRadius }),
    iconLibrary: draft.iconLibrary,
    base: draft.base,
    activeColorMode: draft.activeColorMode,
    syncToCode: draft.syncToCode,
    ...(trimmedCss ? { css: trimmedCss } : {}),
    ...(draft.font && draft.font !== "style" ? { font: draft.font } : {}),
    ...(draft.shadow !== undefined ? { shadow: draft.shadow } : {}),
  };
}

export function formatThemePreviewCss(preview: ShadcnThemePreview): string {
  // The backend has already emitted the exact project declarations.
  const lines = [preview.cssDeclarations, "@theme inline {"];
  for (const key of Object.keys(preview.lightTokens)) {
    const slug = key.replace(/^--/, "");
    lines.push(`  --color-${slug}: var(${key});`);
  }
  lines.push(
    "  --radius-sm: calc(var(--radius) - 4px);",
    "  --radius-md: calc(var(--radius) - 2px);",
    "  --radius-lg: var(--radius);",
    "  --radius-xl: calc(var(--radius) + 4px);",
    "}"
  );
  return lines.join("\n") + "\n";
}
