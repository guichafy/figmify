import type { NodeBounds } from "../lib/figmaGeometry";

interface RTreeNode {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  children?: RTreeNode[];
  items?: NodeBounds[];
}

const MAX_ENTRIES = 12;

/**
 * Pure-TypeScript STR (Sort-Tile-Recursive) packed 2D Spatial R-Tree.
 * Provides O(log N + K) frustum culling and hit-testing for 10,000+ nodes at 60fps.
 */
export class SpatialRTree {
  private root: RTreeNode | null = null;
  public readonly size: number;

  constructor(items: NodeBounds[]) {
    this.size = items.length;
    if (items.length === 0) return;
    this.root = buildStrTree(items);
  }

  /** Return all `NodeBounds` whose bounding boxes intersect the query rectangle. */
  queryRect(minX: number, minY: number, maxX: number, maxY: number): NodeBounds[] {
    const out: NodeBounds[] = [];
    if (!this.root) return out;
    const stack: RTreeNode[] = [this.root];
    while (stack.length > 0) {
      const node = stack.pop()!;
      if (
        node.maxX < minX ||
        node.minX > maxX ||
        node.maxY < minY ||
        node.minY > maxY
      ) {
        continue;
      }
      if (node.items) {
        for (const item of node.items) {
          if (
            item.right >= minX &&
            item.x <= maxX &&
            item.bottom >= minY &&
            item.y <= maxY
          ) {
            out.push(item);
          }
        }
      } else if (node.children) {
        for (const child of node.children) {
          stack.push(child);
        }
      }
    }
    return out;
  }

  /** O(log N) hit-test returning the deepest/topmost visible node under `(x, y)`. */
  hitTest(x: number, y: number, orderMap: Map<string, number>): NodeBounds | null {
    const candidates = this.queryRect(x, y, x, y);
    let best: NodeBounds | null = null;
    let bestOrder = -1;
    for (const b of candidates) {
      const ord = orderMap.get(b.id) ?? 0;
      if (!best || b.depth > best.depth || (b.depth === best.depth && ord >= bestOrder)) {
        best = b;
        bestOrder = ord;
      }
    }
    return best;
  }
}

function buildStrTree(items: NodeBounds[]): RTreeNode {
  if (items.length <= MAX_ENTRIES) {
    return makeLeaf(items);
  }

  // Sort by X center, partition into vertical slices, then sort each slice by Y center
  const sortedX = [...items].sort((a, b) => a.x + a.width / 2 - (b.x + b.width / 2));
  const leafCount = Math.ceil(sortedX.length / MAX_ENTRIES);
  const sliceCount = Math.ceil(Math.sqrt(leafCount));
  const sliceSize = Math.ceil(sortedX.length / sliceCount);

  const leaves: RTreeNode[] = [];
  for (let i = 0; i < sortedX.length; i += sliceSize) {
    const slice = sortedX.slice(i, i + sliceSize);
    slice.sort((a, b) => a.y + a.height / 2 - (b.y + b.height / 2));
    for (let j = 0; j < slice.length; j += MAX_ENTRIES) {
      leaves.push(makeLeaf(slice.slice(j, j + MAX_ENTRIES)));
    }
  }

  let level = leaves;
  while (level.length > 1) {
    const nextLevel: RTreeNode[] = [];
    for (let i = 0; i < level.length; i += MAX_ENTRIES) {
      nextLevel.push(makeInternal(level.slice(i, i + MAX_ENTRIES)));
    }
    level = nextLevel;
  }
  return level[0];
}

function makeLeaf(items: NodeBounds[]): RTreeNode {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const it of items) {
    if (it.x < minX) minX = it.x;
    if (it.y < minY) minY = it.y;
    if (it.right > maxX) maxX = it.right;
    if (it.bottom > maxY) maxY = it.bottom;
  }
  return { minX, minY, maxX, maxY, items };
}

function makeInternal(children: RTreeNode[]): RTreeNode {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const ch of children) {
    if (ch.minX < minX) minX = ch.minX;
    if (ch.minY < minY) minY = ch.minY;
    if (ch.maxX > maxX) maxX = ch.maxX;
    if (ch.maxY > maxY) maxY = ch.maxY;
  }
  return { minX, minY, maxX, maxY, children };
}
