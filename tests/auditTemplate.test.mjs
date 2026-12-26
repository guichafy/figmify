import assert from "node:assert/strict";
import test from "node:test";
import { changes, peakMemory, slug, summary } from "../scripts/audit-template.mjs";

const report = () => ({
  source: { file: "Página inicial (Community).fig", bytes: 2_000_000, release: true },
  ms: { createProject: 10, firstUpdate: 1, updateAfterEdit: 2, editOneLayer: 3, undo: 4, agentSnapshotFile: 5, save: 6 },
  payload: { firstUpdateBytes: 900, editUpdateBytes: 90, imageBytes: 100, agentSnapshotBytes: 800, images: 3, imagesUsed: 2, imagesUsedBytes: 90, imagesMissing: 1 },
  document: {
    nodes: 20, closedInstances: 1, variables: 2, fonts: { Inter: 1, Geist: 4 }, pages: [{ first: null }, { first: "Início" }],
    repeatability: { layers: [20, 20], changedLayerIds: 0, internalLayers: [7, 7], sameVariableOrder: true },
    unsupported: { mirrored: 1, arcs: 2, textStyleDiffers: 3, severalFills: 4 },
  },
  tokens: { total: 5, bySource: { figma_variable: 2 }, inUse: ["Text/Title"], cssBytes: 900 },
  codeConnect: { suggested: [] },
  screens: [
    { page: "Telas", frame: "Início", irNodes: 9, markdownBytes: 2048, agentGetsWholeMarkdown: true, mapped: 1, instances: 3, emptyInstances: 2, allInstances: 4, hardcoded: 0 },
    { page: "Telas", frame: "Conta", irNodes: 8, markdownBytes: 1024, agentGetsWholeMarkdown: false, agentGetsWholeStructure: true, mapped: 0, instances: 2, emptyInstances: 1, allInstances: 2, hardcoded: 1 },
  ],
  roundTrip: { nodes: [20, 20], images: [3, 3] },
});

test("the report name does not depend on accents, spaces or the folder", () => {
  assert.equal(slug("/tmp/a b/Página inicial (Community).fig"), "pagina-inicial-community");
});

test("peak memory is read in bytes on macOS and Linux, and stays empty elsewhere", () => {
  assert.equal(peakMemory("  9340436480  maximum resident set size\n  9688278064  peak memory footprint"), 9688278064);
  assert.equal(peakMemory("\tMaximum resident set size (kbytes): 2048"), 2097152);
  assert.equal(peakMemory("sem medição"), null);
});

test("the summary adds up the screens and says when a reopened copy differs", () => {
  const stable = summary(report(), null);
  assert.match(stable, /percurso inteiro: não medido/);
  assert.match(stable, /Recursos presentes no arquivo de origem/);
  assert.match(stable, /Instâncias vazias: 3 de 6, sendo 1 por causa/);
  assert.match(stable, /1 de 5 instâncias com vínculo/);
  assert.match(stable, /Primeiro quadro do arquivo: Início/);
  assert.match(stable, /\/ Início .* \| inteira \|/);
  assert.match(stable, /\/ Conta .* \| resumida \|/);
  assert.match(stable, /Reabrir a cópia salva sem edições: mesmos IDs e ordem/);
  const compact = report();
  compact.screens[1].agentGetsCompactIr = true;
  assert.match(summary(compact, null), /\/ Conta .* \| compacta \|/);
  const unstable = report();
  unstable.document.repeatability.changedLayerIds = 12;
  assert.match(summary(unstable, 1e9), /percurso inteiro: 1000\.0 MB[\s\S]*resultado diferente \(12 IDs/);
});

test("the comparison ignores times and lists only the stable numbers that changed", () => {
  const after = report();
  after.ms.createProject = 99;
  assert.deepEqual(changes(report(), after), []);
  after.screens[0].emptyInstances = 0;
  assert.deepEqual(changes(report(), after), ["- Instâncias vazias: 3 → 1"]);
});
