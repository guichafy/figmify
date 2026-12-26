import { useEffect, useMemo, useRef, useState } from "react";
import CanvasKitInit, { type CanvasKit, type Surface } from "canvaskit-wasm";
import canvaskitWasmUrl from "canvaskit-wasm/bin/canvaskit.wasm?url";
import { buildFrameGeometryIndex, figmaBlendMode, flattenSolids, imageDrawRect, isRadial, isSolid, layerPaths, linearGradientLine, mirrorTransform, splitAtMask, strokeCap, strokeJoin, textBaseline, visiblePaints } from "../lib/figmaGeometry";
import type { NodeBounds } from "../lib/figmaGeometry";
import { imagesOf } from "../lib/figImages";
import { cssFont, forgetTextLayouts, listenToTypography, savedTextLayout } from "../lib/textLayout";
import type { FigNode, Paint, RgbaColor } from "../types";
import type { CanvasRendererProps, OptimisticRect } from "./renderer";
import { TILE, TileCache, type TilePosition } from "./tiles";
import { SpatialRTree } from "./spatialIndex";

type SkiaPaint = InstanceType<CanvasKit["Paint"]>;

/** For a line without a color of its own. */
const NEUTRAL: RgbaColor = { r: 0.58, g: 0.64, b: 0.72, a: 1 };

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
    case "HUE":
      return ck.BlendMode.Hue;
    case "SATURATION":
      return ck.BlendMode.Saturation;
    case "COLOR":
      return ck.BlendMode.Color;
    case "LUMINOSITY":
      return ck.BlendMode.Luminosity;
    default:
      return ck.BlendMode.SrcOver;
  }
}

/**
 * Level-2 High-Performance Skia / CanvasKit WebGL2 Renderer (Engine 4 - M5).
 *
 * Architecture:
 * - Surface 1 (WebGL2 Skia CanvasKit): paints frames, RRects, ellipses, gradients, images,
 *   SVG vector paths (`Path.MakeFromSVGString`), shadows, blurs, blend modes, and clips at 60fps.
 * - Surface 2 (Synchronized HiDPI Canvas2D Text Layer): paints crisp OS-native typography
 *   (including multi-style `styledSegments` & instance overrides) without requiring embedded
 *   multi-megabyte font files inside WASM. A shape that covers a text erases it from this layer.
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
  const cache = useRef(new TileCache<SkiaTile>()).current;
  const surfaceRef = useRef<Surface | null>(null);
  const surfaceDimsRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });
  const imageCacheRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const skiaImagesRef = useRef<Map<string, SkiaImage>>(new Map());
  const [ck, setCk] = useState<CanvasKit | null>(null);
  const [ckReady, setCkReady] = useState(false);
  const [tilesEnabled, setTilesEnabled] = useState(true);
  const [paintTick, setPaintTick] = useState(0);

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

  useEffect(() => {
    const measureAgain = () => {
      forgetTextLayouts();
      setPaintTick((t) => t + 1);
    };
    document.fonts.addEventListener("loadingdone", measureAgain);
    const unsubscribe = listenToTypography(measureAgain);
    return () => {
      unsubscribe();
      document.fonts.removeEventListener("loadingdone", measureAgain);
    };
  }, []);

  // Load the images of this screen into the HTMLImageElement cache
  useEffect(() => {
    if (!images) return;
    for (const hash of imagesOf(rootFrame)) {
      if (images[hash] && !imageCacheRef.current.has(hash)) {
        const img = new Image();
        // Skia reads the pixels, which the browser allows only for a request with CORS.
        if (!images[hash].startsWith("data:")) img.crossOrigin = "anonymous";
        img.onload = () => setPaintTick((t) => t + 1);
        img.src = images[hash];
        imageCacheRef.current.set(hash, img);
      }
    }
  }, [images, rootFrame]);

  // Build STR Spatial R-Tree once per scene mutation for frustum culling
  const { geometry, rtree } = useMemo(() => {
    const geom = buildFrameGeometryIndex(rootFrame);
    return { geometry: geom, rtree: new SpatialRTree(paintBounds(geom.orderedNodes)) };
  }, [rootFrame]);

  // Cleanup Skia GPU surface on unmount
  useEffect(() => {
    return () => {
      cache.clear();
      if (surfaceRef.current) {
        surfaceRef.current.delete();
        surfaceRef.current = null;
      }
      skiaImagesRef.current.forEach((image) => image.delete());
      skiaImagesRef.current.clear();
    };
  }, []);

  // Main 60fps render effect
  useEffect(() => {
    if (!ckReady) return;
    const t0 = performance.now();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const pw = Math.max(Math.round(viewportWidth * dpr), 2);
    const ph = Math.max(Math.round(viewportHeight * dpr), 2);

    const visibleAt = (left: number, top: number, width: number, height: number, scale: number) => {
      const pad = 64 / Math.max(scale, 0.2);
      const bounds = rtree.queryRect(-left / scale - pad, -top / scale - pad,
        (width - left) / scale + pad, (height - top) / scale + pad);
      const set = new Set<string>([rootFrame.id]);
      if (optimisticRect) set.add(optimisticRect.nodeId);
      for (const b of bounds) {
        set.add(b.id);
        for (const ancestor of geometry.pathById.get(b.id) ?? []) set.add(ancestor.id);
      }
      return set;
    };
    const ovEl = overlayCanvasRef.current;
    if (!ovEl) return;
    if (ovEl.width !== pw || ovEl.height !== ph) {
      ovEl.width = pw;
      ovEl.height = ph;
    }
    const overlay = ovEl.getContext("2d");
    const skiaImage = (hash: string) => {
      const cache = skiaImagesRef.current;
      const loaded = imageCacheRef.current.get(hash);
      if (ck && !cache.has(hash) && loaded?.complete && loaded.naturalWidth) {
        const full = ck.MakeImageFromCanvasImageSource(loaded);
        cache.set(hash, full.makeCopyWithDefaultMipmaps());
        full.delete();
      }
      return cache.get(hash);
    };
    let usedEngine: "skia-webgl" | "canvas2d" = "canvas2d";
    const skiaEl = skiaCanvasRef.current;

    if (ck && skiaEl) {
      if (
        !surfaceRef.current ||
        surfaceDimsRef.current.w !== pw ||
        surfaceDimsRef.current.h !== ph
      ) {
        cache.clear();
        surfaceRef.current?.delete();
        skiaEl.width = pw;
        skiaEl.height = ph;
        surfaceRef.current =
          ck.MakeWebGLCanvasSurface(skiaEl) ?? ck.MakeSWCanvasSurface(skiaEl);
        surfaceDimsRef.current = { w: pw, h: ph };
      }

      const surface = surfaceRef.current;
      // Small frames and live drags are cheaper in one pass. Never store
      // temporary drag geometry or an in-progress text edit in a scene tile.
      if (tilesEnabled && surface && overlay && !optimisticRect && !editingTextNodeId && geometry.orderedNodes.length >= 256) {
        const view = { left: pan.x * dpr, top: pan.y * dpr, width: pw, height: ph, scale: zoom * dpr };
        const raster = ({ x, y, scale }: TilePosition): SkiaTile => {
          const tile = surface.makeSurface({ width: TILE, height: TILE, colorType: ck.ColorType.RGBA_8888,
            alphaType: ck.AlphaType.Premul, colorSpace: ck.ColorSpace.SRGB });
          if (!tile) throw tileAllocationFailed;
          try {
            const left = -x * TILE;
            const top = -y * TILE;
            const visibleSet = visibleAt(left, top, TILE, TILE, scale);
            const canvas = tile.getCanvas();
            canvas.clear(ck.TRANSPARENT);
            canvas.translate(left, top);
            canvas.scale(scale, scale);
            paintNodeSkia({ ck, canvas, visibleSet, optimisticRect: null, skiaImage }, rootFrame, true);
            const text = document.createElement("canvas");
            text.width = text.height = TILE;
            const ctx = text.getContext("2d");
            if (!ctx) throw tileAllocationFailed;
            ctx.setTransform(scale, 0, 0, scale, left, top);
            paintNodeOverlay2D(ctx, rootFrame, true, visibleSet, null, null, imageCacheRef.current, false, []);
            const image = tile.makeImageSnapshot();
            return { image, text, dispose() { image.delete(); text.width = text.height = 0; } };
          } finally {
            tile.delete();
          }
        };
        cache.update(geometry, paintTick);
        let frame = 0;
        let timer = 0;
        const render = () => {
          const start = performance.now();
          const canvas = surface.getCanvas();
          canvas.clear(ck.TRANSPARENT);
          overlay.setTransform(1, 0, 0, 1, 0, 0);
          overlay.clearRect(0, 0, pw, ph);
          const src = ck.XYWHRect(0, 0, TILE, TILE);
          const composite = () => cache.render(view, start, raster, ({ x, y, scale, data }) => {
            const size = TILE * view.scale / scale;
            const left = Math.round(x * size + view.left);
            const top = Math.round(y * size + view.top);
            const width = Math.round((x + 1) * size + view.left) - left;
            const height = Math.round((y + 1) * size + view.top) - top;
            canvas.drawImageRectOptions(data.image, src, ck.XYWHRect(left, top, width, height),
              ck.FilterMode.Linear, ck.MipmapMode.None);
            overlay.drawImage(data.text, left, top, width, height);
          });
          let result;
          try {
            result = composite();
          } catch (error) {
            if (error !== tileAllocationFailed) throw error;
            cache.clear();
            setTilesEnabled(false);
            return;
          }
          surface.flush();
          skiaEl.dataset.tiles = String(result.cached);
          skiaEl.dataset.tileState = result.waiting > 0 ? "zoom" : result.pending ? "painting" : "ready";
          skiaEl.dataset.rasterized = String(result.rendered);
          if (result.waiting > 0) timer = window.setTimeout(render, Math.ceil(result.waiting));
          else if (result.pending) frame = requestAnimationFrame(render);
          if (!result.pending) {
            onRenderStats?.({ engine: "skia-webgl", visibleNodes: rtree.queryRect(-pan.x/zoom, -pan.y/zoom,
              (viewportWidth-pan.x)/zoom, (viewportHeight-pan.y)/zoom).length,
              totalNodes: geometry.orderedNodes.length, frameMs: Math.round((performance.now() - start)*100)/100 });
          }
        };
        render();
        return () => { cancelAnimationFrame(frame); clearTimeout(timer); };
      }
      if (geometry.orderedNodes.length < 256) cache.clear();
      delete skiaEl.dataset.tiles;
      delete skiaEl.dataset.tileState;
      delete skiaEl.dataset.rasterized;
      if (surface) usedEngine = "skia-webgl";
    }
    const visibleSet = visibleAt(pan.x, pan.y, viewportWidth, viewportHeight, zoom);
    const surface = surfaceRef.current;
    if (ck && surface) {
      const canvas = surface.getCanvas();
      canvas.clear(ck.TRANSPARENT);
      canvas.save();
      canvas.scale(dpr, dpr);
      canvas.translate(pan.x, pan.y);
      canvas.scale(zoom, zoom);
      paintNodeSkia({ ck, canvas, visibleSet, optimisticRect, skiaImage }, rootFrame, true);
      canvas.restore();
      surface.flush();
    }
    if (overlay) {
      overlay.setTransform(1, 0, 0, 1, 0, 0);
      overlay.clearRect(0, 0, pw, ph);
      overlay.setTransform(dpr * zoom, 0, 0, dpr * zoom, pan.x * dpr, pan.y * dpr);
      paintNodeOverlay2D(overlay, rootFrame, true, visibleSet, optimisticRect, editingTextNodeId,
        imageCacheRef.current, usedEngine === "canvas2d", []);
    }
    const frameMs = Math.round((performance.now() - t0) * 100) / 100;
    onRenderStats?.({
      engine: usedEngine,
      visibleNodes: visibleSet.size,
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
    paintTick,
    tilesEnabled,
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

type SkiaImage = ReturnType<CanvasKit["MakeImageFromCanvasImageSource"]>;

const tileAllocationFailed = new Error("Skia tile allocation failed");

interface SkiaTile {
  image: SkiaImage;
  text: HTMLCanvasElement;
  dispose(): void;
}

interface SkiaScene {
  ck: CanvasKit;
  canvas: ReturnType<Surface["getCanvas"]>;
  visibleSet: Set<string>;
  optimisticRect: OptimisticRect | null;
  skiaImage: (hash: string) => SkiaImage | undefined;
}

function skiaColor(ck: CanvasKit, color: RgbaColor, opacity = 1) {
  return ck.Color4f(color.r, color.g, color.b, color.a * opacity);
}

function skiaShader({ ck, skiaImage }: SkiaScene, fill: Paint, w: number, h: number) {
  if (fill.paintType === "IMAGE") {
    const image = skiaImage(fill.imageHash!);
    if (!image) return null;
    const [x, y, width] = fill.imageScaleMode === "TILE"
      ? [0, 0, image.width()]
      : imageDrawRect(image.width(), image.height(), w, h, fill.imageScaleMode);
    const scale = width / image.width();
    // A photo in the FIT mode leaves the rest of the layer empty.
    const outside = fill.imageScaleMode === "TILE" ? ck.TileMode.Repeat : fill.imageScaleMode === "FIT" ? ck.TileMode.Decal : ck.TileMode.Clamp;
    return image.makeShaderOptions(outside, outside, ck.FilterMode.Linear, ck.MipmapMode.Linear, [scale, 0, x, 0, scale, y, 0, 0, 1]);
  }
  const colors = fill.gradientStops!.map((s) => skiaColor(ck, s.color));
  const positions = fill.gradientStops!.map((s) => s.position);
  if (isRadial(fill)) {
    return ck.Shader.MakeRadialGradient([0.5, 0.5], 0.5, colors, positions, ck.TileMode.Clamp, [w, 0, 0, 0, h, 0, 0, 0, 1]);
  }
  if (fill.paintType === "GRADIENT_ANGULAR") {
    return ck.Shader.MakeSweepGradient(w / 2, h / 2, colors, positions, ck.TileMode.Clamp);
  }
  const [x1, y1, x2, y2] = linearGradientLine(w, h, fill.gradientTransform);
  return ck.Shader.MakeLinearGradient([x1, y1], [x2, y2], colors, positions, ck.TileMode.Clamp);
}

/** Calls `draw` with each visible paint of the layer, from the bottom to the top. */
function forEachSkiaFill(scene: SkiaScene, fills: Paint[], w: number, h: number, draw: (paint: SkiaPaint) => void) {
  const { ck } = scene;
  for (const fill of visiblePaints(fills)) {
    const paint = new ck.Paint();
    paint.setAntiAlias(true);
    paint.setStyle(ck.PaintStyle.Fill);
    if (isSolid(fill)) {
      paint.setColor(skiaColor(ck, fill.color!, fill.opacity));
      draw(paint);
    } else {
      const shader = skiaShader(scene, fill, w, h);
      if (shader) {
        paint.setShader(shader);
        paint.setAlphaf(fill.opacity);
        draw(paint);
        shader.delete();
      }
    }
    paint.delete();
  }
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

function paintNodeSkia(scene: SkiaScene, node: FigNode, isRoot: boolean) {
  const { ck, canvas, visibleSet, optimisticRect } = scene;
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
  // The paints and the children blend among themselves before the layer blends with what is below.
  const layered = node.nodeType !== "TEXT" && (node.opacity < 0.999 || !!figmaBlendMode(node.blendMode));
  if (layered) {
    const group = new ck.Paint();
    group.setAlphaf(node.opacity);
    group.setBlendMode(mapSkiaBlendMode(ck, node.blendMode));
    canvas.saveLayer(group);
    group.delete();
  }

  const paths = layerPaths(node, w, h)?.flatMap((outline) => {
    const path = ck.Path.MakeFromSVGString(outline.data);
    path?.setFillType(outline.windingRule === "evenodd" ? ck.FillType.EvenOdd : ck.FillType.Winding);
    return path ? [{ outline, path }] : [];
  });
  const rrect = makeSkiaRRect(ck, w, h, node);
  const fillShape = (paint: SkiaPaint) => {
    if (!paths) canvas.drawRRect(rrect, paint);
    else for (const { outline, path } of paths) if (!outline.isStroke) canvas.drawPath(path, paint);
  };

  // Drop Shadows
  for (const ef of node.effects) {
    if (ef.visible && ef.effectType === "DROP_SHADOW" && ef.color) {
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setColor(
        skiaColor(ck, ef.color)
      );
      const mf =
        ef.radius > 0
          ? ck.MaskFilter.MakeBlur(ck.BlurStyle.Normal, ef.radius * 0.5, true)
          : null;
      if (mf) sp.setMaskFilter(mf);
      canvas.save();
      canvas.translate(ef.offsetX, ef.offsetY);
      fillShape(sp);
      canvas.restore();
      mf?.delete();
      sp.delete();
    }
  }

  // Geometry Painting
  const strokeColor = flattenSolids(node.strokes);
  if (node.nodeType === "LINE") {
    const sp = new ck.Paint();
    sp.setAntiAlias(true);
    sp.setStyle(ck.PaintStyle.Stroke);
    sp.setStrokeWidth(Math.max(node.strokeWeight, 2));
    sp.setStrokeCap(ck.StrokeCap.Round);
    sp.setColor(skiaColor(ck, strokeColor ?? flattenSolids(node.fills) ?? NEUTRAL));
    canvas.drawLine(0, h / 2, w, h / 2, sp);
    sp.delete();
  } else if (paths) {
    forEachSkiaFill(scene, node.fills, w, h, fillShape);
    for (const { outline, path } of paths) {
      if (!outline.isStroke && !strokeColor) continue;
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setStyle(ck.PaintStyle.Stroke);
      sp.setStrokeWidth(Math.max(node.strokeWeight, 1.5));
      const cap = strokeCap(outline), join = strokeJoin(outline);
      sp.setStrokeCap(cap === "round" ? ck.StrokeCap.Round : cap === "square" ? ck.StrokeCap.Square : ck.StrokeCap.Butt);
      sp.setStrokeJoin(join === "round" ? ck.StrokeJoin.Round : join === "bevel" ? ck.StrokeJoin.Bevel : ck.StrokeJoin.Miter);
      sp.setColor(skiaColor(ck, strokeColor ?? NEUTRAL));
      canvas.drawPath(path, sp);
      sp.delete();
    }
    paths.forEach(({ path }) => path.delete());
  } else if (node.nodeType !== "TEXT") {
    const blur = node.effects.find((e) => e.visible && e.effectType === "LAYER_BLUR");
    const mf = blur && blur.radius > 0 ? ck.MaskFilter.MakeBlur(ck.BlurStyle.Normal, blur.radius * 0.5, true) : null;
    forEachSkiaFill(scene, node.fills, w, h, (paint) => {
      if (mf) paint.setMaskFilter(mf);
      fillShape(paint);
    });
    mf?.delete();

    // Stroke or Purple Dashed Component Set Border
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
    } else if (strokeColor && node.strokeWeight > 0) {
      const sp = new ck.Paint();
      sp.setAntiAlias(true);
      sp.setStyle(ck.PaintStyle.Stroke);
      sp.setStrokeWidth(Math.max(node.strokeWeight, 1));
      sp.setColor(skiaColor(ck, strokeColor));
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
      paintNodeSkia(scene, child, false);
    }
    if (!split) return;
    const keepInsideMask = new ck.Paint();
    keepInsideMask.setBlendMode(ck.BlendMode.DstIn);
    canvas.saveLayer();
    paintChildren(split.above);
    canvas.saveLayer(keepInsideMask);
    paintNodeSkia(scene, split.mask, false);
    canvas.restore();
    canvas.restore();
    keepInsideMask.delete();
  };
  paintChildren(node.children);

  if (layered) canvas.restore();
  canvas.restore();
}

/** Area of a layer in the pixels of the canvas: left, top, right and bottom. */
type PixelBox = [number, number, number, number];

function pixelBox({ a, b, c, d, e, f }: DOMMatrix, w: number, h: number): PixelBox {
  const xs = [e, e + a * w, e + c * h, e + a * w + c * h];
  const ys = [f, f + b * w, f + d * h, f + b * w + d * h];
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

// Shadow offsets use local axes. Expand the painted area before transforming
// it, leaving the origin inherited by the children unchanged.
function layerPaintBounds(box: NodeBounds, matrix?: DOMMatrix): NodeBounds {
  const { node, width, height } = box;
  const stroke = node.strokeWeight || 0;
  if (!matrix && !stroke && !node.effects.length) return box;
  let x = -stroke, y = -stroke, right = width + stroke, bottom = height + stroke;
  for (const effect of node.effects) {
    const shadow = effect.effectType === "DROP_SHADOW";
    if (!effect.visible || (!shadow && effect.effectType !== "LAYER_BLUR")) continue;
    const pad = 3 * effect.radius + Math.abs(effect.spread || 0);
    const dx = shadow ? effect.offsetX : 0, dy = shadow ? effect.offsetY : 0;
    x = Math.min(x, dx - pad);
    y = Math.min(y, dy - pad);
    right = Math.max(right, width + dx + pad);
    bottom = Math.max(bottom, height + dy + pad);
  }
  if (matrix) {
    const origin = x || y ? matrix.translate(x, y) : matrix;
    [x, y, right, bottom] = pixelBox(origin, right - x, bottom - y);
  } else {
    x += box.x;
    y += box.y;
    right += box.x;
    bottom += box.y;
  }
  return { ...box, x, y, right, bottom, width: right - x, height: bottom - y };
}

// The editor's boxes are upright. Culling needs the painted extent of each
// layer, including rotations inherited from containers outside the tile.
function paintBounds(nodes: NodeBounds[]): NodeBounds[] {
  if (!nodes.some(({ node }) => node.rotation || node.strokeWeight || node.effects.length)) return nodes;
  const transforms: (DOMMatrix | undefined)[] = [];
  return nodes.map((box) => {
    const { node, depth, width, height } = box;
    const parent = transforms[depth - 1];
    const rotation = node.rotation && Math.abs(node.rotation) > 0.01 ? node.rotation : 0;
    const mirror = mirrorTransform(node, width, height);
    if (!parent && !rotation && !mirror) {
      transforms[depth] = undefined;
      return layerPaintBounds(box);
    }
    const matrix = parent ? parent.translate(node.x, node.y) : new DOMMatrix().translateSelf(box.x, box.y);
    if (rotation) {
      const cx = depth ? 0 : width / 2, cy = depth ? 0 : height / 2;
      matrix.translateSelf(cx, cy).rotateSelf(rotation).translateSelf(-cx, -cy);
    }
    if (mirror) matrix.translateSelf(mirror[2], mirror[3]).scaleSelf(mirror[0], mirror[1]);
    transforms[depth] = matrix;
    return layerPaintBounds(box, matrix);
  });
}

const overlaps = (a: PixelBox, b: PixelBox) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];

function paintNodeOverlay2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  isRoot: boolean,
  visibleSet: Set<string>,
  optimisticRect: OptimisticRect | null,
  editingTextNodeId: string | null,
  imageCache: Map<string, HTMLImageElement>,
  drawFallbackShapes: boolean,
  drawnTexts: PixelBox[]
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

  const paintsText = (node.nodeType === "TEXT" && !!node.text && editingTextNodeId !== node.id)
    || (node.nodeType === "INSTANCE" && node.children.length === 0);
  if (node.nodeType !== "TEXT") {
    // Fallback shape drawing if WebGL2 Skia was unavailable
    if (drawFallbackShapes) drawShape2D(ctx, node, w, h, imageCache);
    else if (drawnTexts.length && !figmaBlendMode(node.blendMode) && visiblePaints(node.fills).length) {
      // The shape is in the Skia layer, below this one, so a text that it covers would still show.
      const box = pixelBox(ctx.getTransform(), w, h);
      if (drawnTexts.some((text) => overlaps(text, box))) {
        ctx.save();
        ctx.globalCompositeOperation = "destination-out";
        paintFills2D(ctx, node, w, h, imageCache);
        ctx.restore();
      }
    }
  }
  if (paintsText) drawnTexts.push(pixelBox(ctx.getTransform(), w, h));

  // Crisp OS-Native Typography (TEXT nodes)
  if (node.nodeType === "TEXT" && editingTextNodeId !== node.id) {
    drawText2D(ctx, node, w, h, imageCache);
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
      drawFallbackShapes || inMask,
      drawnTexts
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

/** Style of a paint for a shape or a text, or `null` when the canvas has no style for it. */
function canvasStyle(
  ctx: CanvasRenderingContext2D,
  paint: Paint,
  w: number,
  h: number,
  images?: ReadonlyMap<string, HTMLImageElement>
): string | CanvasGradient | CanvasPattern | null {
  if (isSolid(paint)) return rgbaToCss(paint.color!, paint.opacity);
  if (paint.paintType === "IMAGE") {
    const img = images?.get(paint.imageHash!);
    if (!img?.complete || !img.naturalWidth) return null;
    const pattern = ctx.createPattern(img, paint.imageScaleMode === "TILE" ? "repeat" : "no-repeat");
    if (pattern && paint.imageScaleMode !== "TILE") {
      const [x, y, width] = imageDrawRect(img.naturalWidth, img.naturalHeight, w, h, paint.imageScaleMode);
      const scale = width / img.naturalWidth;
      pattern.setTransform(new DOMMatrix([scale, 0, 0, scale, x, y]));
    }
    return pattern;
  }
  const gradient = isRadial(paint)
    ? ctx.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, Math.max(w, h) / 2)
    : paint.paintType === "GRADIENT_ANGULAR"
      ? ctx.createConicGradient(0, w / 2, h / 2)
      : ctx.createLinearGradient(...linearGradientLine(w, h, paint.gradientTransform));
  for (const s of paint.gradientStops!) gradient.addColorStop(s.position, rgbaToCss(s.color, paint.opacity));
  return gradient;
}

export function drawText2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  width: number,
  height: number,
  images?: ReadonlyMap<string, HTMLImageElement>
) {
  const ts = node.text;
  if (!ts) return;
  const paints = visiblePaints(node.fills);
  const flat = paints.every(isSolid) ? flattenSolids(paints) : null;
  const styles = flat ? [rgbaToCss(flat)]
    : paints.length ? paints.map((paint) => canvasStyle(ctx, paint, width, height, images)).filter((style) => style !== null)
      : ["#F1F5F9"];
  ctx.textBaseline = "alphabetic";
  ctx.textAlign = "left";
  const measure = (text: string, font: string) => {
    ctx.font = font;
    return ctx.measureText(text).width;
  };
  savedTextLayout(ts, width, measure).forEach((line, row) => {
    const space = width - line.width;
    let x = ts.textAlign === "CENTER" ? space / 2 : ts.textAlign === "RIGHT" ? space : 0;
    for (const run of line.runs) {
      const font = cssFont(ts, run.style);
      const spacing = ts.letterSpacingRatio == null ? ts.letterSpacing ?? 0 : ts.letterSpacingRatio * (run.style?.fontSize ?? ts.fontSize);
      ctx.direction = run.rtl ? "rtl" : "ltr";
      const draw = (text: string, at: number) => {
        for (const style of run.style?.color ? [rgbaToCss(run.style.color)] : styles) {
          ctx.fillStyle = style;
          ctx.fillText(text, at, textBaseline(ts, row));
        }
      };
      ctx.font = font;
      if ("letterSpacing" in ctx) {
        ctx.letterSpacing = spacing + "px";
        draw(run.text, x);
      } else if (!spacing || run.rtl) draw(run.text, x);
      else {
        // The canvas of the macOS webview has no letter spacing.
        let before = "";
        for (const char of run.text) {
          draw(char, x + measure(before, font) + spacing * Array.from(before).length);
          before += char;
        }
      }
      x += run.width;
    }
  });
}

/** Fills the outline of a layer with each of its paints, from the bottom to the top. */
function paintFills2D(
  ctx: CanvasRenderingContext2D,
  node: FigNode,
  w: number,
  h: number,
  images?: ReadonlyMap<string, HTMLImageElement>
) {
  type Outline = [] | [Path2D, CanvasFillRule];
  const paths = layerPaths(node, w, h)?.filter((path) => !path.isStroke)
    .map((path): Outline => [new Path2D(path.data), path.windingRule === "evenodd" ? "evenodd" : "nonzero"]);
  const onEach = (apply: (outline: Outline) => void) => {
    if (paths) return paths.forEach(apply);
    traceRoundedPath2D(ctx, w, h, node);
    apply([]);
  };
  const inside = (draw: () => void) => onEach((outline) => {
    ctx.save();
    if (outline.length) ctx.clip(...outline);
    else ctx.clip();
    draw();
    ctx.restore();
  });
  for (const paint of visiblePaints(node.fills)) {
    if (paint.paintType === "IMAGE" && paint.imageScaleMode !== "TILE") {
      const img = images?.get(paint.imageHash!);
      if (!img?.complete || !img.naturalWidth) continue;
      inside(() => {
        ctx.globalAlpha *= paint.opacity;
        ctx.drawImage(img, ...imageDrawRect(img.naturalWidth, img.naturalHeight, w, h, paint.imageScaleMode));
      });
      continue;
    }
    if (isRadial(paint)) {
      inside(() => {
        // The gradient is a circle in a square of size 1, stretched to the box of the layer.
        ctx.scale(w, h);
        ctx.fillStyle = canvasStyle(ctx, paint, 1, 1)!;
        ctx.fillRect(0, 0, 1, 1);
      });
      continue;
    }
    const style = canvasStyle(ctx, paint, w, h, images);
    if (!style) continue;
    ctx.save();
    if (paint.paintType === "IMAGE") ctx.globalAlpha *= paint.opacity;
    ctx.fillStyle = style;
    onEach((outline) => (outline.length ? ctx.fill(...outline) : ctx.fill()));
    ctx.restore();
  }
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
  h: number,
  images?: ReadonlyMap<string, HTMLImageElement>
) {
  ctx.globalCompositeOperation = figmaBlendMode(node.blendMode) ?? "source-over";
  const strokeColor = flattenSolids(node.strokes);
  if (node.nodeType === "LINE") {
    ctx.strokeStyle = rgbaToCss(strokeColor ?? flattenSolids(node.fills) ?? NEUTRAL);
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
    paintFills2D(ctx, node, w, h, images);
    for (const vp of paths) {
      if (!vp.isStroke && !strokeColor) continue;
      ctx.strokeStyle = rgbaToCss(strokeColor ?? flattenSolids(node.fills) ?? NEUTRAL);
      ctx.lineWidth = Math.max(node.strokeWeight, 1.5);
      ctx.lineCap = strokeCap(vp);
      ctx.lineJoin = strokeJoin(vp);
      ctx.stroke(new Path2D(vp.data));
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
  paintFills2D(ctx, node, w, h, images);

  if (!node.isComponentSet && !(strokeColor && node.strokeWeight > 0)) return;
  traceRoundedPath2D(ctx, w, h, node);
  if (node.isComponentSet) {
    ctx.save();
    ctx.setLineDash([6, 4]);
    ctx.strokeStyle = "rgba(151, 71, 255, 0.9)";
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();
  } else {
    ctx.strokeStyle = rgbaToCss(strokeColor!);
    ctx.lineWidth = Math.max(node.strokeWeight, 1);
    ctx.stroke();
  }
}
