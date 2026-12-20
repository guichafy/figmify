import type { CSSProperties } from "react";
import type { FigNode, Paint } from "../types";
import type { CanvasRendererProps, OptimisticRect } from "./renderer";

function paintToCss(paints: Paint[]): string | undefined {
  const solid = paints.find((p) => p.visible && p.paintType === "SOLID" && p.color);
  if (!solid?.color) return undefined;
  const r = Math.round(solid.color.r * 255);
  const g = Math.round(solid.color.g * 255);
  const b = Math.round(solid.color.b * 255);
  const a = +(solid.color.a * solid.opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

function findImageUrl(paints: Paint[], images?: Record<string, string>): string | undefined {
  if (!images) return undefined;
  const imgPaint = paints.find((p) => p.visible && p.paintType === "IMAGE" && p.imageHash);
  if (!imgPaint?.imageHash) return undefined;
  return images[imgPaint.imageHash];
}

/**
 * Level-1 Scene Painting Surface (HTML + SVG).
 * Implements `CanvasRendererProps` so Level-2 Skia/CanvasKit swaps in seamlessly.
 */
export function DomSvgRenderer({
  rootFrame,
  images,
  pan,
  zoom,
  optimisticRect,
  editingTextNodeId,
}: CanvasRendererProps) {
  const rootW =
    optimisticRect && optimisticRect.nodeId === rootFrame.id
      ? optimisticRect.width
      : Math.max(rootFrame.width, 320);
  const rootH =
    optimisticRect && optimisticRect.nodeId === rootFrame.id
      ? optimisticRect.height
      : Math.max(rootFrame.height, 180);

  return (
    <div
      style={{
        transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})`,
        transformOrigin: "0 0",
        width: rootW,
        height: rootH,
      }}
      className="pointer-events-none absolute top-0 left-0 will-change-transform"
    >
      <NodeSurface
        node={rootFrame}
        isRoot
        images={images}
        optimisticRect={optimisticRect}
        editingTextNodeId={editingTextNodeId}
      />
    </div>
  );
}

function NodeSurface({
  node,
  isRoot,
  images,
  optimisticRect,
  editingTextNodeId,
}: {
  node: FigNode;
  isRoot?: boolean;
  images?: Record<string, string>;
  optimisticRect: OptimisticRect | null;
  editingTextNodeId: string | null;
}) {
  if (!node.visible) return null;

  const isOpt = optimisticRect?.nodeId === node.id;
  const x = isRoot ? 0 : isOpt ? optimisticRect.localX : node.x;
  const y = isRoot ? 0 : isOpt ? optimisticRect.localY : node.y;
  const width = Math.max(isOpt ? optimisticRect.width : node.width, 2);
  const height = Math.max(isOpt ? optimisticRect.height : node.height, 2);

  const bg = paintToCss(node.fills);
  const bgImage = findImageUrl(node.fills, images);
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

  const blurEffect = node.effects.find((e) => e.visible && e.effectType === "LAYER_BLUR");

  const borderRadius =
    node.nodeType === "ELLIPSE"
      ? "50%"
      : node.cornerRadii
        ? `${node.cornerRadii[0]}px ${node.cornerRadii[1]}px ${node.cornerRadii[2]}px ${node.cornerRadii[3]}px`
        : node.cornerRadius || undefined;

  if (node.nodeType === "LINE") {
    const stroke = borderColor ?? bg ?? "#94A3B8";
    const sw = Math.max(node.strokeWeight, 2);
    return (
      <svg
        style={{
          position: isRoot ? "relative" : "absolute",
          left: x,
          top: y,
          width,
          height: Math.max(height, sw + 4),
          opacity: node.opacity,
          overflow: "visible",
        }}
      >
        <line
          x1={0}
          y1={Math.max(height, sw + 4) / 2}
          x2={width}
          y2={Math.max(height, sw + 4) / 2}
          stroke={stroke}
          strokeWidth={sw}
          strokeLinecap="round"
        />
      </svg>
    );
  }

  const style: CSSProperties = {
    position: isRoot ? "relative" : "absolute",
    left: x,
    top: y,
    width,
    height,
    backgroundColor: node.nodeType === "TEXT" ? "transparent" : bg,
    backgroundImage: bgImage ? `url(${bgImage})` : undefined,
    backgroundSize: bgImage ? "cover" : undefined,
    backgroundPosition: bgImage ? "center" : undefined,
    border: borderColor
      ? `${Math.max(node.strokeWeight, 1)}px solid ${borderColor}`
      : undefined,
    borderRadius,
    opacity: node.opacity,
    boxShadow: shadowCss || undefined,
    filter: blurEffect ? `blur(${blurEffect.radius}px)` : undefined,
    overflow: node.clipsContent ? "hidden" : undefined,
    boxSizing: "border-box",
  };

  const isEditingThisText = editingTextNodeId === node.id;

  return (
    <div style={style}>
      {/* Text Node Rendering */}
      {node.nodeType === "TEXT" && node.text && !isEditingThisText && (
        <div
          style={{
            color: bg ?? "#F1F5F9",
            fontFamily: node.text.fontFamily,
            fontSize: node.text.fontSize,
            fontWeight: node.text.fontWeight,
            lineHeight: node.text.lineHeight ? `${node.text.lineHeight}px` : "1.35",
            letterSpacing: node.text.letterSpacing ? `${node.text.letterSpacing}px` : undefined,
            textAlign:
              node.text.textAlign === "CENTER"
                ? "center"
                : node.text.textAlign === "RIGHT"
                  ? "right"
                  : "left",
            whiteSpace: "pre-wrap",
          }}
          className="h-full w-full overflow-hidden"
        >
          {node.text.characters}
        </div>
      )}

      {/* Leaf Instance Preview (for imported .fig instances without expanded children) */}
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
        <NodeSurface
          key={child.id}
          node={child}
          images={images}
          optimisticRect={optimisticRect}
          editingTextNodeId={editingTextNodeId}
        />
      ))}
    </div>
  );
}
