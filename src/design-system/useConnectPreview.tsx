import { useEffect, useMemo, useRef, useState } from "react";
import { Play, RefreshCw, Square } from "lucide-react";
import type { ScannedComponent } from "../types";
import { appearanceProps, type IsolatedExample, type MeasureLinks, isLivePreviewRunning, isRepoScannedComponent, type InspectorStateSnapshot } from "../lib/componentWorkbench";
import { useStyleChanges } from "./ComponentStyleFix";
import { LiveComponentPreview } from "./LiveComponentPreview";
import { useWorkbenchPreview } from "./useWorkbenchPreview";

const control = "inline-flex items-center gap-1.5 rounded-md border border-line bg-panel px-2 py-1.5 text-[11px] font-medium text-body hover:border-accent disabled:opacity-50";

const ISOLATED_ISSUES: Record<string, string> = {
  load: "A prévia isolada não carregou o arquivo do componente.",
  render: "O componente falhou ao renderizar isolado. Configure os providers em Analisar todos → Contexto das prévias.",
  context: "O componente falhou dentro dos providers configurados.",
  provider: "Um provider configurado não está no catálogo atual.",
  providerTimeout: "Os providers configurados não terminaram de renderizar.",
  timeout: "O componente não terminou de renderizar isolado.",
  root: "O componente isolado não desenhou um elemento único e visível.",
};

export function useConnectPreview(
  active: boolean,
  component: ScannedComponent | null,
  props: Record<string, string>,
  overlay: boolean,
  onCodeChanged: () => void,
  fallback?: ScannedComponent,
  isolate: IsolatedExample | null = null,
  unwritten?: Record<string, string>
) {
  const local = component && isRepoScannedComponent(component) ? component : null;
  const measureRef = useRef<MeasureLinks>(null);
  const host = local ?? fallback;
  // Tokens hides this view while the user adjusts colors. Preserve the app's route and theme,
  // but never open a frame just because the user went straight to Tokens.
  const [visited, setVisited] = useState(active);
  useEffect(() => {
    if (active) setVisited(true);
  }, [active]);
  const { livePreview, liveBusy, requestStartLivePreview, handleStopLivePreview, trustDialog, errorMsg } =
    useWorkbenchPreview(visited && !!host);
  const running = isLivePreviewRunning(livePreview) ? livePreview : null;
  // A preview started elsewhere opens no frame here until the comparison is on screen.
  const [framed, setFramed] = useState(false);
  useEffect(() => {
    if (!running) setFramed(false);
    else if (active) setFramed(true);
  }, [active, running?.token]);
  const [snapshot, setSnapshot] = useState<InspectorStateSnapshot | null>(null);
  const [index, setIndex] = useState(-1);
  const [context, setContext] = useState(false);
  const [rescan, setRescan] = useState(0);
  const [timedOut, setTimedOut] = useState(false);

  // Selecting a link looks up the instance by its appearance props. The inspector mounts the
  // variant on its own only when no instance of the app looks like it.
  const comparison = useMemo(() => local ? appearanceProps(props) : {}, [props, local]);
  const selection = JSON.stringify([local?.id, comparison]);
  useEffect(() => {
    setSnapshot(null);
    setIndex(-1);
    setContext(false);
  }, [selection, running?.token]);
  const current = running && snapshot?.componentId === local?.id ? snapshot : null;
  const instance = JSON.stringify([selection, current?.instanceIndex, current?.currentPath]);
  const changes = useStyleChanges(running && active ? local?.id : undefined, instance, onCodeChanged);
  const count = current?.instanceCount ?? 0;
  const isolated = current?.isolated === true;
  const mismatch = !isolated && count > 0 && !current?.propsMatch;
  const canMeasure = !!current?.rect && (isolated || count > 0 && !mismatch);
  useEffect(() => {
    setTimedOut(false);
    if (!running || current) return;
    const timer = setTimeout(() => setTimedOut(true), 8000);
    return () => clearTimeout(timer);
  }, [running?.token, current === null, selection, rescan]);

  const controls = local && running && (
    <div className="flex flex-wrap items-center gap-1.5 border-b border-line px-2 py-1.5 text-[11px] text-body">
      <span className="mr-auto font-semibold text-success">React · Vite</span>
      {count > 0 && (
        <select className={control} aria-label="Instância React" value={index < count ? index : -1}
          onChange={(event) => {
            setSnapshot(null);
            setIndex(Number(event.target.value));
          }}>
          <option value={-1}>Auto · {isolated ? "isolado" : `${(current?.instanceIndex ?? 0) + 1}/${count}`}</option>
          {Array.from({ length: count }, (_, i) => <option key={i} value={i}>Instância {i + 1}</option>)}
        </select>
      )}
      {!overlay && (count > 0 || isolated || context) && (
        <button className={control} aria-pressed={context} onClick={() => setContext(!context)}>
          {context ? "Focar" : "Na página"}
        </button>
      )}
      <button className={control} title="Reinspecionar componente" aria-label="Reinspecionar componente" onClick={() => {
        setSnapshot(null);
        changes.refresh();
        setRescan((v) => v + 1);
      }}><RefreshCw size={13} /></button>
      <button className={control} title="Parar prévia" aria-label="Parar prévia" disabled={liveBusy} onClick={handleStopLivePreview}>
        <Square size={12} />
      </button>
    </div>
  );

  const frame = host && running && (active || framed) ? (
    <LiveComponentPreview
      key={running.baseUrl}
      baseUrl={running.baseUrl}
      token={running.token}
      component={host}
      measureRef={measureRef}
      comparison={comparison}
      unwritten={unwritten}
      isolate={local && !(context && !overlay) ? isolate : null}
      stylePlan={changes.plan}
      instanceIndex={index}
      viewport="desktop"
      viewMode={context && !overlay ? "context" : "focus"}
      highlight={context && !overlay}
      pickMode={false}
      rescanNonce={rescan}
      inspectorState={current}
      onReset={() => setSnapshot(null)}
      onInspectorState={setSnapshot}
      onPickComponent={() => {}}
    />
  ) : null;
  const placeholder = local && frame ? null : (
    <div className="flex max-w-xs flex-col items-center gap-3 p-4 text-center text-xs text-muted">
      {!local ? (component ? "Este item existe apenas no perfil. Vincule um export TSX do projeto para inspecioná-lo." :
        "Escolha um componente do repositório.") : <>
        <p>{errorMsg || livePreview?.error || livePreview?.unsupportedReason ||
          (!livePreview ? "Verificando projeto…" : livePreview.plan ?
            "Abra o app local para comparar cores, tipografia, espaçamentos e raios com o Figma." : "Prévia indisponível. Selecione um projeto React com Vite.")}</p>
        {livePreview?.plan && (
          <button className="flex items-center gap-2 rounded-lg bg-action px-3 py-2 font-semibold text-white disabled:opacity-50"
            disabled={liveBusy} onClick={requestStartLivePreview}>
            <Play size={14} />{liveBusy ? "Aguarde…" : "Iniciar prévia real"}
          </button>
        )}
      </>}
    </div>
  );

  const isolatedIssue = isolated && current?.issue
    ? ISOLATED_ISSUES[current.issue] ?? "Não foi possível montar o componente isolado." : null;
  const notice = running && local && (
    errorMsg || isolatedIssue || (timedOut ? "O inspetor não respondeu. Confira se o app carregou e reinspecione o componente."
      : mismatch ? "As props visuais da instância não correspondem ao vínculo. Selecione outra instância ou revise as props."
      : !isolated && count > 0 && !current?.rect ? "A instância está oculta. Abra a página em que ela aparece."
      : canMeasure && !current.colors ? "A comparação de cores requer um único elemento opaco." : null)
  );

  // Keep the same iframe mounted when a link has no local export. The report still needs its route and theme.
  const stage = <>
    {placeholder}
    {frame && <div className={local ? "contents" : "pointer-events-none invisible absolute inset-0"} inert={!local}>{frame}</div>}
  </>;
  return { measureRef, running: !!running, start: livePreview?.plan && !liveBusy ? requestStartLivePreview : null,
    stage, controls, notice, trustDialog, canMeasure, changes, colors: canMeasure ? current.colors : null,
    metrics: canMeasure ? current.metrics : null,
    evidence: canMeasure ? current.evidence : null };
}
