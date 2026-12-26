import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { figmaBlendMode, layerPaths, linearGradientLine, mirrorTransform, splitAtMask, strokeCap, strokeJoin } from "../lib/figmaGeometry";
import { embedImages, embeddedImages, type FigImages } from "../lib/figImages";
import type { FigNode, Paint, RgbaColor } from "../types";
import { exportNodeToSvg, layerBounds } from "./exporter";
import type { CanvasRendererProps, OptimisticRect } from "./renderer";

/** Layer ID -> accessible label. Only the prototype player passes it, making layers receive clicks. */
type Hotspots = ReadonlyMap<string, { label: string }>;

export function rgbaToCss(c: RgbaColor, opacity = 1): string {
  const r = Math.round(c.r * 255);
  const g = Math.round(c.g * 255);
  const b = Math.round(c.b * 255);
  const a = +(c.a * opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

export function paintToCssSolid(paints: Paint[]): string | undefined {
  const solid = paints.find((p) => p.visible && p.paintType === "SOLID" && p.color);
  if (!solid?.color) return undefined;
  return rgbaToCss(solid.color, solid.opacity);
}

export function paintToCssBackground(paints: Paint[], width = 1, height = 1): {
  backgroundColor?: string;
  backgroundImage?: string;
} {
  const visible = paints.filter((p) => p.visible);
  const grad = visible.find(
    (p) =>
      p.paintType.startsWith("GRADIENT_") &&
      p.gradientStops &&
      p.gradientStops.length >= 2
  );
  if (grad && grad.gradientStops) {
    const stops = (start = 0, span = 1) => grad.gradientStops!
      .map((s) => `${rgbaToCss(s.color, grad.opacity)} ${((start + span * s.position) * 100).toFixed(3)}%`)
      .join(", ");
    if (grad.paintType === "GRADIENT_RADIAL" || grad.paintType === "GRADIENT_DIAMOND") {
      return { backgroundImage: `radial-gradient(ellipse closest-side, ${stops()})` };
    }
    if (grad.paintType === "GRADIENT_ANGULAR") {
      return { backgroundImage: `conic-gradient(from 90deg, ${stops()})` };
    }
    // CSS measures stops from the first projected corner of the box.
    const [x1, y1, x2, y2] = linearGradientLine(width, height, grad.gradientTransform);
    const dx = x2 - x1, dy = y2 - y1;
    const angle = Math.atan2(dx, -dy) * 180 / Math.PI;
    const min = Math.min(0, width * dx) + Math.min(0, height * dy);
    const range = Math.abs(width * dx) + Math.abs(height * dy);
    const start = (x1 * dx + y1 * dy - min) / range;
    const span = (dx * dx + dy * dy) / range;
    return { backgroundImage: `linear-gradient(${angle}deg, ${stops(start, span)})` };
  }
  const solid = paintToCssSolid(visible);
  return solid ? { backgroundColor: solid } : {};
}

function findImagePaint(paints: Paint[], images?: Record<string, string>) {
  if (!images) return null;
  const imgPaint = paints.find((p) => p.visible && p.paintType === "IMAGE" && p.imageHash);
  if (!imgPaint?.imageHash) return null;
  const url = images[imgPaint.imageHash];
  if (!url) return null;
  return { url, scaleMode: imgPaint.imageScaleMode ?? "FILL", opacity: imgPaint.opacity };
}

/**
 * Level-1 / Fallback Scene Painting Surface (HTML + SVG).
 * Upgraded in M4 to render real `.fig` vector paths (`commandsBlob`/`vectorNetworkBlob`),
 * linear/radial/angular gradients, images with scale modes, 2D rotation, blend modes,
 * inner shadows, background blur, and styled text segments.
 */
export function DomSvgRenderer({
  rootFrame,
  images,
  pan,
  zoom,
  optimisticRect,
  editingTextNodeId,
  hotspots,
}: CanvasRendererProps & { hotspots?: Hotspots }) {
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
      className={`${hotspots ? "figmify-play " : "pointer-events-none "}absolute top-0 left-0 will-change-transform`}
    >
      <NodeSurface
        node={rootFrame}
        isRoot
        images={images}
        optimisticRect={optimisticRect}
        editingTextNodeId={editingTextNodeId}
        hotspots={hotspots}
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
  hotspots,
}: {
  node: FigNode;
  isRoot?: boolean;
  images?: Record<string, string>;
  optimisticRect: OptimisticRect | null;
  editingTextNodeId: string | null;
  hotspots?: Hotspots;
}) {
  if (!node.visible) return null;

  const hotspot = hotspots?.get(node.id);
  const layerProps = {
    "data-fig-layer": node.id,
    ...(hotspot && { "data-hotspot": "", role: "button", tabIndex: 0, "aria-label": hotspot.label }),
  };

  const isOpt = optimisticRect?.nodeId === node.id;
  const x = isRoot ? 0 : isOpt ? optimisticRect.localX : node.x;
  const y = isRoot ? 0 : isOpt ? optimisticRect.localY : node.y;
  const width = Math.max(isOpt ? optimisticRect.width : node.width, 2);
  const height = Math.max(isOpt ? optimisticRect.height : node.height, 2);

  const solidFill = paintToCssSolid(node.fills);
  const bgStyle = paintToCssBackground(node.fills, width, height);
  const imgPaint = findImagePaint(node.fills, images);
  const borderColor = paintToCssSolid(node.strokes);

  const overrides = node.instanceRef?.overrides ?? {};
  const overrideValues = Object.values(overrides).filter(
    (v): v is string => typeof v === "string"
  );

  const shadows = node.effects
    .filter(
      (e) =>
        e.visible &&
        (e.effectType === "DROP_SHADOW" || e.effectType === "INNER_SHADOW") &&
        e.color
    )
    .map((e) => {
      const c = e.color!;
      const prefix = e.effectType === "INNER_SHADOW" ? "inset " : "";
      return `${prefix}${e.offsetX}px ${e.offsetY}px ${e.radius}px ${e.spread}px ${rgbaToCss(c)}`;
    })
    .join(", ");

  const layerBlur = node.effects.find((e) => e.visible && e.effectType === "LAYER_BLUR");
  const bgBlur = node.effects.find((e) => e.visible && e.effectType === "BACKGROUND_BLUR");

  const borderRadius =
    node.nodeType === "ELLIPSE"
      ? "50%"
      : node.cornerRadii
        ? `${node.cornerRadii[0]}px ${node.cornerRadii[1]}px ${node.cornerRadii[2]}px ${node.cornerRadii[3]}px`
        : node.cornerRadius || undefined;

  const mirror = mirrorTransform(node, width, height);
  // The exported or presented layer turns around its center, where the flip needs no offset.
  const transform = [
    node.rotation && Math.abs(node.rotation) > 0.01 ? `rotate(${node.rotation}deg)` : "",
    mirror && !isRoot ? `translate(${mirror[2]}px, ${mirror[3]}px)` : "",
    mirror ? `scale(${mirror[0]}, ${mirror[1]})` : "",
  ].filter(Boolean).join(" ") || undefined;

  if (node.nodeType === "LINE") {
    const stroke = borderColor ?? solidFill ?? "#94A3B8";
    const sw = Math.max(node.strokeWeight, 2);
    return (
      <svg
        {...layerProps}
        style={{
          position: isRoot ? "relative" : "absolute",
          left: x,
          top: y,
          width,
          height: Math.max(height, sw + 4),
          opacity: node.opacity,
          transform,
          transformOrigin: isRoot ? "center" : "0 0",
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

  // Real `.fig` Vector Paths (`commandsBlob` / `vectorNetworkBlob`)
  const paths = layerPaths(node, width, height);
  if (paths) {
    const gradPaint = node.fills.find(
      (p) => p.visible && p.paintType.startsWith("GRADIENT_") && (p.gradientStops?.length ?? 0) >= 2
    );
    const gradId = `vgrad-${node.id.replace(/[^a-zA-Z0-9]/g, "_")}`;
    const [x1, y1, x2, y2] = linearGradientLine(width, height, gradPaint?.gradientTransform);
    return (
      <svg
        {...layerProps}
        viewBox={`0 0 ${Math.max(width, 1)} ${Math.max(height, 1)}`}
        style={{
          position: isRoot ? "relative" : "absolute",
          left: x,
          top: y,
          width,
          height,
          opacity: node.opacity,
          transform,
          transformOrigin: isRoot ? "center" : "0 0",
          mixBlendMode: figmaBlendMode(node.blendMode),
          filter: layerBlur ? `blur(${layerBlur.radius}px)` : undefined,
          overflow: "visible",
        }}
      >
        {gradPaint?.gradientStops && (
          <defs>
            <linearGradient id={gradId} gradientUnits="userSpaceOnUse" x1={x1} y1={y1} x2={x2} y2={y2}>
              {gradPaint.gradientStops.map((s, idx) => (
                <stop
                  key={idx}
                  offset={`${s.position * 100}%`}
                  stopColor={rgbaToCss(s.color, gradPaint.opacity)}
                />
              ))}
            </linearGradient>
          </defs>
        )}
        {paths.map((vp, idx) => (
          <path
            key={idx}
            d={vp.data}
            fillRule={vp.windingRule === "evenodd" ? "evenodd" : "nonzero"}
            fill={
              vp.isStroke
                ? "none"
                : gradPaint
                  ? `url(#${gradId})`
                  : solidFill ?? "none"
            }
            stroke={vp.isStroke || borderColor ? borderColor ?? solidFill ?? "#94A3B8" : "none"}
            strokeWidth={vp.isStroke || borderColor ? Math.max(node.strokeWeight, 1.5) : 0}
            strokeLinecap={strokeCap(vp)}
            strokeLinejoin={strokeJoin(vp)}
          />
        ))}
      </svg>
    );
  }

  // Figma coordinates start at the frame's outer edge. A CSS border on the
  // frame would move the origin for every child, accumulating at each level.
  const stroke = node.isComponentSet
    ? "1.5px dashed rgba(151, 71, 255, 0.85)"
    : borderColor
      ? `${Math.max(node.strokeWeight, 1)}px solid ${borderColor}`
      : undefined;
  const style: CSSProperties = {
    position: isRoot ? "relative" : "absolute",
    left: x,
    top: y,
    width,
    height,
    backgroundColor: node.nodeType === "TEXT" ? "transparent" : bgStyle.backgroundColor,
    backgroundImage: node.nodeType === "TEXT" ? undefined : bgStyle.backgroundImage,
    borderRadius,
    opacity: node.opacity,
    transform,
    transformOrigin: isRoot ? "center" : "0 0",
    mixBlendMode: figmaBlendMode(node.blendMode),
    boxShadow: shadows || undefined,
    filter: layerBlur ? `blur(${layerBlur.radius}px)` : undefined,
    backdropFilter: bgBlur ? `blur(${bgBlur.radius}px)` : undefined,
    overflow: node.clipsContent ? "hidden" : undefined,
    boxSizing: "border-box",
  };

  const isEditingThisText = editingTextNodeId === node.id;

  const renderChildren = (children: FigNode[]): ReactNode => {
    const split = splitAtMask(children);
    return (
      <>
        {(split?.below ?? children).map((child) => (
          <NodeSurface
            key={child.id}
            node={child}
            images={images}
            optimisticRect={optimisticRect}
            editingTextNodeId={editingTextNodeId}
            hotspots={hotspots}
          />
        ))}
        {split && <MaskedLayers mask={split.mask} images={images}>{renderChildren(split.above)}</MaskedLayers>}
      </>
    );
  };

  return (
    <div {...layerProps} style={style}>
      {imgPaint && node.nodeType !== "TEXT" && (
        <div
          aria-hidden="true"
          style={{
            position: "absolute", inset: 0, borderRadius: "inherit", pointerEvents: "none",
            opacity: imgPaint.opacity,
            backgroundImage: `url(${imgPaint.url})`,
            backgroundSize: imgPaint.scaleMode === "FIT" ? "contain" : imgPaint.scaleMode === "TILE" ? "auto" : "cover",
            backgroundRepeat: imgPaint.scaleMode === "TILE" ? "repeat" : "no-repeat",
            backgroundPosition: imgPaint.scaleMode === "TILE" ? "top left" : "center",
          }}
        />
      )}
      {stroke && (
        <div
          aria-hidden="true"
          style={{
            position: "absolute", inset: 0, pointerEvents: "none",
            boxSizing: "border-box", borderRadius: "inherit", border: stroke,
          }}
        />
      )}
      {/* Text Node Rendering with Styled Segments Support */}
      {node.nodeType === "TEXT" && node.text && !isEditingThisText && (
        <div
          style={{
            color: solidFill ?? "#F1F5F9",
            fontFamily: node.text.fontFamily ? `${node.text.fontFamily}, system-ui, sans-serif` : undefined,
            fontSize: node.text.fontSize,
            fontWeight: node.text.fontWeight,
            lineHeight: node.text.lineHeight ? `${node.text.lineHeight}px` : "1.21",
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
          {node.text.styledSegments && node.text.styledSegments.length > 0
            ? renderStyledRuns(node.text.characters, node.text.styledSegments)
            : node.text.characters}
        </div>
      )}

      {/* Leaf Instance Preview */}
      {node.nodeType === "INSTANCE" && node.children.length === 0 && overrideValues.length > 0 && (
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
              {overrideValues[0]}
            </span>
          )}
        </div>
      )}

      {renderChildren(node.children)}
    </div>
  );
}

/** Cuts the layers above a Figma mask with a picture of the mask. */
function MaskedLayers({ mask, images, children }: { mask: FigNode; images?: Record<string, string>; children: ReactNode }) {
  const [x, y, width, height] = layerBounds(mask);
  const ready = useMemo(() => embeddedImages(mask, images), [mask, images]);
  const [loaded, setLoaded] = useState<FigImages>();
  // A picture inside another picture cannot come from an address.
  useEffect(() => {
    if (ready) return;
    let current = true;
    void embedImages(mask, images).then((next) => { if (current) setLoaded(next); });
    return () => { current = false; };
  }, [ready, mask, images]);
  const embedded = ready ?? loaded;
  const picture = useMemo(() => {
    const svg = exportNodeToSvg({
      ...mask, id: "mask", nodeType: "FRAME", x: 0, y: 0, width, height, rotation: 0, opacity: 1, clipsContent: false,
      fills: [], strokes: [], effects: [], blendMode: undefined, children: [{ ...mask, isMask: false, x: mask.x - x, y: mask.y - y }],
    }, embedded);
    return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
  }, [mask, embedded, x, y, width, height]);
  return (
    // The group covers other layers, so only the layers inside it may receive the pointer.
    <div data-fig-mask={mask.id} style={{
      position: "absolute", left: x, top: y, width, height, pointerEvents: "none",
      maskImage: picture, WebkitMaskImage: picture, maskSize: "100% 100%", WebkitMaskSize: "100% 100%",
      maskRepeat: "no-repeat", WebkitMaskRepeat: "no-repeat",
    }}>
      <div style={{ position: "absolute", left: -x, top: -y }}>{children}</div>
    </div>
  );
}

function renderStyledRuns(
  characters: string,
  segments: NonNullable<NonNullable<FigNode["text"]>["styledSegments"]>
) {
  const chars = Array.from(characters);
  const out: React.ReactNode[] = [];
  let cursor = 0;
  for (let i = 0; i < segments.length; i++) {
    const seg = segments[i];
    if (seg.start > cursor) {
      out.push(<span key={`plain-${cursor}`}>{chars.slice(cursor, seg.start).join("")}</span>);
    }
    out.push(
      <span
        key={`seg-${i}`}
        style={{
          fontFamily: seg.fontFamily ? `${seg.fontFamily}, system-ui, sans-serif` : undefined,
          fontWeight: seg.fontWeight ?? undefined,
          fontSize: seg.fontSize ?? undefined,
          color: seg.color ? rgbaToCss(seg.color) : undefined,
        }}
      >
        {chars.slice(seg.start, seg.end).join("")}
      </span>
    );
    cursor = Math.max(cursor, seg.end);
  }
  if (cursor < chars.length) {
    out.push(<span key={`tail-${cursor}`}>{chars.slice(cursor).join("")}</span>);
  }
  return out;
}
