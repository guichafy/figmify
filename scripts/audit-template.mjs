// Measures the import of local .fig files downloaded from the Figma Community, from the new project
// to what the agent receives. Files run one at a time so that they do not compete for the CPU.
// Usage: pnpm audit:template "/path/to/template.fig" [more files]
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const OUT = "test-results/template-audit";
const mb = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
const list = (counts) =>
  Object.entries(counts).sort((a, b) => b[1] - a[1]).map(([name, total]) => `${name} (${total})`).join(", ") || "nenhum";

export function slug(file) {
  return basename(file, ".fig").normalize("NFD").replace(/\p{M}/gu, "").replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "").toLowerCase();
}

/** The peak printed by `/usr/bin/time`, in bytes. On macOS the resident size leaves compressed pages out and changes with the free memory. */
export function peakMemory(output) {
  const mac = output.match(/(\d+)\s+peak memory footprint/);
  if (mac) return Number(mac[1]);
  const linux = output.match(/Maximum resident set size \(kbytes\): (\d+)/);
  return linux ? Number(linux[1]) * 1024 : null;
}

const sum = (report, field) => report.screens.reduce((total, screen) => total + screen[field], 0);

/** Numbers that do not depend on the machine, so a difference comes from the code. */
const STABLE = [
  ["Camadas nas telas", (r) => r.document.repeatability.layers[0]],
  ["Instâncias vazias", (r) => sum(r, "emptyInstances")],
  ["Instâncias fechadas pelo limite", (r) => r.document.closedInstances],
  ["Instâncias com vínculo", (r) => sum(r, "mapped")],
  ["Bytes ao abrir o projeto", (r) => r.payload.firstUpdateBytes],
  ["Bytes por edição", (r) => r.payload.editUpdateBytes],
  ["Bytes do contexto do agente", (r) => r.payload.agentSnapshotBytes],
  ["Imagens ausentes", (r) => r.payload.imagesMissing],
  ["Tokens", (r) => r.tokens.total],
  ["Bytes do CSS de tokens", (r) => r.tokens.cssBytes],
  ["Bytes da IR", (r) => sum(r, "markdownBytes")],
];

export function changes(before, after) {
  return STABLE.map(([name, read]) => [name, read(before), read(after)])
    .filter(([, a, b]) => a !== b).map(([name, a, b]) => `- ${name}: ${a} → ${b}`);
}

export function summary({ source, ms, payload, document, tokens, codeConnect, screens, roundTrip }, peak) {
  const total = (field) => sum({ screens }, field);
  const { repeatability: twice, unsupported } = document;
  const same = twice.changedLayerIds === 0 && twice.sameVariableOrder && twice.internalLayers[0] === twice.internalLayers[1];
  return [
    `## ${source.file}`,
    "",
    `- Arquivo: ${mb(source.bytes)} · ${document.nodes} camadas · ${document.pages.length} páginas · build ${source.release ? "release" : "debug (tempos não comparáveis)"}`,
    `- Criar o projeto: ${ms.createProject} ms`,
    `- Pico de memória do percurso inteiro: ${peak ? mb(peak) : "não medido"}`,
    `- Resposta ao abrir o projeto: ${mb(payload.firstUpdateBytes)} em ${ms.firstUpdate} ms, sem as imagens (${mb(payload.imageBytes)})`,
    `- Resposta de uma edição: ${(payload.editUpdateBytes / 1e3).toFixed(1)} KB em ${ms.updateAfterEdit} ms`,
    `- Imagens: ${payload.images}, com ${payload.imagesUsed} em uso (${mb(payload.imagesUsedBytes)}) e ${payload.imagesMissing} ausentes`,
    `- Mover uma camada: ${ms.editOneLayer} ms · desfazer: ${ms.undo} ms, antes da resposta`,
    `- Arquivo de contexto do agente: ${mb(payload.agentSnapshotBytes)} em ${ms.agentSnapshotFile} ms`,
    `- Primeiro quadro do arquivo: ${document.pages.find((p) => p.first)?.first ?? "nenhuma"}`,
    `- Fontes: ${list(document.fonts)}`,
    `- Tokens: ${tokens.total} (${list(tokens.bySource)}) · em uso nas telas: ${tokens.inUse.length} · CSS exportado: ${(tokens.cssBytes / 1e3).toFixed(1)} KB · variáveis no arquivo: ${document.variables}`,
    `- Code Connect: ${total("mapped")} de ${total("instances")} instâncias com vínculo · ${codeConnect.suggested.length} sugestões`,
    `- Instâncias vazias: ${total("emptyInstances")} de ${total("allInstances")}, sendo ${document.closedInstances} por causa do limite de camadas`,
    `- Reabrir a cópia salva sem edições: ${same ? "mesmos IDs e ordem" : `resultado diferente (${twice.changedLayerIds} IDs de camadas mudaram, biblioteca interna com ${twice.internalLayers.join(" e ")} camadas)`}`,
    `- Recursos presentes no arquivo de origem: ${unsupported.mirrored} camadas espelhadas · ${unsupported.arcs} arcos · ${unsupported.textStyleDiffers} textos com estilo diferente do salvo na camada · ${unsupported.severalFills} camadas com mais de um preenchimento`,
    `- Salvar sem editar: ${ms.save} ms · camadas ${roundTrip.nodes.join(" → ")} · imagens ${roundTrip.images.join(" → ")}`,
    "",
    "| Tela | Camadas | Instâncias vazias | IR em Markdown | IR no pedido | Vínculos | Cores sem token |",
    "| --- | ---: | ---: | ---: | :---: | ---: | ---: |",
    ...screens.map((s) =>
      `| ${s.page} / ${s.frame} | ${s.irNodes} | ${s.emptyInstances}/${s.allInstances} | ${(s.markdownBytes / 1024).toFixed(1)} KiB | ${s.agentGetsWholeMarkdown ? "inteira" : s.agentGetsCompactIr ? "compacta" : s.agentGetsWholeStructure ? "resumida" : "parcial"} | ${s.mapped}/${s.instances} | ${s.hardcoded} |`),
    "",
  ].join("\n");
}

function testBinary() {
  const build = spawnSync("cargo", [
    "test", "--manifest-path", "src-tauri/Cargo.toml", "--locked", "--release", "--features", "integration-inputs",
    "--lib", "--no-run", "--message-format", "json-render-diagnostics",
  ], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 28 });
  if (build.status !== 0) throw new Error("O backend não compilou.");
  const built = build.stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line))
    .findLast((message) => message.executable && message.profile?.test);
  return built.executable;
}

if (import.meta.filename === process.argv[1]) {
  const files = process.argv.slice(2).filter((arg) => arg !== "--").map((file) => resolve(file));
  if (!files.length) {
    console.error('Informe ao menos um arquivo: pnpm audit:template "/caminho/template.fig"');
    process.exit(1);
  }
  for (const file of files) if (!statSync(file, { throwIfNoEntry: false })?.isFile()) throw new Error(`Arquivo não encontrado: ${file}`);
  const binary = testBinary();
  mkdirSync(OUT, { recursive: true });
  for (const file of files) {
    const out = resolve(join(OUT, `${slug(file)}.json`));
    const previous = existsSync(out) ? JSON.parse(readFileSync(out, "utf8")) : null;
    const timed = process.platform === "darwin" ? ["/usr/bin/time", "-l"] : process.platform === "linux" ? ["/usr/bin/time", "-v"] : [];
    const [command, ...args] = [...timed, binary, "community_template_journey", "--ignored", "--nocapture"];
    const run = spawnSync(command, args, {
      encoding: "utf8", maxBuffer: 1 << 28,
      env: { ...process.env, FIGMIFY_FIG: file, FIGMIFY_AUDIT_OUT: out },
    });
    if (run.error) throw run.error;
    if (run.status !== 0) {
      process.stderr.write(run.stdout + run.stderr);
      process.exitCode = 1;
      continue;
    }
    const report = JSON.parse(readFileSync(out, "utf8"));
    console.log(summary(report, peakMemory(run.stderr)));
    if (previous) {
      const changed = changes(previous, report);
      console.log(["Em relação à medição anterior deste arquivo:", "", ...(changed.length ? changed : ["- Os números estáveis não mudaram."]), ""].join("\n"));
    }
  }
}
