import test from "node:test";
import assert from "node:assert/strict";
import {
  SHADCN_STYLE_OPTIONS,
  SHADCN_BASE_COLORS,
  SHADCN_ACCENT_THEMES,
  SHADCN_RADIUS_OPTIONS,
  SHADCN_ICON_LIBRARIES,
  buildThemeInput,
  formatThemePreviewCss,
} from "../src/lib/shadcnTheme.ts";

test("shadcnTheme exposes official 8 styles, 5 base colors, 10 accents, radius and icon options", () => {
  assert.equal(SHADCN_STYLE_OPTIONS.length, 8);
  assert.deepEqual(
    SHADCN_STYLE_OPTIONS.map((s) => s.id),
    ["vega", "nova", "maia", "lyra", "mira", "luma", "sera", "rhea"]
  );
  assert.equal(SHADCN_BASE_COLORS.length, 5);
  assert.equal(SHADCN_ACCENT_THEMES.length, 10);
  assert.ok(SHADCN_RADIUS_OPTIONS.length >= 5);
  assert.equal(SHADCN_ICON_LIBRARIES.length, 5);
});

test("buildThemeInput locks Lyra radius to 0rem and includes only validated CSS fields", () => {
  const lyra = buildThemeInput({
    style: "lyra",
    baseColor: "zinc",
    accentTheme: "blue",
    radius: "0.75rem",
    iconLibrary: "lucide",
    base: "radix",
    activeColorMode: "dark",
    syncToCode: true,
  });
  assert.equal(lyra.style, "lyra");
  assert.equal(lyra.radius, "0rem");
  assert.equal(lyra.css, undefined);
  assert.equal(lyra.syncToCode, true);

  const cssDraft = buildThemeInput({
    style: "vega",
    baseColor: "neutral",
    accentTheme: "default",
    radius: "0.5rem",
    iconLibrary: "lucide",
    base: "radix",
    activeColorMode: "light",
    syncToCode: false,
    literals: { light: { "--primary": "#2563eb" } },
  });
  assert.equal(cssDraft.css, ":root { --primary: #2563eb; }");
  assert.equal(cssDraft.style, "vega");
  assert.equal(cssDraft.syncToCode, false);
});

test("formatThemePreviewCss generates valid :root, .dark and @theme inline blocks", () => {
  const cssDeclarations = ":root {\n  --radius: 0.5rem;\n  --primary: #18181b;\n}\n\n.dark {\n  --primary: #fafafa;\n}\n";
  const css = formatThemePreviewCss({
    cssDeclarations,
    style: "Nova",
    iconLibrary: "lucide",
    base: "radix",
    radius: "0.5rem",
    lightTokens: { "--background": "#FFFFFF", "--primary": "#18181B" },
    darkTokens: { "--background": "#09090B", "--primary": "#FAFAFA" },
    contrastPairs: [], contrastWarnings: [],
    baseMismatchWarning: null,
    ignoredTokens: [],
  });
  assert.ok(css.startsWith(cssDeclarations));
  assert.ok(css.includes(":root {"));
  assert.ok(css.includes("--radius: 0.5rem;"));
  assert.ok(css.includes(".dark {"));
  assert.ok(css.includes("@theme inline {"));
  assert.ok(css.includes("--color-background: var(--background);"));
});

import { toOklch, swatchCss } from "../src/lib/themeStudio.ts";

test("OKLCH controls preserve alpha", () => {
  const color = toOklch("#FF000080");
  assert.equal(color.l, .628);
  assert.equal(color.h, 29.23);
  assert.equal(color.a, .502);
  assert.match(swatchCss({ dark: { "--card": color } }), /\.dark .*--card: oklch\(0.628 .* \/ 0.502\)/);
});

test("contrast_fix_only_changes_failing_mode", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const { formatContrast } = await import("../src/lib/themeStudio.ts");
  let state = createThemeDraft({ sourceRevision: "1", style: "Vega", colorMode: "dark", gallery: [] });
  const act = (action) => { state = reduceThemeDraft(state, action); };
  const pair = { mode: "light", foreground: "--primary-foreground", background: "--primary",
    ratio: 3.2957, minimum: 4.5, grade: "fail", suggestion: { color: "#09090B", ratio: 6.0367 } };
  assert.equal(formatContrast(pair.ratio), "3,30∶1");
  assert.equal(formatContrast(pair.suggestion.ratio), "6,04∶1");
  for (const swatches of [undefined, { light: { "--primary-foreground": toOklch("#FFFFFF") } }]) {
    act({ type: "editField", patch: { swatches, literals: {
      light: { "--primary": "#16A34A", "--primary-foreground": "hsl(0 0% 100%)" },
      dark: { "--primary": "#22C55E", "--primary-foreground": "#09090B" },
    } } });
    const before = buildThemeInput(state.draft);
    act({ type: "fixContrast", pair });
    assert.equal(state.mode, "light");
    assert.equal(buildThemeInput(state.draft).css,
      ":root { --primary: #16A34A; --primary-foreground: #09090B; }\n.dark { --primary: #22C55E; --primary-foreground: #09090B; }");
    act({ type: "undoContrast", pair });
    assert.deepEqual(buildThemeInput(state.draft), before);
    act({ type: "fixContrast", pair: { ...pair, suggestion: null } });
    assert.deepEqual(buildThemeInput(state.draft), before);
  }
});

test("opening and switching preview mode keep the source untouched", async () => {
  const { draftFromContext } = await import("../src/lib/shadcnTheme.ts");
  const draft = draftFromContext({
    docId: "screen", frameId: "frame", sourceRevision: "a", colorMode: "light",
    style: "Maia", base: "base", radius: "0.875rem", font: "Georgia", mixedModes: true,
  });
  assert.equal(draft.previewMode, "light");
  assert.equal(draft.style, "maia");
  assert.equal(draft.radius, "0.875rem");
  const input = buildThemeInput({ ...draft, previewMode: "dark" });
  assert.deepEqual(input.edits, []);
  assert.equal(input.sourceRevision, "a");
  assert.equal(input.activeColorMode, undefined);
  assert.equal(input.siteMode, undefined);
  assert.equal(buildThemeInput({ ...draft, siteMode: "dark" }).siteMode, undefined);
  assert.equal(buildThemeInput({ ...draft, syncToCode: true, siteMode: "light" }).siteMode, "light");
  assert.deepEqual(buildThemeInput({ ...draft, font: "Arial" }).edits, ["font"]);
});

test("automatic and manual radii survive the temporary Lyra lock", async () => {
  const { draftFromContext } = await import("../src/lib/shadcnTheme.ts");
  const initial = draftFromContext({ sourceRevision: "1", style: "Vega", radius: "0.5rem" });
  assert.equal(initial.radiusSource, "current");
  for (const [radiusSource, radius] of [["current", "0.5rem"], ["style", "0.5rem"], ["custom", "0rem"], ["custom", "1rem"], ["custom", "0.5rem"]]) {
    const draft = { ...initial, radiusSource, radius };
    const before = buildThemeInput(draft);
    assert.equal(before.radiusSource, radiusSource);
    assert.equal(before.radius, radiusSource === "custom" ? radius : undefined);
    assert.equal(before.edits.includes("radius"), radiusSource !== "current");
    draft.style = "lyra";
    assert.equal(buildThemeInput(draft).radius, "0rem");
    draft.style = "vega";
    assert.deepEqual(buildThemeInput(draft), before);
  }
});

test("library shadows follow the selected style until a depth is explicitly chosen", async () => {
  const { draftFromContext } = await import("../src/lib/shadcnTheme.ts");
  const draft = draftFromContext({ sourceRevision: "1", style: "Vega", font: "Inter", shadow: 3 });
  assert.equal(draft.shadow, undefined);
  draft.style = "maia";
  const automatic = buildThemeInput(draft);
  assert.deepEqual(automatic.edits, ["style"]);
  assert.equal(automatic.shadow, undefined);
  for (const shadow of [3, 0]) {
    const manual = buildThemeInput({ ...draft, shadow });
    assert.deepEqual(manual.edits, ["style", "shadow"]);
    assert.equal(manual.shadow, shadow);
  }
  assert.deepEqual(buildThemeInput({ ...draft, shadow: undefined }), automatic);
});

test("preset_fields_reach_draft_once", async () => {
  const { draftFromContext, mergeThemeImport } = await import("../src/lib/shadcnTheme.ts");
  const initial = draftFromContext({ sourceRevision: "a", style: "Vega", base: "base" });
  for (const fields of [
    { style: "nova", accentTheme: "blue", radius: "0.75rem", iconLibrary: "tabler", baseColor: "slate" },
    { style: "lyra", accentTheme: "blue" },
  ]) {
    const draft = mergeThemeImport(initial, { ...fields, base: "radix", lightCss: {}, darkCss: {} }, "merge");
    const input = buildThemeInput(draft);
    for (const [key, value] of Object.entries(fields)) assert.equal(input[key], value);
    assert.equal(input.base, "base");
    assert.equal(input.presetText, undefined);
    assert.equal(buildThemeInput({ ...draft, style: "maia" }).style, "maia");
  }
});

test("merging one token keeps independent edits while replacement marks a new review", async () => {
  const { draftFromContext, mergeThemeImport } = await import("../src/lib/shadcnTheme.ts");
  const initial = draftFromContext({ sourceRevision: "a", style: "Maia", base: "base" });
  const color = toOklch("#FF000080");
  const edited = { ...initial, font: "Georgia", shadow: 3, swatches: {
    light: { "--primary": color, "--card": color }, dark: { "--primary": color },
  } };
  const result = { lightCss: { "--primary": "#11223380" }, darkCss: {} };
  const merged = mergeThemeImport(edited, result, "merge");
  const input = buildThemeInput(merged);
  assert.match(input.css, /:root .*--primary: #11223380/);
  assert.match(input.css, /:root .*--card: oklch/);
  assert.match(input.css, /\.dark .*--primary: oklch/);
  assert.equal(input.css.match(/--primary:/g).length, 2);
  assert.equal(input.font, "Georgia");
  assert.equal(input.shadow, 3);
  assert.equal(input.edits.includes("replace"), false);
  assert.deepEqual(edited.swatches.light["--primary"], color);
  const replaced = buildThemeInput(mergeThemeImport(edited, result, "replace"));
  assert.equal(replaced.edits.includes("replace"), true);
  assert.equal(replaced.base, "base");
  assert.doesNotMatch(replaced.css, /oklch/);
  assert.notEqual(replaced.font, "Georgia");
  assert.notEqual(replaced.shadow, 3);
});

test("gallery_keeps_color_and_restores_selection", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const context = {
    sourceRevision: "1", style: "Vega", colorMode: "light", base: "radix", radius: "0.5rem",
    gallery: [
      { style: "Vega", baseColor: "gray", accentTheme: "green", lightOverrides: { "--primary-foreground": "#09090B" }, darkOverrides: {} },
      { style: "Nova", baseColor: "gray", accentTheme: "blue", lightOverrides: {}, darkOverrides: {} },
    ],
  };
  let state = createThemeDraft(context);
  const act = (action) => { state = reduceThemeDraft(state, action); };
  act({ type: "select", id: "vega" });
  act({ type: "keepColor", value: true });
  act({ type: "select", id: "nova" });
  assert.equal(state.draft.style, "nova");
  assert.equal(state.draft.accentTheme, "green");
  assert.equal(buildThemeInput(state.draft).css, ":root { --primary-foreground: #09090B; }");
  const proposal = state.draft;
  for (const view of ["current", "proposal", "current"]) act({ type: "compare", view });
  act({ type: "mode", mode: "dark" });
  assert.equal(state.draft, proposal);
  act({ type: "restore" });
  assert.equal(state.draft.accentTheme, "blue");
  assert.equal(state.draft.style, "nova");
  assert.equal(buildThemeInput(state.draft).css, undefined);
  act({ type: "edit", draft: { ...state.draft, font: "Georgia" } });
  act({ type: "select", id: "vega" });
  assert.equal(state.pending, "vega");
  act({ type: "resolve", choice: "cancel" });
  assert.equal(state.draft.style, "nova");
  act({ type: "select", id: "vega" });
  act({ type: "resolve", choice: "keep", sample: state.selection.sample });
  assert.equal(state.draft.font, "Georgia");
  assert.equal(state.draft.style, "vega");
  act({ type: "select", id: "nova" });
  act({ type: "resolve", choice: "replace" });
  assert.equal(state.draft.font, "style");
});

test("keeping an accent identical to the destination is not a customization", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  let state = createThemeDraft({
    style: "Vega", base: "radix", radius: "0.5rem", colorMode: "light",
    gallery: [
      { style: "Nova", baseColor: "gray", accentTheme: "blue", lightOverrides: {}, darkOverrides: {} },
      { style: "Vega", baseColor: "gray", accentTheme: "green", lightOverrides: { "--primary-foreground": "#09090B" }, darkOverrides: {} },
    ],
  });
  state = reduceThemeDraft(state, { type: "edit", draft: { ...state.draft, accentTheme: "blue" } });
  state = reduceThemeDraft(state, { type: "select", id: "nova" });
  state = reduceThemeDraft(state, { type: "resolve", choice: "keep", sample: state.selection.sample });
  assert.deepEqual(buildThemeInput(state.draft), buildThemeInput(state.selection.values));
  assert.deepEqual(state.edits, {});
  state = reduceThemeDraft(state, { type: "select", id: "vega" });
  assert.equal(state.pending, undefined);
  assert.equal(state.draft.style, "vega");
  state = reduceThemeDraft(state, { type: "edit", draft: { ...state.draft, accentOverrides: { light: { "--primary-foreground": "#09090B" } } } });
  assert.deepEqual(state.edits, {});
});

test("pinning Default across bases serializes the resolved pair for both modes", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const lightTokens = { "--primary": "#18181B", "--primary-foreground": "#FAFAFA" };
  const darkTokens = { "--primary": "#FAFAFA", "--primary-foreground": "#18181B" };
  const source = {
    style: "Vega", base: "radix", radius: "0.5rem", colorMode: "light",
    lightTokens: { "--primary": "#EE1122" }, darkTokens: { "--primary": "#CCDDEE" },
    gallery: [
      { style: "Vega", baseColor: "gray", accentTheme: "green", lightOverrides: { "--primary-foreground": "#09090B" }, darkOverrides: {},
        lightTokens: { "--primary": "#16A34A", "--primary-foreground": "#09090B" },
        darkTokens: { "--primary": "#22C55E", "--primary-foreground": "#09090B" } },
      { style: "Lyra", baseColor: "gray", accentTheme: "default", lightOverrides: {}, darkOverrides: {},
        lightTokens: { "--primary": "#111827", "--primary-foreground": "#F9FAFB" },
        darkTokens: { "--primary": "#F9FAFB", "--primary-foreground": "#111827" } },
    ],
  };
  let state = createThemeDraft(source);
  const act = (action) => { state = reduceThemeDraft(state, action); };
  act({ type: "edit", draft: { ...state.draft, accentTheme: "default" } });
  act({ type: "keepColor", value: true });
  act({ type: "select", id: "vega" });
  act({ type: "resolve", choice: "keep", sample: { lightTokens, darkTokens } });
  assert.equal(buildThemeInput(state.draft).css,
    ":root { --primary: #18181B; --primary-foreground: #FAFAFA; }\n.dark { --primary: #FAFAFA; --primary-foreground: #18181B; }");
  state = createThemeDraft(source);
  act({ type: "select", id: "lyra" });
  act({ type: "keepColor", value: true });
  act({ type: "select", id: "current" });
  assert.equal(buildThemeInput(state.draft).css,
    ":root { --primary: #111827; --primary-foreground: #F9FAFB; }\n.dark { --primary: #F9FAFB; --primary-foreground: #111827; }");
});

test("returning to Lyra with its pinned colors restores the original selection", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const lyra = {
    style: "Lyra", baseColor: "gray", accentTheme: "default", lightOverrides: {}, darkOverrides: {},
    lightTokens: { "--primary": "#111827", "--primary-foreground": "#F9FAFB" },
    darkTokens: { "--primary": "#F9FAFB", "--primary-foreground": "#111827" },
  };
  let state = createThemeDraft({
    style: "Vega", base: "radix", radius: "0.5rem", colorMode: "light", gallery: [lyra],
    lightTokens: { "--primary": "#18181B", "--primary-foreground": "#FAFAFA" },
    darkTokens: { "--primary": "#FAFAFA", "--primary-foreground": "#18181B" },
  });
  const act = (action) => { state = reduceThemeDraft(state, action); };
  act({ type: "select", id: "lyra" });
  const original = buildThemeInput(state.draft);
  act({ type: "keepColor", value: true });
  act({ type: "select", id: "current" });
  assert.match(buildThemeInput(state.draft).css, /--primary: #111827/);
  act({ type: "select", id: "lyra" });
  assert.equal(state.pending, "lyra");
  act({ type: "resolve", choice: "keep", sample: structuredClone(lyra) });
  assert.deepEqual(buildThemeInput(state.draft), original);
  assert.deepEqual(state.edits, {});
  act({ type: "select", id: "current" });
  assert.equal(state.pending, undefined);
  assert.equal(state.selection.id, "current");
});

test("advanced_edits_survive_navigation", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  let state = createThemeDraft({ style: "Vega", colorMode: "light", gallery: [], radius: "0.5rem" });
  const act = (action) => { state = reduceThemeDraft(state, action); };
  act({ type: "editField", patch: { metricOverrides: { spacingGap: 0, sizeControlMd: 38 },
    literals: { light: { "--primary": "#223344" }, dark: { "--primary": "#aabbcc" } },
    swatches: { light: { "--primary": { l: 0.71, c: 0.22, h: 12, a: 1 } } } } });
  act({ type: "mode", mode: "dark" });
  act({ type: "compare", view: "current" });
  assert.deepEqual(state.draft.metricOverrides, { spacingGap: 0, sizeControlMd: 38 });
  act({ type: "refresh", source: { ...state.source, sourceRevision: "new" } });
  assert.deepEqual(buildThemeInput(state.draft).metricOverrides, { spacingGap: 0, sizeControlMd: 38 });
  act({ type: "resetField", field: "spacingGap" });
  assert.deepEqual(buildThemeInput(state.draft).metricOverrides, { sizeControlMd: 38 });
  act({ type: "resetMode" });
  assert.equal(buildThemeInput(state.draft).css, ":root { --primary: oklch(0.71 0.22 12 / 1); }");
  act({ type: "resetField", field: "--primary", mode: "light" });
  assert.equal(buildThemeInput(state.draft).css, undefined);
  act({ type: "resetTheme" });
  assert.deepEqual(state.edits, {});
  assert.deepEqual(buildThemeInput(state.draft).edits, []);
});

test("verified Create defaults and imported configurations keep local primitives and materialize values", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const { mergeThemeImport } = await import("../src/lib/shadcnTheme.ts");
  const values = { style: "nova", baseColor: "neutral", accentTheme: "default", iconLibrary: "lucide",
    font: "Inter", radiusSource: "style", lightCss: {}, darkCss: {}, ignored: [], incompatible: [] };
  for (const base of ["base", "radix"]) {
    const source = { style: "Vega", colorMode: "dark", base, radius: "0.5rem", gallery: [],
      officialPresets: [{ id: "shadcn-default", name: "Padrão do shadcn", values: { ...values } }] };
    const initial = createThemeDraft(source);
    const chosen = reduceThemeDraft(initial, { type: "select", id: "shadcn-default" });
    assert.equal(chosen.selection.origin, "shadcn/ui");
    const opposite = base === "base" ? "radix" : "base";
    const imported = mergeThemeImport(initial.draft, { ...values, base: opposite }, "merge");
    source.officialPresets[0].values.style = "vega";
    const input = buildThemeInput(chosen.draft);
    assert.deepEqual(input, buildThemeInput(imported));
    assert.equal(input.style, "nova");
    assert.equal(input.font, "Inter");
    assert.equal(input.radiusSource, "style");
    assert.equal(input.base, base);
    assert.equal(input.presetText, undefined);
  }
});

test("a saved copy uses the new document and can pin its resolved colors across selections", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const pair = (primary, foreground) => ({ "--primary": primary, "--primary-foreground": foreground });
  const source = { docId: "new", sourceRevision: "new-revision", style: "Vega", colorMode: "dark", base: "base",
    radius: "0.5rem", gallery: [], lightTokens: pair("#111111", "#FFFFFF"), darkTokens: pair("#FFFFFF", "#111111") };
  const values = { style: "Nova", metrics: { fontSans: "Inter" }, shadow: null, iconLibrary: "lucide",
    lightTokens: pair("#171717", "#FAFAFA"), darkTokens: pair("#FAFAFA", "#171717") };
  const catalog = { themes: [{ id: "copy", name: "Mar", values }], favorites: [], temporary: false };
  let state = createThemeDraft(source);
  const act = (action) => { state = reduceThemeDraft(state, action); };
  act({ type: "catalog", catalog });
  act({ type: "select", id: "copy" });
  const input = buildThemeInput(state.draft);
  assert.equal(input.docId, "new");
  assert.equal(input.sourceRevision, "new-revision");
  assert.equal(input.shadow, 0);
  assert.ok(input.edits.includes("shadow"));
  assert.equal(input.base, "base");
  assert.equal(input.syncToCode, false);
  assert.equal(input.saved.lightTokens["--primary"], "#171717");
  act({ type: "keepColor", value: true });
  act({ type: "select", id: "current" });
  assert.match(buildThemeInput(state.draft).css, /--primary: #171717/);
  act({ type: "select", id: "copy" });
  assert.equal(state.pending, "copy");
  act({ type: "catalog", catalog: { ...catalog, themes: [] } });
  assert.equal(state.pending, undefined);
});

test("explicit style choices survive a matching frame until reset", async () => {
  const { createThemeDraft, reduceThemeDraft } = await import("../src/lib/themeDraft.ts");
  const { mergeThemeImport } = await import("../src/lib/shadcnTheme.ts");
  const source = { style: "Nova", mixedModes: true, gallery: [{ style: "Nova" }] };
  const start = createThemeDraft(source);
  const patch = { style: "nova" };
  const appearance = reduceThemeDraft(start, { type: "editField", patch });
  const imported = mergeThemeImport(start.draft, { ...patch, lightCss: {}, darkCss: {} }, "merge");
  const gallery = reduceThemeDraft(start, { type: "select", id: "nova" });
  assert.deepEqual(buildThemeInput(start.draft).edits, []);
  for (const draft of [appearance.draft, imported, gallery.draft]) {
    assert.ok(buildThemeInput({ ...draft, syncToCode: true }).edits.includes("style"));
  }
  assert.equal(appearance.edits.style, "nova");
  assert.deepEqual(buildThemeInput(reduceThemeDraft(appearance, { type: "resetField", field: "style" }).draft).edits, []);
  assert.deepEqual(buildThemeInput(reduceThemeDraft(appearance, { type: "resetTheme" }).draft).edits, []);
  const refreshed = reduceThemeDraft(appearance, { type: "refresh", source: { ...source, style: "Vega" } });
  assert.equal(buildThemeInput(refreshed.draft).style, "nova");
});
