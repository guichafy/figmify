import { useImperativeHandle, type Ref, useEffect, useMemo, useRef, useState } from "react";
import {
  buildWorkbenchAppUrl,
  computeInspectorTransform,
  VIEWPORT_WIDTH_BY_PRESET,
  type InspectorStateSnapshot,
  type IsolatedExample,
  type MeasureLinks,
  type WorkbenchInspectViewMode,
  type WorkbenchViewportPreset,
} from "../lib/componentWorkbench";
import { paddingKeys, readMetrics, textKeys } from "../lib/connectMetrics";
import { readInspectorColors, readEvidence } from "../lib/connectColor";
import type { ComponentStylePlan, ScannedComponent } from "../types";

export interface ThemePreviewOverrides {
  mode: "light" | "dark";
  values: Record<string, string>;
  revision: string;
  componentKey: string;
}

interface LiveComponentPreviewProps {
  baseUrl: string;
  token: string;
  component: ScannedComponent;
  instanceIndex: number;
  viewport: WorkbenchViewportPreset;
  viewMode: WorkbenchInspectViewMode;
  highlight: boolean;
  pickMode: boolean;
  rescanNonce: number;
  measureRef?: Ref<MeasureLinks>;
  comparison?: Record<string, string>;
  /** What a prop of `comparison` means on an instance that leaves it out. */
  unwritten?: Record<string, string>;
  /** Draws the variant on its own when the app has no instance that looks like it. */
  isolate?: IsolatedExample | null;
  themeOverrides?: ThemePreviewOverrides;
  stylePlan?: ComponentStylePlan | null;
  onReset?: () => void;
  inspectorState: InspectorStateSnapshot | null;
  onInspectorState: (state: InspectorStateSnapshot) => void;
  onPickComponent: (componentId: string, instanceIndex: number) => void;
}

export function LiveComponentPreview({
  baseUrl,
  token,
  component,
  instanceIndex,
  viewport,
  viewMode,
  highlight,
  pickMode,
  rescanNonce,
  comparison,
  unwritten,
  isolate,
  themeOverrides,
  measureRef,
  stylePlan,
  onReset,
  inspectorState,
  onInspectorState,
  onPickComponent,
}: LiveComponentPreviewProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);
  const callbacks = useRef({ onReset, onInspectorState, onPickComponent });
  callbacks.current = { onReset, onInspectorState, onPickComponent };
  const requestId = useRef(0);
  const readyRef = useRef(false);
  const [stageSize, setStageSize] = useState({ width: 960, height: 520 });
  const [iframeLoaded, setIframeLoaded] = useState(false);

  const viewportWidth = VIEWPORT_WIDTH_BY_PRESET[viewport];

  const targetOrigin = useMemo(() => {
    try {
      return new URL(baseUrl).origin;
    } catch {
      return "";
    }
  }, [baseUrl]);

  // Keep iframe URL anchored to the running app root so switching inspected components
  // never reloads the application or loses route/provider state.
  const appUrl = useMemo(() => buildWorkbenchAppUrl(baseUrl, token), [baseUrl, token]);

  const latestCmdRef = useRef<Record<string, unknown> & { themeOverrides?: ThemePreviewOverrides }>({});
  latestCmdRef.current = {
    componentId: component.id,
    comparison,
    unwritten,
    isolate,
    themeOverrides,
    stylePlan,
    instanceIndex,
    highlight,
    spotlight: viewMode === "context" && highlight,
    pickMode,
  };

  useImperativeHandle(measureRef, () => (queries, plans, context, signal, onProgress) => new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const win = iframeRef.current?.contentWindow;
    if (!readyRef.current || !win || !targetOrigin) {
      reject(new Error("Aguarde a prévia do Vite carregar e analise novamente."));
      return;
    }
    const id = crypto.randomUUID();
    function cleanup() {
      window.clearTimeout(timer);
      window.removeEventListener("message", receive);
      signal.removeEventListener("abort", cancel);
    }
    function cancel() {
      cleanup();
      win?.postMessage({ type: "figmify:cancel-links", requestId: id, token }, targetOrigin);
      reject(signal.reason ?? new Error("O inspetor não respondeu. Confira a prévia e analise novamente."));
    }
    // Bound inactivity even for a large catalog if a navigation replaces the inspector.
    let timer = window.setTimeout(cancel, 15000);
    let completed = -1;
    signal.addEventListener("abort", cancel, { once: true });
    function receive(event: MessageEvent) {
      if (event.origin !== targetOrigin || event.source !== win || event.data?.requestId !== id) return;
      if (event.data.type === "figmify:linked-progress") {
        const done = event.data.done;
        if (!Number.isInteger(done) || done <= completed || done > queries.length) return;
        completed = done;
        window.clearTimeout(timer);
        timer = window.setTimeout(cancel, 15000);
        onProgress(done);
        return;
      }
      if (event.data.type !== "figmify:linked-results" || !Array.isArray(event.data.results)
          || event.data.results.length !== queries.length) return;
      cleanup();
      resolve(event.data.results.map((result: Record<string, unknown>) => ({
        colors: readInspectorColors(result?.colors), metrics: readMetrics(result?.metrics),
        evidence: readEvidence(result?.evidence), issue: typeof result?.issue === "string" ? result.issue : undefined,
        isolated: result?.isolated === true,
        inherited: textKeys.filter((key) => Array.isArray(result?.inherited) && result.inherited.includes(key)),
        insets: Object.fromEntries(paddingKeys.flatMap((key) => {
          const value = (result?.insets as Record<string, unknown> | undefined)?.[key];
          return typeof value === "number" && Number.isFinite(value) ? [[key, value]] : [];
        })),
      })));
    }
    window.addEventListener("message", receive);
    win.postMessage({ type: "figmify:measure-links", requestId: id, token, queries, plans, context }, targetOrigin);
  }), [targetOrigin, token]);

  const sendUpdate = () => {
    const win = iframeRef.current?.contentWindow;
    if (!win || !targetOrigin) return;
    win.postMessage(
      {
        type: "figmify:inspector-update",
        token,
        ...latestCmdRef.current,
        requestId: ++requestId.current,
      },
      targetOrigin,
    );
  };

  useEffect(() => {
    readyRef.current = false;
    setIframeLoaded(false);
  }, [baseUrl, token]);

  useEffect(() => {
    const el = stageRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      const width = el.clientWidth;
      const height = el.clientHeight;
      if (width > 0 && height > 0) {
        setStageSize({ width, height });
      }
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (!targetOrigin || event.origin !== targetOrigin) return;
      if (event.source !== iframeRef.current?.contentWindow) return;
      const data = event.data as Record<string, unknown> | null;
      if (!data || typeof data !== "object") return;

      if (data.type === "figmify:inspector-ready") {
        readyRef.current = true;
        setIframeLoaded(true);
        sendUpdate();
      } else if (data.type === "figmify:inspector-state") {
        const theme = latestCmdRef.current.themeOverrides;
        if (theme && (data.themeRevision !== theme.revision || data.isolated !== true)) return;
        if ((theme || latestCmdRef.current.comparison) &&
            (data.requestId !== requestId.current || data.componentId !== latestCmdRef.current.componentId)) return;
        readyRef.current = true;
        setIframeLoaded(true);
        callbacks.current.onInspectorState({
          colors: readInspectorColors(data.colors),
          metrics: readMetrics(data.metrics),
          evidence: readEvidence(data.evidence),
          propsMatch: data.propsMatch === true,
          isolated: data.isolated === true,
          issue: typeof data.issue === "string" ? data.issue : undefined,
          componentId: String(data.componentId ?? ""),
          instanceIndex: Number(data.instanceIndex ?? 0),
          instanceCount: Number(data.instanceCount ?? 0),
          rect: (data.rect as InspectorStateSnapshot["rect"]) ?? null,
          viewportWidth: Number(data.viewportWidth ?? viewportWidth),
          viewportHeight: Number(data.viewportHeight ?? 900),
          runtimeProps: Array.isArray(data.runtimeProps)
            ? (data.runtimeProps as InspectorStateSnapshot["runtimeProps"])
            : [],
          mountedCounts:
            data.mountedCounts && typeof data.mountedCounts === "object"
              ? (data.mountedCounts as Record<string, number>)
              : {},
          currentPath: String(data.currentPath ?? "/"),
        });
      } else if (data.type === "figmify:inspector-pick") {
        const pickedId = typeof data.componentId === "string" ? data.componentId : "";
        const pickedIndex = typeof data.instanceIndex === "number" ? data.instanceIndex : 0;
        if (pickedId) {
          callbacks.current.onPickComponent(pickedId, pickedIndex);
        }
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [targetOrigin, token]);

  useEffect(() => {
    if (!readyRef.current) return;
    sendUpdate();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [component.id, instanceIndex, highlight, viewMode, pickMode, targetOrigin, token, comparison, unwritten, isolate, stylePlan, themeOverrides]);

  useEffect(() => {
    if (rescanNonce === 0) return;
    const win = iframeRef.current?.contentWindow;
    if (!win || !targetOrigin) return;
    win.postMessage({ type: "figmify:inspector-rescan", token }, targetOrigin);
  }, [rescanNonce, targetOrigin, token]);

  const activeState = inspectorState && inspectorState.componentId === component.id ? inspectorState : null;
  const activeRect = activeState?.rect ?? null;
  const isolated = activeState?.isolated === true;
  const missing = !isolated && activeState?.instanceCount === 0;

  const transform = computeInspectorTransform({
    stageWidth: stageSize.width,
    stageHeight: stageSize.height,
    viewportWidth,
    viewMode: missing ? "context" : viewMode,
    rect: activeRect,
  });

  // Keep Code Connect aligned with FigmaMiniPreview. The theme also shows outer rings and shadows.
  const margin = themeOverrides ? 40 : 0;
  const crop = (comparison || themeOverrides) && viewMode === "focus" && activeRect ? {
    left: activeRect.left - margin, top: activeRect.top - margin,
    width: activeRect.width + 2 * margin, height: activeRect.height + 2 * margin,
  } : null;
  if (crop) {
    const width = themeOverrides ? stageSize.width : Math.min(stageSize.width, 360);
    const height = themeOverrides ? stageSize.height : 170;
    transform.scale = Math.min(1, width / crop.width, height / crop.height);
    transform.translateX = stageSize.width / 2 - (crop.left + crop.width / 2) * transform.scale;
    transform.translateY = stageSize.height / 2 - (crop.top + crop.height / 2) * transform.scale;
  }

  return (
    <div className="flex min-h-0 w-full flex-1 flex-col">
      {isolated && !themeOverrides && (
        <div role="status" className="shrink-0 border-b border-accent/30 bg-selected px-4 py-1.5 text-xs text-accent">
          <strong>Isolado via Vite</strong> · o app não mostra <code>&lt;{component.name} /&gt;</code> com esta aparência agora.
        </div>
      )}
      {missing && (
        <div
          role="status"
          className="shrink-0 border-b border-warning/30 bg-warning/10 px-4 py-2 text-xs text-warning"
        >
          <code>&lt;{component.name} /&gt;</code> não está montado nesta tela do app. Navegue na
          prévia abaixo (ex.: abra outra rota ou modal) — a detecção acompanha o DOM em tempo real.
        </div>
      )}
      {pickMode && (
        <div
          role="status"
          className="shrink-0 border-b border-success/30 bg-success/10 px-4 py-1.5 text-xs text-success"
        >
          Modo inspetor ativo: passe o mouse sobre a página e clique em qualquer elemento para
          selecionar seu componente React.
        </div>
      )}
      <div
        ref={stageRef}
        className={themeOverrides ? "relative min-h-0 w-full flex-1 overflow-hidden" :
          comparison ? "relative min-h-56 w-full flex-1 overflow-hidden" : "relative min-h-[380px] w-full flex-1 overflow-hidden bg-workspace"}
      >
        {!iframeLoaded && (
          <div
            role="status"
            className="pointer-events-none absolute top-3 right-3 z-10 rounded-full border border-line bg-panel/95 px-2.5 py-1 text-[11px] font-medium text-muted shadow-sm"
          >
            Carregando app real…
          </div>
        )}
        <iframe
          ref={iframeRef}
          title={themeOverrides ? `Prévia do tema: ${component.name}` : `Prévia real do app: ${component.name}`}
          inert={!!themeOverrides}
          tabIndex={themeOverrides ? -1 : undefined}
          src={appUrl}
          onLoad={() => {
            setIframeLoaded(true);
            callbacks.current.onReset?.();
            readyRef.current = true;
            sendUpdate();
          }}
          style={{
            width: `${transform.iframeWidth}px`,
            height: `${transform.iframeHeight}px`,
            transform: `translate(${transform.translateX}px, ${transform.translateY}px) scale(${transform.scale})`,
            transformOrigin: "0 0",
            clipPath: crop ? `inset(${crop.top}px ${transform.iframeWidth - crop.left - crop.width}px ${transform.iframeHeight - crop.top - crop.height}px ${crop.left}px)` : undefined,
          }}
          className="absolute top-0 left-0 block max-w-none border-0 bg-white"
        />
      </div>
    </div>
  );
}
