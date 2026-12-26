import type { FrameGeometryIndex, NodeBounds } from "../lib/figmaGeometry.ts";

export const TILE = 256;
export const ZOOM_SETTLE = 150;
export const RENDER_BUDGET = 6;
const MAX_TILES = 192;

export interface TilePosition {
  scale: number;
  x: number;
  y: number;
}

interface Tile<T> extends TilePosition {
  data: T;
  revision: number;
}

interface View {
  width: number;
  height: number;
  left: number;
  top: number;
  scale: number;
}

// A patch recreates the ancestors on the way to the edited layer. Their boxes
// are often the whole screen, so invalidate them only on an actual own change.
function changed(a: NodeBounds, b: NodeBounds) {
  if (a.x !== b.x || a.y !== b.y || a.parentId !== b.parentId) return true;
  if (a.node === b.node) return false;
  const { children: before, ...left } = a.node;
  const { children: after, ...right } = b.node;
  if (JSON.stringify(left) !== JSON.stringify(right)) return true;
  const ids = new Set(after.map((n) => n.id));
  const common = before.filter((n) => ids.has(n.id));
  const kept = new Set(common.map((n) => n.id));
  return after.filter((n) => kept.has(n.id)).some((n, index) => n.id !== common[index]?.id);
}

function intersects(tile: TilePosition, box: NodeBounds) {
  const pad = 2 + (box.node.strokeWeight || 0) + (box.node.effects ?? []).reduce((m, effect) =>
    Math.max(m, 3 * effect.radius + Math.abs(effect.offsetX) + Math.abs(effect.offsetY) + Math.abs(effect.spread)), 0);
  const size = TILE / tile.scale;
  return box.x - pad < (tile.x + 1) * size && box.right + pad > tile.x * size &&
    box.y - pad < (tile.y + 1) * size && box.bottom + pad > tile.y * size;
}

export class TileCache<T extends { dispose(): void }> {
  private entries = new Map<string, Tile<T>>();
  private geometry?: FrameGeometryIndex;
  private revision = 0;
  private scale = 0;
  private requested = 0;
  private settle = 0;
  private paint = -1;

  clear() {
    this.entries.forEach((tile) => tile.data.dispose());
    this.entries.clear();
    this.geometry = undefined;
    this.requested = this.scale = this.settle = 0;
  }

  update(geometry: FrameGeometryIndex, paint: number) {
    const old = this.geometry;
    if (old === geometry && paint === this.paint) return;
    const first = old?.orderedNodes[0]?.node;
    const root = geometry.orderedNodes[0]?.node;
    if (!old || this.paint !== paint || first?.id !== root?.id || first?.docId !== root?.docId) {
      this.clear();
    } else {
      const dirty: NodeBounds[] = [];
      for (const b of old.orderedNodes) {
        const next = geometry.boundsById.get(b.id);
        if (!next || changed(b, next)) {
          dirty.push(b);
          if (next) dirty.push(next);
        }
      }
      for (const b of geometry.orderedNodes) if (!old.boundsById.has(b.id)) dirty.push(b);
      const transformed = dirty.some((b) => [old, geometry].some((g) =>
        g.pathById.get(b.id)?.some((p) => p.rotation || p.isMask)));
      for (const [key, tile] of this.entries) {
        if (transformed || dirty.some((b) => intersects(tile, b))) {
          tile.data.dispose();
          this.entries.delete(key);
        } else {
          tile.revision = this.revision + 1;
        }
      }
    }
    this.paint = paint;
    this.geometry = geometry;
    this.revision++;
  }

  // While the wheel is moving we only composite the last sharp level. Retain
  // that level until every visible replacement has finished rasterizing.
  render(view: View, now: number, raster: (position: TilePosition) => T, draw: (tile: Tile<T>) => void) {
    const { left, top, width, height, scale } = view;
    if (this.requested !== scale) {
      this.settle = this.scale && this.scale !== scale ? now + ZOOM_SETTLE : 0;
      this.requested = scale;
    }
    const x0 = Math.floor(-left / TILE) || 0;
    const y0 = Math.floor(-top / TILE) || 0;
    const x1 = Math.ceil((width - left) / TILE);
    const y1 = Math.ceil((height - top) / TILE);
    const waiting = this.settle - now;
    const deadline = performance.now() + RENDER_BUDGET;
    let rendered = 0;
    let pending = false;
    if (waiting <= 0) {
      for (let y = y0; y < y1; y++) {
        for (let x = x0; x < x1; x++) {
          const key = `${scale}/${x}/${y}`;
          let tile = this.entries.get(key);
          if (!tile) {
            if (rendered && performance.now() >= deadline) {
              pending = true;
              continue;
            }
            tile = { x, y, scale, revision: this.revision, data: raster({ x, y, scale }) };
            rendered++;
          }
          this.entries.delete(key);
          this.entries.set(key, tile);
        }
      }
      if (!pending || !this.scale) this.scale = scale;
    }
    const display = this.scale || scale;
    const factor = scale / display;
    for (const tile of this.entries.values()) {
      if (tile.revision !== this.revision || tile.scale !== display) continue;
      const x = tile.x * TILE * factor + left;
      const y = tile.y * TILE * factor + top;
      if (x < width && x + TILE * factor > 0 && y < height && y + TILE * factor > 0) draw(tile);
    }
    // A very large monitor can require a level bigger than the ordinary LRU.
    const capacity = Math.max(MAX_TILES, (x1 - x0) * (y1 - y0) * 2);
    while (this.entries.size > capacity) {
      const key = this.entries.keys().next().value!;
      this.entries.get(key)!.data.dispose();
      this.entries.delete(key);
    }
    return { rendered, pending, waiting, cached: this.entries.size, display };
  }
}
