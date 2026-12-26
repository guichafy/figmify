import { useEffect, useMemo, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { figmaBlendMode, flattenSolids, isRadial, isSolid, layerPaths, linearGradientLine, mirrorTransform, splitAtMask, strokeCap, strokeJoin, visiblePaints } from "../lib/figmaGeometry";
import { embedImages, embeddedImages, type FigImages } from "../lib/figImages";
import { fontStack, italicText, listenToTypography, nativeLayout, typographyRevision } from "../lib/textLayout";
import type { FigNode, Paint, RgbaColor } from "../types";
import { exportNodeToSvg, layerBounds } from "./exporter";
import type { CanvasRendererProps, OptimisticRect } from "./renderer";

/** Layer ID -> accessible label. Only the prototype player passes it, making layers receive clicks. */
type Hotspots = ReadonlyMap<string, { label: string; control?: ReactNode }>;

export function rgbaToCss(c: RgbaColor, opacity = 1): string {
  const r = Math.round(c.r * 255);
  const g = Math.round(c.g * 255);
  const b = Math.round(c.b * 255);
  const a = +(c.a * opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

/** Background of a layer with one color or gradient. */
export function paintToCssBackground(paint: Paint, width = 1, height = 1): { backgroundColor?: string; backgroundImage?: string } {
  if (isSolid(paint)) return { backgroundColor: rgbaToCss(paint.color!, paint.opacity) };
  const stops = (start = 0, span = 1) => paint.gradientStops!
    .map((s) => `${rgbaToCss(s.color, paint.opacity)} ${((start + span * s.position) * 100).toFixed(3)}%`)
    .join(", ");
  if (isRadial(paint)) return { backgroundImage: `radial-gradient(ellipse closest-side, ${stops()})` };
  if (paint.paintType === "GRADIENT_ANGULAR") return { backgroundImage: `conic-gradient(from 90deg, ${stops()})` };
  // CSS measures stops from the first projected corner of the box.
  const [x1, y1, x2, y2] = linearGradientLine(width, height, paint.gradientTransform);
  const dx = x2 - x1, dy = y2 - y1;
  const angle = Math.atan2(dx, -dy) * 180 / Math.PI;
  const min = Math.min(0, width * dx) + Math.min(0, height * dy);
  const range = Math.abs(width * dx) + Math.abs(height * dy);
  const start = (x1 * dx + y1 * dy - min) / range;
  const span = (dx * dx + dy * dy) / range;
  return { backgroundImage: `linear-gradient(${angle}deg, ${stops(start, span)})` };
}

function imageBackground(paint: Paint, images?: Record<string, string>): CSSProperties | null {
  const url = images?.[paint.imageHash!];
  if (!url) return null;
  const mode = paint.imageScaleMode;
  return {
    opacity: paint.opacity,
    backgroundImage: `url(${url})`,
    backgroundSize: mode === "FIT" ? "contain" : mode === "TILE" ? "auto" : "cover",
    backgroundRepeat: mode === "TILE" ? "repeat" : "no-repeat",
    backgroundPosition: mode === "TILE" ? "top left" : "center",
  };
}

/** Color of a text, or the background that shows through its letters. */
function textFill(paints: Paint[], width: number, height: number, images?: Record<string, string>): CSSProperties {
  if (paints.every(isSolid)) {
    const color = flattenSolids(paints);
    return { color: color ? rgbaToCss(color) : "#F1F5F9" };
  }
  // CSS lists the top background first and takes a color only at the bottom.
  const layers = [...paints].reverse().flatMap((paint) => {
    if (paint.paintType === "IMAGE") return imageBackground(paint, images) ?? [];
    const { backgroundColor, backgroundImage } = paintToCssBackground(paint, width, height);
    return { backgroundImage: backgroundImage ?? `linear-gradient(${backgroundColor}, ${backgroundColor})` };
  });
  const list = (value: (layer: CSSProperties) => unknown) => layers.map(value).join(", ");
  return {
    color: "transparent",
    backgroundImage: list((layer) => layer.backgroundImage),
    backgroundSize: list((layer) => layer.backgroundSize ?? "auto"),
    backgroundRepeat: list((layer) => layer.backgroundRepeat ?? "no-repeat"),
    backgroundPosition: list((layer) => layer.backgroundPosition ?? "center"),
    backgroundClip: "text",
    WebkitBackgroundClip: "text",
  };
}

/** Definition that an SVG shape uses to show a gradient or a picture. */
function SvgFill({ id, paint, width, height, images }: { id: string; paint: Paint; width: number; height: number; images?: Record<string, string> }) {
  if (paint.paintType === "IMAGE") {
    const url = images?.[paint.imageHash!];
    return (
      <pattern id={id} patternUnits="userSpaceOnUse" width={width} height={height}>
        {url && <image href={url} width={width} height={height} opacity={paint.opacity}
          preserveAspectRatio={`xMidYMid ${paint.imageScaleMode === "FIT" ? "meet" : "slice"}`} />}
      </pattern>
    );
  }
  const stops = paint.gradientStops!.map((s, idx) => (
    <stop key={idx} offset={`${s.position * 100}%`} stopColor={rgbaToCss(s.color, paint.opacity)} />
  ));
  if (isRadial(paint)) return <radialGradient id={id} cx="50%" cy="50%" r="50%">{stops}</radialGradient>;
  const [x1, y1, x2, y2] = linearGradientLine(width, height, paint.gradientTransform);
  return <linearGradient id={id} gradientUnits="userSpaceOnUse" x1={x1} y1={y1} x2={x2} y2={y2}>{stops}</linearGradient>;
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
  useSyncExternalStore(listenToTypography, typographyRevision, typographyRevision);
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

  const lines = node.text && nativeLayout(node.text, width);
  const fills = visiblePaints(node.fills);
  const flatFill = flattenSolids(fills);
  const solidFill = flatFill ? rgbaToCss(flatFill) : undefined;
  const flatStroke = flattenSolids(node.strokes);
  const borderColor = flatStroke ? rgbaToCss(flatStroke) : undefined;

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
    const fillId = (idx: number) => `vfill-${node.id.replace(/[^a-zA-Z0-9]/g, "_")}-${idx}`;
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
        {!fills.every(isSolid) && (
          <defs>
            {fills.map((paint, idx) => !isSolid(paint) && (
              <SvgFill key={idx} id={fillId(idx)} paint={paint} width={width} height={height} images={images} />
            ))}
          </defs>
        )}
        {fills.map((paint, idx) => paths.map((vp, at) => !vp.isStroke && (
          <path
            key={`${idx}-${at}`}
            d={vp.data}
            fillRule={vp.windingRule === "evenodd" ? "evenodd" : "nonzero"}
            fill={isSolid(paint) ? rgbaToCss(paint.color!, paint.opacity) : `url(#${fillId(idx)})`}
          />
        )))}
        {paths.map((vp, at) => (vp.isStroke || borderColor) && (
          <path
            key={`stroke-${at}`}
            d={vp.data}
            fill="none"
            stroke={borderColor ?? solidFill ?? "#94A3B8"}
            strokeWidth={Math.max(node.strokeWeight, 1.5)}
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
  // The first color or gradient is the background of the layer. The other paints go over it.
  const [first] = node.nodeType === "TEXT" ? [] : fills;
  const base = first && first.paintType !== "IMAGE" ? first : undefined;
  const above = node.nodeType === "TEXT" ? [] : fills.slice(base ? 1 : 0);
  const style: CSSProperties = {
    position: isRoot ? "relative" : "absolute",
    left: x,
    top: y,
    width,
    height,
    ...(base && paintToCssBackground(base, width, height)),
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

  if (hotspot?.control) {
    return <div data-fig-layer={node.id} data-live-control="" style={{ ...style, border: stroke, overflow: "visible" }}>
      {hotspot.control}
    </div>;
  }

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
      {above.map((paint, idx) => (
        <div
          key={`fill-${idx}`}
          aria-hidden="true"
          style={{
            position: "absolute", inset: 0, borderRadius: "inherit", pointerEvents: "none",
            ...(paint.paintType === "IMAGE" ? imageBackground(paint, images) : paintToCssBackground(paint, width, height)),
          }}
        />
      ))}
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
            ...textFill(fills, width, height, images),
            fontFamily: fontStack(node.text.fontFamily),
            fontSize: node.text.fontSize,
            fontStyle: italicText(node.text) ? "italic" : "normal",
            position: "relative",
            fontWeight: node.text.fontWeight,
            lineHeight: node.text.lineHeight ? `${node.text.lineHeight}px` : "1.21",
            letterSpacing: node.text.letterSpacing ? `${node.text.letterSpacing}px` : undefined,
            textAlign:
              node.text.textAlign === "CENTER"
                ? "center"
                : node.text.textAlign === "RIGHT"
                  ? "right"
                  : "left",
            whiteSpace: node.text.autoWidth ? "pre" : "pre-wrap",
            overflowWrap: "break-word",
            // A text wider than its box overflows on the sides that its alignment leaves free.
            ...(node.text.autoWidth && {
              display: "flex",
              justifyContent: node.text.textAlign === "CENTER" ? "center" : node.text.textAlign === "RIGHT" ? "flex-end" : "flex-start",
            }),
          }}
          className="h-full w-full"
        >
          {lines ? lines.map((line, row) => {
            const text = node.text!;
            const space = width - line.width;
            let pos = text.textAlign === "CENTER" ? space / 2 : text.textAlign === "RIGHT" ? space : 0;
            const rowHeight = Math.max(1, text.lineHeight ?? text.fontSize * 1.21);
            return line.runs.map((run, at) => {
              const left = pos;
              pos += run.width;
              const size = run.style?.fontSize ?? text.fontSize;
              return <span key={`${row}-${at}`} data-text-line={row} dir={run.rtl ? "rtl" : "ltr"}
                style={{
                  position: "absolute", left, top: row * rowHeight, width: run.width,
                  textAlign: "left", whiteSpace: "pre", lineHeight: rowHeight + "px",
                  fontFamily: fontStack(run.style?.fontFamily ?? text.fontFamily),
                  fontSize: size, fontWeight: run.style?.fontWeight ?? text.fontWeight,
                  fontStyle: italicText(text, run.style) ? "italic" : "normal",
                  letterSpacing: text.letterSpacingRatio == null ? undefined : text.letterSpacingRatio * size,
                  color: run.style?.color ? rgbaToCss(run.style.color) : undefined,
                }}>{run.text}</span>;
            });
          }) : <div className={node.text.autoWidth ? "shrink-0" : undefined}>
            {node.text.styledSegments && node.text.styledSegments.length > 0
              ? renderStyledRuns(node.text.characters, node.text.styledSegments)
              : node.text.characters}
          </div>}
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
          fontFamily: seg.fontFamily ? fontStack(seg.fontFamily) : undefined,
          fontWeight: seg.fontWeight ?? undefined,
          fontStyle: seg.italic == null ? undefined : seg.italic ? "italic" : "normal",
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
