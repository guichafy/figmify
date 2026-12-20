import type { FigNode, RgbaColor } from "../types";
import { drawShape2D, traceRoundedPath2D } from "./SkiaCanvasRenderer";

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

/**
 * Export any Figma node subtree to clean standalone SVG with `<defs>` deduplication
 * for gradients, clips, vector paths, rounded rects, ellipses, lines, images, and text.
 */
export function exportNodeToSvg(
  root: FigNode,
  images?: Record<string, string>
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
    const key = `${p.paintType}:${p.gradientStops
      .map((s) => `${s.position.toFixed(2)}:${rgbaToCss(s.color, p.opacity)}`)
      .join("|")}`;
    const existing = defsMap.get(key);
    if (existing) return existing;

    const id = `ff-grad-${defSeq++}`;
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
      defs.push(
        `<linearGradient id="${id}" x1="0" y1="0" x2="${w}" y2="${h}" gradientUnits="userSpaceOnUse">${stopsXml}</linearGradient>`
      );
    }
    defsMap.set(key, id);
    return id;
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
      transforms.push(`rotate(${node.rotation} ${w / 2} ${h / 2})`);
    }
    const tfAttr = transforms.length ? ` transform="${transforms.join(" ")}"` : "";
    const opAttr = node.opacity < 0.999 ? ` opacity="${node.opacity.toFixed(3)}"` : "";

    const gradPaint = node.fills.find(
      (p) =>
        p.visible &&
        p.paintType.startsWith("GRADIENT_") &&
        (p.gradientStops?.length ?? 0) >= 2
    );
    const solidFill = node.fills.find((p) => p.visible && p.paintType === "SOLID" && p.color);
    const strokePaint = node.strokes.find((p) => p.visible && p.color);
    const imgPaint = node.fills.find((p) => p.visible && p.paintType === "IMAGE" && p.imageHash);

    let fillAttr = "none";
    if (gradPaint) {
      const gid = registerGradient(gradPaint, w, h);
      if (gid) fillAttr = `url(#${gid})`;
    } else if (solidFill?.color) {
      fillAttr = rgbaToCss(solidFill.color, solidFill.opacity);
    }

    const strokeAttr =
      strokePaint?.color && node.strokeWeight > 0
        ? ` stroke="${rgbaToCss(strokePaint.color, strokePaint.opacity)}" stroke-width="${Math.max(
            node.strokeWeight,
            1
          )}"`
        : "";

    let body = "";
    if (node.nodeType === "LINE") {
      const col =
        strokePaint?.color
          ? rgbaToCss(strokePaint.color, strokePaint.opacity)
          : fillAttr !== "none"
            ? fillAttr
            : "#94A3B8";
      body += `<line x1="0" y1="${h / 2}" x2="${w}" y2="${h / 2}" stroke="${col}" stroke-width="${Math.max(
        node.strokeWeight,
        2
      )}" stroke-linecap="round" />`;
    } else if (
      (node.nodeType === "VECTOR" || node.nodeType === "BOOLEAN_OPERATION") &&
      node.vectorPaths &&
      node.vectorPaths.length > 0
    ) {
      for (const vp of node.vectorPaths) {
        body += `<path d="${escapeXml(vp.data)}" fill-rule="${vp.windingRule}" fill="${
          vp.isStroke ? "none" : fillAttr
        }"${strokeAttr} />`;
      }
    } else if (node.nodeType === "TEXT" && node.text) {
      const ts = node.text;
      const anchor =
        ts.textAlign === "CENTER" ? "middle" : ts.textAlign === "RIGHT" ? "end" : "start";
      const tx = anchor === "middle" ? w / 2 : anchor === "end" ? w : 0;
      const lh = ts.lineHeight ?? ts.fontSize * 1.35;
      const lines = ts.characters.split("\n");
      const textFill = fillAttr !== "none" ? fillAttr : "#F1F5F9";
      const tspans = lines
        .map(
          (ln, i) =>
            `<tspan x="${tx}" dy="${i === 0 ? ts.fontSize : lh}">${escapeXml(ln)}</tspan>`
        )
        .join("");
      body += `<text fill="${textFill}" font-family="${escapeXml(
        ts.fontFamily
      )}, sans-serif" font-size="${ts.fontSize}" font-weight="${
        ts.fontWeight
      }" text-anchor="${anchor}">${tspans}</text>`;
    } else if (node.nodeType === "ELLIPSE") {
      body += `<ellipse cx="${w / 2}" cy="${h / 2}" rx="${w / 2}" ry="${h / 2}" fill="${fillAttr}"${strokeAttr} />`;
    } else {
      const rx = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
      body += `<rect width="${w}" height="${h}" rx="${rx}" fill="${fillAttr}"${strokeAttr} />`;
      if (imgPaint?.imageHash && images?.[imgPaint.imageHash]) {
        body += `<image href="${images[imgPaint.imageHash]}" width="${w}" height="${h}" preserveAspectRatio="xMidYMid slice" />`;
      }
      if (node.nodeType === "INSTANCE" && node.children.length === 0) {
        const vals = Object.values(node.instanceRef?.overrides ?? {}).filter(
          (v): v is string => typeof v === "string"
        );
        const label = vals[0] ?? node.name;
        body += `<text x="${w / 2}" y="${h / 2 + 4}" fill="#F8FAFC" font-family="Inter, sans-serif" font-size="12" font-weight="600" text-anchor="middle">${escapeXml(
          label
        )}</text>`;
      }
    }

    let clipAttr = "";
    if (node.clipsContent && node.children.length > 0) {
      const clipId = `ff-clip-${defSeq++}`;
      const rx = Math.min(node.cornerRadius || 0, Math.min(w, h) / 2);
      defs.push(`<clipPath id="${clipId}"><rect width="${w}" height="${h}" rx="${rx}" /></clipPath>`);
      clipAttr = ` clip-path="url(#${clipId})"`;
    }

    const childrenXml = node.children.map((c) => renderNode(c, false)).join("");
    const wrappedChildren = childrenXml
      ? clipAttr
        ? `<g${clipAttr}>${childrenXml}</g>`
        : childrenXml
      : "";

    return `<g data-id="${escapeXml(node.id)}" data-name="${escapeXml(
      node.name
    )}"${tfAttr}${opAttr}>${body}${wrappedChildren}</g>`;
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
    await Promise.all(
      Object.entries(images).map(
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

  const paintExportRecursive = (node: FigNode, isRoot: boolean) => {
    if (!node.visible) return;
    const x = isRoot ? 0 : node.x;
    const y = isRoot ? 0 : node.y;
    const w = Math.max(node.width, 1);
    const h = Math.max(node.height, 1);

    ctx.save();
    ctx.translate(x, y);
    ctx.globalAlpha *= node.opacity;
    if (node.rotation && Math.abs(node.rotation) > 0.01) {
      ctx.translate(w / 2, h / 2);
      ctx.rotate((node.rotation * Math.PI) / 180);
      ctx.translate(-w / 2, -h / 2);
    }

    // Shadows
    for (const ef of node.effects) {
      if (ef.visible && ef.effectType === "DROP_SHADOW" && ef.color) {
        ctx.save();
        ctx.shadowColor = rgbaToCss(ef.color);
        ctx.shadowBlur = ef.radius;
        ctx.shadowOffsetX = ef.offsetX;
        ctx.shadowOffsetY = ef.offsetY;
        traceRoundedPath2D(ctx, w, h, node);
        ctx.fillStyle = "rgba(0,0,0,0.01)";
        ctx.fill();
        ctx.restore();
      }
    }

    if (node.nodeType !== "TEXT") {
      drawShape2D(ctx, node, w, h);
    }

    const imgPaint = node.fills.find((p) => p.visible && p.paintType === "IMAGE" && p.imageHash);
    if (imgPaint?.imageHash) {
      const im = imgMap.get(imgPaint.imageHash);
      if (im) {
        ctx.save();
        traceRoundedPath2D(ctx, w, h, node);
        ctx.clip();
        ctx.drawImage(im, 0, 0, w, h);
        ctx.restore();
      }
    }

    if (node.nodeType === "TEXT" && node.text) {
      const solid = node.fills.find((p) => p.visible && p.paintType === "SOLID" && p.color);
      ctx.fillStyle = solid?.color ? rgbaToCss(solid.color, solid.opacity) : "#F1F5F9";
      const ts = node.text;
      ctx.font = `${ts.fontWeight} ${ts.fontSize}px ${ts.fontFamily}, -apple-system, sans-serif`;
      ctx.textBaseline = "top";
      const align =
        ts.textAlign === "CENTER" ? "center" : ts.textAlign === "RIGHT" ? "right" : "left";
      ctx.textAlign = align;
      const tx = align === "center" ? w / 2 : align === "right" ? w : 0;
      const lh = ts.lineHeight ?? ts.fontSize * 1.35;
      ts.characters.split("\n").forEach((line, i) => ctx.fillText(line, tx, i * lh, w + 4));
    }

    if (node.nodeType === "INSTANCE" && node.children.length === 0) {
      const vals = Object.values(node.instanceRef?.overrides ?? {}).filter(
        (v): v is string => typeof v === "string"
      );
      ctx.textBaseline = "middle";
      ctx.textAlign = "center";
      ctx.fillStyle = "#F8FAFC";
      ctx.font = "600 12px Inter, -apple-system, sans-serif";
      ctx.fillText(vals[0] ?? node.name, w / 2, h / 2, w - 16);
    }

    if (node.clipsContent && node.nodeType !== "TEXT") {
      traceRoundedPath2D(ctx, w, h, node);
      ctx.clip();
    }
    for (const c of node.children) paintExportRecursive(c, false);
    ctx.restore();
  };

  paintExportRecursive(root, true);

  const dataUrl = canvas.toDataURL(format, 0.94);
  const base64 = dataUrl.split(",")[1] ?? "";
  return { dataUrl, base64, pixelWidth: outW, pixelHeight: outH };
}
