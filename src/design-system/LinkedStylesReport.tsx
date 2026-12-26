import { useEffect, useRef, useState } from "react";
import { ArrowRight, ClipboardCheck, RefreshCw, SlidersHorizontal, Undo2, X } from "lucide-react";
import type { CodeConnectEntry, ComponentStylePlan, DesignSystemProfile, DesignToken, FigNode, ParsedFigDocument, ScannedComponent } from "../types";
import { findFigmaNodeForPreview } from "../lib/figmaGeometry";
import { componentDefaults, figmaVariants } from "../lib/codeConnectVariants";
import { mappedProps } from "../lib/componentSnippet";
import { appearanceProps, isolatedProps, isRepoScannedComponent, unwrittenDefaults, type LinkedReading } from "../lib/componentWorkbench";
import { analyzeLinks, confirmedFixes, linkedSelection, type LinkedReport, type ReportRow } from "../lib/linkedStyles";
import { providerKey, readContext, resolveContext, type PreviewContext } from "../lib/previewContext";
import { PreviewContextForm } from "./PreviewContextForm";
import { api } from "../lib/tauri";
import type { useConnectPreview } from "./useConnectPreview";

interface Props {
  storageKey: string;
  onOpenComponentCode: (component: ScannedComponent) => void;
  onInspect: (id: string) => void;
  hasDraft: boolean;
  entries: CodeConnectEntry[];
  documents: ParsedFigDocument[];
  catalog: ScannedComponent[];
  selection: FigNode | null;
  selectionId?: string;
  tokens: DesignToken[];
  profile: DesignSystemProfile | null;
  live: ReturnType<typeof useConnectPreview>;
}

type Result = { report: LinkedReport; plans: Record<string, ComponentStylePlan> };
const control = "inline-flex items-center justify-center gap-1.5 rounded-lg border border-line px-3 py-2 font-medium text-body hover:bg-hover disabled:opacity-50";
const action = "rounded-lg bg-action px-4 py-2 font-semibold text-white hover:bg-action-hover disabled:opacity-50";
const filters = ["Todos", "Divergentes", "Sem diferenças", "Incompletos"] as const;

function group(row: ReportRow) {
  return row.differences.length ? 1 : row.issue || row.unknown.length || row.check.length ? 3 : 2;
}

function Reading({ value }: { value: string }) {
  return <code className="inline-flex items-center gap-1.5 break-all text-ink">
    {value.startsWith("#") && <span className="size-3 shrink-0 rounded-sm border border-line" style={{ backgroundColor: value }} />}
    {value}
  </code>;
}

function Findings({ items }: { items: ReportRow["differences"] }) {
  const groups = new Map<string, typeof items>();
  for (const item of items) {
    const reason = item.reason ?? "";
    if (!groups.has(reason)) groups.set(reason, []);
    groups.get(reason)!.push(item);
  }
  return [...groups].map(([reason, findings]) => (
    <div key={reason} className="rounded-lg bg-surface px-3 py-2">
      {reason && <p className="mb-1.5 text-muted">{reason}</p>}
      {findings.map((diff, i) => <div key={i} className="grid grid-cols-[1.2fr_1fr_1fr] items-center gap-2 py-1 text-body">
        <span>{diff.label}</span><span>React <Reading value={diff.actual} /></span>
        <span>Figma <Reading value={diff.target} /></span>
      </div>)}
    </div>
  ));
}

export function LinkedStylesReport({ entries, documents, catalog, selection, selectionId, tokens, profile, live,
  storageKey, onOpenComponentCode, onInspect, hasDraft }: Props) {
  const [context, setContext] = useState(() => {
    try { return readContext(storageKey); } catch { return null; }
  });
  const [configuring, setConfiguring] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [review, setReview] = useState(false);
  const [filter, setFilter] = useState(0);
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [excluded, setExcluded] = useState(new Set<string>());
  const [choices, setChoices] = useState<Record<string, string>>({});
  const { changes } = live;
  const loading = !!busy || changes.busy;

  const scanController = useRef<AbortController | null>(null);
  useEffect(() => () => scanController.current?.abort(), []);

  async function scan(signal: AbortSignal, config: PreviewContext, verify = false): Promise<Result> {
    const runtime = resolveContext(config, catalog, true);
    const targets = entries.map((entry) => {
      const layer = (selectionId === entry.id && selection) ||
        findFigmaNodeForPreview(documents, entry.figmaComponentKey, entry.figmaNamePattern)?.node;
      // A set only frames its variants. Its first one stands for the link.
      const node = figmaVariants(layer)[0]?.node ?? layer;
      const candidates = catalog.filter((c) => isRepoScannedComponent(c) && c.name === entry.componentName.trim()
        && c.importPath === entry.importPath.trim() && c.exportType === entry.exportType);
      const comp = candidates.length === 1 ? candidates[0] : undefined;
      const issue = !node ? "Camada não encontrada no Figma" : !comp ? candidates.length ? "Export ambíguo" : "TSX fora do catálogo"
        : !live.running ? "Inicie a prévia real" : undefined;
      const values = node?.instanceRef?.componentPropValues;
      const props = mappedProps(entry.propMappings, node?.instanceRef?.overrides, node?.variantProperties, values,
        values ? {} : componentDefaults(layer));
      return { id: entry.id, label: entry.figmaNamePattern || entry.componentName, component: entry.componentName,
        componentId: comp?.id, path: comp?.filePath, node, issue,
        comparison: appearanceProps(props), unwritten: unwrittenDefaults(entry.propMappings), props: comp ? isolatedProps(props, entry.propMappings, comp.props) : null };
    });
    const ids = new Set(targets.flatMap(({ componentId, issue }) => componentId && !issue ? [componentId] : []));
    const plans = ids.size ? await api.planLinkedStyles([...ids]) : {};
    const readings: (LinkedReading | undefined)[] = [];
    const read = async (retry = false) => {
      signal.throwIfAborted();
      // A disposable root imported the saved module afresh. Only live page
      // instances need HMR polling, which must not repeat isolated effects.
      const pending = targets.flatMap(({ componentId, comparison, unwritten, props, issue }, index) =>
        componentId && !issue && !(retry && readings[index]?.isolated)
          ? [{ index, query: { componentId, comparison, unwritten, props } }] : []);
      if (pending.length) {
        const measure = live.measureRef.current;
        if (!measure) throw new Error("Aguarde a prévia real e analise novamente.");
        const values = await measure(pending.map((item) => item.query), plans, runtime, signal, (done) => {
          setBusy(`Medindo vínculos no Vite · ${done} de ${pending.length}`);
        });
        pending.forEach(({ index }, i) => { readings[index] = values[i]; });
      }
      return analyzeLinks(targets, readings, plans, tokens, profile);
    };
    let report = await read();
    // HMR can update each module separately. Only count a fix once every affected binding matches.
    if (verify && batch) {
      for (let attempt = 0; attempt < 6 && confirmedFixes(report, batch.selected) < batch.selected.length; attempt++) {
        await new Promise((resolve) => setTimeout(resolve, 300));
        report = await read(true);
      }
      const confirmed = confirmedFixes(report, batch.selected);
      setMessage(batch.selected.length === 1
        ? confirmed ? "Correção confirmada no React." : "Correção salva. A prévia ainda não confirmou a mudança."
        : `Lote aplicado · ${confirmed} de ${batch.selected.length} correções confirmadas no React.`);
    }
    return { report, plans };
  }

  function show(next: Result) {
    setResult(next);
    setReview(false);
    setFilter(0);
    setSearch("");
    setChoices({});
    setExcluded(new Set());
  }

  async function run(mode: "scan" | "apply" | "undo", config = context) {
    if (loading) return;
    if (!config) { setConfiguring(true); return; }
    scanController.current = new AbortController();
    const { signal } = scanController.current;
    if (mode === "scan") { setReview(false); setResult(null); }
    setError("");
    setMessage("");
    setBusy(mode === "undo" ? "Restaurando arquivos…" : mode === "apply" ? "Conferindo a prévia…" : "Analisando vínculos…");
    try {
      if (mode === "apply" && result && batch && !batch.conflict && batch.inputs.length) {
        const fresh = await scan(signal, config);
        signal.throwIfAborted();
        if (JSON.stringify(fresh.report) !== JSON.stringify(result.report)) {
          show(fresh);
          setError("O código ou a prévia mudou. Confira o relatório atualizado antes de aplicar.");
          return;
        }
        setBusy("Aplicando correções…");
        const failure = await changes.applyLinked(batch.inputs, batch.paths);
        if (failure) throw new Error(failure);
        setMessage("Lote salvo. Aguardando confirmação do React.");
      } else if (mode === "undo") {
        const failure = await changes.undo();
        if (failure) throw new Error(failure);
        setMessage("Lote desfeito. Os arquivos foram restaurados.");
      }
      setReview(false);
      setResult(null);
      if (mode !== "scan") {
        setBusy("Atualizando a prévia…");
        // Vite may remount the iframe or refresh individual exports after the write.
        await new Promise((resolve) => setTimeout(resolve, 550));
      }
      show(await scan(signal, config, mode === "apply"));
    } catch (err) {
      if (signal.aborted) return;
      setError(String(err).replace(/^(Error: |Invalid input: )+/, ""));
      setReview(false);
      setResult(null);
    } finally {
      setBusy("");
    }
  }

  const rows = result?.report.rows ?? [];
  const checkCount = rows.reduce((count, row) => count + row.check.length, 0);
  const differences = rows.reduce((count, row) => count + row.differences.length, 0);
  const batch = result && linkedSelection(result.report, choices, excluded, result.plans);
  const visible = rows.filter((row) => (!filter || group(row) === filter) &&
    [row.label, row.component, row.path].join(" ").toLowerCase().includes(search.trim().toLowerCase()));
  const labels = new Map(rows.map((row) => [row.id, row.label]));
  const canClose = !loading || !review && !changes.busy;
  const close = () => dialog.current?.close();
  function configure() {
    setConfiguring(true);
    if (!dialog.current?.open) dialog.current?.showModal();
  }
  const contextTitle = context?.providers.length ? context.providers.map(({ key }) =>
    catalog.find((item) => providerKey(item) === key)?.name ?? "Indisponível").join(" → ") : "";
  const fixByKey = new Map(batch?.items.map((item) => [item.key, item]));
  return <>
    <button type="button" className="mt-3 flex w-full items-center justify-center gap-2 rounded-lg border border-accent/35 bg-selected px-3 py-2 text-xs font-semibold text-accent hover:bg-accent/15 disabled:opacity-50"
      title={context?.isolated ? "Monta todos os vínculos no Vite com o contexto escolhido"
        : "Mede a página atual e executa os componentes ausentes com as props mapeadas no Vite"}
      disabled={loading} onClick={() => { dialog.current?.showModal(); void run("scan"); }}>
      <ClipboardCheck size={15} /> Analisar todos ({entries.length})
    </button>
    <button type="button" className="mt-1 flex w-full items-center justify-center gap-1.5 rounded-lg py-1.5 text-[11px] text-muted hover:bg-hover hover:text-ink"
      disabled={loading} onClick={configure}><SlidersHorizontal size={13} /> Contexto das prévias{contextTitle && ` (${context?.providers.length})`}</button>
    <dialog className="figmify-dialog text-xs" style={{ maxWidth: "min(860px, calc(100vw - 32px))" }}
      ref={dialog} aria-labelledby="linked-styles-title" onClose={() => { scanController.current?.abort(); setConfiguring(false); }}
      onCancel={(e) => { if (!canClose) e.preventDefault(); }}>
      {configuring ? <PreviewContextForm initial={context} storageKey={storageKey} catalog={catalog}
        onCancel={() => { if (result || error) setConfiguring(false); else close(); }}
        onSave={(config) => { setContext(config); setConfiguring(false); void run("scan", config); }} /> : <>
      <header className="shrink-0 space-y-3 border-b border-line px-5 py-4">
        <div className="flex items-center gap-3">
          <h2 id="linked-styles-title" className="mr-auto text-sm font-semibold">
            {review ? "Revisar correções dos vínculos" : "Relatório do Code Connect"}
          </h2>
          {!review && <button type="button" disabled={loading} className={control} onClick={configure}><SlidersHorizontal size={13} /> Contexto</button>}
          {!review && <button type="button" disabled={loading} className={control} onClick={() => void run("scan")}><RefreshCw size={13} /> Analisar novamente</button>}
          <button type="button" aria-label="Fechar relatório" disabled={!canClose} className="rounded p-1 text-muted hover:bg-hover" onClick={close}><X size={16} /></button>
        </div>
        <p className="text-muted">{review ? "Confira cada troca. Uma declaração compartilhada altera todos os seus usos."
          : context?.isolated ? "Todos os vínculos usam prévias isoladas com as props mapeadas."
          : "O Vite monta em prévias isoladas apenas os componentes e variantes ausentes da página."}
          {contextTitle && <span className="block truncate text-accent" title={contextTitle}>Providers · {contextTitle}</span>}</p>
        {message && <p role="status" className="font-medium text-success">{message}</p>}
        {error && <p role="alert" className="text-warning">{error}</p>}
        {busy && <p role="status" className="text-accent">{busy}</p>}
        {!review && result && <div className="flex flex-wrap items-center gap-1.5">
          {filters.map((name, index) => <button type="button" key={name} aria-pressed={filter === index}
            className={`rounded-md px-2 py-1.5 font-medium ${filter === index ? "bg-selected text-accent" : "text-muted hover:bg-hover"}`}
            onClick={() => setFilter(index)}>{name} ({index ? rows.filter((row) => group(row) === index).length : rows.length})</button>)}
          <input type="search" aria-label="Filtrar relatório" placeholder="Vínculo ou arquivo" value={search}
            className="ml-auto w-48 rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-body" onChange={(e) => setSearch(e.target.value)} />
        </div>}
        {review && batch && <div className="flex justify-between gap-2">
          <span>{batch.selected.length} de {batch.items.length} selecionadas · {batch.paths.length} {batch.paths.length === 1 ? "arquivo" : "arquivos"}</span>
          <button className="font-medium text-accent" type="button" disabled={loading} onClick={() =>
            setExcluded(excluded.size ? new Set() : new Set(batch.items.map((item) => item.key)))}>
            {excluded.size ? "Selecionar todas" : "Limpar seleção"}
          </button>
        </div>}
      </header>
      <div className="figmify-scroll min-h-0 divide-y divide-line overflow-y-auto">
        {!review && result && !visible.length && <p className="p-5 text-muted">Nenhum vínculo corresponde ao filtro.</p>}
        {!review && visible.map((row) => (
          <section key={row.id} aria-label={row.label} className="space-y-2 px-5 py-3.5">
            <div className="flex flex-wrap items-center gap-2">
              <strong>{row.label}</strong><code className="text-muted">&lt;{row.component} /&gt;</code>
              {row.source && <span className={`rounded-full px-2 py-0.5 text-[11px] ${row.source === "isolated" ? "bg-selected text-accent" : "bg-surface text-muted"}`}>
                {row.source === "isolated" ? "Isolado via Vite" : "Na página"}
              </span>}
              <span className={`ml-auto max-w-full font-medium ${group(row) === 1 ? "text-warning" : group(row) === 2 ? "text-success" : "text-muted"}`}>
                {row.issue || (row.differences.length ? row.differences.length + (row.differences.length === 1 ? " diferença" : " diferenças")
                  : row.check.length ? "A conferir" : row.unknown.length ? "Comparação parcial" : "Sem diferenças")}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-3 text-[11px]">
              <code className="mr-auto break-all text-muted">{row.path}</code>
              {hasDraft ? <span className="text-muted">Salve o rascunho para navegar.</span> : <>
                <button type="button" className="text-accent hover:underline" onClick={() => { close(); onInspect(row.id); }}>Rever vínculo</button>
                {row.path && <button type="button" className="text-accent hover:underline" onClick={() => {
                  const component = catalog.find((item) => item.filePath === row.path && item.name === row.component);
                  if (component) { close(); onOpenComponentCode(component); }
                }}>Abrir TSX</button>}
              </>}
            </div>
            {row.differences.filter((diff) => !diff.reason).map((diff, i) => {
              const fix = diff.key ? fixByKey.get(diff.key) : undefined;
              return <div key={i} className="grid grid-cols-[1fr_1fr_1fr_1.35fr] items-center gap-2 rounded-lg bg-surface px-3 py-2 text-body">
                <span>{diff.label}</span><span>React <Reading value={diff.actual} /></span>
                <span>Figma <Reading value={diff.target} /></span>
                <code className="wrap-anywhere text-accent">{diff.reason || fix?.token || "Escolher token na revisão"}</code>
              </div>;
            })}
            <Findings items={row.differences.filter((diff) => diff.reason)} />
            {row.check.length > 0 && <>
              <p className="text-muted">A conferir · {row.check.length} {row.check.length === 1 ? "medida" : "medidas"} fora da contagem de diferenças e do lote</p>
              <Findings items={row.check} />
            </>}
            {row.unknown.length > 0 && <p className="text-muted">Sem medição · {row.unknown.join(", ")}</p>}
          </section>
        ))}
        {review && batch && [...new Set(batch.items.map((item) => item.path))].map((path) => (
          <section key={path} aria-label={path} className="divide-y divide-line px-5">
            <h3 className="break-all py-3 font-mono text-xs font-semibold">{path}</h3>
            {batch.items.filter((item) => item.path === path).map((item) => (
              <div key={item.key} className="flex items-start gap-3 py-3">
                <input type="checkbox" className="size-4 shrink-0 accent-action" aria-label={item.label}
                  disabled={!item.token || loading} checked={item.selected} onChange={(event) => {
                    const next = new Set(excluded);
                    if (event.target.checked) next.delete(item.key);
                    else next.add(item.key);
                    setExcluded(next);
                  }} />
                <div className="min-w-0 flex-1 space-y-1.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <strong className="wrap-anywhere">{item.links.map((id) => labels.get(id)).join(" · ")} / {item.label}</strong>
                    <span className="inline-flex items-center gap-2"><Reading value={item.actual} /><ArrowRight size={12} /><Reading value={item.target} /></span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2 text-muted">
                    Linha {item.line} · {item.property}
                    <code className="break-all line-through">{item.before}</code><ArrowRight size={12} />
                    <code className="break-all text-success">{item.after}</code>
                    {item.options.length > 1 && <select className="ml-auto max-w-52 rounded border border-line bg-panel p-1 text-ink" disabled={loading}
                      aria-label={"Token para " + item.label} value={item.token} onChange={(e) => setChoices({ ...choices, [item.key]: e.target.value })}>
                      {!item.suggested && <option value="">Escolher token</option>}
                      {item.options.map((token) => <option key={token}>{token}</option>)}
                    </select>}
                  </div>
                </div>
              </div>
            ))}
          </section>
        ))}
      </div>
      <footer className="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-4">
        {!review && changes.linked && <button className={control + " mr-auto"} type="button" disabled={loading} onClick={() => void run("undo")}><Undo2 size={13} /> Desfazer tudo</button>}
        {!live.running && live.start && <button type="button" className={action} onClick={() => { close(); live.start?.(); }}>Iniciar prévia real</button>}
        {review && batch?.conflict && <p role="alert" className="mr-auto max-w-sm text-warning">Desmarque as medidas relativas à fonte nos componentes que também mudarão de tamanho de fonte.</p>}
        {!review && result && <span className="mr-auto text-muted">
          {rows.length} {rows.length === 1 ? "vínculo analisado" : "vínculos analisados"} · {differences} {differences === 1 ? "diferença" : "diferenças"}
          {checkCount > 0 && ` · ${checkCount} a conferir`}
        </span>}
        {!review && batch && batch.items.length > 0 && <button type="button" className={action} disabled={loading}
          onClick={() => setReview(true)}>Revisar lote completo ({batch.items.length})</button>}
        {review && batch && <>
          <button type="button" className={control} disabled={loading} onClick={() => setReview(false)}>Voltar</button>
          <button type="button" className={action} disabled={loading || batch.conflict || !batch.selected.length}
            onClick={() => void run("apply")}>Aplicar {batch.selected.length} {batch.selected.length === 1 ? "correção" : "correções"}</button>
        </>}
      </footer>
      </>}
    </dialog>
  </>;
}
