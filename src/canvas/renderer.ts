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

/**
 * Pluggable Canvas Scene Renderer contract (Engine 4).
 *
 * Level 1 implements this with `DomSvgRenderer` (HTML + SVG).
 * Level 2 (M5) drops in `CanvasKitRenderer` (Skia WebGL2) behind the exact same contract
 * without touching rulers, selection handles, smart guides, tools, Inspector, or Undo/Redo.
 */
export interface CanvasRendererProps {
  rootFrame: FigNode;
  images?: Record<string, string>;
  pan: { x: number; y: number };
  zoom: number;
  optimisticRect: OptimisticRect | null;
  editingTextNodeId: string | null;
}
