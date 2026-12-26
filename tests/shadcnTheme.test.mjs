import test from "node:test";
import assert from "node:assert/strict";
import {
  SHADCN_STYLE_OPTIONS,
  SHADCN_BASE_COLORS,
  SHADCN_ACCENT_THEMES,
  SHADCN_RADIUS_OPTIONS,
  SHADCN_ICON_LIBRARIES,
  defaultSyncToCode,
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

test("buildThemeInput locks Lyra radius to 0rem and preserves preset or css fields", () => {
  const lyra = buildThemeInput({
    mode: "presets",
    style: "lyra",
    baseColor: "zinc",
    accentTheme: "blue",
    radius: "0.75rem",
    iconLibrary: "lucide",
    base: "radix",
    activeColorMode: "dark",
    syncToCode: true,
    css: "",
    presetText: "",
  });
  assert.equal(lyra.style, "lyra");
  assert.equal(lyra.radius, "0rem");
  assert.equal(lyra.css, undefined);
  assert.equal(lyra.syncToCode, true);

  const cssDraft = buildThemeInput({
    mode: "css",
    style: "vega",
    baseColor: "neutral",
    accentTheme: "default",
    radius: "0.5rem",
    iconLibrary: "lucide",
    base: "radix",
    activeColorMode: "light",
    syncToCode: false,
    css: ":root { --primary: #2563eb; }",
    presetText: "",
  });
  assert.equal(cssDraft.css, ":root { --primary: #2563eb; }");
  assert.equal(cssDraft.style, "vega");
  assert.equal(cssDraft.syncToCode, false);
});

test("defaultSyncToCode is true only for Figmify-created apps with a repo and false for external repos", () => {
  assert.equal(defaultSyncToCode(true, true), true);
  assert.equal(defaultSyncToCode(true, false), false);
  assert.equal(defaultSyncToCode(false, true), false);
  assert.equal(defaultSyncToCode(false, false), false);
});

test("formatThemePreviewCss generates valid :root, .dark and @theme inline blocks", () => {
  const css = formatThemePreviewCss({
    style: "Nova",
    iconLibrary: "lucide",
    base: "radix",
    radius: "0.5rem",
    lightTokens: { "--background": "#FFFFFF", "--primary": "#18181B" },
    darkTokens: { "--background": "#09090B", "--primary": "#FAFAFA" },
    contrastWarnings: [],
    baseMismatchWarning: null,
    ignoredTokens: [],
  });
  assert.ok(css.includes(":root {"));
  assert.ok(css.includes("--radius: 0.5rem;"));
  assert.ok(css.includes(".dark {"));
  assert.ok(css.includes("@theme inline {"));
  assert.ok(css.includes("--color-background: var(--background);"));
});
