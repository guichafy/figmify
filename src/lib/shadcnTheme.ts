import { swatchCss, type Swatches } from "./themeStudio.ts";
import type { ShadcnThemeInput, ShadcnThemePreview } from "../types/index.ts";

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
  { id: "vega", label: "Vega", description: "Clássico shadcn/ui, equilibrado" },
  { id: "nova", label: "Nova", description: "Compacto para apps densos" },
  { id: "maia", label: "Maia", description: "Suave e arredondado" },
  { id: "lyra", label: "Lyra", description: "Quadrado e técnico (mono)", lockedRadius: "0rem" },
  { id: "mira", label: "Mira", description: "Ultra compacto para dashboards" },
  { id: "luma", label: "Luma", description: "Luminoso e espaçoso" },
  { id: "sera", label: "Sera", description: "Editorial refinado" },
  { id: "rhea", label: "Rhea", description: "Bordas marcadas e precisas" },
];

export const SHADCN_BASE_COLORS: readonly ShadcnColorSwatch[] = [
  { id: "neutral", label: "Neutral", hex: "#737373" },
  { id: "zinc", label: "Zinc", hex: "#71717A" },
  { id: "slate", label: "Slate", hex: "#64748B" },
  { id: "stone", label: "Stone", hex: "#78716C" },
  { id: "gray", label: "Gray", hex: "#6B7280" },
];

export const SHADCN_ACCENT_THEMES: readonly ShadcnColorSwatch[] = [
  { id: "default", label: "Padrão", hex: "#18181B" },
  { id: "blue", label: "Blue", hex: "#2563EB" },
  { id: "violet", label: "Violet", hex: "#7C3AED" },
  { id: "green", label: "Green", hex: "#16A34A" },
  { id: "emerald", label: "Emerald", hex: "#059669" },
  { id: "orange", label: "Orange", hex: "#EA580C" },
  { id: "amber", label: "Amber", hex: "#D97706" },
  { id: "red", label: "Red", hex: "#DC2626" },
  { id: "rose", label: "Rose", hex: "#E11D48" },
  { id: "yellow", label: "Yellow", hex: "#CA8A04" },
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
  font?: string;
  shadow?: number;
  swatches?: Swatches;
  mode: "presets" | "css";
  style: string;
  baseColor: string;
  accentTheme: string;
  radius: string;
  iconLibrary: string;
  base: "radix" | "base";
  activeColorMode: "dark" | "light";
  syncToCode: boolean;
  css: string;
  presetText: string;
}

export function buildThemeInput(draft: ShadcnThemeDraft): ShadcnThemeInput {
  const styleLower = draft.style.trim().toLowerCase();
  const effectiveRadius = styleLower === "lyra" ? "0rem" : draft.radius;
  const trimmedCss = [draft.mode === "css" ? draft.css.trim() : "", swatchCss(draft.swatches)].filter(Boolean).join("\n");
  const trimmedPreset = draft.presetText.trim();

  return {
    style: draft.style,
    baseColor: draft.baseColor,
    accentTheme: draft.accentTheme,
    radius: effectiveRadius,
    iconLibrary: draft.iconLibrary,
    base: draft.base,
    activeColorMode: draft.activeColorMode,
    syncToCode: draft.syncToCode,
    ...(trimmedCss ? { css: trimmedCss } : {}),
    ...(draft.font ? { font: draft.font } : {}),
    ...(draft.shadow !== undefined ? { shadow: draft.shadow } : {}),
    ...(draft.mode === "presets" && trimmedPreset ? { presetText: trimmedPreset } : {}),
  };
}

export function formatThemePreviewCss(preview: ShadcnThemePreview): string {
  const lines: string[] = [":root {"];
  if (preview.radius) {
    lines.push(`  --radius: ${preview.radius};`);
  }
  for (const [key, val] of Object.entries({ ...(preview.lightCss ?? preview.lightTokens), ...preview.styleTokens })) {
    lines.push(`  ${key}: ${val};`);
  }
  lines.push("}", "", ".dark {");
  for (const [key, val] of Object.entries(preview.darkCss ?? preview.darkTokens)) {
    lines.push(`  ${key}: ${val};`);
  }
  lines.push("}", "", "@theme inline {");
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
