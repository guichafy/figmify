import type {
  CodeConnectEntry,
  CodeConnectRegistry,
  FigNode,
  Paint,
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
    originX: number,
    originY: number,
    parentId: string | null,
    depth: number,
    ancestors: FigNode[]
  ) => {
    if (!node.visible) return;
    const x = depth === 0 ? 0 : originX + node.x;
    const y = depth === 0 ? 0 : originY + node.y;
    const width = Math.max(node.width, 1);
    const height = Math.max(node.height, 1);
    const bounds: NodeBounds = {
      id: node.id,
      x,
      y,
      width,
      height,
      right: x + width,
      bottom: y + height,
      parentId,
      depth,
      node,
    };
    const trail = [...ancestors, node];
    boundsById.set(node.id, bounds);
    pathById.set(node.id, trail);
    orderedNodes.push(bounds);

    for (const child of node.children) {
      walk(child, x, y, node.id, depth + 1, trail);
    }
  };

  walk(rootFrame, 0, 0, null, 0, []);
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

export function paintToCssColor(paint: Paint): string | null {
  if (!paint.color) return null;
  const r = Math.round(Math.min(1, Math.max(0, paint.color.r)) * 255);
  const g = Math.round(Math.min(1, Math.max(0, paint.color.g)) * 255);
  const b = Math.round(Math.min(1, Math.max(0, paint.color.b)) * 255);
  const a = +(paint.color.a * paint.opacity).toFixed(2);
  if (a < 0.99) {
    return `rgba(${r}, ${g}, ${b}, ${a})`;
  }
  return paintToHex(paint);
}

export function tokenToCssVar(tokenName: string): string {
  const slug = tokenName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  return `--${slug}`;
}

export function findCodeConnectEntry(
  node: FigNode | null,
  registry: CodeConnectRegistry
): CodeConnectEntry | null {
  if (!node?.instanceRef) return null;
  const key = node.componentKey ?? node.instanceRef.componentKey;
  const name = (node.instanceRef.componentName ?? node.name).toLowerCase();
  return (
    registry.entries.find((e) => {
      if (key && e.figmaComponentKey === key) return true;
      const pat = e.figmaNamePattern.toLowerCase();
      return pat === name || (pat.endsWith("*") && name.startsWith(pat.slice(0, -1)));
    }) ?? null
  );
}

export function isComponentLike(node: FigNode): boolean {
  return (
    node.nodeType === "INSTANCE" ||
    node.nodeType === "SYMBOL" ||
    node.isComponentSet
  );
}

export function generateNodeCss(node: FigNode): string {
  const lines: string[] = [];
  if (node.autoLayout) {
    const al = node.autoLayout;
    lines.push("display: flex;");
    lines.push(
      `flex-direction: ${al.mode === "VERTICAL" ? "column" : "row"};`
    );
    if (al.wrap) lines.push("flex-wrap: wrap;");
    if (al.spacing > 0) lines.push(`gap: ${Math.round(al.spacing)}px;`);
    if (
      al.paddingTop > 0 ||
      al.paddingRight > 0 ||
      al.paddingBottom > 0 ||
      al.paddingLeft > 0
    ) {
      if (
        al.paddingTop === al.paddingBottom &&
        al.paddingLeft === al.paddingRight
      ) {
        if (al.paddingTop === al.paddingLeft) {
          lines.push(`padding: ${Math.round(al.paddingTop)}px;`);
        } else {
          lines.push(
            `padding: ${Math.round(al.paddingTop)}px ${Math.round(al.paddingRight)}px;`
          );
        }
      } else {
        lines.push(
          `padding: ${Math.round(al.paddingTop)}px ${Math.round(al.paddingRight)}px ${Math.round(al.paddingBottom)}px ${Math.round(al.paddingLeft)}px;`
        );
      }
    }
    const justifyMap: Record<string, string> = {
      MIN: "flex-start",
      CENTER: "center",
      MAX: "flex-end",
      SPACE_BETWEEN: "space-between",
    };
    const alignMap: Record<string, string> = {
      MIN: "flex-start",
      CENTER: "center",
      MAX: "flex-end",
    };
    if (justifyMap[al.primaryAlign]) {
      lines.push(`justify-content: ${justifyMap[al.primaryAlign]};`);
    }
    if (alignMap[al.counterAlign]) {
      lines.push(`align-items: ${alignMap[al.counterAlign]};`);
    }
  }

  lines.push(`width: ${Math.round(node.width)}px;`);
  lines.push(`height: ${Math.round(node.height)}px;`);

  if (node.cornerRadius > 0) {
    lines.push(
      `border-radius: ${node.cornerRadius >= 999 ? "9999px" : `${Math.round(node.cornerRadius)}px`};`
    );
  }

  const solidFill = node.fills.find((f) => f.visible && f.paintType === "SOLID");
  if (solidFill) {
    const cssColor = paintToCssColor(solidFill);
    const prop = node.nodeType === "TEXT" ? "color" : "background";
    if (solidFill.boundVariable && cssColor) {
      lines.push(
        `${prop}: var(${tokenToCssVar(solidFill.boundVariable)}, ${cssColor});`
      );
    } else if (cssColor) {
      lines.push(`${prop}: ${cssColor};`);
    }
  }

  const solidStroke = node.strokes.find((s) => s.visible && s.paintType === "SOLID");
  if (solidStroke) {
    const strokeCss = paintToCssColor(solidStroke);
    if (strokeCss) {
      lines.push(`border: ${Math.max(1, Math.round(node.strokeWeight))}px solid ${strokeCss};`);
    }
  }

  if (node.text) {
    lines.push(`font-family: "${node.text.fontFamily}", sans-serif;`);
    lines.push(`font-size: ${Math.round(node.text.fontSize)}px;`);
    lines.push(`font-weight: ${node.text.fontWeight};`);
    if (node.text.lineHeight) {
      lines.push(`line-height: ${Math.round(node.text.lineHeight)}px;`);
    }
  }

  if (node.opacity < 0.99) {
    lines.push(`opacity: ${node.opacity.toFixed(2)};`);
  }

  return lines.join("\n");
}

function pxTw(prefix: string, px: number): string {
  const r = Math.round(px);
  if (r % 4 === 0 && r <= 96) return `${prefix}-${r / 4}`;
  return `${prefix}-[${r}px]`;
}

export function generateNodeTailwind(node: FigNode): string {
  const cls: string[] = [];
  if (node.autoLayout) {
    const al = node.autoLayout;
    cls.push("flex", al.mode === "VERTICAL" ? "flex-col" : "flex-row");
    if (al.wrap) cls.push("flex-wrap");
    if (al.spacing > 0) cls.push(pxTw("gap", al.spacing));
    if (al.paddingTop === al.paddingBottom && al.paddingLeft === al.paddingRight) {
      if (al.paddingTop === al.paddingLeft && al.paddingTop > 0) {
        cls.push(pxTw("p", al.paddingTop));
      } else {
        if (al.paddingLeft > 0) cls.push(pxTw("px", al.paddingLeft));
        if (al.paddingTop > 0) cls.push(pxTw("py", al.paddingTop));
      }
    } else {
      if (al.paddingTop > 0) cls.push(pxTw("pt", al.paddingTop));
      if (al.paddingRight > 0) cls.push(pxTw("pr", al.paddingRight));
      if (al.paddingBottom > 0) cls.push(pxTw("pb", al.paddingBottom));
      if (al.paddingLeft > 0) cls.push(pxTw("pl", al.paddingLeft));
    }
    if (al.primaryAlign === "CENTER") cls.push("justify-center");
    if (al.primaryAlign === "MAX") cls.push("justify-end");
    if (al.primaryAlign === "SPACE_BETWEEN") cls.push("justify-between");
    if (al.counterAlign === "CENTER") cls.push("items-center");
    if (al.counterAlign === "MAX") cls.push("items-end");
  }

  if (node.cornerRadius > 0) {
    const r = Math.round(node.cornerRadius);
    cls.push(
      r >= 999
        ? "rounded-full"
        : r === 8
          ? "rounded-lg"
          : r === 12
            ? "rounded-xl"
            : r === 16
              ? "rounded-2xl"
              : `rounded-[${r}px]`
    );
  }

  const solidFill = node.fills.find((f) => f.visible && f.paintType === "SOLID");
  if (solidFill) {
    const hex = paintToHex(solidFill);
    const prefix = node.nodeType === "TEXT" ? "text" : "bg";
    if (solidFill.boundVariable) {
      cls.push(`${prefix}-[var(${tokenToCssVar(solidFill.boundVariable)})]`);
    } else if (hex) {
      cls.push(`${prefix}-[${hex}]`);
    }
  }

  if (node.strokes.some((s) => s.visible)) {
    cls.push("border");
  }

  if (node.text) {
    cls.push(`text-[${Math.round(node.text.fontSize)}px]`);
    if (node.text.fontWeight >= 700) cls.push("font-bold");
    else if (node.text.fontWeight >= 600) cls.push("font-semibold");
    else if (node.text.fontWeight >= 500) cls.push("font-medium");
    if (node.text.lineHeight) {
      cls.push(`leading-[${Math.round(node.text.lineHeight)}px]`);
    }
  }

  return cls.join(" ");
}

export function generateNodeTsx(
  node: FigNode,
  entry: CodeConnectEntry | null
): string {
  if (entry) {
    const imp =
      entry.exportType === "default"
        ? `import ${entry.componentName} from '${entry.importPath}';`
        : `import { ${entry.componentName} } from '${entry.importPath}';`;

    const resolved: Record<string, string> = {};
    const overrides = node.instanceRef?.overrides ?? {};
    for (const pm of entry.propMappings) {
      if (pm.fixedValue) {
        resolved[pm.codeProp] = pm.fixedValue;
      } else if (typeof overrides[pm.figmaProp] === "string") {
        resolved[pm.codeProp] = overrides[pm.figmaProp] as string;
      } else if (pm.defaultValue) {
        resolved[pm.codeProp] = pm.defaultValue;
      }
    }
    const children = resolved.children ?? resolved.label;
    const attrs = Object.entries(resolved)
      .filter(([k]) => k !== "children" && k !== "label")
      .map(([k, v]) => `${k}="${v}"`)
      .join(" ");

    const jsx = children
      ? attrs
        ? `<${entry.componentName} ${attrs}>\n  ${children}\n</${entry.componentName}>`
        : `<${entry.componentName}>${children}</${entry.componentName}>`
      : attrs
        ? `<${entry.componentName} ${attrs} />`
        : `<${entry.componentName} />`;

    return `${imp}\n\n${jsx}`;
  }

  const tw = generateNodeTailwind(node);
  if (node.nodeType === "TEXT" && node.text) {
    return `<p className="${tw}">\n  ${node.text.characters}\n</p>`;
  }
  return `<div className="${tw}">\n  {/* ${node.name} */}\n</div>`;
}
