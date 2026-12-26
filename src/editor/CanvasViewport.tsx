import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Circle,
  ClipboardCopy,
  Component,
  Cpu,
  Download,
  Eye,
  Frame,
  Hand,
  Layers,
  Maximize2,
  Minus,
  MousePointer2,
  Redo2,
  Ruler,
  Save,
  Search,
  ShieldCheck,
  FilePlus2,
  FolderOpen,
  Square,
  SunMoon,
  Type,
  Undo2,
} from "lucide-react";
import { DomSvgRenderer } from "../canvas/DomSvgRenderer";
import { SkiaCanvasRenderer } from "../canvas/SkiaCanvasRenderer";
import type {
  CanvasRendererBackend,
  CanvasRenderStats,
  OptimisticRect,
} from "../canvas/renderer";
import { computeMoveSmartGuides, type SmartGuideLine } from "../canvas/smartGuides";
import { SpatialRTree } from "../canvas/spatialIndex";
import {
  buildFrameGeometryIndex,
  computeRedlineMeasurements,
  findCodeConnectEntry,
  isComponentLike,
  type NodeBounds,
} from "../lib/figmaGeometry";
import { resolveActiveCollectionModeId } from "../lib/shadcnAssets";
import type {
  CodeConnectRegistry,
  DesignIRDocument,
  DesignSystemProfile,
  EditorOp,
  FigNode,
  HistoryStatus,
  VariableCollection,
  VariableMode,
} from "../types";

export type CanvasTool =
  | "select"
  | "frame"
  | "rectangle"
  | "ellipse"
  | "line"
  | "text"
  | "hand"
  | "measure"
  | "zoom";

type ResizeHandle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export interface DroppedDsComponentPayload {
  componentName: string;
  figmaName: string;
  componentKey?: string | null;
  primaryHex?: string | null;
  labelText?: string | null;
  tokenName?: string | null;
}

interface CanvasViewportProps {
  docId: string | null;
  docName: string | null;
  docImages?: Record<string, string>;
  rootFrame: FigNode | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  codeConnect: CodeConnectRegistry;
  activeDesignSystem: DesignSystemProfile | null;
  availableModes: VariableMode[];
  variableCollections?: VariableCollection[];
  frameIr: DesignIRDocument | null;
  historyStatus: HistoryStatus | null;
  onSelectNode: (nodeId: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onDispatchOps: (
    label: string,
    ops: EditorOp[],
    coalesceKey?: string
  ) => Promise<string | null>;
  onUndo: () => void;
  onRedo: () => void;
  onSaveFig: () => void;
  onCopyAsFigma: (nodeId: string) => void;
  onCreateNewDocument: () => void;
  onOpenFig: () => void;
  onApplyVariableMode: (nodeId: string, modeId: string) => void;
  onApplyCollectionMode?: (
    nodeId: string,
    collectionId: string,
    modeId: string
  ) => void;
  onOpenShadcnTheme?: () => void;
  onInstantiateComponentAt?: (
    symbolDocId: string,
    symbolNodeId: string,
    parentId: string,
    x: number,
    y: number
  ) => Promise<void> | void;
  onExportAsset: (node: FigNode, format: "png" | "svg" | "pdf", scale?: number) => void;
}

const RULER_SIZE = 20;
const MIN_ZOOM = 0.2;
const MAX_ZOOM = 4.0;

const CREATION_TOOLS: Set<CanvasTool> = new Set([
  "frame",
  "rectangle",
  "ellipse",
  "line",
  "text",
]);

function pickRulerStep(zoom: number): number {
  const minScreenPx = 56;
  const candidates = [5, 10, 25, 50, 100, 200, 500, 1000];
  for (const step of candidates) {
    if (step * zoom >= minScreenPx) return step;
  }
  return 1000;
}

function isContainerNode(node: FigNode): boolean {
  return (
    node.nodeType === "FRAME" ||
    node.nodeType === "GROUP" ||
    node.nodeType === "SECTION" ||
    node.nodeType === "CANVAS"
  );
}

export function CanvasViewport({
  docId,
  docName,
  docImages,
  rootFrame,
  selectedNodeId,
  hoveredNodeId,
  codeConnect,
  activeDesignSystem,
  availableModes,
  variableCollections = [],
  frameIr,
  historyStatus,
  onSelectNode,
  onHoverNode,
  onDispatchOps,
  onUndo,
  onRedo,
  onSaveFig,
  onCopyAsFigma,
  onCreateNewDocument,
  onOpenFig,
  onApplyVariableMode,
  onApplyCollectionMode,
  onOpenShadcnTheme,
  onInstantiateComponentAt,
  onExportAsset,
}: CanvasViewportProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [stageSize, setStageSize] = useState({ width: 0, height: 0 });
  const autoFit = useRef(true);
  const [zoom, setZoom] = useState(0.8);
  const [pan, setPan] = useState({ x: 80, y: 64 });
  const [tool, setTool] = useState<CanvasTool>("select");
  const [rendererBackend, setRendererBackend] = useState<CanvasRendererBackend>("skia");
  const [renderStats, setRenderStats] = useState<CanvasRenderStats | null>(null);
  const [exportMenuOpen, setExportMenuOpen] = useState(false);
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [spacePressed, setSpacePressed] = useState(false);
  const [altPressed, setAltPressed] = useState(false);
  const [isPanning, setIsPanning] = useState(false);
  const [showOverlay, setShowOverlay] = useState(false);
  const [showRulers, setShowRulers] = useState(true);
  const [showGrid, setShowGrid] = useState(true);
  const [zoomMenuOpen, setZoomMenuOpen] = useState(false);
  const [cursorCanvasPos, setCursorCanvasPos] = useState<{ x: number; y: number } | null>(
    null
  );

  // Direct manipulation 60fps state
  const [optimisticRect, setOptimisticRect] = useState<OptimisticRect | null>(null);
  const [smartGuides, setSmartGuides] = useState<SmartGuideLine[]>([]);
  const [autoLayoutDrop, setAutoLayoutDrop] = useState<{
    parentId: string;
    insertIndex: number;
    orientation: "horizontal" | "vertical";
    x1: number;
    y1: number;
    x2: number;
    y2: number;
  } | null>(null);
  const [freePositionModeDrag, setFreePositionModeDrag] = useState(false);
  const [drawDraft, setDrawDraft] = useState<{
    tool: CanvasTool;
    parentId: string;
    parentAbsX: number;
    parentAbsY: number;
    startX: number;
    startY: number;
    currX: number;
    currY: number;
  } | null>(null);
  const [editingTextNodeId, setEditingTextNodeId] = useState<string | null>(null);
  const [editingTextDraft, setEditingTextDraft] = useState("");
  const [isDragOverAsset, setIsDragOverAsset] = useState(false);

  const panDragRef = useRef<{
    startX: number;
    startY: number;
    origPanX: number;
    origPanY: number;
  } | null>(null);

  const moveDragRef = useRef<{
    nodeId: string;
    parentBounds: NodeBounds | null;
    parentAutoLayoutMode: string | null;
    isAbsoluteChild: boolean;
    siblings: NodeBounds[];
    startCanvasX: number;
    startCanvasY: number;
    origLocalX: number;
    origLocalY: number;
    origAbsX: number;
    origAbsY: number;
    width: number;
    height: number;
    moved: boolean;
  } | null>(null);

  const resizeDragRef = useRef<{
    nodeId: string;
    handle: ResizeHandle;
    startCanvasX: number;
    startCanvasY: number;
    origLocalX: number;
    origLocalY: number;
    origAbsX: number;
    origAbsY: number;
    origW: number;
    origH: number;
    isRoot: boolean;
  } | null>(null);

  const geometry = useMemo(() => buildFrameGeometryIndex(rootFrame), [rootFrame]);
  const { rtree, orderMap } = useMemo(() => {
    const map = new Map<string, number>();
    geometry.orderedNodes.forEach((b, idx) => map.set(b.id, idx));
    return { rtree: new SpatialRTree(geometry.orderedNodes), orderMap: map };
  }, [geometry.orderedNodes]);

  const effectiveTool: CanvasTool = spacePressed
    ? "hand"
    : altPressed && tool !== "zoom" && !CREATION_TOOLS.has(tool)
      ? "measure"
      : tool;

  const selectedBounds = useMemo(() => {
    const raw = selectedNodeId ? geometry.boundsById.get(selectedNodeId) ?? null : null;
    if (!raw) return null;
    if (optimisticRect && optimisticRect.nodeId === raw.id) {
      return {
        ...raw,
        x: optimisticRect.absX,
        y: optimisticRect.absY,
        width: optimisticRect.width,
        height: optimisticRect.height,
        right: optimisticRect.absX + optimisticRect.width,
        bottom: optimisticRect.absY + optimisticRect.height,
      };
    }
    return raw;
  }, [selectedNodeId, geometry.boundsById, optimisticRect]);

  const hoveredBounds = hoveredNodeId
    ? geometry.boundsById.get(hoveredNodeId) ?? null
    : null;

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

  const aiHighlightSet = useMemo(
    () => new Set(historyStatus?.lastAiNodeIds ?? []),
    [historyStatus?.lastAiNodeIds]
  );

  // Measure the space between the sidebars before the first paint.
  useLayoutEffect(() => {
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

  // Fit frame neatly inside viewport
  const fitToScreen = useCallback(() => {
    if (!rootFrame || !stageSize.width || !stageSize.height) return;
    autoFit.current = true;
    const availW = Math.max(stageSize.width - (showRulers ? RULER_SIZE : 0) - 96, 200);
    const availH = Math.max(stageSize.height - (showRulers ? RULER_SIZE : 0) - 144, 180);
    const fw = Math.max(rootFrame.width, 1);
    const fh = Math.max(rootFrame.height, 1);
    const nextZoom = Math.min(1.0, Math.max(MIN_ZOOM, Math.min(availW / fw, availH / fh)));
    const nextPanX = Math.round((availW - fw * nextZoom) / 2 + 48);
    const nextPanY = Math.round((availH - fh * nextZoom) / 2 + 44);
    setZoom(nextZoom);
    setPan({ x: nextPanX, y: nextPanY });
  }, [rootFrame, stageSize, showRulers]);

  useLayoutEffect(() => {
    autoFit.current = true;
  }, [docId, rootFrame?.id]);

  // Keep the frame fitted on window resize until the user pans or zooms.
  useLayoutEffect(() => {
    if (autoFit.current) fitToScreen();
  }, [fitToScreen]);

  // Clear inline text edit when selection switches
  useEffect(() => {
    if (editingTextNodeId && editingTextNodeId !== selectedNodeId) {
      setEditingTextNodeId(null);
    }
  }, [selectedNodeId, editingTextNodeId]);

  const zoomAtPoint = useCallback(
    (nextZoomRaw: number, stageLocalX: number, stageLocalY: number) => {
      autoFit.current = false;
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

  const commitInlineTextEdit = useCallback(async () => {
    if (!editingTextNodeId) return;
    const targetId = editingTextNodeId;
    const chars = editingTextDraft;
    setEditingTextNodeId(null);
    await onDispatchOps("Editar texto", [
      {
        op: "update_node",
        nodeId: targetId,
        patch: { text: { characters: chars } },
      },
    ]);
  }, [editingTextNodeId, editingTextDraft, onDispatchOps]);

  // Full Figma keyboard shortcuts: Tools, Undo/Redo, Duplicate, Delete, Auto Layout, Group, Nudge, Copy/Save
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
      if (e.defaultPrevented || e.isComposing || document.querySelector('dialog[open], header button[aria-expanded="true"]')) return;
      if (e.target instanceof Element && e.target.closest("button, a") &&
          (e.code === "Space" || e.key === "Enter")) return;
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

      const mod = e.metaKey || e.ctrlKey;
      const lower = e.key.toLowerCase();

      if (mod) {
        if (lower === "z" && !e.shiftKey) {
          e.preventDefault();
          onUndo();
          return;
        }
        if ((lower === "z" && e.shiftKey) || lower === "y") {
          e.preventDefault();
          onRedo();
          return;
        }
        if (lower === "s") {
          e.preventDefault();
          onSaveFig();
          return;
        }
        if (lower === "d" && selectedNodeId && rootFrame && selectedNodeId !== rootFrame.id) {
          e.preventDefault();
          void onDispatchOps("Duplicar camada", [
            { op: "duplicate_nodes", nodeIds: [selectedNodeId], offsetX: 24, offsetY: 24 },
          ]);
          return;
        }
        if (lower === "g" && selectedNodeId && rootFrame && selectedNodeId !== rootFrame.id) {
          e.preventDefault();
          if (e.shiftKey) {
            void onDispatchOps("Desagrupar", [{ op: "ungroup_node", nodeId: selectedNodeId }]);
          } else {
            void onDispatchOps("Agrupar seleção", [
              { op: "group_nodes", nodeIds: [selectedNodeId], name: "Group" },
            ]);
          }
          return;
        }
        if (lower === "c" && selectedNodeId) {
          e.preventDefault();
          onCopyAsFigma(selectedNodeId);
          return;
        }
        if (e.key === "=" || e.key === "+") {
          e.preventDefault();
          zoomAtCenter(zoom * 1.2);
          return;
        }
        if (e.key === "-") {
          e.preventDefault();
          zoomAtCenter(zoom / 1.2);
          return;
        }
        if (e.key === "0") {
          e.preventDefault();
          zoomAtCenter(1);
          return;
        }
        return;
      }

      // Delete selected non-root node
      if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selectedNodeId &&
        rootFrame &&
        selectedNodeId !== rootFrame.id
      ) {
        e.preventDefault();
        const parentId = geometry.boundsById.get(selectedNodeId)?.parentId ?? rootFrame.id;
        void onDispatchOps("Excluir camada", [
          { op: "delete_nodes", nodeIds: [selectedNodeId] },
        ]).then(() => onSelectNode(parentId));
        return;
      }

      // Arrow keys nudge (1px, Shift = 10px)
      if (
        ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key) &&
        selectedNodeId &&
        rootFrame &&
        selectedNodeId !== rootFrame.id
      ) {
        const b = geometry.boundsById.get(selectedNodeId);
        if (b && !b.node.locked) {
          e.preventDefault();
          const step = e.shiftKey ? 10 : 1;
          const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
          const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
          void onDispatchOps(
            "Mover com setas",
            [
              {
                op: "move_nodes",
                moves: [{ nodeId: b.id, x: b.node.x + dx, y: b.node.y + dy }],
              },
            ],
            `nudge:${b.id}`
          );
          return;
        }
      }

      // Shift+A: Toggle Auto Layout
      if (e.shiftKey && lower === "a" && selectedNodeId) {
        const b = geometry.boundsById.get(selectedNodeId);
        if (b) {
          e.preventDefault();
          const enable = !b.node.autoLayout;
          void onDispatchOps(enable ? "Ativar Auto Layout" : "Remover Auto Layout", [
            { op: "toggle_auto_layout", nodeId: b.id, enabled: enable },
          ]);
          return;
        }
      }

      if (e.shiftKey && lower === "r") {
        e.preventDefault();
        setShowRulers((v) => !v);
      } else if (e.shiftKey && lower === "o") {
        e.preventDefault();
        setShowOverlay((v) => !v);
      } else if (e.shiftKey && (e.key === "!" || e.code === "Digit1")) {
        e.preventDefault();
        fitToScreen();
      } else if (e.shiftKey && (e.key === ")" || e.code === "Digit0")) {
        e.preventDefault();
        zoomAtCenter(1);
      } else if (lower === "v") setTool("select");
      else if (lower === "f") setTool("frame");
      else if (lower === "r") setTool("rectangle");
      else if (lower === "o") setTool("ellipse");
      else if (lower === "l") setTool("line");
      else if (lower === "t") setTool("text");
      else if (lower === "h") setTool("hand");
      else if (lower === "m") setTool((t) => (t === "measure" ? "select" : "measure"));
      else if (lower === "z") setTool("zoom");
      else if (e.key === "=" || e.key === "+") zoomAtCenter(zoom * 1.2);
      else if (e.key === "-") zoomAtCenter(zoom / 1.2);
      else if (e.key === "Escape") {
        if (tool !== "select") {
          setTool("select");
        } else if (selectedNodeId) {
          const curr = geometry.boundsById.get(selectedNodeId);
          if (curr?.parentId) onSelectNode(curr.parentId);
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
      moveDragRef.current = null;
      resizeDragRef.current = null;
      setOptimisticRect(null);
      setSmartGuides([]);
      setAutoLayoutDrop(null);
      setFreePositionModeDrag(false);
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [
    fitToScreen,
    geometry.boundsById,
    onCopyAsFigma,
    onDispatchOps,
    onRedo,
    onSaveFig,
    onSelectNode,
    onUndo,
    rootFrame,
    selectedNodeId,
    tool,
    zoom,
    zoomAtCenter,
  ]);

  // Native non-passive wheel listener for pinch-zoom + 2D trackpad pan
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
        autoFit.current = false;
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
      return rtree.hitTest(canvasX, canvasY, orderMap);
    },
    [rtree, orderMap]
  );

  const hitTestContainerAt = useCallback(
    (canvasX: number, canvasY: number): NodeBounds | null => {
      let best: NodeBounds | null = null;
      // An instance follows its component, so a new layer goes to whatever is around it.
      const followsComponent = (b: NodeBounds): boolean => {
        const parent = b.parentId ? geometry.boundsById.get(b.parentId) : undefined;
        return b.node.nodeType === "INSTANCE" || (!!parent && followsComponent(parent));
      };
      for (const b of geometry.orderedNodes) {
        if (
          isContainerNode(b.node) &&
          canvasX >= b.x &&
          canvasX <= b.right &&
          canvasY >= b.y &&
          canvasY <= b.bottom
        ) {
          if ((!best || b.depth >= best.depth) && !followsComponent(b)) {
            best = b;
          }
        }
      }
      return best ?? (rootFrame ? geometry.boundsById.get(rootFrame.id) ?? null : null);
    },
    [geometry.orderedNodes, geometry.boundsById, rootFrame]
  );

  const resolveSmartTarget = useCallback(
    (deepest: NodeBounds | null, deepSelect: boolean): NodeBounds | null => {
      if (!deepest) return null;
      if (deepSelect || deepest.depth <= 1) return deepest;

      const trail = geometry.pathById.get(deepest.id) ?? [];
      if (trail.length <= 2) return deepest;

      // Never accidentally drill inside an already-selected node (e.g. a Button's inner "Label" text)
      // on single-click! Keep the selected node active so dragging moves the Button/Container itself.
      // Use double-click (inline text / drill-in) or Cmd/Ctrl+Click for deep selection, just like Figma.
      if (selectedNodeId) {
        if (trail.some((n) => n.id === selectedNodeId)) {
          return geometry.boundsById.get(selectedNodeId) ?? deepest;
        }
        const selBounds = geometry.boundsById.get(selectedNodeId);
        if (selBounds) {
          const selTrail = geometry.pathById.get(selectedNodeId) ?? [];
          const sameParentTarget = trail.find((n) => {
            const nb = geometry.boundsById.get(n.id);
            return nb?.parentId === selBounds.parentId;
          });
          if (sameParentTarget) {
            return geometry.boundsById.get(sameParentTarget.id) ?? deepest;
          }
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

  const startResizeHandle = (handle: ResizeHandle, e: React.PointerEvent) => {
    e.stopPropagation();
    if (!selectedBounds || !rootFrame || selectedBounds.node.locked) return;
    const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
    resizeDragRef.current = {
      nodeId: selectedBounds.id,
      handle,
      startCanvasX: canvasX,
      startCanvasY: canvasY,
      origLocalX: selectedBounds.node.x,
      origLocalY: selectedBounds.node.y,
      origAbsX: selectedBounds.x,
      origAbsY: selectedBounds.y,
      origW: selectedBounds.width,
      origH: selectedBounds.height,
      isRoot: selectedBounds.id === rootFrame.id,
    };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    setZoomMenuOpen(false);
    setExportMenuOpen(false);
    setModeMenuOpen(false);
    if (editingTextNodeId) {
      void commitInlineTextEdit();
    }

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

    if (e.button !== 0 || !rootFrame) return;

    if (effectiveTool === "zoom") {
      const next = e.altKey ? zoom / 1.35 : zoom * 1.35;
      zoomAtPoint(next, localX, localY);
      return;
    }

    // Creation tools: Frame, Rectangle, Ellipse, Line, Text
    if (CREATION_TOOLS.has(effectiveTool)) {
      const container = hitTestContainerAt(canvasX, canvasY);
      const parentId = container?.id ?? rootFrame.id;
      const parentAbsX = container?.x ?? 0;
      const parentAbsY = container?.y ?? 0;
      e.currentTarget.setPointerCapture(e.pointerId);
      setDrawDraft({
        tool: effectiveTool,
        parentId,
        parentAbsX,
        parentAbsY,
        startX: Math.round(canvasX),
        startY: Math.round(canvasY),
        currX: Math.round(canvasX),
        currY: Math.round(canvasY),
      });
      return;
    }

    const deepest = hitTestDeepestNode(canvasX, canvasY);
    if (!deepest) {
      onSelectNode(rootFrame.id);
      return;
    }

    const deepSelect = e.metaKey || e.ctrlKey || effectiveTool === "measure";
    const target = resolveSmartTarget(deepest, deepSelect);
    if (!target) return;

    onSelectNode(target.id);

    // In Select tool, start direct drag-to-move for unlocked non-root nodes
    if (
      effectiveTool === "select" &&
      target.id !== rootFrame.id &&
      !target.node.locked
    ) {
      const parentBounds = target.parentId
        ? geometry.boundsById.get(target.parentId) ?? null
        : null;
      const parentAutoLayoutMode = parentBounds?.node.autoLayout?.mode ?? null;
      const isAbsoluteChild = target.node.layoutPositioning === "ABSOLUTE";
      const siblings = geometry.orderedNodes.filter(
        (b) => b.parentId === target.parentId && b.id !== target.id
      );
      e.currentTarget.setPointerCapture(e.pointerId);
      moveDragRef.current = {
        nodeId: target.id,
        parentBounds,
        parentAutoLayoutMode,
        isAbsoluteChild,
        siblings,
        startCanvasX: canvasX,
        startCanvasY: canvasY,
        origLocalX: target.node.x,
        origLocalY: target.node.y,
        origAbsX: target.x,
        origAbsY: target.y,
        width: target.width,
        height: target.height,
        moved: false,
      };
    }
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (effectiveTool === "hand" || effectiveTool === "zoom" || !rootFrame) return;
    const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
    const deepest = hitTestDeepestNode(canvasX, canvasY);
    if (!deepest) return;

    onSelectNode(deepest.id);

    // Enter inline text editing if double-clicking a TEXT node or an INSTANCE with a TEXT child
    if (deepest.node.nodeType === "TEXT" && deepest.node.text && !deepest.node.locked) {
      setEditingTextNodeId(deepest.id);
      setEditingTextDraft(deepest.node.text.characters);
      return;
    }
    const textChild = deepest.node.children.find((c) => c.nodeType === "TEXT" && c.text);
    if (textChild && textChild.text && !textChild.locked) {
      onSelectNode(textChild.id);
      setEditingTextNodeId(textChild.id);
      setEditingTextDraft(textChild.text.characters);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (panDragRef.current) {
      autoFit.current = false;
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

    // Live creation drag preview
    if (drawDraft) {
      setDrawDraft((prev) =>
        prev
          ? {
              ...prev,
              currX: Math.round(canvasX),
              currY: Math.round(canvasY),
            }
          : null
      );
      return;
    }

    // Live 8-point resize drag
    if (resizeDragRef.current) {
      const r = resizeDragRef.current;
      const dx = canvasX - r.startCanvasX;
      const dy = canvasY - r.startCanvasY;
      let nextW = r.origW;
      let nextH = r.origH;
      let nextLocalX = r.origLocalX;
      let nextLocalY = r.origLocalY;
      let nextAbsX = r.origAbsX;
      let nextAbsY = r.origAbsY;

      if (r.handle.includes("e")) nextW = Math.max(8, r.origW + dx);
      if (r.handle.includes("s")) nextH = Math.max(8, r.origH + dy);
      if (r.handle.includes("w") && !r.isRoot) {
        const clampedDx = Math.min(dx, r.origW - 8);
        nextW = Math.max(8, r.origW - clampedDx);
        nextLocalX = r.origLocalX + clampedDx;
        nextAbsX = r.origAbsX + clampedDx;
      }
      if (r.handle.includes("n") && !r.isRoot) {
        const clampedDy = Math.min(dy, r.origH - 8);
        nextH = Math.max(8, r.origH - clampedDy);
        nextLocalY = r.origLocalY + clampedDy;
        nextAbsY = r.origAbsY + clampedDy;
      }

      if (e.shiftKey && r.origH > 0) {
        const ratio = r.origW / r.origH;
        nextH = Math.max(8, nextW / ratio);
      }

      setOptimisticRect({
        nodeId: r.nodeId,
        localX: Math.round(nextLocalX),
        localY: Math.round(nextLocalY),
        width: Math.round(nextW),
        height: Math.round(nextH),
        absX: Math.round(nextAbsX),
        absY: Math.round(nextAbsY),
      });
      return;
    }

    // Live drag-to-move: supports Free Move (with Smart Guides) AND Figma Auto Layout Reorder
    if (moveDragRef.current) {
      const m = moveDragRef.current;
      const dx = canvasX - m.startCanvasX;
      const dy = canvasY - m.startCanvasY;
      if (!m.moved && Math.hypot(dx, dy) < 2.5 / zoom) {
        return;
      }
      m.moved = true;

      const rawAbsX = m.origAbsX + dx;
      const rawAbsY = m.origAbsY + dy;

      const inAutoLayoutFlow =
        !!m.parentAutoLayoutMode && !m.isAbsoluteChild && !!m.parentBounds;

      // Inside an Auto Layout parent: dragging along the stack axis reorders siblings with a blue
      // Figma insertion bar; dragging sideways (>72px off-axis) or holding Shift switches to Free/Absolute move!
      const isVerticalStack = m.parentAutoLayoutMode === "VERTICAL";
      const offAxisDist = isVerticalStack ? Math.abs(dx) : Math.abs(dy);
      const flowSiblings = m.siblings.filter(
        (s) => s.node.layoutPositioning !== "ABSOLUTE"
      );
      const wantAutoLayoutReorder =
        inAutoLayoutFlow && !e.shiftKey && offAxisDist < 72 && flowSiblings.length > 0;

      if (wantAutoLayoutReorder && m.parentBounds) {
        setFreePositionModeDrag(false);
        setSmartGuides([]);
        setOptimisticRect({
          nodeId: m.nodeId,
          localX: Math.round(m.origLocalX + dx),
          localY: Math.round(m.origLocalY + dy),
          width: m.width,
          height: m.height,
          absX: Math.round(rawAbsX),
          absY: Math.round(rawAbsY),
        });

        // Compute insertion slot among parent's flow children (excluding moving node)
        const orderedFlow = m.parentBounds.node.children
          .filter(
            (c) =>
              c.visible &&
              c.id !== m.nodeId &&
              c.layoutPositioning !== "ABSOLUTE"
          )
          .map((c) => geometry.boundsById.get(c.id))
          .filter((b): b is NodeBounds => !!b);

        const cursorCenterX = rawAbsX + m.width / 2;
        const cursorCenterY = rawAbsY + m.height / 2;
        let insertIndex = orderedFlow.length;
        for (let i = 0; i < orderedFlow.length; i++) {
          const sb = orderedFlow[i];
          const mid = isVerticalStack ? sb.y + sb.height / 2 : sb.x + sb.width / 2;
          const cur = isVerticalStack ? cursorCenterY : cursorCenterX;
          if (cur < mid) {
            insertIndex = i;
            break;
          }
        }

        const pb = m.parentBounds;
        if (isVerticalStack) {
          const lineY =
            insertIndex === 0
              ? orderedFlow[0].y - 6
              : insertIndex >= orderedFlow.length
                ? orderedFlow[orderedFlow.length - 1].bottom + 6
                : (orderedFlow[insertIndex - 1].bottom + orderedFlow[insertIndex].y) / 2;
          setAutoLayoutDrop({
            parentId: pb.id,
            insertIndex,
            orientation: "horizontal",
            x1: pb.x + 12,
            y1: lineY,
            x2: pb.right - 12,
            y2: lineY,
          });
        } else {
          const lineX =
            insertIndex === 0
              ? orderedFlow[0].x - 6
              : insertIndex >= orderedFlow.length
                ? orderedFlow[orderedFlow.length - 1].right + 6
                : (orderedFlow[insertIndex - 1].right + orderedFlow[insertIndex].x) / 2;
          setAutoLayoutDrop({
            parentId: pb.id,
            insertIndex,
            orientation: "vertical",
            x1: lineX,
            y1: pb.y + 8,
            x2: lineX,
            y2: pb.bottom - 8,
          });
        }
        return;
      }

      setAutoLayoutDrop(null);
      setFreePositionModeDrag(inAutoLayoutFlow);

      if (e.metaKey || e.ctrlKey) {
        setSmartGuides([]);
        setOptimisticRect({
          nodeId: m.nodeId,
          localX: Math.round(m.origLocalX + dx),
          localY: Math.round(m.origLocalY + dy),
          width: m.width,
          height: m.height,
          absX: Math.round(rawAbsX),
          absY: Math.round(rawAbsY),
        });
      } else {
        const snap = computeMoveSmartGuides(
          rawAbsX,
          rawAbsY,
          m.width,
          m.height,
          m.nodeId,
          m.siblings,
          m.parentBounds,
          zoom
        );
        const snapDeltaX = snap.x - m.origAbsX;
        const snapDeltaY = snap.y - m.origAbsY;
        setSmartGuides(snap.guides);
        setOptimisticRect({
          nodeId: m.nodeId,
          localX: Math.round(m.origLocalX + snapDeltaX),
          localY: Math.round(m.origLocalY + snapDeltaY),
          width: m.width,
          height: m.height,
          absX: snap.x,
          absY: snap.y,
        });
      }
      return;
    }

    if (effectiveTool === "hand" || effectiveTool === "zoom" || CREATION_TOOLS.has(effectiveTool)) {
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

  const handlePointerUp = async (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }

    if (panDragRef.current) {
      panDragRef.current = null;
      setIsPanning(false);
      return;
    }

    // Commit Creation Draw
    if (drawDraft) {
      const d = drawDraft;
      setDrawDraft(null);
      const minX = Math.min(d.startX, d.currX);
      const minY = Math.min(d.startY, d.currY);
      const rawW = Math.abs(d.currX - d.startX);
      const rawH = Math.abs(d.currY - d.startY);
      const isClick = rawW < 6 && rawH < 6;

      const defaults: Record<string, { w: number; h: number; nodeType: string; name: string }> = {
        frame: { w: 320, h: 200, nodeType: "FRAME", name: "Frame" },
        rectangle: { w: 180, h: 100, nodeType: "RECTANGLE", name: "Rectangle" },
        ellipse: { w: 100, h: 100, nodeType: "ELLIPSE", name: "Ellipse" },
        line: { w: 200, h: 2, nodeType: "LINE", name: "Line" },
        text: { w: 220, h: 32, nodeType: "TEXT", name: "Text" },
      };
      const cfg = defaults[d.tool] ?? defaults.rectangle;
      const width = isClick ? cfg.w : Math.max(rawW, 12);
      const height = d.tool === "line" ? 2 : isClick ? cfg.h : Math.max(rawH, 12);
      const localX = Math.round(minX - d.parentAbsX);
      const localY = Math.round(minY - d.parentAbsY);

      const brandHex = activeDesignSystem?.brandColor;
      const brandColor = brandHex ? hexToRgba(brandHex) : null;

      const createdId = await onDispatchOps(`Criar ${cfg.name}`, [
        {
          op: "create_node",
          parentId: d.parentId,
          spec: {
            name: cfg.name,
            nodeType: cfg.nodeType,
            x: localX,
            y: localY,
            width,
            height,
            cornerRadius: cfg.nodeType === "FRAME" ? 12 : cfg.nodeType === "RECTANGLE" ? 8 : 0,
            fills:
              cfg.nodeType === "RECTANGLE" || cfg.nodeType === "ELLIPSE"
                ? [
                    {
                      paintType: "SOLID",
                      visible: true,
                      opacity: 1,
                      color: brandColor ?? { r: 0.39, g: 0.4, b: 0.95, a: 1 },
                      imageHash: null,
                      boundVariable: null,
                    },
                  ]
                : undefined,
          },
        },
      ]);

      setTool("select");
      if (createdId && d.tool === "text") {
        setEditingTextNodeId(createdId);
        setEditingTextDraft("Double-click to edit");
      }
      return;
    }

    // Commit Resize
    if (resizeDragRef.current) {
      const r = resizeDragRef.current;
      resizeDragRef.current = null;
      const rect = optimisticRect;
      setOptimisticRect(null);
      if (rect && rect.nodeId === r.nodeId) {
        await onDispatchOps("Redimensionar camada", [
          {
            op: "resize_node",
            nodeId: r.nodeId,
            x: rect.localX,
            y: rect.localY,
            width: rect.width,
            height: rect.height,
          },
        ]);
      }
      return;
    }

    // Commit Move (either Auto Layout Reorder OR Free / Absolute Move)
    if (moveDragRef.current) {
      const m = moveDragRef.current;
      moveDragRef.current = null;
      const rect = optimisticRect;
      const alDrop = autoLayoutDrop;
      const wasInAutoLayout = !!m.parentAutoLayoutMode;
      setOptimisticRect(null);
      setSmartGuides([]);
      setAutoLayoutDrop(null);
      setFreePositionModeDrag(false);

      if (m.moved) {
        if (alDrop) {
          await onDispatchOps("Reordenar no Auto Layout", [
            {
              op: "reparent_node",
              nodeId: m.nodeId,
              newParentId: alDrop.parentId,
              index: alDrop.insertIndex,
            },
          ]);
        } else if (rect && rect.nodeId === m.nodeId) {
          await onDispatchOps("Mover camada", [
            {
              op: "move_nodes",
              moves: [
                {
                  nodeId: m.nodeId,
                  x: rect.localX,
                  y: rect.localY,
                  absolute: wasInAutoLayout ? true : undefined,
                },
              ],
            },
          ]);
        }
      }
    }
  };

  const handlePointerLeave = () => {
    setCursorCanvasPos(null);
    if (hoveredNodeId) onHoverNode(null);
  };

  // Drag-and-drop real Library Component or DS Component from Left Panel "Assets" directly onto Canvas
  const handleAssetDrop = async (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsDragOverAsset(false);
    if (!rootFrame) return;

    const rawLibrary = e.dataTransfer.getData("application/x-figmify-library-symbol");
    if (rawLibrary && onInstantiateComponentAt) {
      try {
        const payload = JSON.parse(rawLibrary) as {
          symbolDocId: string;
          symbolNodeId: string;
        };
        const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
        const container = hitTestContainerAt(canvasX, canvasY);
        const parentId = container?.id ?? rootFrame.id;
        const localX = Math.round(canvasX - (container?.x ?? 0) - 40);
        const localY = Math.round(canvasY - (container?.y ?? 0) - 18);
        await onInstantiateComponentAt(
          payload.symbolDocId,
          payload.symbolNodeId,
          parentId,
          Math.max(0, localX),
          Math.max(0, localY)
        );
      } catch {
        // ignore invalid drag payload
      }
      return;
    }

    const raw = e.dataTransfer.getData("application/x-figmify-ds-component");
    if (!raw) return;
    try {
      const payload = JSON.parse(raw) as DroppedDsComponentPayload;
      const { canvasX, canvasY } = clientToCanvas(e.clientX, e.clientY);
      const container = hitTestContainerAt(canvasX, canvasY);
      const parentId = container?.id ?? rootFrame.id;
      const localX = Math.round(canvasX - (container?.x ?? 0) - 80);
      const localY = Math.round(canvasY - (container?.y ?? 0) - 20);
      await onDispatchOps(`Inserir <${payload.componentName} />`, [
        {
          op: "insert_ds_component",
          parentId,
          componentName: payload.componentName,
          figmaName: payload.figmaName,
          componentKey: payload.componentKey ?? null,
          x: Math.max(0, localX),
          y: Math.max(0, localY),
          primaryHex: payload.primaryHex ?? activeDesignSystem?.brandColor ?? "#6366F1",
          labelText: payload.labelText ?? null,
          tokenName: payload.tokenName ?? null,
        },
      ]);
    } catch {
      // ignore invalid drag payload
    }
  };

  if (!rootFrame) {
    return (
      <section className="figmify-canvas-grid flex flex-1 flex-col items-center justify-center p-8 text-center">
        <Layers className="h-10 w-10 text-muted" aria-hidden="true" />
        <h1 className="mt-3 text-base font-semibold text-body">
          {docId ? "Nenhum frame selecionado" : "Comece sua primeira tela"}
        </h1>
        <p className="mt-1 max-w-sm text-sm leading-relaxed text-muted">
          {docId
            ? "Selecione um frame na barra lateral, crie uma tela ou cole uma seleção do Figma."
            : "Abra um arquivo .fig, crie uma tela em branco ou cole uma seleção do Figma."}
        </p>
        <div className="mt-5 flex items-center gap-2">
          <button type="button" onClick={onCreateNewDocument}
            className="flex items-center gap-2 rounded-lg bg-action px-3.5 py-2 text-xs font-medium text-white hover:bg-action-hover">
            <FilePlus2 size={15} aria-hidden="true" /> Criar tela em branco
          </button>
          <button type="button" onClick={onOpenFig}
            className="flex items-center gap-2 rounded-lg border border-edge bg-panel px-3.5 py-2 text-xs font-medium text-body hover:bg-hover">
            <FolderOpen size={15} aria-hidden="true" /> Abrir .fig
          </button>
        </div>
      </section>
    );
  }

  const breadcrumb = selectedNodeId
    ? geometry.pathById.get(selectedNodeId) ?? [rootFrame]
    : [rootFrame];

  const cursorClass = isPanning
    ? "figmify-cursor-hand-grabbing"
    : effectiveTool === "hand"
      ? "figmify-cursor-hand"
      : effectiveTool === "measure"
        ? "figmify-cursor-measure"
        : effectiveTool === "zoom"
          ? altPressed
            ? "figmify-cursor-zoom-out"
            : "figmify-cursor-zoom-in"
          : CREATION_TOOLS.has(effectiveTool)
            ? "cursor-crosshair"
            : "figmify-cursor-select";

  const coverage = frameIr?.audit.coveragePercent ?? 100;
  const rulerOffset = showRulers ? RULER_SIZE : 0;
  const viewportW = Math.max(stageSize.width - rulerOffset, 100);
  const viewportH = Math.max(stageSize.height - rulerOffset, 100);
  const rulerStep = pickRulerStep(zoom);

  const xTicks: number[] = [];
  if (showRulers) {
    const startX = Math.floor(-pan.x / zoom / rulerStep) * rulerStep;
    const endX = Math.ceil((viewportW - pan.x) / zoom / rulerStep) * rulerStep;
    for (let x = startX; x <= endX; x += rulerStep) xTicks.push(x);
  }
  const yTicks: number[] = [];
  if (showRulers) {
    const startY = Math.floor(-pan.y / zoom / rulerStep) * rulerStep;
    const endY = Math.ceil((viewportH - pan.y) / zoom / rulerStep) * rulerStep;
    for (let y = startY; y <= endY; y += rulerStep) yTicks.push(y);
  }

  const selColor =
    selectedBounds && isComponentLike(selectedBounds.node) ? "#9747FF" : "#0D99FF";
  const hoverColor =
    hoveredBounds && isComponentLike(hoveredBounds.node) ? "#9747FF" : "#0D99FF";

  const editingTextBounds = editingTextNodeId
    ? geometry.boundsById.get(editingTextNodeId) ?? null
    : null;

  return (
    <section
      aria-label="Canvas editor interativo estilo Figma"
      className="relative flex flex-1 flex-col overflow-hidden bg-canvas"
    >
      {/* Top Info, Breadcrumb, Undo/Redo & Export Bar */}
      <div className="z-20 flex h-11 shrink-0 items-center justify-between gap-2 border-b border-line bg-panel px-3 text-xs">
        <nav
          aria-label="Caminho da camada selecionada"
          className="flex min-w-0 items-center gap-1 overflow-hidden"
        >
          {docName && (
            <>
              <span className="hidden max-w-28 shrink-0 items-center gap-1 text-[11px] text-muted min-[1400px]:flex">
                <span className="truncate" title={docName}>{docName}</span>
                {historyStatus?.dirty && (
                  <span
                    title="Alterações não salvas"
                    className="h-1.5 w-1.5 rounded-full bg-amber-400"
                  />
                )}
              </span>
              <ChevronRight className="hidden h-3 w-3 shrink-0 text-muted min-[1400px]:inline" aria-hidden="true" />
            </>
          )}
          {breadcrumb.map((crumb, idx) => {
            const isLast = idx === breadcrumb.length - 1;
            const comp = isComponentLike(crumb);
            return (
              <div key={crumb.id} className="hidden min-w-0 items-center gap-1 last:flex min-[1400px]:flex">
                {idx > 0 && (
                  <ChevronRight className="hidden h-3 w-3 shrink-0 text-muted min-[1400px]:inline" aria-hidden="true" />
                )}
                <button
                  type="button"
                  title={crumb.name}
                  onClick={() => onSelectNode(crumb.id)}
                  onMouseEnter={() => onHoverNode(crumb.id)}
                  onMouseLeave={() => onHoverNode(null)}
                  className={`flex min-w-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] transition-colors ${
                    isLast
                      ? comp
                        ? "bg-component/8 font-semibold text-component"
                        : "bg-selected font-semibold text-accent"
                      : "text-muted hover:bg-hover hover:text-ink"
                  }`}
                >
                  {comp ? (
                    <Component className="h-3 w-3 shrink-0" aria-hidden="true" />
                  ) : crumb.nodeType === "TEXT" ? (
                    <Type className="h-3 w-3 shrink-0" aria-hidden="true" />
                  ) : (
                    <Frame className="h-3 w-3 shrink-0" aria-hidden="true" />
                  )}
                  <span className="max-w-32 truncate">{crumb.name}</span>
                </button>
              </div>
            );
          })}
        </nav>

        {/* Right Controls: Undo/Redo, Copy as Figma, Save .fig, Coords, DS Coverage, Zoom */}
        <div className="flex shrink-0 items-center gap-1 min-[1400px]:gap-1.5">
          <div className="flex items-center gap-0.5 rounded-md border border-line bg-workspace p-0.5">
            <button
              type="button"
              disabled={!historyStatus?.canUndo}
              onClick={onUndo}
              title={
                historyStatus?.undoLabel
                  ? `Desfazer: ${historyStatus.undoLabel} (⌘Z)`
                  : "Desfazer (⌘Z)"
              }
              aria-label="Desfazer"
              className="rounded p-1 text-body hover:bg-hover hover:text-ink disabled:opacity-35"
            >
              <Undo2 className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              disabled={!historyStatus?.canRedo}
              onClick={onRedo}
              title={
                historyStatus?.redoLabel
                  ? `Refazer: ${historyStatus.redoLabel} (⇧⌘Z)`
                  : "Refazer (⇧⌘Z)"
              }
              aria-label="Refazer"
              className="rounded p-1 text-body hover:bg-hover hover:text-ink disabled:opacity-35"
            >
              <Redo2 className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>

          {/* Engine Switcher (Level 2 Skia WebGL2 + R-Tree vs Level 1 DOM/SVG) */}
          <button
            type="button"
            onClick={() =>
              setRendererBackend((b) => (b === "skia" ? "dom" : "skia"))
            }
            title={
              rendererBackend === "skia" && renderStats
                ? `Engine: ${renderStats.engine} · ${renderStats.visibleNodes}/${renderStats.totalNodes} nós visíveis (${renderStats.frameMs}ms) — clique para alternar para DOM/SVG`
                : "Alternar engine de renderização (Skia WebGL2 / DOM SVG)"
            }
            className={`flex min-h-6 items-center gap-1 rounded-md border px-2 py-0.5 font-mono text-[10px] font-semibold transition-colors ${
              rendererBackend === "skia"
                ? "border-component/50 bg-component/8 text-component hover:bg-component/15"
                : "border-line bg-workspace text-body hover:border-edge"
            }`}
          >
            <Cpu className="h-3 w-3" aria-hidden="true" />
            <span className="hidden min-[1200px]:inline">{rendererBackend === "skia" ? "Skia" : "DOM"}</span>
          </button>

          {/* Live Multi-Collection Variable Modes Switcher (with single-mode fallback) */}
          {variableCollections.length > 0 && onApplyCollectionMode ? (
            <div className="flex items-center gap-1">
              {variableCollections.map((col) => {
                const activeId = resolveActiveCollectionModeId(rootFrame, col);
                return (
                  <label
                    key={col.id}
                    className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-1.5 py-0.5 text-[10px] text-muted"
                  >
                    <span className="hidden font-medium min-[1280px]:inline">
                      {col.name}
                    </span>
                    <select
                      aria-label={`Modo da coleção ${col.name}`}
                      value={activeId}
                      onChange={(e) =>
                        onApplyCollectionMode(rootFrame.id, col.id, e.target.value)
                      }
                      className="bg-transparent text-[10px] font-medium text-ink focus:outline-none"
                    >
                      {col.modes.map((m) => (
                        <option key={m.modeId} value={m.modeId}>
                          {m.name}
                        </option>
                      ))}
                    </select>
                  </label>
                );
              })}
            </div>
          ) : (
            availableModes.length > 0 && (
              <div className="relative">
                <button
                  type="button"
                  onClick={() => {
                    setModeMenuOpen((v) => !v);
                    setExportMenuOpen(false);
                    setZoomMenuOpen(false);
                  }}
                  aria-expanded={modeMenuOpen}
                  title={`Alternar Variable Mode dentro de ${activeDesignSystem?.name ?? "Design System ativo"} (Dark / Light / High Contrast)`}
                  className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-2 py-0.5 text-[11px] text-body hover:border-accent/60"
                >
                  <SunMoon className="h-3 w-3 text-warning" aria-hidden="true" />
                  <span className="hidden max-w-24 truncate min-[1400px]:inline">
                    {availableModes.find((m) => m.modeId === rootFrame.activeModeId)?.name ??
                      "Mode"}
                  </span>
                </button>
                {modeMenuOpen && (
                  <div className="absolute right-0 top-8 z-40 w-48 rounded-xl border border-line bg-panel p-1 text-xs shadow-popover">
                    <div className="truncate px-2 py-1 text-[10px] font-semibold text-muted">
                      Modos · {activeDesignSystem?.name ?? "DS"}
                    </div>
                    {availableModes.map((m) => {
                      const active = (rootFrame.activeModeId ?? "dark") === m.modeId;
                      return (
                        <button
                          key={m.modeId}
                          type="button"
                          onClick={() => {
                            onApplyVariableMode(rootFrame.id, m.modeId);
                            setModeMenuOpen(false);
                          }}
                          className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] ${
                            active
                              ? "bg-action text-white"
                              : "text-body hover:bg-hover"
                          }`}
                        >
                          <span>{m.name}</span>
                          {active && <span className="font-mono text-[10px]">✓</span>}
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            )
          )}

          {/* Compact shadcn theme trigger */}
          {activeDesignSystem?.spec === "shadcn-registry" && onOpenShadcnTheme && (
            <button
              type="button"
              onClick={onOpenShadcnTheme}
              title="Configurar tema shadcn/ui Create ou importar tweakcn CSS"
              className="flex min-h-6 items-center gap-1 rounded-md border border-accent/45 bg-selected px-2 py-0.5 text-[10px] font-medium text-accent hover:bg-accent/15"
            >
              <span>Tema shadcn</span>
            </button>
          )}

          {/* Export PNG / SVG / PDF Dropdown (M5) */}
          <div className="relative">
            <button
              type="button"
              onClick={() => {
                setExportMenuOpen((v) => !v);
                setModeMenuOpen(false);
                setZoomMenuOpen(false);
              }}
              aria-expanded={exportMenuOpen}
              title="Exportar seleção ou frame como PNG, SVG ou PDF"
              className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-2 py-0.5 text-[11px] text-body hover:border-accent/60 hover:text-ink"
            >
              <Download className="h-3 w-3 text-accent" aria-hidden="true" />
              <span className="hidden xl:inline">Exportar</span>
            </button>
            {exportMenuOpen && (
              <div className="absolute right-0 top-8 z-40 w-44 rounded-xl border border-line bg-panel p-1 text-xs shadow-popover">
                <div className="px-2 py-1 text-[10px] font-semibold text-muted">
                  Exportar {selectedBounds ? selectedBounds.node.name.slice(0, 14) : "Frame"}
                </div>
                {(
                  [
                    ["PNG @1x", "png", 1],
                    ["PNG @2x (Retina)", "png", 2],
                    ["PNG @3x", "png", 3],
                    ["SVG Limpo", "svg", 1],
                    ["PDF 1.4", "pdf", 2],
                  ] as const
                ).map(([label, fmt, scale]) => (
                  <button
                    key={label}
                    type="button"
                    onClick={() => {
                      const target = selectedBounds?.node ?? rootFrame;
                      onExportAsset(target, fmt, scale);
                      setExportMenuOpen(false);
                    }}
                    className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-body hover:bg-accent/15 hover:text-accent"
                  >
                    <span>{label}</span>
                    <span className="font-mono text-[9px] uppercase opacity-70">{fmt}</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          {selectedNodeId && docId && (
            <button
              type="button"
              onClick={() => onCopyAsFigma(selectedNodeId)}
              title="Copiar camada no formato Figma Clipboard (cole direto no Figma com Cmd+V)"
              className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-2 py-0.5 text-[11px] text-body hover:border-accent/60 hover:text-ink"
            >
              <ClipboardCopy className="h-3 w-3 text-accent" aria-hidden="true" />
              <span className="hidden min-[1400px]:inline">Copiar p/ Figma</span>
            </button>
          )}

          {docId && (
            <button
              type="button"
              onClick={onSaveFig}
              title="Salvar arquivo .fig (Round-Trip Kiwi — Cmd+S)"
              className={`flex min-h-6 items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors ${
                historyStatus?.dirty
                  ? "border-success/60 bg-success/8 text-success hover:bg-success/15"
                  : "border-line bg-workspace text-body hover:border-edge hover:text-ink"
              }`}
            >
              <Save className="h-3 w-3" aria-hidden="true" />
              <span className="hidden min-[1200px]:inline">Salvar .fig</span>
            </button>
          )}

          {effectiveTool === "measure" && (
            <span className="hidden rounded bg-danger/10 min-[1200px]:inline px-1.5 py-0.5 font-mono text-[10px] font-semibold text-danger">
              MEDINDO
            </span>
          )}

          <div className="hidden items-center gap-1.5 font-mono text-[10px] text-muted 2xl:flex">
            <span>
              X <strong className="font-normal text-body">{cursorCanvasPos ? cursorCanvasPos.x : "—"}</strong>
            </span>
            <span>
              Y <strong className="font-normal text-body">{cursorCanvasPos ? cursorCanvasPos.y : "—"}</strong>
            </span>
          </div>

          {frameIr && (
            <button
              type="button"
              title="Mostrar mapeamentos do Code Connect (Shift+O)"
              aria-pressed={showOverlay}
              onClick={() => setShowOverlay((v) => !v)}
              className={`flex items-center gap-1 rounded-full px-2 py-1 text-[10px] font-medium whitespace-nowrap aria-pressed:ring-1 ${
                coverage >= 80
                  ? "bg-success/8 text-success"
                  : "bg-warning/8 text-warning"
              }`}
            >
              <ShieldCheck className="h-3 w-3" aria-hidden="true" />
              DS {coverage.toFixed(0)}%
            </button>
          )}

          {/* Zoom Dropdown */}
          <div className="relative">
            <button
              type="button"
              onClick={() => setZoomMenuOpen((o) => !o)}
              aria-expanded={zoomMenuOpen}
              className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-2 py-0.5 font-mono text-[11px] text-body hover:border-edge"
            >
              <span>{Math.round(zoom * 100)}%</span>
              <ChevronDown className="h-3 w-3 text-muted" aria-hidden="true" />
            </button>

            {zoomMenuOpen && (
              <div className="absolute right-0 top-8 z-40 w-44 rounded-xl border border-line bg-panel p-1 text-xs shadow-popover">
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
                    className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-body hover:bg-accent/15 hover:text-accent"
                  >
                    <span>{item.label}</span>
                    {item.shortcut && (
                      <span className="font-mono text-[10px] opacity-70">{item.shortcut}</span>
                    )}
                  </button>
                ))}
                <div className="my-1 border-t border-line" />
                <button
                  type="button"
                  onClick={() => {
                    setShowRulers((v) => !v);
                    setZoomMenuOpen(false);
                  }}
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-body hover:bg-hover"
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
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px] text-body hover:bg-hover"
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
        {showRulers && (
          <div
            aria-hidden="true"
            style={{ width: RULER_SIZE, height: RULER_SIZE }}
            className="absolute top-0 left-0 z-30 border-r border-b border-line bg-surface"
          />
        )}

        {showRulers && (
          <div
            aria-hidden="true"
            style={{ left: RULER_SIZE, height: RULER_SIZE }}
            className="pointer-events-none absolute top-0 right-0 z-20 overflow-hidden border-b border-line bg-surface select-none"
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
            {xTicks.map((x) => (
              <div
                key={x}
                style={{ left: pan.x + x * zoom }}
                className="absolute top-0 bottom-0 border-l border-edge"
              >
                <span className="ml-1 font-mono text-[9px] leading-[18px] text-muted">
                  {x}
                </span>
              </div>
            ))}
            {cursorCanvasPos && (
              <div
                style={{ left: pan.x + cursorCanvasPos.x * zoom }}
                className="absolute top-0 bottom-0 w-px bg-[#0D99FF]"
              />
            )}
          </div>
        )}

        {showRulers && (
          <div
            aria-hidden="true"
            style={{ top: RULER_SIZE, width: RULER_SIZE }}
            className="pointer-events-none absolute bottom-0 left-0 z-20 overflow-hidden border-r border-line bg-surface select-none"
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
            {yTicks.map((y) => (
              <div
                key={y}
                style={{ top: pan.y + y * zoom }}
                className="absolute right-0 left-0 border-t border-edge"
              >
                <span
                  style={{ writingMode: "vertical-rl" }}
                  className="mt-0.5 block rotate-180 font-mono text-[9px] text-muted"
                >
                  {y}
                </span>
              </div>
            ))}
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
          onDragOver={(e) => {
            if (
              e.dataTransfer.types.includes("application/x-figmify-library-symbol") ||
              e.dataTransfer.types.includes("application/x-figmify-ds-component")
            ) {
              e.preventDefault();
              e.dataTransfer.dropEffect = "copy";
              setIsDragOverAsset(true);
            }
          }}
          onDragLeave={() => setIsDragOverAsset(false)}
          onDrop={handleAssetDrop}
          className={`absolute right-0 bottom-0 overflow-hidden select-none ${
            showGrid ? "figmify-canvas-grid" : "bg-canvas"
          } ${cursorClass} ${isDragOverAsset ? "ring-2 ring-inset ring-accent/80" : ""}`}
        >
          {/* Pluggable Scene Painting Surface (Level 2: Skia WebGL2 + R-Tree | Level 1: DOM/SVG) */}
          {rendererBackend === "skia" ? (
            <SkiaCanvasRenderer
              rootFrame={rootFrame}
              images={docImages}
              pan={pan}
              zoom={zoom}
              viewportWidth={viewportW}
              viewportHeight={viewportH}
              optimisticRect={optimisticRect}
              editingTextNodeId={editingTextNodeId}
              onRenderStats={setRenderStats}
            />
          ) : (
            <DomSvgRenderer
              rootFrame={rootFrame}
              images={docImages}
              pan={pan}
              zoom={zoom}
              optimisticRect={optimisticRect}
              editingTextNodeId={editingTextNodeId}
            />
          )}

          {/* Crisp Screen-Space Interaction Overlay */}
          <div className="pointer-events-none absolute inset-0 overflow-hidden">
            {/* Root Frame Title */}
            <button
              type="button"
              onPointerDown={(e) => {
                e.stopPropagation();
                onSelectNode(rootFrame.id);
              }}
              style={{ left: pan.x, top: pan.y - 22 }}
              className={`pointer-events-auto absolute flex items-center gap-1 rounded px-1 py-0.5 text-[11px] font-medium transition-colors ${
                selectedNodeId === rootFrame.id
                  ? "text-accent"
                  : "text-muted hover:text-body"
              }`}
            >
              <span>{rootFrame.name}</span>
              {rootFrame.autoLayout && (
                <span className="rounded bg-selected px-1 py-px font-mono text-[9px] text-accent">
                  AL
                </span>
              )}
            </button>

            {/* AI Created/Edited Node Highlight Badges */}
            {aiHighlightSet.size > 0 &&
              geometry.orderedNodes
                .filter((b) => aiHighlightSet.has(b.id) && b.id !== rootFrame.id)
                .map((b) => (
                  <div
                    key={`ai-${b.id}`}
                    style={{
                      left: pan.x + b.x * zoom,
                      top: pan.y + b.y * zoom,
                      width: b.width * zoom,
                      height: b.height * zoom,
                    }}
                    className="absolute rounded-sm border border-component/80 shadow-[0_0_0_2px_rgba(139,92,246,0.2)]"
                  >
                    <span className="absolute -top-4 right-0 rounded bg-violet-500 px-1 py-px font-mono text-[9px] font-semibold text-white shadow">
                      ✦ Agente
                    </span>
                  </div>
                ))}

            {/* Design System Code Connect Coverage Overlay */}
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
                      style={{ left: sx, top: sy, width: sw, height: sh }}
                      className={`absolute ${
                        isSel
                          ? ""
                          : entry
                            ? "border border-success/65"
                            : "border border-dashed border-warning/90"
                      }`}
                    >
                      {zoom >= 0.45 && (
                        <span
                          className={`absolute -top-4 left-0 max-w-full truncate rounded border border-line bg-panel px-1 py-px font-mono text-[9px] font-semibold shadow-sm ${
                            entry
                              ? "text-success"
                              : "text-warning"
                          }`}
                        >
                          {entry ? `<${entry.componentName} />` : "⚠ Unmapped"}
                        </span>
                      )}
                    </div>
                  );
                })}

            {/* Hovered Layer Outline */}
            {hoveredBounds && hoveredBounds.id !== selectedNodeId && !optimisticRect && (
              <div
                style={{
                  left: pan.x + hoveredBounds.x * zoom,
                  top: pan.y + hoveredBounds.y * zoom,
                  width: hoveredBounds.width * zoom,
                  height: hoveredBounds.height * zoom,
                  borderColor: effectiveTool === "measure" ? "#FF3366" : hoverColor,
                }}
                className="absolute border-[1.5px]"
              >
                <span
                  style={{
                    backgroundColor: effectiveTool === "measure" ? "#FF3366" : hoverColor,
                  }}
                  className="absolute -top-5 right-0 whitespace-nowrap rounded px-1.5 py-0.5 font-mono text-[10px] font-medium text-white shadow"
                >
                  {hoveredBounds.node.name} · {Math.round(hoveredBounds.width)}×
                  {Math.round(hoveredBounds.height)}
                </span>
              </div>
            )}

            {/* Selected Layer Bounding Box + 8 Interactive Resize Handles */}
            {selectedBounds && !editingTextNodeId && (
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
                {!selectedBounds.node.locked &&
                  (
                    [
                      ["nw", "-top-1 -left-1 cursor-nwse-resize"],
                      ["n", "-top-1 left-1/2 -translate-x-1/2 cursor-ns-resize"],
                      ["ne", "-top-1 -right-1 cursor-nesw-resize"],
                      ["e", "top-1/2 -right-1 -translate-y-1/2 cursor-ew-resize"],
                      ["se", "-bottom-1 -right-1 cursor-nwse-resize"],
                      ["s", "-bottom-1 left-1/2 -translate-x-1/2 cursor-ns-resize"],
                      ["sw", "-bottom-1 -left-1 cursor-nesw-resize"],
                      ["w", "top-1/2 -left-1 -translate-y-1/2 cursor-ew-resize"],
                    ] as [ResizeHandle, string][]
                  ).map(([handle, posClass]) => {
                    const isCorner = handle.length === 2;
                    return (
                      <div
                        key={handle}
                        onPointerDown={(e) => startResizeHandle(handle, e)}
                        style={{ borderColor: selColor }}
                        className={`pointer-events-auto absolute bg-white shadow-xs ${
                          isCorner
                            ? "h-2 w-2 rounded-[1px] border-[1.5px]"
                            : "h-1.5 w-1.5 rounded-full border"
                        } ${posClass}`}
                      />
                    );
                  })}

                <span
                  style={{ backgroundColor: selColor }}
                  className="absolute -bottom-6 left-1/2 -translate-x-1/2 whitespace-nowrap rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold text-white shadow-md"
                >
                  {Math.round(selectedBounds.width)} × {Math.round(selectedBounds.height)}
                  {selectedBounds.node.layoutPositioning === "ABSOLUTE" || freePositionModeDrag
                    ? " · Livre"
                    : ""}
                  {selectedBounds.node.locked ? " 🔒" : ""}
                </span>
              </div>
            )}

            {/* Figma Auto Layout Reorder Insertion Bar */}
            {autoLayoutDrop && (
              <svg
                aria-hidden="true"
                className="absolute inset-0 h-full w-full overflow-visible"
              >
                <line
                  x1={pan.x + autoLayoutDrop.x1 * zoom}
                  y1={pan.y + autoLayoutDrop.y1 * zoom}
                  x2={pan.x + autoLayoutDrop.x2 * zoom}
                  y2={pan.y + autoLayoutDrop.y2 * zoom}
                  stroke="#0D99FF"
                  strokeWidth="3"
                  strokeLinecap="round"
                />
                <circle
                  cx={pan.x + autoLayoutDrop.x1 * zoom}
                  cy={pan.y + autoLayoutDrop.y1 * zoom}
                  r="4"
                  fill="#0D99FF"
                />
                <circle
                  cx={pan.x + autoLayoutDrop.x2 * zoom}
                  cy={pan.y + autoLayoutDrop.y2 * zoom}
                  r="4"
                  fill="#0D99FF"
                />
              </svg>
            )}

            {/* Live Creation Blueprint Box (F, R, O, L, T) */}
            {drawDraft && (
              <div
                style={{
                  left: pan.x + Math.min(drawDraft.startX, drawDraft.currX) * zoom,
                  top: pan.y + Math.min(drawDraft.startY, drawDraft.currY) * zoom,
                  width: Math.max(Math.abs(drawDraft.currX - drawDraft.startX) * zoom, 2),
                  height: Math.max(Math.abs(drawDraft.currY - drawDraft.startY) * zoom, 2),
                  borderRadius: drawDraft.tool === "ellipse" ? "50%" : undefined,
                }}
                className="absolute border-[1.5px] border-dashed border-[#0D99FF] bg-[#0D99FF]/15"
              >
                <span className="absolute -bottom-6 left-1/2 -translate-x-1/2 whitespace-nowrap rounded bg-[#0D99FF] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-white shadow">
                  {Math.abs(drawDraft.currX - drawDraft.startX)} ×{" "}
                  {Math.abs(drawDraft.currY - drawDraft.startY)}
                </span>
              </div>
            )}

            {/* Inline Text Editor Overlay */}
            {editingTextBounds && editingTextBounds.node.text && (
              <textarea
                autoFocus
                value={editingTextDraft}
                onChange={(e) => setEditingTextDraft(e.target.value)}
                onBlur={() => void commitInlineTextEdit()}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Escape") {
                    setEditingTextNodeId(null);
                  } else if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void commitInlineTextEdit();
                  }
                }}
                style={{
                  left: pan.x + editingTextBounds.x * zoom,
                  top: pan.y + editingTextBounds.y * zoom,
                  width: Math.max(editingTextBounds.width * zoom, 120),
                  height: Math.max(editingTextBounds.height * zoom, 32),
                  fontSize: editingTextBounds.node.text.fontSize * zoom,
                  fontWeight: editingTextBounds.node.text.fontWeight,
                  fontFamily: editingTextBounds.node.text.fontFamily,
                  lineHeight: editingTextBounds.node.text.lineHeight
                    ? `${editingTextBounds.node.text.lineHeight * zoom}px`
                    : "1.35",
                }}
                className="pointer-events-auto absolute resize-none rounded border-2 border-[#0D99FF] bg-panel/90 px-1 text-ink outline-none shadow-lg"
              />
            )}

            {/* Smart Alignment Guides (Magenta Snap Lines during Drag) */}
            {smartGuides.length > 0 && (
              <svg
                aria-hidden="true"
                className="absolute inset-0 h-full w-full overflow-visible"
              >
                {smartGuides.map((g) =>
                  g.orientation === "vertical" ? (
                    <line
                      key={g.id}
                      x1={pan.x + g.pos * zoom}
                      y1={pan.y + g.start * zoom}
                      x2={pan.x + g.pos * zoom}
                      y2={pan.y + g.end * zoom}
                      stroke="#FF3366"
                      strokeWidth="1"
                      strokeDasharray="4 2"
                    />
                  ) : (
                    <line
                      key={g.id}
                      x1={pan.x + g.start * zoom}
                      y1={pan.y + g.pos * zoom}
                      x2={pan.x + g.end * zoom}
                      y2={pan.y + g.pos * zoom}
                      stroke="#FF3366"
                      strokeWidth="1"
                      strokeDasharray="4 2"
                    />
                  )
                )}
              </svg>
            )}

            {/* Alt-Key Redline Measurement Guides SVG */}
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
                      <line x1={sx1} y1={sy1} x2={sx2} y2={sy2} stroke="#FF3366" strokeWidth="1.25" />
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
                      <rect x={mx - pillW / 2} y={my - 8} width={pillW} height={16} rx={4} fill="#FF3366" />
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

        {/* Figma UI3 Floating Bottom Tool Dock (Full Creation + Navigation Tools) */}
        <div
          role="toolbar"
          aria-label="Ferramentas do Canvas"
          className="absolute bottom-4 left-1/2 z-30 flex -translate-x-1/2 items-center gap-1 rounded-2xl border border-edge bg-panel/95 px-2 py-1.5 shadow-popover backdrop-blur-md"
        >
          <DockButton
            active={effectiveTool === "select"}
            label="Mover / Selecionar (V)"
            shortcut="V"
            onClick={() => setTool("select")}
          >
            <MousePointer2 className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <div className="mx-0.5 h-5 w-px bg-line" aria-hidden="true" />

          <DockButton
            active={effectiveTool === "frame"}
            label="Criar Frame (F)"
            shortcut="F"
            onClick={() => setTool("frame")}
          >
            <Frame className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "rectangle"}
            label="Criar Retângulo (R)"
            shortcut="R"
            onClick={() => setTool("rectangle")}
          >
            <Square className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "ellipse"}
            label="Criar Elipse (O)"
            shortcut="O"
            onClick={() => setTool("ellipse")}
          >
            <Circle className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "line"}
            label="Criar Linha (L)"
            shortcut="L"
            onClick={() => setTool("line")}
          >
            <Minus className="h-4 w-4 -rotate-45" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "text"}
            label="Criar Texto (T)"
            shortcut="T"
            onClick={() => setTool("text")}
          >
            <Type className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <div className="mx-0.5 h-5 w-px bg-line" aria-hidden="true" />

          <DockButton
            active={effectiveTool === "hand"}
            label="Mão / Mover Canvas (H ou Espaço)"
            shortcut="H"
            onClick={() => setTool("hand")}
          >
            <Hand className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "measure"}
            label="Medir distâncias / Redlines (M ou Alt)"
            shortcut="M"
            onClick={() => setTool((t) => (t === "measure" ? "select" : "measure"))}
          >
            <Ruler className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <DockButton
            active={effectiveTool === "zoom"}
            label="Zoom (Z)"
            shortcut="Z"
            onClick={() => setTool("zoom")}
          >
            <Search className="h-4 w-4" aria-hidden="true" />
          </DockButton>

          <div className="mx-0.5 h-5 w-px bg-line" aria-hidden="true" />

          <DockButton
            active={showOverlay}
            accent="emerald"
            label="Overlay Code Connect / DS (Shift+O)"
            shortcut="⇧O"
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

          <span className="ml-1 hidden border-l border-line pl-2 text-[10px] text-muted 2xl:inline">
            <kbd className="rounded bg-surface px-1 py-0.5 font-mono text-[9px] text-body">⇧A</kbd> Auto Layout ·{" "}
            <kbd className="rounded bg-surface px-1 py-0.5 font-mono text-[9px] text-body">⌘D</kbd> dup ·{" "}
            <kbd className="rounded bg-surface px-1 py-0.5 font-mono text-[9px] text-body">2×click</kbd> texto
          </span>
        </div>
      </div>
    </section>
  );
}

function hexToRgba(hex: string) {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length !== 6) return null;
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  if ([r, g, b].some(Number.isNaN)) return null;
  return { r, g, b, a: 1 };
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
      ? "bg-success/15 text-success ring-1 ring-success/50"
      : "bg-action text-white shadow-sm";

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
          : "text-body hover:bg-hover hover:text-ink"
      }`}
    >
      {children}
      <span className="pointer-events-none absolute -bottom-0.5 right-0.5 font-mono text-[8px] opacity-60">
        {shortcut}
      </span>
    </button>
  );
}
