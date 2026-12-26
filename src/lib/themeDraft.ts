import { draftFromContext, mergeThemeImport, SHADCN_BASE_COLORS, SHADCN_ICON_LIBRARIES, SHADCN_STYLE_OPTIONS, type ShadcnThemeDraft } from "./shadcnTheme.ts";
import type { SavedThemeCatalog, ThemeFavorite, DensityMetric, ShadcnThemePreview, ThemeContext, ThemeContrastPair, ThemeSample } from "../types/index.ts";

export interface ThemeGalleryEntry {
  id: string;
  name: string;
  description: string;
  origin: "Do projeto" | "Da sessão" | "Figmify" | "shadcn/ui";
  favorite?: boolean;
  values: ShadcnThemeDraft;
  sample: ThemeSample;
}

export interface ThemeDraftState {
  source: ThemeContext;
  gallery: ThemeGalleryEntry[];
  catalog?: SavedThemeCatalog;
  selection: ThemeGalleryEntry;
  draft: ShadcnThemeDraft;
  edits: Partial<ShadcnThemeDraft>;
  reviewed?: ShadcnThemePreview;
  mode: "dark" | "light";
  view: "current" | "proposal";
  keepColor: boolean;
  pending?: string;
}

export type ThemeField = "style" | "font" | "shadow" | "iconLibrary" | "baseColor" | "accentTheme" | "radius";

export type ThemeDraftAction =
  | { type: "catalog"; catalog: SavedThemeCatalog }
  | { type: "fixContrast" | "undoContrast"; pair: ThemeContrastPair }
  | { type: "editField"; patch: Partial<ShadcnThemeDraft> }
  | { type: "resetField"; field: ThemeField | DensityMetric }
  | { type: "resetField"; field: string; mode: ThemeDraftState["mode"] }
  | { type: "resetMode" }
  | { type: "resetTheme" }
  | { type: "edit"; draft: ShadcnThemeDraft }
  | { type: "select"; id: string }
  | { type: "resolve"; choice: "keep"; sample: ThemeSample }
  | { type: "resolve"; choice: "replace" | "cancel" }
  | { type: "restore" }
  | { type: "refresh"; source: ThemeContext }
  | { type: "review"; preview?: ShadcnThemePreview }
  | { type: "mode"; mode: ThemeDraftState["mode"] }
  | { type: "compare"; view: ThemeDraftState["view"] }
  | { type: "keepColor"; value: boolean };

const descriptions: Record<string, string> = {
  vega: "Clássico e equilibrado",
  nova: "Compacto",
  maia: "Cantos arredondados",
  lyra: "Reto e monoespaçado",
};

export function createThemeDraft(source: ThemeContext): ThemeDraftState {
  const draft = draftFromContext(source);
  const selection: ThemeGalleryEntry = {
    id: "current", name: "Tema atual", description: source.style,
    origin: "Do projeto", values: draft, sample: source,
  };
  const gallery = [selection, ...source.gallery.map((sample): ThemeGalleryEntry => {
    const id = sample.style.toLowerCase();
    return {
      id, name: sample.style, origin: "Figmify", sample, description: descriptions[id],
      values: {
        ...draft, style: id, explicitStyle: true, baseColor: sample.baseColor, accentTheme: sample.accentTheme,
        radiusSource: "style", font: "style",
        accentOverrides: { light: sample.lightOverrides, dark: sample.darkOverrides },
      },
    };
  }), ...(source.officialPresets ?? []).map((sample): ThemeGalleryEntry => {
    const { id, name, values } = sample;
    const fields = [
      values.sourceVersion, sample.code,
      SHADCN_STYLE_OPTIONS.find((item) => item.id === values.style)?.label,
      SHADCN_BASE_COLORS.find((item) => item.id === values.baseColor)?.label,
      values.font, SHADCN_ICON_LIBRARIES.find((item) => item.id === values.iconLibrary)?.label,
    ];
    return {
      id, name, origin: "shadcn/ui", sample,
      description: fields.filter(Boolean).join(" · "),
      values: mergeThemeImport(draft, values, "merge"),
    };
  })];
  return { source, selection, gallery, draft, edits: {}, mode: draft.previewMode, view: "proposal", keepColor: false };
}

export function favoriteKey(entry: ThemeGalleryEntry): ThemeFavorite {
  return { id: entry.id, origin: entry.origin === "shadcn/ui" ? "shadcn" : entry.origin === "Figmify" ? "figmify" : "saved" };
}

function withCatalog(state: ThemeDraftState, catalog: SavedThemeCatalog): ThemeDraftState {
  const builtins = state.gallery.filter((entry) => !entry.values.saved);
  const copies = catalog.themes.map(({ id, name, values }): ThemeGalleryEntry => ({
    id, name, origin: catalog.temporary ? "Da sessão" : "Do projeto",
    description: values.style,
    sample: { ...values, styleTokens: {} },
    values: {
      ...draftFromContext(state.source), saved: values, style: values.style.toLowerCase(), explicitStyle: true,
      font: values.metrics.fontSans, shadow: values.shadow ?? 0,
      iconLibrary: values.iconLibrary ?? state.source.detectedShadcn?.iconLibrary ?? "lucide",
    },
  }));
  const gallery = [...builtins, ...copies].map((entry) => {
    const key = favoriteKey(entry);
    return { ...entry, favorite: catalog.favorites.some((item) => item.id === key.id && item.origin === key.origin) };
  });
  // Renaming or removing a copy must not change an in-progress proposal.
  const active = gallery.find((entry) => entry.id === state.selection.id);
  const selection = active ? { ...state.selection, name: active.name } : state.selection;
  const pending = gallery.some((entry) => entry.id === state.pending) ? state.pending : undefined;
  return { ...state, catalog, gallery, selection, pending };
}

function sameOverrides(a: ShadcnThemeDraft["accentOverrides"], b: ShadcnThemeDraft["accentOverrides"]) {
  return (["light", "dark"] as const).every((mode) => {
    const left = a?.[mode] ?? {};
    const right = b?.[mode] ?? {};
    return Object.keys(left).length === Object.keys(right).length &&
      Object.entries(left).every(([name, value]) => right[name] === value);
  });
}

// Compare against the selected combination, independently of changes against the document.
function edit(state: ThemeDraftState, draft: ShadcnThemeDraft): ThemeDraftState {
  const initial = state.selection.values;
  const edits: Partial<ShadcnThemeDraft> = {};
  if (draft.style !== initial.style || draft.explicitStyle !== initial.explicitStyle) {
    edits.style = draft.style;
    edits.explicitStyle = true;
  }
  for (const field of ["font", "shadow", "iconLibrary", "baseColor", "radiusSource", "replace"] as const) {
    if (draft[field] !== initial[field]) Object.assign(edits, { [field]: draft[field] });
  }
  if (Object.keys(draft.metricOverrides ?? {}).length) edits.metricOverrides = draft.metricOverrides;
  if (draft.radiusSource === "custom" && draft.radius !== initial.radius) edits.radius = draft.radius;
  if (draft.accentTheme !== initial.accentTheme || !sameOverrides(draft.accentOverrides, initial.accentOverrides)) {
    edits.accentTheme = draft.accentTheme;
    edits.accentOverrides = draft.accentOverrides;
  }
  for (const field of ["swatches", "literals", "contrastFixes"] as const) {
    if (Object.values(draft[field] ?? {}).some((values) => Object.keys(values).length)) {
      Object.assign(edits, { [field]: draft[field] });
    }
  }
  return { ...state, draft, edits, reviewed: undefined, pending: undefined, view: "proposal" };
}

// Choosing a visual style never enables disk sync or changes the selected scope.
function choose(state: ThemeDraftState, selection: ThemeGalleryEntry, keep: boolean, pinned?: ThemeSample) {
  const { syncToCode, siteMode, activeColorMode, accentTheme, accentOverrides } = state.draft;
  const draft = {
    ...selection.values, syncToCode, siteMode, activeColorMode,
    ...(keep && state.edits),
    ...(pinned && { accentTheme, accentOverrides }),
  };
  // Current and saved palettes both use “custom” even when their colors differ.
  // Pin their resolved pair, just like Default when moving between bases.
  if (pinned && (accentTheme === "default" || accentTheme === "custom")) {
    const pair = (tokens: Record<string, string>) => ({
      "--primary": tokens["--primary"],
      "--primary-foreground": tokens["--primary-foreground"],
    });
    const colors = (sample: ThemeSample) => ({ light: pair(sample.lightTokens), dark: pair(sample.darkTokens) });
    const preserved = colors(pinned);
    if (draft.baseColor === selection.values.baseColor && sameOverrides(preserved, colors(selection.sample))) {
      draft.accentTheme = selection.values.accentTheme;
      draft.accentOverrides = selection.values.accentOverrides;
    } else if (accentTheme === "custom" || draft.baseColor !== state.draft.baseColor) {
      draft.accentOverrides = preserved;
    }
  }
  return edit({ ...state, selection }, draft);
}

function resetColors(state: ThemeDraftState, mode: ThemeDraftState["mode"], field?: string) {
  const swatches = { ...state.draft.swatches?.[mode] };
  const literals = { ...state.draft.literals?.[mode] };
  const fixes = { ...state.draft.contrastFixes?.[mode] };
  if (field) {
    delete swatches[field];
    delete literals[field];
    delete fixes[field];
  }
  return edit(state, {
    ...state.draft,
    swatches: { ...state.draft.swatches, [mode]: field ? swatches : {} },
    literals: { ...state.draft.literals, [mode]: field ? literals : {} },
    contrastFixes: { ...state.draft.contrastFixes, [mode]: field ? fixes : {} },
  });
}

export function reduceThemeDraft(state: ThemeDraftState, action: ThemeDraftAction): ThemeDraftState {
  switch (action.type) {
    case "catalog": return withCatalog(state, action.catalog);
    case "fixContrast":
    case "undoContrast": {
      const { mode, foreground, suggestion } = action.pair;
      const fixes = { ...state.draft.contrastFixes?.[mode] };
      if (action.type === "fixContrast") {
        if (!suggestion) return state;
        fixes[foreground] = suggestion.color;
      } else {
        delete fixes[foreground];
      }
      return edit({ ...state, mode }, {
        ...state.draft, contrastFixes: { ...state.draft.contrastFixes, [mode]: fixes },
      });
    }
    case "mode": return { ...state, mode: action.mode };
    case "compare": return { ...state, view: action.view };
    case "keepColor": return { ...state, keepColor: action.value };
    case "review": return { ...state, reviewed: action.preview };
    case "editField": return edit(state, { ...state.draft, ...action.patch, ...(action.patch.style && { explicitStyle: true }) });
    case "resetMode": return resetColors(state, state.mode);
    case "resetField": {
      if ("mode" in action) return resetColors(state, action.mode, action.field);
      const { field } = action;
      const origin = state.selection.values;
      if (field === "radius") return edit(state, { ...state.draft, radius: origin.radius, radiusSource: origin.radiusSource });
      if (field === "accentTheme") return edit(state, { ...state.draft, accentTheme: origin.accentTheme, accentOverrides: origin.accentOverrides });
      if (field === "style") return edit(state, { ...state.draft, style: origin.style, explicitStyle: origin.explicitStyle });
      if (field === "font" || field === "shadow" || field === "iconLibrary" || field === "baseColor") {
        return edit(state, { ...state.draft, [field]: origin[field] });
      }
      const metricOverrides = { ...state.draft.metricOverrides };
      delete metricOverrides[field];
      return edit(state, { ...state.draft, metricOverrides });
    }
    case "edit": return edit(state, action.draft);
    case "select": {
      const next = state.gallery.find((entry) => entry.id === action.id);
      if (!next || next.id === state.selection.id) return state;
      if (Object.keys(state.edits).length) return { ...state, pending: next.id };
      return choose(state, next, false, state.keepColor ? state.selection.sample : undefined);
    }
    case "resolve": {
      const next = state.gallery.find((entry) => entry.id === state.pending);
      if (!next || action.choice === "cancel") return { ...state, pending: undefined };
      return choose(state, next, action.choice === "keep", action.choice === "keep" && state.keepColor ? action.sample : undefined);
    }
    case "resetTheme":
    case "restore": return choose(state, state.selection, false);
    case "refresh": {
      const initial = createThemeDraft(action.source);
      const fresh = state.catalog ? withCatalog(initial, state.catalog) : initial;
      const selection = state.selection.values.saved
        ? { ...state.selection, values: { ...state.selection.values, source: action.source, base: action.source.base } }
        : fresh.gallery.find((entry) => entry.id === state.selection.id) ?? fresh.selection;
      const next = choose({ ...state, source: fresh.source, gallery: fresh.gallery }, selection, true);
      return { ...next, draft: { ...next.draft, syncToCode: action.source.canSync && next.draft.syncToCode } };
    }
  }
}
