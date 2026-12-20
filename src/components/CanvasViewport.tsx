import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Component,
  Eye,
  Frame,
  Hand,
  Layers,
  Maximize2,
  MousePointer2,
  Ruler,
  Search,
  ShieldCheck,
  Type,
} from "lucide-react";
import {
  buildFrameGeometryIndex,
  computeRedlineMeasurements,
  findCodeConnectEntry,
  isComponentLike,
  type NodeBounds,
} from "../lib/figmaGeometry";
import type {
  CodeConnectRegistry,
  DesignIRDocument,
  FigNode,
  Paint,
} from "../types";

export type CanvasTool = "select" | "hand" | "measure" | "zoom";

interface CanvasViewportProps {
  docName: string | null;
  rootFrame: FigNode | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  codeConnect: CodeConnectRegistry;
  frameIr: DesignIRDocument | null;
  onSelectNode: (nodeId: string) => void;
  onHoverNode: (nodeId: string | null) => void;
}

const RULER_SIZE = 20;
const MIN_ZOOM = 0.2;
const MAX_ZOOM = 4.0;

function paintToCss(paints: Paint[]): string | undefined {
  const solid = paints.find((p) => p.visible && p.paintType === "SOLID" && p.color);
  if (!solid?.color) return undefined;
  const r = Math.round(solid.color.r * 255);
  const g = Math.round(solid.color.g * 255);
  const b = Math.round(solid.color.b * 255);
  const a = +(solid.color.a * solid.opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

function pickRulerStep(zoom: number): number {
  const minScreenPx = 56;
  const candidates = [5, 10, 25, 50, 100, 200, 500, 1000];
  for (const step of candidates) {
    if (step * zoom >= minScreenPx) return step;
  }
  return 1000;
}

export function CanvasViewport({
  docName,
  rootFrame,
  selectedNodeId,
  hoveredNodeId,
  codeConnect,
  frameIr,
  onSelectNode,
  onHoverNode,
}: CanvasViewportProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [stageSize, setStageSize] = useState({ width: 900, height: 640 });
  const [zoom, setZoom] = useState(0.8);
  const [pan, setPan] = useState({ x: 80, y: 64 });
  const [tool, setTool] = useState<CanvasTool>("select");
  const [spacePressed, setSpacePressed] = useState(false);
  const [altPressed, setAltPressed] = useState(false);
  const [isPanning, setIsPanning] = useState(false);
  const [showOverlay, setShowOverlay] = useState(true);
  const [showRulers, setShowRulers] = useState(true);
  const [showGrid, setShowGrid] = useState(true);
  const [zoomMenuOpen, setZoomMenuOpen] = useState(false);
  const [cursorCanvasPos, setCursorCanvasPos] = useState<{ x: number; y: number } | null>(
    null
  );

  const panDragRef = useRef<{
    startX: number;
    startY: number;
    origPanX: number;
    origPanY: number;
  } | null>(null);

  const geometry = useMemo(() => buildFrameGeometryIndex(rootFrame), [rootFrame]);

  const effectiveTool: CanvasTool = spacePressed
    ? "hand"
    : altPressed && tool !== "zoom"
      ? "measure"
      : tool;

  // Measure canvas stage container cleanly via ResizeObserver
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      setStageSize({ width: rect.width, height: rect.height });
    };
    update();
    const obs = new ResizeObserver(update);
    obs.observe(el);
    return () => obs.disconnect();
  }, [rootFrame?.id]);

  // Fit frame neatly inside canvas viewport
  const fitToScreen = useCallback(() => {
    if (!rootFrame) return;
    const availW = Math.max(stageSize.width - (showRulers ? RULER_SIZE : 0) - 96, 200);
    const availH = Math.max(stageSize.height - (showRulers ? RULER_SIZE : 0) - 128, 180);
    const fw = Math.max(rootFrame.width, 320);
    const fh = Math.max(rootFrame.height, 180);
    const nextZoom = Math.min(1.0, Math.max(MIN_ZOOM, Math.min(availW / fw, availH / fh)));
    const nextPanX = Math.round((availW - fw * nextZoom) / 2 + 48);
    const nextPanY = Math.round((availH - fh * nextZoom) / 2 + 44);
    setZoom(nextZoom);
    setPan({ x: nextPanX, y: nextPanY });
  }, [rootFrame, stageSize, showRulers]);

  // Auto-fit when switching root frames
  useEffect(() => {
    if (rootFrame) {
      fitToScreen();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rootFrame?.id]);

  const zoomAtPoint = useCallback(
    (nextZoomRaw: number, stageLocalX: number, stageLocalY: number) => {
      const nextZoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, nextZoomRaw));
      setZoom((prevZoom) => {
        setPan((prevPan) => {
          const canvasX = (stageLocalX - prevPan.x) / prevZoom;
          const canvasY = (stageLocalY - prevPan.y) / prevZoom;
          return {
            x: stageLocalX - canvasX * nextZoom,
            y: stageLocalY - canvasY * nextZoom,
          };
        });
        return nextZoom;
      });
    },
    []
  );

  const zoomAtCenter = useCallback(
    (nextZoomRaw: number) => {
      const offset = showRulers ? RULER_SIZE : 0;
      const cx = (stageSize.width - offset) / 2;
      const cy = (stageSize.height - offset) / 2;
      zoomAtPoint(nextZoomRaw, cx, cy);
    },
    [stageSize, showRulers, zoomAtPoint]
  );

  // Figma keyboard shortcuts: V, H, M, Z, Space (hold), Alt (hold), Shift+1, Shift+0, Shift+R, +, -, Esc
  useEffect(() => {
    const isTypingTarget = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      return (
        !!el &&
        (el.tagName === "INPUT" ||
          el.tagName === "TEXTAREA" ||
          el.tagName === "SELECT" ||
          el.isContentEditable)
      );
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Alt") {
        setAltPressed(true);
        return;
      }
      if (isTypingTarget(e.target)) return;

      if (e.code === "Space" && !e.repeat) {
        e.preventDefault();
        setSpacePressed(true);
        return;
      }
      if (e.metaKey || e.ctrlKey) {
        if (e.key === "=" || e.key === "+") {
          e.preventDefault();
          zoomAtCenter(zoom * 1.2);
        } else if (e.key === "-") {
          e.preventDefault();
          zoomAtCenter(zoom / 1.2);
        } else if (e.key === "0") {
          e.preventDefault();
          zoomAtCenter(1);
        }
        return;
      }

      const lower = e.key.toLowerCase();
      if (lower === "v") setTool("select");
      else if (lower === "h") setTool("hand");
      else if (lower === "m") setTool((t) => (t === "measure" ? "select" : "measure"));
      else if (lower === "z") setTool("zoom");
      else if (lower === "o") setShowOverlay((v) => !v);
      else if (e.shiftKey && lower === "r") {
        e.preventDefault();
        setShowRulers((v) => !v);
      } else if (e.shiftKey && (e.key === "!" || e.code === "Digit1")) {
        e.preventDefault();
        fitToScreen();
      } else if (e.shiftKey && (e.key === ")" || e.code === "Digit0")) {
        e.preventDefault();
        zoomAtCenter(1);
      } else if (e.key === "=" || e.key === "+") {
        zoomAtCenter(zoom * 1.2);
      } else if (e.key === "-") {
        zoomAtCenter(zoom / 1.2);
      } else if (e.key === "Escape" && selectedNodeId) {
        const curr = geometry.boundsById.get(selectedNodeId);
        if (curr?.parentId) {
          onSelectNode(curr.parentId);
        }
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") setSpacePressed(false);
      if (e.key === "Alt") setAltPressed(false);
    };

    const onBlur = () => {
      setSpacePressed(false);
      setAltPressed(false);
      setIsPanning(false);
      panDragRef.current = null;
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [fitToScreen, geometry.boundsById, onSelectNode, selectedNodeId, zoom, zoomAtCenter]);

  // Native non-passive wheel listener for silky Figma pinch-zoom + 2D trackpad panning
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;

    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const rulerOffset = showRulers ? RULER_SIZE : 0;
      const localX = e.clientX - rect.left - rulerOffset;
      const localY = e.clientY - rect.top - rulerOffset;

      if (e.ctrlKey || e.metaKey) {
        const factor = Math.exp(-e.deltaY * 0.008);
        zoomAtPoint(zoom * factor, localX, localY);
      } else {
        setPan((prev) => ({
          x: prev.x - e.deltaX,
          y: prev.y - e.deltaY,
        }));
      }
    };

    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [showRulers, zoom, zoomAtPoint]);

  const hitTestDeepestNode = useCallback(
    (canvasX: number, canvasY: number): NodeBounds | null => {
      let best: NodeBounds | null = null;
      for (const b of geometry.orderedNodes) {
        if (
          canvasX >= b.x &&
          canvasX <= b.right &&
          canvasY >= b.y &&
          canvasY <= b.bottom
        ) {
          // Prefer deeper child; for equal depth, later sibling wins (topmost z-order)
          if (!best || b.depth >= best.depth) {
            best = b;
          }
        }
      }
      return best;
    },
    [geometry.orderedNodes]
  );

  // Smart Figma selection: single-click selects top-level child or peer unless deepSelect (Cmd/Ctrl or double-click)
  const resolveSmartTarget = useCallback(
    (deepest: NodeBounds | null, deepSelect: boolean): NodeBounds | null => {
      if (!deepest) return null;
      if (deepSelect || deepest.depth <= 1) return deepest;

      const trail = geometry.pathById.get(deepest.id) ?? [];
      if (trail.length <= 2) return deepest;

      // If user already has an ancestor or sibling inside this subtree selected, allow selecting one level deeper
      if (selectedNodeId) {
        const selBounds = geometry.boundsById.get(selectedNodeId);
        if (selBounds) {
          const selTrail = geometry.pathById.get(selectedNodeId) ?? [];
          // Clicking inside currently selected container drills 1 level down
          if (trail.some((n) => n.id === selectedNodeId)) {
            const idx = trail.findIndex((n) => n.id === selectedNodeId);
            const nextChild = trail[Math.min(idx + 1, trail.length - 1)];
            return geometry.boundsById.get(nextChild.id) ?? deepest;
          }
          // Clicking a peer at the same parent depth selects that peer directly
          const sameParentTarget = trail.find((n) => {
            const nb = geometry.boundsById.get(n.id);
            return nb?.parentId === selBounds.parentId;
          });
          if (sameParentTarget) {
            return geometry.boundsById.get(sameParentTarget.id) ?? deepest;
          }
          // Or if same shared container branch, select direct child of LCA
          let common = 0;
          while (
            common < selTrail.length &&
            common < trail.length &&
            selTrail[common].id === trail[common].id
          ) {
            common++;
          }
          if (common > 0 && common < trail.length) {
            return geometry.boundsById.get(trail[common].id) ?? deepest;
          }
        }
      }

      // Default: select top-level child inside root frame (or instance leaf directly if it's an INSTANCE)
      const instanceInTrail = trail.find((n) => n.nodeType === "INSTANCE");
      if (instanceInTrail) {
        return geometry.boundsById.get(instanceInTrail.id) ?? deepest;
      }
      return geometry.boundsById.get(trail[1].id) ?? deepest;
    },
    [geometry, selectedNodeId]
  );

  const clientToCanvas = useCallback(
    (clientX: number, clientY: number) => {
      const el = stageRef.current;
      if (!el) return { localX: 0, localY: 0, canvasX: 0, canvasY: 0 };
      const rect = el.getBoundingClientRect();
      const rulerOffset = showRulers ? RULER_SIZE : 0;
      const localX = clientX - rect.left - rulerOffset;
      const localY = clientY - rect.top - rulerOffset;
      return {
        localX,
        localY,
        canvasX: (localX - pan.x) / zoom,
        canvasY: (localY - pan.y) / zoom,
      };
    },
    [pan, zoom, showRulers]
  );

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    setZoomMenuOpen(false);
    const { localX, localY, canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);

    // Middle-click or Hand tool / Space pan
    if (e.button === 1 || effectiveTool === "hand") {
      e.preventDefault();
      e.currentTarget.setPointerCapture(e.pointerId);
      setIsPanning(true);
      panDragRef.current = {
        startX: e.clientX,
        startY: e.clientY,
        origPanX: pan.x,
        origPanY: pan.y,
      };
      return;
    }

    if (e.button !== 0) return;

    if (effectiveTool === "zoom") {
      const next = e.altKey ? zoom / 1.35 : zoom * 1.35;
      zoomAtPoint(next, localX, localY);
      return;
    }

    const deepest = hitTestDeepestNode(canvasX, canvasY);
    if (!deepest) {
      if (rootFrame) onSelectNode(rootFrame.id);
      return;
    }

    const deepSelect = e.metaKey || e.ctrlKey || effectiveTool === "measure";
    const target = resolveSmartTarget(deepest, deepSelect);
    if (target) {
      onSelectNode(target.id);
    }
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (effectiveTool === "hand" || effectiveTool === "zoom") return;
    const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
    const deepest = hitTestDeepestNode(canvasX, canvasY);
    if (deepest) {
      onSelectNode(deepest.id);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (panDragRef.current) {
      const dx = e.clientX - panDragRef.current.startX;
      const dy = e.clientY - panDragRef.current.startY;
      setPan({
        x: panDragRef.current.origPanX + dx,
        y: panDragRef.current.origPanY + dy,
      });
      return;
    }

    const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
    setCursorCanvasPos({ x: Math.round(canvasX), y: Math.round(canvasY) });

    if (effectiveTool === "hand" || effectiveTool === "zoom") {
      if (hoveredNodeId) onHoverNode(null);
      return;
    }

    const deepest = hitTestDeepestNode(canvasX, canvasY);
    if (!deepest) {
      if (hoveredNodeId) onHoverNode(null);
      return;
    }

    const target = resolveSmartTarget(
      deepest,
      e.metaKey || e.ctrlKey || effectiveTool === "measure"
    );
    const nextId = target?.id ?? null;
    if (nextId !== hoveredNodeId) {
      onHoverNode(nextId);
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (panDragRef.current) {
      panDragRef.current = null;
      setIsPanning(false);
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    }
  };

  const handlePointerLeave = () => {
    setCursorCanvasPos(null);
    if (hoveredNodeId) onHoverNode(null);
  };

  const selectedBounds = selectedNodeId
    ? geometry.boundsById.get(selectedNodeId) ?? null
    : null;
  const hoveredBounds = hoveredNodeId
    ? geometry.boundsById.get(hoveredNodeId) ?? null
    : null;

  // Redline measurements: active when holding Alt or in Measure mode
  const redlines = useMemo(() => {
    if (effectiveTool !== "measure" || !selectedBounds) return null;
    const target =
      hoveredBounds && hoveredBounds.id !== selectedBounds.id
        ? hoveredBounds
        : selectedBounds.parentId
          ? geometry.boundsById.get(selectedBounds.parentId) ?? null
          : null;
    if (!target) return null;
    return computeRedlineMeasurements(selectedBounds, target);
  }, [effectiveTool, selectedBounds, hoveredBounds, geometry.boundsById]);

  if (!rootFrame) {
    return (
      <section className="ff-canvas-grid flex flex-1 flex-col items-center justify-center p-8 text-center">
        <Layers className="h-10 w-10 text-slate-600" aria-hidden="true" />
        <h1 className="mt-3 text-base font-semibold text-slate-200">
          Nenhum frame selecionado
        </h1>
        <p className="mt-1 max-w-md text-xs text-slate-400">
          Selecione um frame ou componente na barra lateral, abra um arquivo{" "}
          <code>.fig</code> local ou cole direto do Figma com <code>Cmd+V</code>.
        </p>
      </section>
    );
  }

  const breadcrumb = selectedNodeId
    ? geometry.pathById.get(selectedNodeId) ?? [rootFrame]
    : [rootFrame];

  const cursorClass = isPanning
    ? "ff-cursor-hand-grabbing"
    : effectiveTool === "hand"
      ? "ff-cursor-hand"
      : effectiveTool === "measure"
        ? "ff-cursor-measure"
        : effectiveTool === "zoom"
          ? altPressed
            ? "ff-cursor-zoom-out"
            : "ff-cursor-zoom-in"
          : "ff-cursor-select";

  const coverage = frameIr?.audit.coveragePercent ?? 100;
  const rulerOffset = showRulers ? RULER_SIZE : 0;
  const viewportW = Math.max(stageSize.width - rulerOffset, 100);
  const viewportH = Math.max(stageSize.height - rulerOffset, 100);
  const rulerStep = pickRulerStep(zoom);

  // Compute visible ruler ticks
  const xTicks: number[] = [];
  if (showRulers) {
    const startX = Math.floor(-pan.x / zoom / rulerStep) * rulerStep;
    const endX = Math.ceil((viewportW - pan.x) / zoom / rulerStep) * rulerStep;
    for (let x = startX; x <= endX; x += rulerStep) {
      xTicks.push(x);
    }
  }
  const yTicks: number[] = [];
  if (showRulers) {
    const startY = Math.floor(-pan.y / zoom / rulerStep) * rulerStep;
    const endY = Math.ceil((viewportH - pan.y) / zoom / rulerStep) * rulerStep;
    for (let y = startY; y <= endY; y += rulerStep) {
      yTicks.push(y);
    }
  }

  const selColor =
    selectedBounds && isComponentLike(selectedBounds.node)
      ? "#9747FF"
      : "#0D99FF";
  const hoverColor =
    hoveredBounds && isComponentLike(hoveredBounds.node)
      ? "#9747FF"
      : "#0D99FF";

  return (
    <section
      aria-label="Canvas interativo estilo Figma"
      className="relative flex flex-1 flex-col overflow-hidden bg-[#111319]"
    >
      {/* Top Figma-style Info & Breadcrumb Bar */}
      <div className="z-20 flex h-9 shrink-0 items-center justify-between gap-3 border-b border-[var(--ff-border)] bg-[#161925] px-3 text-xs">
        {/* Clickable Layer Breadcrumb */}
        <nav
          aria-label="Caminho da camada selecionada"
          className="flex min-w-0 items-center gap-1 overflow-hidden"
        >
          {docName && (
            <>
              <span className="shrink-0 truncate text-[11px] text-slate-500">
                {docName}
              </span>
              <ChevronRight className="h-3 w-3 shrink-0 text-slate-600" aria-hidden="true" />
            </>
          )}
          {breadcrumb.map((crumb, idx) => {
            const isLast = idx === breadcrumb.length - 1;
            const comp = isComponentLike(crumb);
            return (
              <div key={crumb.id} className="flex min-w-0 items-center gap-1">
                {idx > 0 && (
                  <ChevronRight
                    className="h-3 w-3 shrink-0 text-slate-600"
                    aria-hidden="true"
                  />
                )}
                <button
                  type="button"
                  onClick={() => onSelectNode(crumb.id)}
                  onMouseEnter={() => onHoverNode(crumb.id)}
                  onMouseLeave={() => onHoverNode(null)}
                  className={`flex min-w-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] transition-colors ${
                    isLast
                      ? comp
                        ? "bg-[#9747FF]/15 font-semibold text-[#c49bff]"
                        : "bg-[#0D99FF]/15 font-semibold text-[#66c2ff]"
                      : "text-slate-400 hover:bg-slate-800 hover:text-slate-100"
                  }`}
                >
                  {comp ? (
                    <Component className="h-3 w-3 shrink-0" aria-hidden="true" />
                  ) : crumb.nodeType === "TEXT" ? (
                    <Type className="h-3 w-3 shrink-0" aria-hidden="true" />
                  ) : (
                    <Frame className="h-3 w-3 shrink-0" aria-hidden="true" />
                  )}
                  <span className="max-w-36 truncate">{crumb.name}</span>
                </button>
              </div>
            );
          })}
        </nav>

        {/* Right Info Status: Cursor Coords, Alt Measure Indicator, DS Coverage, Zoom Dropdown */}
        <div className="flex shrink-0 items-center gap-2.5">
          {effectiveTool === "measure" && (
            <span className="rounded bg-[#FF3366]/20 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[#ff6b8f]">
              MEDINDO (ALT)
            </span>
          )}

          <div className="hidden items-center gap-2 font-mono text-[11px] text-slate-400 lg:flex">
            <span>
              X{" "}
              <strong className="font-normal text-slate-200">
                {cursorCanvasPos ? cursorCanvasPos.x : "—"}
              </strong>
            </span>
            <span>
              Y{" "}
              <strong className="font-normal text-slate-200">
                {cursorCanvasPos ? cursorCanvasPos.y : "—"}
              </strong>
            </span>
          </div>

          {frameIr && (
            <span
              className={`flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                coverage >= 80
                  ? "bg-emerald-500/15 text-emerald-300"
                  : "bg-amber-500/15 text-amber-300"
              }`}
            >
              <ShieldCheck className="h-3 w-3" aria-hidden="true" />
              DS {coverage.toFixed(0)}%
            </span>
          )}

          {/* Figma-style Zoom Dropdown */}
          <div className="relative">
            <button
              type="button"
              onClick={() => setZoomMenuOpen((o) => !o)}
              aria-expanded={zoomMenuOpen}
              className="flex min-h-6 items-center gap-1 rounded-md border border-[var(--ff-border)] bg-[#0f121b] px-2 py-0.5 font-mono text-[11px] text-slate-200 hover:border-slate-500"
            >
              <span>{Math.round(zoom * 100)}%</span>
              <ChevronDown className="h-3 w-3 text-slate-400" aria-hidden="true" />
            </button>

            {zoomMenuOpen && (
              <div className="absolute right-0 top-8 z-40 w-44 rounded-xl border border-[var(--ff-border)] bg-[#181c28] p-1 text-xs shadow-2xl">
                {[
                  { label: "Zoom in", shortcut: "+", action: () => zoomAtCenter(zoom * 1.25) },
                  { label: "Zoom out", shortcut: "-", action: () => zoomAtCenter(zoom / 1.25) },
                  { label: "Zoom to fit", shortcut: "⇧1", action: fitToScreen },
                  { label: "Zoom to 50%", shortcut: "", action: () => zoomAtCenter(0.5) },
                  { label: "Zoom to 100%", shortcut: "⇧0", action: () => zoomAtCenter(1) },
                  { label: "Zoom to 200%", shortcut: "", action: () => zoomAtCenter(2) },
                ].map((item) => (
                  <button
                    key={item.label}
                    type="button"
                    onClick={() => {
                      item.action();
                      setZoomMenuOpen(false);
                    }}
                    className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-slate-200 hover:bg-[#0D99FF] hover:text-white"
                  >
                    <span>{item.label}</span>
                    {item.shortcut && (
                      <span className="font-mono text-[10px] opacity-70">
                        {item.shortcut}
                      </span>
                    )}
                  </button>
                ))}
                <div className="my-1 border-t border-[var(--ff-border)]" />
                <button
                  type="button"
                  onClick={() => {
                    setShowRulers((v) => !v);
                    setZoomMenuOpen(false);
                  }}
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-slate-200 hover:bg-slate-700"
                >
                  <span>{showRulers ? "✓ Réguas" : "Réguas"}</span>
                  <span className="font-mono text-[10px] opacity-70">⇧R</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setShowGrid((v) => !v);
                    setZoomMenuOpen(false);
                  }}
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-slate-200 hover:bg-slate-700"
                >
                  <span>{showGrid ? "✓ Pixel Grid" : "Pixel Grid"}</span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Main Infinite Canvas Stage + Rulers */}
      <div ref={stageRef} className="relative flex-1 overflow-hidden">
        {/* Corner box between top & left rulers */}
        {showRulers && (
          <div
            aria-hidden="true"
            style={{ width: RULER_SIZE, height: RULER_SIZE }}
            className="absolute top-0 left-0 z-30 border-r border-b border-[var(--ff-border)] bg-[#141722]"
          />
        )}

        {/* Top Horizontal Pixel Ruler */}
        {showRulers && (
          <div
            aria-hidden="true"
            style={{ left: RULER_SIZE, height: RULER_SIZE }}
            className="pointer-events-none absolute top-0 right-0 z-20 overflow-hidden border-b border-[var(--ff-border)] bg-[#141722] select-none"
          >
            {selectedBounds && (
              <div
                style={{
                  left: pan.x + selectedBounds.x * zoom,
                  width: Math.max(selectedBounds.width * zoom, 2),
                  backgroundColor: `${selColor}33`,
                }}
                className="absolute top-0 bottom-0"
              />
            )}
            {xTicks.map((x) => {
              const sx = pan.x + x * zoom;
              return (
                <div
                  key={x}
                  style={{ left: sx }}
                  className="absolute top-0 bottom-0 border-l border-slate-700/80"
                >
                  <span className="ml-1 font-mono text-[9px] leading-[18px] text-slate-500">
                    {x}
                  </span>
                </div>
              );
            })}
            {cursorCanvasPos && (
              <div
                style={{ left: pan.x + cursorCanvasPos.x * zoom }}
                className="absolute top-0 bottom-0 w-px bg-[#0D99FF]"
              />
            )}
          </div>
        )}

        {/* Left Vertical Pixel Ruler */}
        {showRulers && (
          <div
            aria-hidden="true"
            style={{ top: RULER_SIZE, width: RULER_SIZE }}
            className="pointer-events-none absolute bottom-0 left-0 z-20 overflow-hidden border-r border-[var(--ff-border)] bg-[#141722] select-none"
          >
            {selectedBounds && (
              <div
                style={{
                  top: pan.y + selectedBounds.y * zoom,
                  height: Math.max(selectedBounds.height * zoom, 2),
                  backgroundColor: `${selColor}33`,
                }}
                className="absolute right-0 left-0"
              />
            )}
            {yTicks.map((y) => {
              const sy = pan.y + y * zoom;
              return (
                <div
                  key={y}
                  style={{ top: sy }}
                  className="absolute right-0 left-0 border-t border-slate-700/80"
                >
                  <span
                    style={{ writingMode: "vertical-rl" }}
                    className="mt-0.5 block rotate-180 font-mono text-[9px] text-slate-500"
                  >
                    {y}
                  </span>
                </div>
              );
            })}
            {cursorCanvasPos && (
              <div
                style={{ top: pan.y + cursorCanvasPos.y * zoom }}
                className="absolute right-0 left-0 h-px bg-[#0D99FF]"
              />
            )}
          </div>
        )}

        {/* Interactive Infinite Canvas Surface */}
        <div
          style={{
            left: rulerOffset,
            top: rulerOffset,
            touchAction: "none",
          }}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerLeave={handlePointerLeave}
          onDoubleClick={handleDoubleClick}
          className={`absolute right-0 bottom-0 overflow-hidden select-none ${
            showGrid ? "ff-canvas-grid" : "bg-[#111319]"
          } ${cursorClass}`}
        >
          {/* Transformed Figma Artboard Layer */}
          <div
            style={{
              transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})`,
              transformOrigin: "0 0",
              width: Math.max(rootFrame.width, 320),
              height: Math.max(rootFrame.height, 180),
            }}
            className="pointer-events-none absolute top-0 left-0 will-change-transform"
          >
            <FigNodeSurface node={rootFrame} isRoot />
          </div>

          {/* Crisp Screen-Space Vector Overlay (Selection handles, Hover outline, DS Overlay, Redlines) */}
          <div className="pointer-events-none absolute inset-0 overflow-hidden">
            {/* Root Frame Figma Label above top-left */}
            <button
              type="button"
              onPointerDown={(e) => {
                e.stopPropagation();
                onSelectNode(rootFrame.id);
              }}
              style={{
                left: pan.x,
                top: pan.y - 22,
              }}
              className={`pointer-events-auto absolute flex items-center gap-1 rounded px-1 py-0.5 text-[11px] font-medium transition-colors ${
                selectedNodeId === rootFrame.id
                  ? "text-[#38bdf8]"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              <span>{rootFrame.name}</span>
            </button>

            {/* Design System Code Connect Coverage Badges Overlay */}
            {showOverlay &&
              geometry.orderedNodes
                .filter((b) => b.node.nodeType === "INSTANCE")
                .map((b) => {
                  const entry = findCodeConnectEntry(b.node, codeConnect);
                  const sx = pan.x + b.x * zoom;
                  const sy = pan.y + b.y * zoom;
                  const sw = b.width * zoom;
                  const sh = b.height * zoom;
                  const isSel = selectedNodeId === b.id;
                  return (
                    <div
                      key={`ov-${b.id}`}
                      style={{
                        left: sx,
                        top: sy,
                        width: sw,
                        height: sh,
                      }}
                      className={`absolute ${
                        isSel
                          ? ""
                          : entry
                            ? "border border-emerald-400/65"
                            : "border border-dashed border-amber-400/90"
                      }`}
                    >
                      {zoom >= 0.45 && (
                        <span
                          className={`absolute -top-4 left-0 whitespace-nowrap rounded px-1 py-px font-mono text-[9px] font-semibold shadow ${
                            entry
                              ? "bg-emerald-500/90 text-slate-950"
                              : "bg-amber-400/95 text-slate-950"
                          }`}
                        >
                          {entry ? `<${entry.componentName} />` : `⚠ Unmapped`}
                        </span>
                      )}
                    </div>
                  );
                })}

            {/* Hovered Layer Outline (Figma Blue or Component Purple) */}
            {hoveredBounds && hoveredBounds.id !== selectedNodeId && (
              <div
                style={{
                  left: pan.x + hoveredBounds.x * zoom,
                  top: pan.y + hoveredBounds.y * zoom,
                  width: hoveredBounds.width * zoom,
                  height: hoveredBounds.height * zoom,
                  borderColor:
                    effectiveTool === "measure" ? "#FF3366" : hoverColor,
                }}
                className="absolute border-[1.5px]"
              >
                <span
                  style={{
                    backgroundColor:
                      effectiveTool === "measure" ? "#FF3366" : hoverColor,
                  }}
                  className="absolute -top-5 right-0 whitespace-nowrap rounded px-1.5 py-0.5 font-mono text-[10px] font-medium text-white shadow"
                >
                  {hoveredBounds.node.name} · {Math.round(hoveredBounds.width)}×
                  {Math.round(hoveredBounds.height)}
                </span>
              </div>
            )}

            {/* Selected Layer Figma Bounding Box + Corner Handles + Dimension Pill */}
            {selectedBounds && (
              <div
                style={{
                  left: pan.x + selectedBounds.x * zoom,
                  top: pan.y + selectedBounds.y * zoom,
                  width: selectedBounds.width * zoom,
                  height: selectedBounds.height * zoom,
                  borderColor: selColor,
                }}
                className="absolute border-[1.5px]"
              >
                {/* 4 Crisp Figma Resize Handles */}
                {[
                  "-top-1 -left-1",
                  "-top-1 -right-1",
                  "-bottom-1 -left-1",
                  "-bottom-1 -right-1",
                ].map((pos) => (
                  <span
                    key={pos}
                    style={{ borderColor: selColor }}
                    className={`absolute h-2 w-2 rounded-[1px] border-[1.5px] bg-white shadow-xs ${pos}`}
                  />
                ))}

                {/* Centered Figma Dimension Badge */}
                <span
                  style={{ backgroundColor: selColor }}
                  className="absolute -bottom-6 left-1/2 -translate-x-1/2 whitespace-nowrap rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold text-white shadow-md"
                >
                  {Math.round(selectedBounds.width)} ×{" "}
                  {Math.round(selectedBounds.height)}
                </span>
              </div>
            )}

            {/* Figma Alt-Key Redline Measurement Guides SVG */}
            {redlines && redlines.segments.length > 0 && (
              <svg
                aria-hidden="true"
                className="absolute inset-0 h-full w-full overflow-visible"
              >
                {redlines.extensions.map((ext) => (
                  <line
                    key={ext.id}
                    x1={pan.x + ext.x1 * zoom}
                    y1={pan.y + ext.y1 * zoom}
                    x2={pan.x + ext.x2 * zoom}
                    y2={pan.y + ext.y2 * zoom}
                    stroke="#FF3366"
                    strokeWidth="1"
                    strokeDasharray="3 3"
                    opacity="0.75"
                  />
                ))}
                {redlines.segments.map((seg) => {
                  const sx1 = pan.x + seg.x1 * zoom;
                  const sy1 = pan.y + seg.y1 * zoom;
                  const sx2 = pan.x + seg.x2 * zoom;
                  const sy2 = pan.y + seg.y2 * zoom;
                  const mx = (sx1 + sx2) / 2;
                  const my = (sy1 + sy2) / 2;
                  const labelText = `${seg.distance}`;
                  const pillW = Math.max(22, labelText.length * 7 + 8);
                  return (
                    <g key={seg.id}>
                      <line
                        x1={sx1}
                        y1={sy1}
                        x2={sx2}
                        y2={sy2}
                        stroke="#FF3366"
                        strokeWidth="1.25"
                      />
                      {seg.orientation === "horizontal" ? (
                        <>
                          <line x1={sx1} y1={sy1 - 4} x2={sx1} y2={sy1 + 4} stroke="#FF3366" strokeWidth="1.25" />
                          <line x1={sx2} y1={sy2 - 4} x2={sx2} y2={sy2 + 4} stroke="#FF3366" strokeWidth="1.25" />
                        </>
                      ) : (
                        <>
                          <line x1={sx1 - 4} y1={sy1} x2={sx1 + 4} y2={sy1} stroke="#FF3366" strokeWidth="1.25" />
                          <line x1={sx2 - 4} y1={sy2} x2={sx2 + 4} y2={sy2} stroke="#FF3366" strokeWidth="1.25" />
                        </>
                      )}
                      <rect
                        x={mx - pillW / 2}
                        y={my - 8}
                        width={pillW}
                        height={16}
                        rx={4}
                        fill="#FF3366"
                      />
                      <text
                        x={mx}
                        y={my + 3.5}
                        textAnchor="middle"
                        fill="#FFFFFF"
                        fontSize="10"
                        fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
                        fontWeight="600"
                      >
                        {labelText}
                      </text>
                    </g>
                  );
                })}
              </svg>
            )}
          </div>
        </div>

        {/* Figma UI3 Floating Bottom Tool Dock */}
        <div
          role="toolbar"
          aria-label="Ferramentas do Canvas"
          className="absolute bottom-4 left-1/2 z-30 flex -translate-x-1/2 items-center gap-1 rounded-2xl border border-[#2c3347] bg-[#181c28]/95 px-2 py-1.5 shadow-2xl backdrop-blur-md"
        >
          <DockButton
            active={effectiveTool === "select"}
            label="Mover / Selecionar (V)"
            shortcut="V"
            onClick={() => setTool("select")}
          >
            <MousePointer2 className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "hand"}
            label="Mão / Mover Canvas (H ou segure Espaço)"
            shortcut="H"
            onClick={() => setTool("hand")}
          >
            <Hand className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "measure"}
            label="Medir distâncias / Redlines (M ou segure Alt)"
            shortcut="M"
            onClick={() => setTool((t) => (t === "measure" ? "select" : "measure"))}
          >
            <Ruler className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "zoom"}
            label="Zoom (Z · clique amplia · Alt+clique reduz)"
            shortcut="Z"
            onClick={() => setTool("zoom")}
          >
            <Search className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <div className="mx-1 h-5 w-px bg-[var(--ff-border)]" aria-hidden="true" />

          <DockButton
            active={showOverlay}
            accent="emerald"
            label="Alternar Overlay Code Connect / DS (O)"
            shortcut="O"
            onClick={() => setShowOverlay((v) => !v)}
          >
            <Eye className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={false}
            label="Ajustar frame à tela (Shift+1)"
            shortcut="⇧1"
            onClick={fitToScreen}
          >
            <Maximize2 className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <span className="ml-1.5 hidden border-l border-[var(--ff-border)] pl-2.5 text-[10px] text-slate-400 xl:inline">
            <kbd className="rounded bg-slate-800 px-1 py-0.5 font-mono text-[9px] text-slate-300">Space</kbd> pan ·{" "}
            <kbd className="rounded bg-slate-800 px-1 py-0.5 font-mono text-[9px] text-slate-300">Alt</kbd> redlines ·{" "}
            <kbd className="rounded bg-slate-800 px-1 py-0.5 font-mono text-[9px] text-slate-300">⌘+Click</kbd> deep
          </span>
        </div>
      </div>
    </section>
  );
}

function DockButton({
  active,
  accent = "blue",
  label,
  shortcut,
  onClick,
  children,
}: {
  active: boolean;
  accent?: "blue" | "emerald";
  label: string;
  shortcut: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  const activeStyle =
    accent === "emerald"
      ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/50"
      : "bg-[#0D99FF] text-white shadow-sm";

  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={active}
      onClick={onClick}
      className={`group relative flex h-8 w-8 items-center justify-center rounded-xl transition-colors ${
        active
          ? activeStyle
          : "text-slate-300 hover:bg-slate-800 hover:text-white"
      }`}
    >
      {children}
      <span className="pointer-events-none absolute -bottom-0.5 right-0.5 font-mono text-[8px] opacity-60">
        {shortcut}
      </span>
    </button>
  );
}

function FigNodeSurface({ node, isRoot }: { node: FigNode; isRoot?: boolean }) {
  if (!node.visible) return null;

  const bg = paintToCss(node.fills);
  const borderColor = paintToCss(node.strokes);

  const overrides = node.instanceRef?.overrides ?? {};
  const overrideValues = Object.values(overrides).filter(
    (v): v is string => typeof v === "string"
  );

  const shadowCss = node.effects
    .filter((e) => e.visible && e.effectType === "DROP_SHADOW" && e.color)
    .map((e) => {
      const c = e.color!;
      return `${e.offsetX}px ${e.offsetY}px ${e.radius}px ${e.spread}px rgba(${Math.round(c.r * 255)}, ${Math.round(c.g * 255)}, ${Math.round(c.b * 255)}, ${c.a.toFixed(2)})`;
    })
    .join(", ");

  const style: React.CSSProperties = {
    position: isRoot ? "relative" : "absolute",
    left: isRoot ? 0 : node.x,
    top: isRoot ? 0 : node.y,
    width: Math.max(node.width, 16),
    height: Math.max(node.height, 16),
    backgroundColor: node.nodeType === "TEXT" ? "transparent" : bg,
    border: borderColor
      ? `${Math.max(node.strokeWeight, 1)}px solid ${borderColor}`
      : undefined,
    borderRadius: node.cornerRadius || undefined,
    opacity: node.opacity,
    boxShadow: shadowCss || undefined,
    boxSizing: "border-box",
  };

  return (
    <div style={style}>
      {/* Text Node Rendering */}
      {node.nodeType === "TEXT" && node.text && (
        <div
          style={{
            color: bg ?? "#F1F5F9",
            fontFamily: node.text.fontFamily,
            fontSize: node.text.fontSize,
            fontWeight: node.text.fontWeight,
            lineHeight: node.text.lineHeight ? `${node.text.lineHeight}px` : "1.35",
            textAlign:
              node.text.textAlign === "CENTER"
                ? "center"
                : node.text.textAlign === "RIGHT"
                  ? "right"
                  : "left",
          }}
          className="h-full w-full overflow-hidden"
        >
          {node.text.characters}
        </div>
      )}

      {/* Leaf Instance Preview */}
      {node.nodeType === "INSTANCE" && node.children.length === 0 && (
        <div className="flex h-full w-full flex-col justify-center overflow-hidden px-3.5 py-2">
          {overrideValues.length >= 2 ? (
            <>
              <span className="truncate text-[11px] font-medium text-slate-400">
                {overrideValues[0]}
              </span>
              <span className="mt-1 truncate text-xl font-bold text-slate-100">
                {overrideValues[1]}
              </span>
            </>
          ) : (
            <span
              className={`truncate text-xs font-semibold ${
                node.name.includes("Input")
                  ? "font-normal text-slate-400"
                  : node.name.includes("Badge")
                    ? "text-center text-[11px] text-emerald-300"
                    : "text-center text-slate-100"
              }`}
            >
              {overrideValues[0] ?? node.name}
            </span>
          )}
        </div>
      )}

      {node.children.map((child) => (
        <FigNodeSurface key={child.id} node={child} />
      ))}
    </div>
  );
}
