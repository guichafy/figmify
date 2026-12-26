import test from "node:test";
import assert from "node:assert/strict";
import {
  defaultTokenExportPath,
  extractTokenProposal,
  isEditableFigmaVariable,
  isSafeRelativeRepoPath,
  mergeProposalIntoTokenConfig,
  normalizeCssVarName,
  normalizeHexForColorInput,
  parseTokenProposalJson,
  parseVariableEditValue,
  resolveVariableValueType,
  suggestTokenMappings,
} from "../src/lib/tokenConfig.ts";

test("extractTokenProposal parses valid fenced blocks and drops unsafe repository paths", () => {
  const reply = [
    "Analisei o projeto e encontrei os tokens em src/index.css.",
    "```figmify-token-proposal",
    JSON.stringify({
      summary: "Mapeamento sugerido para shadcn/ui",
      format: "shadcn-css-vars",
      targetFiles: ["src/index.css", "../outside.css", "/etc/passwd", "src/index.css"],
      cssPrefix: "--",
      modeStrategy: "class-dark",
      mappings: [
        {
          figmaTokenName: "Brand/Primary",
          figmaCollection: "Semantic",
          tokenType: "color",
          codeToken: "--primary",
          usageHint: "bg-primary",
          modeValues: { Light: "#4F46E5", Dark: "#818CF8" },
          action: "map_existing",
          reason: "Corresponde ao token --primary",
          inferredFromLayers: false,
        },
        {
          figmaTokenName: "brand/primary",
          codeToken: "--duplicate-ignored",
          action: "create_in_code",
        },
        {
          figmaTokenName: "color/observed-surface",
          codeToken: "--card",
          action: "map_existing",
          inferredFromLayers: true,
        },
      ],
      plannedCodeChanges: ["Atualizar --primary em src/index.css"],
      warnings: ["1 cor sem correspondência exata"],
    }),
    "```",
  ].join("\n");

  const proposal = extractTokenProposal(reply);
  assert.ok(proposal);
  assert.equal(proposal.format, "shadcn-css-vars");
  assert.deepEqual(proposal.targetFiles, ["src/index.css"]);
  assert.equal(proposal.mappings.length, 2);
  assert.equal(proposal.mappings[0].codeToken, "--primary");
  assert.equal(proposal.mappings[1].inferredFromLayers, true);
  assert.equal(isSafeRelativeRepoPath("src/styles/tokens.css"), true);
  assert.equal(isSafeRelativeRepoPath("../tokens.css"), false);
  assert.equal(isSafeRelativeRepoPath("/abs/tokens.css"), false);
});

test("mergeProposalIntoTokenConfig preserves existing manual mappings and resolves export paths", () => {
  const current = {
    format: "css-vars",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: "none",
    notes: null,
    mappings: [
      {
        id: "manual-bg",
        figmaTokenName: "Surface/Bg",
        figmaCollection: "Base",
        tokenType: "color",
        codeToken: "--background",
        usageHint: "bg-background",
        modeValues: { Light: "#FFFFFF" },
        source: "manual",
        notes: null,
      },
    ],
  };

  const proposal = {
    summary: "Proposta",
    format: "tailwind-v4",
    targetFiles: ["src/styles/theme.css"],
    cssPrefix: "--color-",
    modeStrategy: "class-dark",
    notes: "Usa @theme inline",
    mappings: [
      {
        figmaTokenName: "Brand/Primary",
        figmaCollection: "Brand",
        tokenType: "color",
        codeToken: "--color-primary",
        usageHint: "bg-primary",
        modeValues: { Light: "#4F46E5", Dark: "#818CF8" },
        action: "create_in_code",
        reason: "Novo token primário",
        inferredFromLayers: false,
      },
    ],
    plannedCodeChanges: [],
    warnings: [],
  };

  const merged = mergeProposalIntoTokenConfig(current, proposal);
  assert.equal(merged.format, "tailwind-v4");
  assert.equal(merged.mappings.length, 2);
  assert.equal(defaultTokenExportPath(merged, "tailwind"), "src/styles/theme.css");
  assert.equal(defaultTokenExportPath(merged, "dtcg"), "tokens/design-tokens.dtcg.json");
});

test("a proposal without a valid mode strategy keeps the saved one", () => {
  const current = {
    format: "css-vars",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: "data-theme",
    notes: null,
    mappings: [],
  };
  for (const [modeStrategy, expected] of [
    [undefined, "data-theme"],
    ["automatic", "data-theme"],
    ["none", "none"],
    ["media", "media"],
  ]) {
    const proposal = parseTokenProposalJson({ targetFiles: ["src/theme.css"], modeStrategy });
    assert.equal(mergeProposalIntoTokenConfig(current, proposal).modeStrategy, expected);
  }
});

test("parseVariableEditValue validates and normalizes COLOR, FLOAT, BOOLEAN and STRING edits", () => {
  assert.deepEqual(parseVariableEditValue("COLOR", "#4f46e5"), { ok: true, value: "#4F46E5" });
  assert.deepEqual(parseVariableEditValue("COLOR", "#abc"), { ok: true, value: "#AABBCC" });
  assert.deepEqual(parseVariableEditValue("COLOR", "#abcd"), { ok: true, value: "#AABBCCDD" });
  assert.equal(parseVariableEditValue("COLOR", "rgb(1,2,3)").ok, false);

  assert.deepEqual(parseVariableEditValue("FLOAT", "12px"), { ok: true, value: 12 });
  assert.deepEqual(parseVariableEditValue("FLOAT", "8,5"), { ok: true, value: 8.5 });
  assert.equal(parseVariableEditValue("FLOAT", "auto").ok, false);

  assert.deepEqual(parseVariableEditValue("BOOLEAN", true), { ok: true, value: true });
  assert.deepEqual(parseVariableEditValue("BOOLEAN", "false"), { ok: true, value: false });
  assert.equal(parseVariableEditValue("BOOLEAN", "maybe").ok, false);

  assert.deepEqual(parseVariableEditValue("STRING", "Geist Sans"), { ok: true, value: "Geist Sans" });
  assert.equal(normalizeHexForColorInput("#abc"), "#aabbcc");
  assert.equal(normalizeHexForColorInput("#11223380"), "#112233");
  assert.equal(normalizeHexForColorInput("invalid"), "#000000");

  assert.equal(resolveVariableValueType({ rawValueType: "FLOAT", tokenType: "dimension" }), "FLOAT");
  assert.equal(resolveVariableValueType({ rawValueType: null, tokenType: "color" }), "COLOR");
  assert.equal(resolveVariableValueType({ rawValueType: undefined, tokenType: "boolean" }), "BOOLEAN");

  assert.equal(
    isEditableFigmaVariable({
      id: "1:1",
      name: "Brand/Primary",
      cssVar: "--brand-primary",
      collection: "Theme",
      tokenType: "color",
      value: "#4F46E5",
      sourceDoc: "DS.fig",
      sourceDocId: "doc-lib",
      sourceKind: "figma_variable",
    }),
    true,
  );
  assert.equal(
    isEditableFigmaVariable({
      id: "1:2",
      name: "Heading/H1",
      cssVar: "--heading-h1",
      collection: "Estilos",
      tokenType: "typography",
      value: "700 24px Inter",
      sourceDoc: "DS.fig",
      sourceDocId: "doc-lib",
      sourceKind: "figma_style",
    }),
    false,
  );
});

const color = (name, more = {}) => ({
  id: name, name, cssVar: normalizeCssVarName(name), collection: "Tokens", tokenType: "color", value: "#111111",
  sourceDoc: "a.fig", sourceKind: "figma_variable", ...more,
});
const links = (entries) => entries.map((entry) => `${entry.figmaTokenName} → ${entry.codeToken}`);

test("suggestTokenMappings links the names of a community template to the ones of shadcn/ui", () => {
  const tokens = [
    color("Gray/50"),
    color("Surface/surface-default", { inUse: true, modeValues: { "Mode 1": "#fff" } }),
    color("Surface/surface-primary"),
    color("Surface/surface-subtle"),
    color("Text/Body", { inUse: true }),
    color("Text/Title", { inUse: true }),
    color("Text/Subtitle"),
    color("Text/Invert"),
    color("Border/Default"),
    color("Brand Color/Primary"),
    color("Spacing/ring", { tokenType: "dimension" }),
    color("Background", { sourceKind: "profile" }),
  ];
  const suggested = suggestTokenMappings(tokens, []);
  assert.deepEqual(links(suggested), [
    "Surface/surface-default → --background",
    "Text/Title → --foreground",
    "Brand Color/Primary → --primary",
    "Text/Invert → --primary-foreground",
    "Surface/surface-subtle → --muted",
    "Text/Subtitle → --muted-foreground",
    "Border/Default → --border",
  ]);
  assert.deepEqual(suggested[0].modeValues, { "Mode 1": "#fff" });
  assert.equal(new Set(suggested.map((entry) => entry.id)).size, suggested.length);
  assert.deepEqual(suggestTokenMappings(tokens, suggested), []);
});

test("suggestTokenMappings respects what is linked, already named or in use", () => {
  const linked = { figmaTokenName: "Marca", codeToken: "--primary" };
  const tokens = [color("Marca"), color("Brand/Primary"), color("background"), color("Surface/default"),
    color("Danger"), color("Colors/Error", { inUse: true })];
  assert.deepEqual(links(suggestTokenMappings(tokens, [linked])), ["Colors/Error → --destructive"]);
});
