import { useEffect, useMemo, useRef, useState } from "react";
import CanvasKitInit, { type CanvasKit, type Surface } from "canvaskit-wasm";
import canvaskitWasmUrl from "canvaskit-wasm/bin/canvaskit.wasm?url";
import { buildFrameGeometryIndex, figmaBlendMode, imageDrawRect, layerPaths, linearGradientLine, mirrorTransform, splitAtMask, strokeCap, strokeJoin, textBaseline, textRunsByLine } from "../lib/figmaGeometry";
import { imagesOf } from "../lib/figImages";
import type { FigNode, Paint, RgbaColor } from "../types";
import type { CanvasRendererProps, OptimisticRect } from "./renderer";
import { SpatialRTree } from "./spatialIndex";

let canvasKitPromise: Promise<CanvasKit | null> | null = null;

function loadCanvasKitOnce(): Promise<CanvasKit | null> {
  if (!canvasKitPromise) {
    canvasKitPromise = CanvasKitInit({
      locateFile: () => canvaskitWasmUrl,
    }).catch((err) => {
      console.warn("[Figmify Skia] CanvasKit init fallback to HiDPI Canvas2D:", err);
      return null;
    });
  }
  return canvasKitPromise;
}

function rgbaToCss(c: RgbaColor, opacity = 1): string {
  const r = Math.round(c.r * 255);
  const g = Math.round(c.g * 255);
  const b = Math.round(c.b * 255);
  const a = +(c.a * opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

function mapSkiaBlendMode(ck: CanvasKit, mode?: string) {
  switch (mode) {
    case "MULTIPLY":
      return ck.BlendMode.Multiply;
    case "SCREEN":
      return ck.BlendMode.Screen;
    case "OVERLAY":
      return ck.BlendMode.Overlay;
    case "DARKEN":
      return ck.BlendMode.Darken;
    case "LIGHTEN":
      return ck.BlendMode.Lighten;
    case "COLOR_DODGE":
      return ck.BlendMode.ColorDodge;
    case "COLOR_BURN":
      return ck.BlendMode.ColorBurn;
    case "HARD_LIGHT":
      return ck.BlendMode.HardLight;
    case "SOFT_LIGHT":
      return ck.BlendMode.SoftLight;
    case "DIFFERENCE":
      return ck.BlendMode.Difference;
    case "EXCLUSION":
      return ck.BlendMode.Exclusion;
    default:
      return ck.BlendMode.SrcOver;
  }
}

/**
 * Level-2 High-Performance Skia / CanvasKit WebGL2 Renderer (Engine 4 - M5).
 *
 * Architecture:
 * - Surface 1 (WebGL2 Skia CanvasKit): paints frames, RRects, ellipses, gradients,
 *   SVG vector paths (`Path.MakeFromSVGString`), shadows, blurs, blend modes, and clips at 60fps.
 * - Surface 2 (Synchronized HiDPI Canvas2D Text & Image Layer): paints crisp OS-native typography
 *   (including multi-style `styledSegments` & instance overrides) and decoded image assets
 *   without requiring embedded multi-megabyte font files inside WASM.
 * - Uses STR 2D Spatial R-Tree for frustum culling (`O(log N + K)`).
 */
export function SkiaCanvasRenderer({
  rootFrame,
  images,
  pan,
  zoom,
  viewportWidth = 900,
  viewportHeight = 640,
  optimisticRect,
  editingTextNodeId,
  onRenderStats,
}: CanvasRendererProps) {
  const skiaCanvasRef = useRef<HTMLCanvasElement>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);
  const surfaceRef = useRef<Surface | null>(null);
  const surfaceDimsRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });
  const imageCacheRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const [ck, setCk] = useState<CanvasKit | null>(null);
  const [ckReady, setCkReady] = useState(false);
  const [imageTick, setImageTick] = useState(0);

  // Lazy-load Skia CanvasKit WASM once
  useEffect(() => {
    let active = true;
    loadCanvasKitOnce().then((inst) => {
      if (active) {
        setCk(inst);
        setCkReady(true);
      }
    });
    return () => {
      active = false;
    };
  }, []);

  // Load the images of this screen into the HTMLImageElement cache
  useEffect(() => {
    if (!images) return;
    for (const hash of imagesOf(rootFrame)) {
      if (images[hash] && !imageCacheRef.current.has(hash)) {
        const img = new Image();
        img.onload = () => setImageTick((t) => t + 1);
        img.src = images[hash];
        imageCacheRef.current.set(hash, img);
      }
    }
  }, [images, rootFrame]);

  // Build STR Spatial R-Tree once per scene mutation for frustum culling
  const { geometry, rtree } = useMemo(() => {
    const geom = buildFrameGeometryIndex(rootFrame);
    return { geometry: geom, rtree: new SpatialRTree(geom.orderedNodes) };
  }, [rootFrame]);

  // Cleanup Skia GPU surface on unmount
  useEffect(() => {
    return () => {
      if (surfaceRef.current) {
        surfaceRef.current.delete();
        surfaceRef.current = null;
      }
    };
  }, []);

  // Main 60fps render effect
  useEffect(() => {
    if (!ckReady) return;
    const t0 = performance.now();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const pw = Math.max(Math.round(viewportWidth * dpr), 2);
    const ph = Math.max(Math.round(viewportHeight * dpr), 2);

    // Compute visible world-space viewport rect for R-Tree frustum culling
    const padCanvas = 64 / Math.max(zoom, 0.2);
    const viewMinX = -pan.x / zoom - padCanvas;
    const viewMinY = -pan.y / zoom - padCanvas;
    const viewMaxX = (viewportWidth - pan.x) / zoom + padCanvas;
    const viewMaxY = (viewportHeight - pan.y) / zoom + padCanvas;

    const visibleBounds = rtree.queryRect(viewMinX, viewMinY, viewMaxX, viewMaxY);
    const visibleSet = new Set<string>(visibleBounds.map((b) => b.id));
    if (optimisticRect) visibleSet.add(optimisticRect.nodeId);
    visibleSet.add(rootFrame.id);

    // Ensure ancestors of visible nodes stay in traversal so clips/transforms apply cleanly
    for (const b of visibleBounds) {
      const trail = geometry.pathById.get(b.id);
      if (trail) {
        for (const anc of trail) visibleSet.add(anc.id);
      }
    }

    let usedEngine: "skia-webgl" | "canvas2d" = "canvas2d";
    const skiaEl = skiaCanvasRef.current;

    if (ck && skiaEl) {
      if (
        !surfaceRef.current ||
        surfaceDimsRef.current.w !== pw ||
        surfaceDimsRef.current.h !== ph
      ) {
        surfaceRef.current?.delete();
        skiaEl.width = pw;
        skiaEl.height = ph;
        surfaceRef.current =
          ck.MakeWebGLCanvasSurface(skiaEl) ?? ck.MakeSWCanvasSurface(skiaEl);
        surfaceDimsRef.current = { w: pw, h: ph };
      }

      const surface = surfaceRef.current;
      if (surface) {
        usedEngine = "skia-webgl";
        const canvas = surface.getCanvas();
        canvas.clear(ck.TRANSPARENT);
        canvas.save();
        canvas.scale(dpr, dpr);
        canvas.translate(pan.x, pan.y);
        canvas.scale(zoom, zoom);

        paintNodeSkia(ck, canvas, rootFrame, true, visibleSet, optimisticRect);

        canvas.restore();
        surface.flush();
      }
    }

    // Layer 2: Synchronized HiDPI Canvas2D pass for crisp OS typography, images, and fallback shapes
    const ovEl = overlayCanvasRef.current;
    if (ovEl) {
      if (ovEl.width !== pw || ovEl.height !== ph) {
        ovEl.width = pw;
        ovEl.height = ph;
      }
      const ctx = ovEl.getContext("2d");
      if (ctx) {
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.clearRect(0, 0, pw, ph);
        ctx.scale(dpr, dpr);
        ctx.translate(pan.x, pan.y);
        ctx.scale(zoom, zoom);

        paintNodeOverlay2D(
          ctx,
          rootFrame,
          true,
          visibleSet,
          optimisticRect,
          editingTextNodeId,
          imageCacheRef.current,
          usedEngine === "canvas2d"
        );
      }
    }

    const frameMs = Math.round((performance.now() - t0) * 100) / 100;
    onRenderStats?.({
      engine: usedEngine,
      visibleNodes: visibleBounds.length,
      totalNodes: geometry.orderedNodes.length,
      frameMs,
    });
  }, [
    ck,
    ckReady,
    rootFrame,
    pan,
    zoom,
    viewportWidth,
    viewportHeight,
    optimisticRect,
    editingTextNodeId,
    geometry,
    rtree,
    imageTick,
    onRenderStats,
  ]);

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <canvas
        ref={skiaCanvasRef}
        style={{ width: viewportWidth, height: viewportHeight }}
        className="absolute top-0 left-0 block"
      />
      <canvas
        ref={overlayCanvasRef}
        style={{ width: viewportWidth, height: viewportHeight }}
        className="absolute top-0 left-0 block"
      />
    </div>
  );
}

function makeSkiaPaintForFill(
  ck: CanvasKit,
  paints: Paint[],
  w: number,
  h: number,
  nodeOpacity: number,
  blendMode?: string
) {
  const visible = paints.filter((p) => p.visible);
  const grad = visible.find(
    (p) =>
      p.paintType.startsWith("GRADIENT_") &&
      p.gradientStops &&
      p.gradientStops.length >= 2
  );
  const paint = new ck.Paint();
  paint.setAntiAlias(true);
  paint.setStyle(ck.PaintStyle.Fill);
  paint.setBlendMode(mapSkiaBlendMode(ck, blendMode));

  if (grad && grad.gradientStops) {
    const colors = grad.gradientStops.map((s) =>
      ck.Color4f(s.color.r, s.color.g, s.color.b, s.color.a * grad.opacity * nodeOpacity)
    );
    const positions = grad.gradientStops.map((s) => s.position);
    let shader = null;
    if (grad.paintType === "GRADIENT_RADIAL" || grad.paintType === "GRADIENT_DIAMOND") {
      shader = ck.Shader.MakeRadialGradient(
        [0.5, 0.5],
        0.5,
        colors,
        positions,
        ck.TileMode.Clamp,
        [w, 0, 0, 0, h, 0, 0, 0, 1]
      );
    } else if (grad.paintType === "GRADIENT_ANGULAR") {
      shader = ck.Shader.MakeSweepGradient(
        w / 2,
        h / 2,
        colors,
        positions,
        ck.TileMode.Clamp
      );
    } else {
      const [x1, y1, x2, y2] = linearGradientLine(w, h, grad.gradientTransform);
      shader = ck.Shader.MakeLinearGradient(
        [x1, y1],
        [x2, y2],
        colors,
        positions,
        ck.TileMode.Clamp
      );
    }
    if (shader) {
      paint.setShader(shader);
      return { paint, shader };
    }
  }

  const solid = visible.find((p) => p.paintType === "SOLID" && p.color);
  if (solid?.color) {
    paint.setColor(
      ck.Color4f(
        solid.color.r,
        solid.color.g,
        solid.color.b,
        solid.color.a * solid.opacity * nodeOpacity
      )
    );
    return { paint, shader: null };
  }

  paint.delete();
  return null;
}

function makeSkiaRRect(ck: CanvasKit, w: number, h: number, node: FigNode) {
  const rect = ck.LTRBRect(0, 0, w, h);
  if (node.nodeType === "ELLIPSE") {
    return ck.RRectXY(rect, w / 2, h / 2);
  }
  if (node.cornerRadii) {
    const [tl, tr, br, bl] = node.cornerRadii;
    return Float32Array.of(0, 0, w, h, tl, tl, tr, tr, br, br, bl, bl);
  }
  const r = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
  return ck.RRectXY(rect, r, r);
}

function paintNodeSkia(
  ck: CanvasKit,
  canvas: ReturnType<Surface["getCanvas"]>,
  node: FigNode,
  isRoot: boolean,
  visibleSet: Set<string>,
  optimisticRect: OptimisticRect | null
) {
  if (!node.visible || !visibleSet.has(node.id)) return;

  const isOpt = optimisticRect?.nodeId === node.id;
  const x = isRoot ? 0 : isOpt ? optimisticRect.localX : node.x;
  const y = isRoot ? 0 : isOpt ? optimisticRect.localY : node.y;
  const w = Math.max(isOpt ? optimisticRect.width : node.width, 1);
  const h = Math.max(isOpt ? optimisticRect.height : node.height, 1);

  canvas.save();
  canvas.translate(x, y);

  if (node.rotation && Math.abs(node.rotation) > 0.01) {
    canvas.rotate(node.rotation, isRoot ? w / 2 : 0, isRoot ? h / 2 : 0);
  }
  const mirror = mirrorTransform(node, w, h);
  if (mirror) {
    canvas.translate(mirror[2], mirror[3]);
    canvas.scale(mirror[0], mirror[1]);
  }

  // Drop Shadows
  for (const ef of node.effects) {
    if (ef.visible && ef.effectType === "DROP_SHADOW" && ef.color) {
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setColor(
        ck.Color4f(ef.color.r, ef.color.g, ef.color.b, ef.color.a * node.opacity)
      );
      const mf =
        ef.radius > 0
          ? ck.MaskFilter.MakeBlur(ck.BlurStyle.Normal, ef.radius * 0.5, true)
          : null;
      if (mf) sp.setMaskFilter(mf);
      canvas.save();
      canvas.translate(ef.offsetX, ef.offsetY);
      canvas.drawRRect(makeSkiaRRect(ck, w, h, node), sp);
      canvas.restore();
      mf?.delete();
      sp.delete();
    }
  }

  // Geometry Painting
  const paths = layerPaths(node, w, h);
  if (node.nodeType === "LINE") {
    const strokeP =
      node.strokes.find((p) => p.visible && p.color) ??
      node.fills.find((p) => p.visible && p.color);
    const sp = new ck.Paint();
    sp.setAntiAlias(true);
    sp.setStyle(ck.PaintStyle.Stroke);
    sp.setStrokeWidth(Math.max(node.strokeWeight, 2));
    sp.setStrokeCap(ck.StrokeCap.Round);
    if (strokeP?.color) {
      sp.setColor(
        ck.Color4f(
          strokeP.color.r,
          strokeP.color.g,
          strokeP.color.b,
          strokeP.color.a * strokeP.opacity * node.opacity
        )
      );
    } else {
      sp.setColor(ck.Color4f(0.58, 0.64, 0.72, node.opacity));
    }
    canvas.drawLine(0, h / 2, w, h / 2, sp);
    sp.delete();
  } else if (paths) {
    const fillBundle = makeSkiaPaintForFill(ck, node.fills, w, h, node.opacity, node.blendMode);
    for (const vp of paths) {
      const skPath = ck.Path.MakeFromSVGString(vp.data);
      if (!skPath) continue;
      skPath.setFillType(
        vp.windingRule === "evenodd" ? ck.FillType.EvenOdd : ck.FillType.Winding
      );
      if (!vp.isStroke && fillBundle) {
        canvas.drawPath(skPath, fillBundle.paint);
      }
      const strokeSolid = node.strokes.find((p) => p.visible && p.color);
      if (vp.isStroke || strokeSolid?.color) {
        const sp = new ck.Paint();
        sp.setAntiAlias(true);
        sp.setStyle(ck.PaintStyle.Stroke);
        sp.setStrokeWidth(Math.max(node.strokeWeight, 1.5));
        const cap = strokeCap(vp), join = strokeJoin(vp);
        sp.setStrokeCap(cap === "round" ? ck.StrokeCap.Round : cap === "square" ? ck.StrokeCap.Square : ck.StrokeCap.Butt);
        sp.setStrokeJoin(join === "round" ? ck.StrokeJoin.Round : join === "bevel" ? ck.StrokeJoin.Bevel : ck.StrokeJoin.Miter);
        const sc = strokeSolid?.color ?? { r: 0.58, g: 0.64, b: 0.72, a: 1 };
        sp.setColor(ck.Color4f(sc.r, sc.g, sc.b, sc.a * node.opacity * (strokeSolid?.opacity ?? 1)));
        canvas.drawPath(skPath, sp);
        sp.delete();
      }
      skPath.delete();
    }
    fillBundle?.shader?.delete();
    fillBundle?.paint.delete();
  } else if (node.nodeType !== "TEXT") {
    const rrect = makeSkiaRRect(ck, w, h, node);
    const fillBundle = makeSkiaPaintForFill(ck, node.fills, w, h, node.opacity, node.blendMode);
    if (fillBundle) {
      const blur = node.effects.find((e) => e.visible && e.effectType === "LAYER_BLUR");
      const mf =
        blur && blur.radius > 0
          ? ck.MaskFilter.MakeBlur(ck.BlurStyle.Normal, blur.radius * 0.5, true)
          : null;
      if (mf) fillBundle.paint.setMaskFilter(mf);
      canvas.drawRRect(rrect, fillBundle.paint);
      mf?.delete();
      fillBundle.shader?.delete();
      fillBundle.paint.delete();
    }

    // Stroke or Purple Dashed Component Set Border
    const strokeSolid = node.strokes.find((p) => p.visible && p.color);
    if (node.isComponentSet) {
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setStyle(ck.PaintStyle.Stroke);
      sp.setStrokeWidth(1.5);
      sp.setColor(ck.Color4f(0.59, 0.28, 1.0, 0.9));
      const dash = ck.PathEffect.MakeDash([6, 4], 0);
      sp.setPathEffect(dash);
      canvas.drawRRect(rrect, sp);
      dash.delete();
      sp.delete();
    } else if (strokeSolid?.color && node.strokeWeight > 0) {
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setStyle(ck.PaintStyle.Stroke);
      sp.setStrokeWidth(Math.max(node.strokeWeight, 1));
      sp.setColor(
        ck.Color4f(
          strokeSolid.color.r,
          strokeSolid.color.g,
          strokeSolid.color.b,
          strokeSolid.color.a * strokeSolid.opacity * node.opacity
        )
      );
      canvas.drawRRect(rrect, sp);
      sp.delete();
    }

    // Clip children if frame clipsContent
    if (node.clipsContent) {
      canvas.clipRRect(rrect, ck.ClipOp.Intersect, true);
    }
  }

  const paintChildren = (children: FigNode[]) => {
    const split = splitAtMask(children);
    for (const child of split?.below ?? children) {
      paintNodeSkia(ck, canvas, child, false, visibleSet, optimisticRect);
    }
    if (!split) return;
    const keepInsideMask = new ck.Paint();
    keepInsideMask.setBlendMode(ck.BlendMode.DstIn);
    canvas.saveLayer();
    paintChildren(split.above);
    canvas.saveLayer(keepInsideMask);
    paintNodeSkia(ck, canvas, opaqueImages(split.mask), false, visibleSet, optimisticRect);
    canvas.restore();
    canvas.restore();
    keepInsideMask.delete();
  };
  paintChildren(node.children);

  canvas.restore();
}

/** Skia leaves the pictures to the 2D layer, so a mask made of one needs its shape here. */
function opaqueImages(node: FigNode): FigNode {
  const color = { r: 0, g: 0, b: 0, a: 1 };
  return {
    ...node,
    fills: node.fills.map((paint) => (paint.paintType === "IMAGE" ? { ...paint, paintType: "SOLID", color } : paint)),
    children: node.children.map(opaqueImages),
  };
}

function paintNodeOverlay2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  isRoot: boolean,
  visibleSet: Set<string>,
  optimisticRect: OptimisticRect | null,
  editingTextNodeId: string | null,
  imageCache: Map<string, HTMLImageElement>,
  drawFallbackShapes: boolean
) {
  if (!node.visible || !visibleSet.has(node.id)) return;

  const isOpt = optimisticRect?.nodeId === node.id;
  const x = isRoot ? 0 : isOpt ? optimisticRect.localX : node.x;
  const y = isRoot ? 0 : isOpt ? optimisticRect.localY : node.y;
  const w = Math.max(isOpt ? optimisticRect.width : node.width, 1);
  const h = Math.max(isOpt ? optimisticRect.height : node.height, 1);

  ctx.save();
  ctx.translate(x, y);
  ctx.globalAlpha *= node.opacity;

  if (node.rotation && Math.abs(node.rotation) > 0.01) {
    if (isRoot) ctx.translate(w / 2, h / 2);
    ctx.rotate((node.rotation * Math.PI) / 180);
    if (isRoot) ctx.translate(-w / 2, -h / 2);
  }
  const mirror = mirrorTransform(node, w, h);
  if (mirror) ctx.transform(mirror[0], 0, 0, mirror[1], mirror[2], mirror[3]);

  // Fallback shape drawing if WebGL2 Skia was unavailable
  if (drawFallbackShapes && node.nodeType !== "TEXT") {
    drawShape2D(ctx, node, w, h);
  }

  // Image fills (drawn with full HiDPI scaling + clip)
  drawImageFill2D(ctx, node, w, h, imageCache);

  // Crisp OS-Native Typography (TEXT nodes)
  if (node.nodeType === "TEXT" && node.text && editingTextNodeId !== node.id) {
    drawText2D(ctx, node, w);
  }

  // Leaf Instance Label Previews (for `.fig` instances without expanded children)
  if (node.nodeType === "INSTANCE" && node.children.length === 0) {
    const overrides = node.instanceRef?.overrides ?? {};
    const vals = Object.values(overrides).filter((v): v is string => typeof v === "string");
    ctx.textBaseline = "middle";
    if (vals.length >= 2) {
      ctx.textAlign = "left";
      ctx.fillStyle = "#94A3B8";
      ctx.font = "500 11px Inter, -apple-system, sans-serif";
      ctx.fillText(vals[0], 14, h * 0.34, w - 28);
      ctx.fillStyle = "#F1F5F9";
      ctx.font = "700 20px Inter, -apple-system, sans-serif";
      ctx.fillText(vals[1], 14, h * 0.66, w - 28);
    } else if (vals.length === 1) {
      const isInput = node.name.includes("Input");
      const isBadge = node.name.includes("Badge");
      ctx.textAlign = isInput ? "left" : "center";
      ctx.fillStyle = isInput ? "#94A3B8" : isBadge ? "#6EE7B7" : "#F8FAFC";
      ctx.font = `${isInput ? 400 : 600} ${isBadge ? 11 : 12}px Inter, -apple-system, sans-serif`;
      ctx.fillText(vals[0], isInput ? 14 : w / 2, h / 2, w - 16);
    }
  }

  if (node.clipsContent && node.nodeType !== "TEXT") {
    traceRoundedPath2D(ctx, w, h, node);
    ctx.clip();
  }

  paintChildren2D(ctx, node.children, (target, child, inMask) =>
    paintNodeOverlay2D(
      target,
      child,
      false,
      visibleSet,
      optimisticRect,
      editingTextNodeId,
      imageCache,
      drawFallbackShapes || inMask
    )
  );

  ctx.restore();
}

/** Draws the children in order. The layers above a mask go to a separate canvas, cut before it is copied back. */
export function paintChildren2D(
  ctx: CanvasRenderingContext2D,
  children: FigNode[],
  paint: (ctx: CanvasRenderingContext2D, child: FigNode, inMask: boolean) => void,
  inMask = false
) {
  const split = splitAtMask(children);
  for (const child of split?.below ?? children) paint(ctx, child, inMask);
  if (!split) return;
  const separate = () => {
    const canvas = document.createElement("canvas");
    canvas.width = ctx.canvas.width;
    canvas.height = ctx.canvas.height;
    const target = canvas.getContext("2d")!;
    target.setTransform(ctx.getTransform());
    return target;
  };
  const content = separate();
  paintChildren2D(content, split.above, paint, inMask);
  const mask = separate();
  paint(mask, split.mask, true);
  content.setTransform(1, 0, 0, 1, 0, 0);
  content.globalCompositeOperation = "destination-in";
  content.drawImage(mask.canvas, 0, 0);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(content.canvas, 0, 0);
  ctx.restore();
}

export function drawText2D(ctx: CanvasRenderingContext2D, node: FigNode, width: number) {
  const ts = node.text;
  if (!ts) return;
  const solid = node.fills.find((p) => p.visible && p.paintType === "SOLID" && p.color);
  const color = solid?.color ? rgbaToCss(solid.color, solid.opacity) : "#F1F5F9";
  ctx.textBaseline = "alphabetic";
  ctx.textAlign = "left";
  textRunsByLine(ts).forEach((line, row) => {
    const runs = line.map(({ text, style }) => {
      const font = `${style?.fontWeight ?? ts.fontWeight} ${style?.fontSize ?? ts.fontSize}px ${style?.fontFamily ?? ts.fontFamily}, -apple-system, sans-serif`;
      ctx.font = font;
      return { text, font, color: style?.color ? rgbaToCss(style.color) : color, width: ctx.measureText(text).width };
    });
    const length = runs.reduce((sum, run) => sum + run.width, 0);
    const ratio = length > width ? width / length : 1;
    const space = width - length * ratio;
    let x = ts.textAlign === "CENTER" ? space / 2 : ts.textAlign === "RIGHT" ? space : 0;
    for (const run of runs) {
      ctx.font = run.font;
      ctx.fillStyle = run.color;
      ctx.fillText(run.text, x, textBaseline(ts, row), run.width * ratio);
      x += run.width * ratio;
    }
  });
}

export function drawImageFill2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  w: number,
  h: number,
  images: ReadonlyMap<string, HTMLImageElement>
) {
  const paint = node.fills.find((p) => p.visible && p.paintType === "IMAGE" && p.imageHash);
  if (!paint?.imageHash) return;
  const img = images.get(paint.imageHash);
  if (!img?.complete || !img.naturalWidth || !img.naturalHeight) return;
  ctx.save();
  ctx.globalAlpha *= paint.opacity;
  traceRoundedPath2D(ctx, w, h, node);
  ctx.clip();
  if (paint.imageScaleMode === "TILE") {
    const pattern = ctx.createPattern(img, "repeat");
    if (pattern) {
      ctx.fillStyle = pattern;
      ctx.fillRect(0, 0, w, h);
    }
  } else {
    ctx.drawImage(img, ...imageDrawRect(img.naturalWidth, img.naturalHeight, w, h, paint.imageScaleMode));
  }
  ctx.restore();
}

export function traceRoundedPath2D(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  node: FigNode
) {
  ctx.beginPath();
  if (node.nodeType === "ELLIPSE") {
    ctx.ellipse(w / 2, h / 2, w / 2, h / 2, 0, 0, Math.PI * 2);
  } else if (node.cornerRadii) {
    ctx.roundRect(0, 0, w, h, node.cornerRadii);
  } else {
    const r = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
    ctx.roundRect(0, 0, w, h, r);
  }
}

export function drawShape2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  w: number,
  h: number
) {
  ctx.globalCompositeOperation = figmaBlendMode(node.blendMode) ?? "source-over";
  if (node.nodeType === "LINE") {
    const sp =
      node.strokes.find((p) => p.visible && p.color) ??
      node.fills.find((p) => p.visible && p.color);
    ctx.strokeStyle = sp?.color ? rgbaToCss(sp.color, sp.opacity) : "#94A3B8";
    ctx.lineWidth = Math.max(node.strokeWeight, 2);
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(0, h / 2);
    ctx.lineTo(w, h / 2);
    ctx.stroke();
    return;
  }

  const paths = layerPaths(node, w, h);
  if (paths) {
    const solid = node.fills.find((p) => p.visible && p.color);
    const stroke = node.strokes.find((p) => p.visible && p.color);
    for (const vp of paths) {
      const p2d = new Path2D(vp.data);
      if (!vp.isStroke && solid?.color) {
        ctx.fillStyle = rgbaToCss(solid.color, solid.opacity);
        ctx.fill(p2d, vp.windingRule === "evenodd" ? "evenodd" : "nonzero");
      }
      if (vp.isStroke || stroke?.color) {
        ctx.strokeStyle = stroke?.color
          ? rgbaToCss(stroke.color, stroke.opacity)
          : solid?.color
            ? rgbaToCss(solid.color, solid.opacity)
            : "#94A3B8";
        ctx.lineWidth = Math.max(node.strokeWeight, 1.5);
        ctx.lineCap = strokeCap(vp);
        ctx.lineJoin = strokeJoin(vp);
        ctx.stroke(p2d);
      }
    }
    return;
  }

  for (const effect of node.effects) {
    if (!effect.visible || effect.effectType !== "DROP_SHADOW" || !effect.color) continue;
    // Canvas shadows use device pixels. Clip out the caster so a translucent
    // card does not darken, while retaining the full alpha of the shadow.
    const { a, b, c, d } = ctx.getTransform();
    const margin = 3 * effect.radius + Math.abs(effect.offsetX) + Math.abs(effect.offsetY) + 1;
    ctx.save();
    traceRoundedPath2D(ctx, w, h, node);
    ctx.rect(-margin, -margin, w + 2 * margin, h + 2 * margin);
    ctx.clip("evenodd");
    ctx.shadowColor = rgbaToCss(effect.color);
    ctx.shadowBlur = effect.radius * Math.hypot(a, b);
    ctx.shadowOffsetX = a * effect.offsetX + c * effect.offsetY;
    ctx.shadowOffsetY = b * effect.offsetX + d * effect.offsetY;
    traceRoundedPath2D(ctx, w, h, node);
    ctx.fillStyle = "#000";
    ctx.fill();
    ctx.restore();
  }
  traceRoundedPath2D(ctx, w, h, node);
  const grad = node.fills.find(
    (p) =>
      p.visible &&
      p.paintType.startsWith("GRADIENT_") &&
      p.gradientStops &&
      p.gradientStops.length >= 2
  );
  if (grad && grad.gradientStops) {
    ctx.save();
    let g: CanvasGradient;
    if (grad.paintType === "GRADIENT_RADIAL") {
      ctx.scale(w, h);
      g = ctx.createRadialGradient(0.5, 0.5, 0, 0.5, 0.5, 0.5);
    } else if (grad.paintType === "GRADIENT_ANGULAR") {
      g = ctx.createConicGradient(0, w / 2, h / 2);
    } else {
      g = ctx.createLinearGradient(...linearGradientLine(w, h, grad.gradientTransform));
    }
    for (const s of grad.gradientStops) {
      g.addColorStop(s.position, rgbaToCss(s.color, grad.opacity));
    }
    ctx.fillStyle = g;
    ctx.fill();
    ctx.restore();
  } else {
    const solid = node.fills.find((p) => p.visible && p.paintType === "SOLID" && p.color);
    if (solid?.color) {
      ctx.fillStyle = rgbaToCss(solid.color, solid.opacity);
      ctx.fill();
    }
  }

  const stroke = node.strokes.find((p) => p.visible && p.color);
  if (node.isComponentSet) {
    ctx.save();
    ctx.setLineDash([6, 4]);
    ctx.strokeStyle = "rgba(151, 71, 255, 0.9)";
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();
  } else if (stroke?.color && node.strokeWeight > 0) {
    ctx.strokeStyle = rgbaToCss(stroke.color, stroke.opacity);
    ctx.lineWidth = Math.max(node.strokeWeight, 1);
    ctx.stroke();
  }
}
