import { useEffect, useMemo, useRef, useState } from "react";
import {
  buildWorkbenchAppUrl,
  computeInspectorTransform,
  VIEWPORT_WIDTH_BY_PRESET,
  type InspectorStateSnapshot,
  type WorkbenchInspectViewMode,
  type WorkbenchViewportPreset,
} from "../lib/componentWorkbench";
import type { ScannedComponent } from "../types";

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
  inspectorState,
  onInspectorState,
  onPickComponent,
}: LiveComponentPreviewProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);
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

  const latestCmdRef = useRef({
    componentId: component.id,
    instanceIndex,
    highlight,
    spotlight: viewMode === "context" && highlight,
    pickMode,
  });
  latestCmdRef.current = {
    componentId: component.id,
    instanceIndex,
    highlight,
    spotlight: viewMode === "context" && highlight,
    pickMode,
  };

  const sendUpdate = () => {
    const win = iframeRef.current?.contentWindow;
    if (!win || !targetOrigin) return;
    win.postMessage(
      {
        type: "figmify:inspector-update",
        token,
        ...latestCmdRef.current,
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
        readyRef.current = true;
        setIframeLoaded(true);
        onInspectorState({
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
          onPickComponent(pickedId, pickedIndex);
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
  }, [component.id, instanceIndex, highlight, viewMode, pickMode, targetOrigin, token]);

  useEffect(() => {
    if (rescanNonce === 0) return;
    const win = iframeRef.current?.contentWindow;
    if (!win || !targetOrigin) return;
    win.postMessage({ type: "figmify:inspector-rescan", token }, targetOrigin);
  }, [rescanNonce, targetOrigin, token]);

  const activeRect =
    inspectorState && inspectorState.componentId === component.id ? inspectorState.rect : null;
  const activeCount =
    inspectorState && inspectorState.componentId === component.id
      ? inspectorState.instanceCount
      : null;

  const transform = computeInspectorTransform({
    stageWidth: stageSize.width,
    stageHeight: stageSize.height,
    viewportWidth,
    viewMode: activeCount === 0 ? "context" : viewMode,
    rect: activeRect,
  });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {activeCount === 0 && (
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
        className="relative min-h-[380px] w-full flex-1 overflow-hidden bg-workspace"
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
          title={`Prévia real do app: ${component.name}`}
          src={appUrl}
          onLoad={() => {
            setIframeLoaded(true);
            if (!readyRef.current) {
              readyRef.current = true;
              sendUpdate();
            }
          }}
          style={{
            width: `${transform.iframeWidth}px`,
            height: `${transform.iframeHeight}px`,
            transform: `translate(${transform.translateX}px, ${transform.translateY}px) scale(${transform.scale})`,
            transformOrigin: "0 0",
          }}
          className="block border-0 bg-white transition-transform duration-150 ease-out"
        />
      </div>
    </div>
  );
}
