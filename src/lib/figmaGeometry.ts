import type {
  CodeConnectEntry,
  CodeConnectRegistry,
  EllipseArc,
  FigNode,
  Paint,
  ParsedFigDocument,
  RgbaColor,
  StyledTextSegment,
  TextStyle,
  VectorPathData,
} from "../types";

export function strokeCap(path: VectorPathData) {
  return path.strokeCap === "ROUND" ? "round" : path.strokeCap === "SQUARE" ? "square" : "butt";
}

export function strokeJoin(path: VectorPathData) {
  return path.strokeJoin === "ROUND" ? "round" : path.strokeJoin === "BEVEL" ? "bevel" : "miter";
}

const FULL_TURN = Math.PI * 2;

/** SVG path of a ring, a slice or an open arc. `arc_path` in `vectors.rs` draws the same. */
export function arcPath(arc: EllipseArc, width: number, height: number): string {
  const [rx, ry] = [width / 2, height / 2];
  const sweep = Math.min(FULL_TURN, Math.max(-FULL_TURN, arc.end - arc.start));
  const point = (angle: number, scale: number) =>
    `${(rx + rx * scale * Math.cos(angle)).toFixed(3)} ${(ry + ry * scale * Math.sin(angle)).toFixed(3)}`;
  // Two halves, because one SVG arc cannot return to where it starts.
  const trace = (from: number, turn: number, scale: number) => [from + turn / 2, from + turn]
    .map((to) => `A ${(rx * scale).toFixed(3)} ${(ry * scale).toFixed(3)} 0 0 ${turn > 0 ? 1 : 0} ${point(to, scale)}`)
    .join(" ");
  const hole = arc.innerRadius;
  const outside = `M ${point(arc.start, 1)} ${trace(arc.start, sweep, 1)}`;
  if (Math.abs(sweep) >= FULL_TURN - 0.001) return `${outside} Z M ${point(arc.start, hole)} ${trace(arc.start, sweep, hole)} Z`;
  if (hole > 0) return `${outside} L ${point(arc.end, hole)} ${trace(arc.end, -sweep, hole)} Z`;
  return `${outside} L ${rx.toFixed(3)} ${ry.toFixed(3)} Z`;
}

/** The outline of a layer that is not a box or a whole ellipse. */
export function layerPaths(node: FigNode, width: number, height: number): VectorPathData[] | null {
  if (node.arc) return [{ data: arcPath(node.arc, width, height), windingRule: "evenodd", isStroke: false }];
  if (node.nodeType !== "VECTOR" && node.nodeType !== "BOOLEAN_OPERATION") return null;
  return node.vectorPaths?.length ? node.vectorPaths : null;
}

const blendModes = {
  MULTIPLY: "multiply",
  SCREEN: "screen",
  OVERLAY: "overlay",
  DARKEN: "darken",
  LIGHTEN: "lighten",
  COLOR_DODGE: "color-dodge",
  COLOR_BURN: "color-burn",
  HARD_LIGHT: "hard-light",
  SOFT_LIGHT: "soft-light",
  DIFFERENCE: "difference",
  EXCLUSION: "exclusion",
  HUE: "hue",
  SATURATION: "saturation",
  COLOR: "color",
  LUMINOSITY: "luminosity",
} as const;

export function figmaBlendMode(mode?: string) {
  if (!mode || !Object.hasOwn(blendModes, mode)) return undefined;
  return blendModes[mode as keyof typeof blendModes];
}

/** Paints that show something, in the order of the file: the first one is at the bottom. */
export function visiblePaints(paints: Paint[]): Paint[] {
  return paints.filter((paint) => paint.visible && paint.opacity > 0 && (
    paint.paintType.startsWith("GRADIENT_") ? (paint.gradientStops?.length ?? 0) >= 2
      : paint.paintType === "IMAGE" ? paint.imageHash
        : paint.color
  ));
}

/** One color for the solid paints of a layer laid over each other. `flat_color` in `parser.rs` does the same. */
export function flattenSolids(paints: Paint[]): RgbaColor | null {
  return visiblePaints(paints).reduce<RgbaColor | null>((below, { color, opacity }) => {
    if (!color) return below;
    const top = { ...color, a: color.a * opacity };
    if (!below || top.a >= 1) return top;
    const a = top.a + below.a * (1 - top.a);
    const mix = (over: number, under: number) => (a ? (over * top.a + under * below.a * (1 - top.a)) / a : 0);
    return { r: mix(top.r, below.r), g: mix(top.g, below.g), b: mix(top.b, below.b), a };
  }, null);
}

export const isSolid = (paint: Paint) => !!paint.color && paint.paintType !== "IMAGE" && !paint.paintType.startsWith("GRADIENT_");
export const isRadial = (paint: Paint) => paint.paintType === "GRADIENT_RADIAL" || paint.paintType === "GRADIENT_DIAMOND";

/** A Figma mask cuts the later layers of its parent and is not drawn itself. */
export function splitAtMask(children: FigNode[]): { below: FigNode[]; mask: FigNode; above: FigNode[] } | null {
  const at = children.findIndex((child) => child.isMask && child.visible);
  return at < 0 ? null : { below: children.slice(0, at), mask: children[at], above: children.slice(at + 1) };
}

/** Keep the same alphabetic baseline as the editable Kiwi glyphs in text_layout.rs. */
export function textBaseline(text: TextStyle, row: number) {
  const lineHeight = Math.max(1, text.lineHeight ?? text.fontSize * 1.21);
  return (row + 0.5) * lineHeight + text.fontSize * 0.36;
}

/** Figma offsets count Unicode characters, including each line break. */
export function textRunsByLine(text: TextStyle) {
  const segments = text.styledSegments ?? [];
  let offset = 0;
  let index = 0;
  return text.characters.split("\n").map((line) => {
    const runs: { text: string; style?: StyledTextSegment }[] = [];
    if (!segments.length) return [{ text: line }];
    for (const ch of line) {
      while (index < segments.length && segments[index].end <= offset) index++;
      const style = segments[index]?.start <= offset ? segments[index] : undefined;
      const prev = runs.at(-1);
      if (prev && prev.style === style) prev.text += ch;
      else runs.push(style ? { text: ch, style } : { text: ch });
      offset++;
    }
    offset++;
    return runs;
  });
}

/** Figma maps a point to the stop position a*x/width + b*y/height + offset.
 * Canvas and SVG use the endpoints of its perpendicular gradient line. */
export function linearGradientLine(
  width: number,
  height: number,
  transform?: Paint["gradientTransform"]
): [number, number, number, number] {
  const fallback: [number, number, number, number] = [0, 0, width, height];
  if (!transform || width <= 0 || height <= 0) return fallback;
  const [a, b, offset] = transform;
  const x = a / width;
  const y = b / height;
  const norm = x * x + y * y;
  if (!norm || !Number.isFinite(norm) || !Number.isFinite(offset)) return fallback;
  const dx = x / norm;
  const dy = y / norm;
  return [-offset * dx || 0, -offset * dy || 0, (1 - offset) * dx, (1 - offset) * dy];
}

/** Destination rectangle before clipping to the shape of the image layer. */
export function imageDrawRect(
  imageWidth: number,
  imageHeight: number,
  width: number,
  height: number,
  mode?: string | null
): [number, number, number, number] {
  const scale = (mode === "FIT" ? Math.min : Math.max)(width / imageWidth, height / imageHeight);
  const w = imageWidth * scale;
  const h = imageHeight * scale;
  return [(width - w) / 2, (height - h) / 2, w, h];
}

/** Scale and offset that flip a mirrored layer inside its own box: `[scaleX, scaleY, x, y]`. */
export function mirrorTransform(node: FigNode, width: number, height: number): [number, number, number, number] | null {
  if (node.mirror === "HORIZONTAL") return [-1, 1, width, 0];
  if (node.mirror === "VERTICAL") return [1, -1, 0, height];
  return null;
}

export interface NodeBounds {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  right: number;
  bottom: number;
  parentId: string | null;
  depth: number;
  node: FigNode;
  /** Axes on which the content of the layer runs backwards, because it or a parent is mirrored. */
  flipped: { x: boolean; y: boolean };
}

export interface RedlineSegment {
  id: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  distance: number;
  orientation: "horizontal" | "vertical";
}

export interface RedlineExtension {
  id: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface RedlineMeasurement {
  segments: RedlineSegment[];
  extensions: RedlineExtension[];
}

export interface FrameGeometryIndex {
  boundsById: Map<string, NodeBounds>;
  pathById: Map<string, FigNode[]>;
  orderedNodes: NodeBounds[];
}

/** Corner of a box of the screen in the coordinates of its container, which may be mirrored. */
export function localPosition(container: NodeBounds | null, x: number, y: number, width: number, height: number) {
  if (!container) return { x, y };
  return {
    x: container.flipped.x ? container.right - x - width : x - container.x,
    y: container.flipped.y ? container.bottom - y - height : y - container.y,
  };
}

/**
 * Walk a decoded Figma root frame once and compute exact absolute bounding boxes
 * (in root-frame local coordinates) and breadcrumb ancestor paths for every visible node.
 */
export function buildFrameGeometryIndex(rootFrame: FigNode | null): FrameGeometryIndex {
  const boundsById = new Map<string, NodeBounds>();
  const pathById = new Map<string, FigNode[]>();
  const orderedNodes: NodeBounds[] = [];

  if (!rootFrame) {
    return { boundsById, pathById, orderedNodes };
  }

  const walk = (
    node: FigNode,
    parent: NodeBounds | null,
    depth: number,
    ancestors: FigNode[]
  ) => {
    if (!node.visible) return;
    const width = Math.max(node.width, 1);
    const height = Math.max(node.height, 1);
    const x = !parent ? 0 : parent.flipped.x ? parent.right - node.x - width : parent.x + node.x;
    const y = !parent ? 0 : parent.flipped.y ? parent.bottom - node.y - height : parent.y + node.y;
    const bounds: NodeBounds = {
      id: node.id,
      x,
      y,
      width,
      height,
      right: x + width,
      bottom: y + height,
      parentId: parent?.id ?? null,
      depth,
      node,
      flipped: {
        x: (parent?.flipped.x ?? false) !== (node.mirror === "HORIZONTAL"),
        y: (parent?.flipped.y ?? false) !== (node.mirror === "VERTICAL"),
      },
    };
    const trail = [...ancestors, node];
    boundsById.set(node.id, bounds);
    pathById.set(node.id, trail);
    orderedNodes.push(bounds);

    for (const child of node.children) {
      walk(child, bounds, depth + 1, trail);
    }
  };

  walk(rootFrame, null, 0, []);
  return { boundsById, pathById, orderedNodes };
}

function contains(outer: NodeBounds, inner: NodeBounds): boolean {
  return (
    inner.x >= outer.x - 0.5 &&
    inner.y >= outer.y - 0.5 &&
    inner.right <= outer.right + 0.5 &&
    inner.bottom <= outer.bottom + 0.5
  );
}

/**
 * Compute Figma-style Alt-hover redline measurement guides between `selected` and `target`.
 */
export function computeRedlineMeasurements(
  selected: NodeBounds,
  target: NodeBounds
): RedlineMeasurement {
  const segments: RedlineSegment[] = [];
  const extensions: RedlineExtension[] = [];

  if (selected.id === target.id) {
    return { segments, extensions };
  }

  // Case 1: One box contains the other (parent <-> child padding/inset measurements)
  if (contains(target, selected) || contains(selected, target)) {
    const outer = contains(target, selected) ? target : selected;
    const inner = contains(target, selected) ? selected : target;
    const midX = inner.x + inner.width / 2;
    const midY = inner.y + inner.height / 2;

    const top = Math.round(inner.y - outer.y);
    const bottom = Math.round(outer.bottom - inner.bottom);
    const left = Math.round(inner.x - outer.x);
    const right = Math.round(outer.right - inner.right);

    if (top > 0) {
      segments.push({
        id: "inset-top",
        x1: midX,
        y1: outer.y,
        x2: midX,
        y2: inner.y,
        distance: top,
        orientation: "vertical",
      });
    }
    if (bottom > 0) {
      segments.push({
        id: "inset-bottom",
        x1: midX,
        y1: inner.bottom,
        x2: midX,
        y2: outer.bottom,
        distance: bottom,
        orientation: "vertical",
      });
    }
    if (left > 0) {
      segments.push({
        id: "inset-left",
        x1: outer.x,
        y1: midY,
        x2: inner.x,
        y2: midY,
        distance: left,
        orientation: "horizontal",
      });
    }
    if (right > 0) {
      segments.push({
        id: "inset-right",
        x1: inner.right,
        y1: midY,
        x2: outer.right,
        y2: midY,
        distance: right,
        orientation: "horizontal",
      });
    }
    return { segments, extensions };
  }

  // Case 2: Separate or partially overlapping sibling nodes
  const selMidX = selected.x + selected.width / 2;
  const selMidY = selected.y + selected.height / 2;

  // Horizontal gap
  if (selected.right < target.x) {
    const dist = Math.round(target.x - selected.right);
    if (dist > 0) {
      segments.push({
        id: "gap-right",
        x1: selected.right,
        y1: selMidY,
        x2: target.x,
        y2: selMidY,
        distance: dist,
        orientation: "horizontal",
      });
      if (selMidY < target.y || selMidY > target.bottom) {
        extensions.push({
          id: "ext-right",
          x1: target.x,
          y1: selMidY,
          x2: target.x,
          y2: selMidY < target.y ? target.y : target.bottom,
        });
      }
    }
  } else if (target.right < selected.x) {
    const dist = Math.round(selected.x - target.right);
    if (dist > 0) {
      segments.push({
        id: "gap-left",
        x1: target.right,
        y1: selMidY,
        x2: selected.x,
        y2: selMidY,
        distance: dist,
        orientation: "horizontal",
      });
      if (selMidY < target.y || selMidY > target.bottom) {
        extensions.push({
          id: "ext-left",
          x1: target.right,
          y1: selMidY,
          x2: target.right,
          y2: selMidY < target.y ? target.y : target.bottom,
        });
      }
    }
  }

  // Vertical gap
  if (selected.bottom < target.y) {
    const dist = Math.round(target.y - selected.bottom);
    if (dist > 0) {
      segments.push({
        id: "gap-bottom",
        x1: selMidX,
        y1: selected.bottom,
        x2: selMidX,
        y2: target.y,
        distance: dist,
        orientation: "vertical",
      });
      if (selMidX < target.x || selMidX > target.right) {
        extensions.push({
          id: "ext-bottom",
          x1: selMidX,
          y1: target.y,
          x2: selMidX < target.x ? target.x : target.right,
          y2: target.y,
        });
      }
    }
  } else if (target.bottom < selected.y) {
    const dist = Math.round(selected.y - target.bottom);
    if (dist > 0) {
      segments.push({
        id: "gap-top",
        x1: selMidX,
        y1: target.bottom,
        x2: selMidX,
        y2: selected.y,
        distance: dist,
        orientation: "vertical",
      });
      if (selMidX < target.x || selMidX > target.right) {
        extensions.push({
          id: "ext-top",
          x1: selMidX,
          y1: target.bottom,
          x2: selMidX < target.x ? target.x : target.right,
          y2: target.bottom,
        });
      }
    }
  }

  return { segments, extensions };
}

export function paintToHex(paint: Paint): string | null {
  if (!paint.color) return null;
  const r = Math.round(Math.min(1, Math.max(0, paint.color.r)) * 255);
  const g = Math.round(Math.min(1, Math.max(0, paint.color.g)) * 255);
  const b = Math.round(Math.min(1, Math.max(0, paint.color.b)) * 255);
  return `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${b.toString(16).padStart(2, "0")}`.toUpperCase();
}

export function findCodeConnectEntry(
  node: FigNode | null,
  registry: CodeConnectRegistry
): CodeConnectEntry | null {
  if (!node || (!node.instanceRef && !isComponentLike(node))) return null;
  const key = node.componentKey ?? node.instanceRef?.componentKey;
  const name = (node.instanceRef?.componentName ?? node.name).trim().toLowerCase();
  const { entries } = registry;
  const named = (name: string) =>
    entries.find((entry) => entry.figmaNamePattern.trim().toLowerCase() === name) ??
    entries.find((entry) => {
      const pattern = entry.figmaNamePattern.trim().toLowerCase();
      return pattern.endsWith("*") && name.startsWith(pattern.slice(0, -1));
    });
  // Key, exact name, wildcard, then the set of the variant, in the same order as CodeConnectRegistry::find_component.
  const set = node.instanceRef?.setName?.trim().toLowerCase();
  return (
    (key != null ? entries.find((entry) => entry.figmaComponentKey === key) : null) ??
    named(name) ??
    (set ? named(set) : null) ??
    null
  );
}

export function isComponentLike(node: FigNode): boolean {
  return (
    node.nodeType === "INSTANCE" ||
    node.nodeType === "SYMBOL" ||
    node.nodeType === "COMPONENT" ||
    node.isComponentSet
  );
}

export interface ResolvedFigmaTarget {
  node: FigNode;
  docName: string;
  docRole: ParsedFigDocument["role"];
}

/**
 * Find the best visual `FigNode` (preferring master `SYMBOL` from a DesignSystem `.fig`,
 * then matching `INSTANCE` from loaded screens) for a given `componentKey` or Figma name.
 */
export function findFigmaNodeForPreview(
  documents: ParsedFigDocument[],
  componentKey: string | null | undefined,
  figmaNamePattern: string
): ResolvedFigmaTarget | null {
  const needle = figmaNamePattern.trim().toLowerCase();
  const isWildcard = needle.endsWith("*");
  const prefix = isWildcard ? needle.slice(0, -1) : needle;
  const names = (node: FigNode) => [node.name, node.instanceRef?.componentName ?? "", node.instanceRef?.setName ?? ""]
    .filter(Boolean)
    .map((name) => name.toLowerCase());
  const ordered = [
    ...documents.filter((doc) => doc.role === "design_system"),
    ...documents.filter((doc) => doc.role !== "design_system"),
  ];

  const search = (matches: (node: FigNode) => boolean): ResolvedFigmaTarget | null => {
    let fallbackInstance: ResolvedFigmaTarget | null = null;
    const visit = (node: FigNode, doc: ParsedFigDocument): ResolvedFigmaTarget | null => {
      const target = { node, docName: doc.name, docRole: doc.role };
      if ((node.nodeType === "SYMBOL" || node.isComponentSet) && matches(node)) return target;
      if (!fallbackInstance && node.nodeType === "INSTANCE" && matches(node)) fallbackInstance = target;
      for (const child of node.children) {
        const found = visit(child, doc);
        if (found) return found;
      }
      return null;
    };
    for (const doc of ordered) {
      for (const page of doc.pages) {
        const hit = visit(page, doc);
        if (hit) return hit;
      }
    }
    return fallbackInstance;
  };

  // Key, exact name, then wildcard, like findCodeConnectEntry: a looser match found earlier
  // in the document (the "alert-circle" icon for "Alert*") must not win.
  return (
    (componentKey ? search((node) => (node.componentKey ?? node.instanceRef?.componentKey) === componentKey) : null) ??
    search((node) => names(node).includes(prefix)) ??
    (isWildcard ? search((node) => names(node).some((name) => name.startsWith(prefix))) : null)
  );
}
