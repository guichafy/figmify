import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { DomSvgRenderer } from "../canvas/DomSvgRenderer";
import type { FigNode, VisualComparison } from "../types";

export type VisualCapture = {
  image: string;
  comparison?: VisualComparison;
  warning?: string;
};

export type VisualReference = ReturnType<typeof makeReference>;

export function selectionSize(node: FigNode | null) {
  if (!node?.visible) return null;
  const w = Math.round(node.width), h = Math.round(node.height);
  return w > 0 && h > 0 && w <= 3840 && h <= 2160 ? [w, h] : null;
}

// Reuse the Canvas painter, without the editor, zoom, selection outlines or
// optimistic transforms. Only this static fragment goes to the offline renderer.
export function makeReference(docId: string, node: FigNode, images?: Record<string, string>) {
  const [width, height] = selectionSize(node) ?? [0, 0];
  if (!width) throw new Error("Selecione uma camada visível de até 3840 × 2160 px.");
  const assets = Object.fromEntries(Object.entries(images ?? {}).filter(([, src]) =>
    /^data:image\/(png|jpe?g|webp|gif);base64,/i.test(src)));
  const host = document.createElement("div");
  // Match the offline document when resolving inherited styles. Switching the
  // editor theme must not change the Canvas markup used for comparison.
  host.style.cssText = "position:fixed;top:0;left:0;visibility:hidden;pointer-events:none;contain:strict;color:#191e29";
  host.style.width = width + "px";
  host.style.height = height + "px";
  document.body.appendChild(host);
  const root = createRoot(host);
  try {
    flushSync(() => root.render(
      <DomSvgRenderer rootFrame={node} images={assets} zoom={1} pan={{ x: 0, y: 0 }}
        optimisticRect={null} editingTextNodeId={null} />,
    ));
    // Materialize class-only styles (notably the fallback instance labels).
    // Inline paints, gradients and transforms are already produced by the Canvas.
    for (const el of host.querySelectorAll<HTMLElement>("[class]")) {
      const computed = getComputedStyle(el);
      for (const prop of ["display", "position", "overflow", "flex-direction", "justify-content",
        "text-overflow", "white-space", "text-align", "padding", "margin", "font-size",
        "font-weight", "line-height", "color"]) {
        if (!el.style.getPropertyValue(prop)) el.style.setProperty(prop, computed.getPropertyValue(prop));
      }
      if (el.classList.contains("w-full")) el.style.width = "100%";
      if (el.classList.contains("h-full")) el.style.height = "100%";
    }
    const nodes = new Map<string, FigNode>();
    function visit(layer: FigNode) {
      if (!layer.visible) return;
      nodes.set(layer.id, layer);
      layer.children.forEach(visit);
    }
    visit(node);
    const origin = host.getBoundingClientRect();
    const layers = [];
    let rootStyle = "";
    for (const el of host.querySelectorAll<HTMLElement>("[data-fig-layer]")) {
      const id = el.dataset.figLayer!;
      const layer = nodes.get(id);
      if (!layer) continue;
      // Do not send asset URLs or embedded images as agent context.
      const style = [el, ...Array.from(el.children).filter((child) =>
        child.tagName === "DIV" && !child.hasAttribute("data-fig-layer"))]
        .map((child) => child.getAttribute("style") ?? "")
        .filter((style) => !/url\s*\(/i.test(style)).join(" ").slice(0, 1000);
      if (layer === node) {
        rootStyle = style;
        continue;
      }
      if (layers.length === 256) break;
      const rect = el.getBoundingClientRect();
      layers.push({ id, name: layer.name.slice(0, 240), style, x: rect.left - origin.left,
        y: rect.top - origin.top, width: rect.width, height: rect.height });
    }
    const html = `<style>
      *{box-sizing:border-box}html,body{margin:0;width:100%;height:100%;overflow:hidden;background:white;color:#191e29;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,sans-serif;-webkit-font-smoothing:antialiased}
      svg{display:block}body>div{position:absolute;left:0;top:0;will-change:transform}
    </style>${host.innerHTML}`;
    return { docId, nodeId: node.id, width, height, html, layers, rootStyle, truncated: nodes.size > layers.length + 1 };
  } finally {
    root.unmount();
    host.remove();
  }
}

const number = (v: number) => v.toLocaleString("pt-BR", { maximumFractionDigits: 3 });
export function visualChange({ initial, final }: VisualComparison) {
  return (initial ? number(initial.pctAbove16) + "% → " : "") + number(final.pctAbove16) + "%";
}

export function ComparisonDetails({ comparison }: { comparison: VisualComparison }) {
  const { final: report, checks } = comparison;
  return (
    <details aria-label="Comparação visual com o Figma" className="shrink-0 border-b border-line bg-panel text-xs text-body">
      <summary className="px-4 py-2.5 font-medium text-ink">
        Diferença visual · <span className="tabular-nums">{visualChange(comparison)}</span>
        <span className="ml-2 font-normal text-muted"> · {number(report.above16)} de {number(report.total)} pixels</span>
      </summary>
      <div className="figmify-scroll max-h-40 overflow-auto px-4 pb-3">
        <p className="mb-2 leading-relaxed text-muted">
          Canvas e Chrome em 1× · {report.width} × {report.height} px · Erro médio RGB {number(report.maeRgb)} de 255.
          {" "}A comparação usa o início da página com as animações estabilizadas.
          {" "}Contamos pixels com diferença acima de 16 em qualquer canal. As camadas podem se sobrepor.
        </p>
        {checks > 0 && (
          <p className="mb-2 tabular-nums">
            Medições do agente · {comparison.measurements.map((pct) => number(pct) + "%").join(" → ") || "Sem resultado"}
            {checks > comparison.measurements.length && ` · Sem resultado em ${checks - comparison.measurements.length} de ${checks} consultas`}
          </p>
        )}
        {report.regions.map((r) => (
          <div key={r.id} className="flex items-center gap-3 border-t border-line py-1.5 tabular-nums">
            <span className="min-w-0 flex-1 truncate" title={r.name + " · " + r.id}>{r.name}</span>
            <span className="text-muted">x {number(r.x)} · y {number(r.y)}</span>
            <span>{number(r.above16)} px</span>
            <span className="w-16 text-right">{number(r.pctAbove16)}%</span>
          </div>
        ))}
        {report.regionsTruncated && <p>Mostrando as principais diferenças. A medição total inclui todo o frame.</p>}
      </div>
    </details>
  );
}
