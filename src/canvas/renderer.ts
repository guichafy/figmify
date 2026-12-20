import type { FigNode } from "../types";

export interface OptimisticRect {
  nodeId: string;
  /** Local coordinates relative to parent node (for fast 60fps rendering) */
  localX: number;
  localY: number;
  width: number;
  height: number;
  /** Absolute coordinates in root-frame space (for crisp screen-space overlay handles) */
  absX: number;
  absY: number;
}

export type CanvasRendererBackend = "skia" | "dom";

export interface CanvasRenderStats {
  engine: "skia-webgl" | "canvas2d" | "dom-svg";
  visibleNodes: number;
  totalNodes: number;
  frameMs: number;
}

/**
 * Pluggable Canvas Scene Renderer contract (Engine 4).
 *
 * Level 1 implements `DomSvgRenderer` (HTML + SVG).
 * Level 2 (M5) implements `SkiaCanvasRenderer` (Skia / CanvasKit WebGL2 + STR R-Tree culling)
 * behind the exact same contract without touching interaction overlays, handles, or Undo/Redo.
 */
export interface CanvasRendererProps {
  rootFrame: FigNode;
  images?: Record<string, string>;
  pan: { x: number; y: number };
  zoom: number;
  viewportWidth?: number;
  viewportHeight?: number;
  optimisticRect: OptimisticRect | null;
  editingTextNodeId: string | null;
  onRenderStats?: (stats: CanvasRenderStats) => void;
}
