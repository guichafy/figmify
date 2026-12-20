import type { NodeBounds } from "../lib/figmaGeometry";

export interface SmartGuideLine {
  id: string;
  orientation: "horizontal" | "vertical";
  /** Position in root-frame canvas coordinates */
  pos: number;
  /** Start and end extent along the guide axis */
  start: number;
  end: number;
}

export interface SnapResult {
  x: number;
  y: number;
  guides: SmartGuideLine[];
}

/**
 * Compute Figma-style magnetic alignment snapping & magenta smart guides while moving a node.
 */
export function computeMoveSmartGuides(
  draftAbsX: number,
  draftAbsY: number,
  width: number,
  height: number,
  movingNodeId: string,
  siblings: NodeBounds[],
  parentBounds: NodeBounds | null,
  zoom: number
): SnapResult {
  const threshold = Math.max(3, 6 / Math.max(zoom, 0.2));
  const targets: NodeBounds[] = [];
  if (parentBounds) targets.push(parentBounds);
  for (const s of siblings) {
    if (s.id !== movingNodeId) targets.push(s);
  }

  let bestDx = threshold + 1;
  let snappedX = draftAbsX;
  let xGuide: SmartGuideLine | null = null;

  const movingXs = [
    { val: draftAbsX, offset: 0 },
    { val: draftAbsX + width / 2, offset: width / 2 },
    { val: draftAbsX + width, offset: width },
  ];

  for (const t of targets) {
    const tXs = [t.x, t.x + t.width / 2, t.right];
    for (const mx of movingXs) {
      for (const tx of tXs) {
        const diff = Math.abs(tx - mx.val);
        if (diff < bestDx) {
          bestDx = diff;
          snappedX = tx - mx.offset;
          xGuide = {
            id: `snap-v-${t.id}-${Math.round(tx)}`,
            orientation: "vertical",
            pos: tx,
            start: Math.min(draftAbsY, t.y) - 12,
            end: Math.max(draftAbsY + height, t.bottom) + 12,
          };
        }
      }
    }
  }

  let bestDy = threshold + 1;
  let snappedY = draftAbsY;
  let yGuide: SmartGuideLine | null = null;

  const movingYs = [
    { val: draftAbsY, offset: 0 },
    { val: draftAbsY + height / 2, offset: height / 2 },
    { val: draftAbsY + height, offset: height },
  ];

  for (const t of targets) {
    const tYs = [t.y, t.y + t.height / 2, t.bottom];
    for (const my of movingYs) {
      for (const ty of tYs) {
        const diff = Math.abs(ty - my.val);
        if (diff < bestDy) {
          bestDy = diff;
          snappedY = ty - my.offset;
          yGuide = {
            id: `snap-h-${t.id}-${Math.round(ty)}`,
            orientation: "horizontal",
            pos: ty,
            start: Math.min(snappedX, t.x) - 12,
            end: Math.max(snappedX + width, t.right) + 12,
          };
        }
      }
    }
  }

  const guides: SmartGuideLine[] = [];
  if (xGuide) guides.push(xGuide);
  if (yGuide) guides.push(yGuide);

  return {
    x: Math.round(snappedX),
    y: Math.round(snappedY),
    guides,
  };
}
