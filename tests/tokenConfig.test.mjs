import test from "node:test";
import assert from "node:assert/strict";
import {
  defaultTokenExportPath,
  extractTokenProposal,
  isSafeRelativeRepoPath,
  mergeProposalIntoTokenConfig,
  parseTokenProposalJson,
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
    format: "mui-theme",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: "mui-color-schemes",
    notes: null,
    mappings: [],
  };
  for (const [modeStrategy, expected] of [
    [undefined, "mui-color-schemes"],
    ["automatic", "mui-color-schemes"],
    ["none", "none"],
    ["media", "media"],
  ]) {
    const proposal = parseTokenProposalJson({ targetFiles: ["src/theme.ts"], modeStrategy });
    assert.equal(mergeProposalIntoTokenConfig(current, proposal).modeStrategy, expected);
  }
});
