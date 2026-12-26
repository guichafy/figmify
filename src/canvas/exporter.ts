import type { FigNode, Paint, RgbaColor } from "../types";
import { embedImages } from "../lib/figImages";
import { fontStack, italicText, layoutText, measureInBrowser, type MeasureText } from "../lib/textLayout";
import { drawShape2D, drawText2D, paintChildren2D, traceRoundedPath2D } from "./SkiaCanvasRenderer";
import { figmaBlendMode, flattenSolids, isSolid, layerPaths, linearGradientLine, mirrorTransform, splitAtMask, strokeCap, strokeJoin, textBaseline, visiblePaints } from "../lib/figmaGeometry";

function rgbaToCss(c: RgbaColor, opacity = 1): string {
  const r = Math.round(c.r * 255);
  const g = Math.round(c.g * 255);
  const b = Math.round(c.b * 255);
  const a = +(c.a * opacity).toFixed(3);
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

function escapeXml(str: string): string {
  return str
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Box around a layer in the coordinates of its parent, including its rotation around the top left corner. */
export function layerBounds(node: FigNode): [x: number, y: number, width: number, height: number] {
  const angle = ((node.rotation ?? 0) * Math.PI) / 180;
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  const xs = [0, node.width * cos, -node.height * sin, node.width * cos - node.height * sin];
  const ys = [0, node.width * sin, node.height * cos, node.width * sin + node.height * cos];
  const [left, top] = [Math.floor(node.x + Math.min(...xs)), Math.floor(node.y + Math.min(...ys))];
  return [left, top, Math.ceil(node.x + Math.max(...xs)) - left, Math.ceil(node.y + Math.max(...ys)) - top];
}

/**
 * Export any Figma node subtree to clean standalone SVG with `<defs>` deduplication
 * for gradients, clips, vector paths, rounded rects, ellipses, lines, images, and text.
 */
export function exportNodeToSvg(
  root: FigNode,
  images?: Record<string, string>,
  measure: MeasureText = measureInBrowser
): string {
  const defs: string[] = [];
  const defsMap = new Map<string, string>();
  let defSeq = 1;

  const registerGradient = (
    p: NonNullable<FigNode["fills"]>[number],
    w: number,
    h: number
  ): string | null => {
    if (!p.gradientStops || p.gradientStops.length < 2) return null;
    const key = JSON.stringify([p.paintType, p.gradientTransform, w, h, p.opacity, p.gradientStops]);
    const existing = defsMap.get(key);
    if (existing) return existing;

    const id = `figmify-grad-${defSeq++}`;
    const stopsXml = p.gradientStops
      .map(
        (s) =>
          `<stop offset="${(s.position * 100).toFixed(1)}%" stop-color="${rgbaToCss(
            s.color,
            p.opacity
          )}" />`
      )
      .join("");
    if (p.paintType === "GRADIENT_RADIAL" || p.paintType === "GRADIENT_DIAMOND") {
      defs.push(`<radialGradient id="${id}" cx="50%" cy="50%" r="50%">${stopsXml}</radialGradient>`);
    } else {
      const [x1, y1, x2, y2] = linearGradientLine(w, h, p.gradientTransform);
      defs.push(
        `<linearGradient id="${id}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" gradientUnits="userSpaceOnUse">${stopsXml}</linearGradient>`
      );
    }
    defsMap.set(key, id);
    return id;
  };

  const renderChildren = (children: FigNode[]): string => {
    const split = splitAtMask(children);
    const below = (split?.below ?? children).map((c) => renderNode(c, false)).join("");
    if (!split) return below;
    const id = `figmify-mask-${defSeq++}`;
    const [x, y, w, h] = layerBounds(split.mask);
    // Figma masks use the transparency of the layer. SVG would use its brightness.
    defs.push(
      `<mask id="${id}" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="${x}" y="${y}" width="${w}" height="${h}">${renderNode(split.mask, false)}</mask>`
    );
    return `${below}<g mask="url(#${id})">${renderChildren(split.above)}</g>`;
  };

  const renderNode = (node: FigNode, isRoot: boolean): string => {
    if (!node.visible) return "";
    const x = isRoot ? 0 : node.x;
    const y = isRoot ? 0 : node.y;
    const w = Math.max(node.width, 1);
    const h = Math.max(node.height, 1);

    const transforms: string[] = [];
    if (x !== 0 || y !== 0) transforms.push(`translate(${x} ${y})`);
    if (node.rotation && Math.abs(node.rotation) > 0.01) {
      transforms.push(isRoot ? `rotate(${node.rotation} ${w / 2} ${h / 2})` : `rotate(${node.rotation})`);
    }
    const mirror = mirrorTransform(node, w, h);
    if (mirror) transforms.push(`translate(${mirror[2]} ${mirror[3]}) scale(${mirror[0]} ${mirror[1]})`);
    const tfAttr = transforms.length ? ` transform="${transforms.join(" ")}"` : "";
    const blend = figmaBlendMode(node.blendMode);
    const blendAttr = blend ? ` style="mix-blend-mode:${blend}"` : "";
    const opAttr = node.opacity < 0.999 ? ` opacity="${node.opacity.toFixed(3)}"` : "";

    const strokeColor = flattenSolids(node.strokes);
    const fillOf = (paint: Paint): string | null => {
      if (isSolid(paint)) return rgbaToCss(paint.color!, paint.opacity);
      if (paint.paintType !== "IMAGE") return `url(#${registerGradient(paint, w, h)})`;
      const url = images?.[paint.imageHash!];
      if (!url) return null;
      // A pattern follows the actual shape, including ellipse avatars and rounded corners.
      const id = `figmify-image-${defSeq++}`;
      const fit = paint.imageScaleMode === "FIT" ? "meet" : "slice";
      defs.push(
        `<pattern id="${id}" patternUnits="userSpaceOnUse" width="${w}" height="${h}">` +
        `<image href="${escapeXml(url)}" width="${w}" height="${h}" opacity="${paint.opacity}" preserveAspectRatio="xMidYMid ${fit}" />` +
        `</pattern>`
      );
      return `url(#${id})`;
    };
    // SVG has one fill for each element, so a layer repeats its shape for each paint.
    const paints = visiblePaints(node.fills);
    const text = node.nodeType === "TEXT" && paints.every(isSolid) ? flattenSolids(paints) : null;
    const fills = text ? [rgbaToCss(text)] : paints.map(fillOf).filter((fill): fill is string => !!fill);

    const strokeAttr =
      strokeColor && node.strokeWeight > 0
        ? ` stroke="${rgbaToCss(strokeColor)}" stroke-width="${Math.max(
            node.strokeWeight,
            1
          )}"`
        : "";

    // The stroke goes over all the fills.
    const shape = (element: (fill: string, stroke: string) => string, onlyStroke = false) => {
      const layers = onlyStroke || !fills.length ? ["none"] : fills;
      return layers.map((fill, i) => element(fill, i === layers.length - 1 ? strokeAttr : "")).join("");
    };
    const paths = layerPaths(node, w, h);
    let body = "";
    if (node.nodeType === "LINE") {
      const col =
        strokeColor
          ? rgbaToCss(strokeColor)
          : fills.at(-1) ?? "#94A3B8";
      body += `<line x1="0" y1="${h / 2}" x2="${w}" y2="${h / 2}" stroke="${col}" stroke-width="${Math.max(
        node.strokeWeight,
        2
      )}" stroke-linecap="round" />`;
    } else if (paths) {
      for (const vp of paths) {
        const lineStyle = strokeAttr ? ` stroke-linecap="${strokeCap(vp)}" stroke-linejoin="${strokeJoin(vp)}"` : "";
        body += shape((fill, stroke) =>
          `<path d="${escapeXml(vp.data)}" fill-rule="${vp.windingRule}" fill="${fill}"${stroke}${stroke && lineStyle} />`, vp.isStroke);
      }
    } else if (node.nodeType === "TEXT" && node.text) {
      const ts = node.text;
      const anchor =
        ts.textAlign === "CENTER" ? "middle" : ts.textAlign === "RIGHT" ? "end" : "start";
      const tx = anchor === "middle" ? w / 2 : anchor === "end" ? w : 0;
      const lines = layoutText(ts, w, measure);
      const spacing = ts.letterSpacing ? ` letter-spacing="${ts.letterSpacing}"` : "";
      body += (fills.length ? fills : ["#F1F5F9"]).map((textFill) => {
        const tspans = lines.map((line, i) => {
          if (line.native) {
            let x = anchor === "middle" ? (w - line.width) / 2 : anchor === "end" ? w - line.width : 0;
            return line.runs.map(({ text, width, style, rtl }) => {
              const left = x;
              x += width;
              const family = fontStack(style?.fontFamily ?? ts.fontFamily);
              const fill = style?.color ? rgbaToCss(style.color) : textFill;
              const size = style?.fontSize ?? ts.fontSize;
              const spacing = ts.letterSpacingRatio == null ? ts.letterSpacing ?? 0 : ts.letterSpacingRatio * size;
              return `<tspan x="${left}" y="${textBaseline(ts, i)}" text-anchor="${rtl ? "end" : "start"}" direction="${rtl ? "rtl" : "ltr"}" unicode-bidi="isolate" xml:space="preserve" fill="${fill}" font-family="${escapeXml(family)}" font-size="${size}" font-style="${italicText(ts, style) ? "italic" : "normal"}" font-weight="${style?.fontWeight ?? ts.fontWeight}" letter-spacing="${spacing}">${escapeXml(text)}</tspan>`;
            }).join("");
          }
          const content = line.runs.map(({ text, style }) => {
            if (!style) return escapeXml(text);
            const fill = style.color ? rgbaToCss(style.color) : textFill;
            return `<tspan fill="${fill}" font-family="${escapeXml(fontStack(style.fontFamily ?? ts.fontFamily))}" font-size="${style.fontSize ?? ts.fontSize}" font-weight="${style.fontWeight ?? ts.fontWeight}">${escapeXml(text)}</tspan>`;
          }).join("");
          return `<tspan x="${tx}" y="${textBaseline(ts, i)}">${content}</tspan>`;
        }).join("");
        return `<text fill="${textFill}" font-family="${escapeXml(fontStack(ts.fontFamily))}" font-size="${ts.fontSize}" font-weight="${ts.fontWeight}"${spacing} text-anchor="${anchor}">${tspans}</text>`;
      }).join("");
    } else if (node.nodeType === "ELLIPSE") {
      body += shape((fill, stroke) => `<ellipse cx="${w / 2}" cy="${h / 2}" rx="${w / 2}" ry="${h / 2}" fill="${fill}"${stroke} />`);
    } else {
      const rx = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
      body += shape((fill, stroke) => `<rect width="${w}" height="${h}" rx="${rx}" fill="${fill}"${stroke} />`);
      if (node.nodeType === "INSTANCE" && node.children.length === 0) {
        const vals = Object.values(node.instanceRef?.overrides ?? {}).filter(
          (v): v is string => typeof v === "string"
        );
        const label = vals[0];
        if (label) body += `<text x="${w / 2}" y="${h / 2 + 4}" fill="#F8FAFC" font-family="Inter, sans-serif" font-size="12" font-weight="600" text-anchor="middle">${escapeXml(
          label
        )}</text>`;
      }
    }

    let clipAttr = "";
    if (node.clipsContent && node.children.length > 0) {
      const clipId = `figmify-clip-${defSeq++}`;
      const rx = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
      defs.push(`<clipPath id="${clipId}"><rect width="${w}" height="${h}" rx="${rx}" /></clipPath>`);
      clipAttr = ` clip-path="url(#${clipId})"`;
    }

    const childrenXml = renderChildren(node.children);
    const wrappedChildren = childrenXml
      ? clipAttr
        ? `<g${clipAttr}>${childrenXml}</g>`
        : childrenXml
      : "";

    return `<g data-id="${escapeXml(node.id)}" data-name="${escapeXml(
      node.name
    )}"${tfAttr}${opAttr}${blendAttr}>${body}${wrappedChildren}</g>`;
  };

  const w = Math.max(Math.round(root.width), 1);
  const h = Math.max(Math.round(root.height), 1);
  const content = renderNode(root, true);
  const defsBlock = defs.length > 0 ? `<defs>${defs.join("")}</defs>` : "";
  return `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">\n${defsBlock}${content}\n</svg>`;
}

/**
 * Render any node subtree to a HiDPI offscreen Canvas and return base64 PNG or JPEG bytes
 * (`@1x`, `@2x`, `@3x` export or `400x240` `.fig` thumbnail.png).
 */
export async function renderNodeToDataUrl(
  root: FigNode,
  images?: Record<string, string>,
  scale = 2,
  format: "image/png" | "image/jpeg" = "image/png",
  fixedBounds?: { width: number; height: number }
): Promise<{ dataUrl: string; base64: string; pixelWidth: number; pixelHeight: number }> {
  const srcW = Math.max(root.width, 16);
  const srcH = Math.max(root.height, 16);

  const outW = fixedBounds ? fixedBounds.width : Math.round(srcW * scale);
  const outH = fixedBounds ? fixedBounds.height : Math.round(srcH * scale);

  const canvas = document.createElement("canvas");
  canvas.width = outW;
  canvas.height = outH;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("2D export context unavailable");
  }

  // Preload referenced images
  const imgMap = new Map<string, HTMLImageElement>();
  if (images) {
    // Embedded, because the browser does not read back a canvas with a picture from another address.
    await Promise.all(
      Object.entries(await embedImages(root, images)).map(
        ([hash, uri]) =>
          new Promise<void>((resolve) => {
            const img = new Image();
            img.onload = () => {
              imgMap.set(hash, img);
              resolve();
            };
            img.onerror = () => resolve();
            img.src = uri;
          })
      )
    );
  }

  if (format === "image/jpeg" || fixedBounds) {
    ctx.fillStyle = "#0F111A";
    ctx.fillRect(0, 0, outW, outH);
  }

  if (fixedBounds) {
    const fitScale = Math.min((outW - 24) / srcW, (outH - 24) / srcH);
    const ox = (outW - srcW * fitScale) / 2;
    const oy = (outH - srcH * fitScale) / 2;
    ctx.translate(ox, oy);
    ctx.scale(fitScale, fitScale);
  } else {
    ctx.scale(scale, scale);
  }

  const paintExportRecursive = (ctx: CanvasRenderingContext2D, node: FigNode, isRoot: boolean) => {
    if (!node.visible) return;
    const x = isRoot ? 0 : node.x;
    const y = isRoot ? 0 : node.y;
    const w = Math.max(node.width, 1);
    const h = Math.max(node.height, 1);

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

    if (node.nodeType !== "TEXT") {
      drawShape2D(ctx, node, w, h, imgMap);
    } else {
      drawText2D(ctx, node, w, h, imgMap);
    }

    if (node.nodeType === "INSTANCE" && node.children.length === 0) {
      const vals = Object.values(node.instanceRef?.overrides ?? {}).filter(
        (v): v is string => typeof v === "string"
      );
      ctx.textBaseline = "middle";
      ctx.textAlign = "center";
      ctx.fillStyle = "#F8FAFC";
      ctx.font = "600 12px Inter, -apple-system, sans-serif";
      if (vals[0]) ctx.fillText(vals[0], w / 2, h / 2, w - 16);
    }

    if (node.clipsContent && node.nodeType !== "TEXT") {
      traceRoundedPath2D(ctx, w, h, node);
      ctx.clip();
    }
    paintChildren2D(ctx, node.children, (target, child) => paintExportRecursive(target, child, false));
    ctx.restore();
  };

  paintExportRecursive(ctx, root, true);

  const dataUrl = canvas.toDataURL(format, 0.94);
  const base64 = dataUrl.split(",")[1] ?? "";
  return { dataUrl, base64, pixelWidth: outW, pixelHeight: outH };
}
