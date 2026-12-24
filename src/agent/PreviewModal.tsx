import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Frame, Maximize2, Minus, Plus, X } from "lucide-react";
import { DomSvgRenderer } from "../canvas/DomSvgRenderer";
import type { FigNode, VisualComparison } from "../types";
import { ComparisonDetails } from "./visualReview";

export type PreviewModalPayload =
  | {
      kind: "figma";
      node: FigNode;
      images?: Record<string, string>;
    }
  | {
      kind: "capture";
      title: string;
      png?: string;
      html?: string;
      width?: number;
      height?: number;
      screenshotPath?: string | null;
      comparison?: VisualComparison | null;
    };

interface PreviewModalProps {
  payload: PreviewModalPayload | null;
  onClose: () => void;
}

// Parse in an inert template. Block navigation and external resources, and
// never grant script or same-origin privileges to the preview document.
function staticPreview(html: string) {
  const template = document.createElement("template");
  template.innerHTML = html;
  template.content
    .querySelectorAll("meta,link,base,script,iframe,object,embed,template,frame")
    .forEach((el) => el.remove());
  template.content.querySelectorAll("*").forEach((el) => {
    for (const attr of Array.from(el.attributes)) {
      if (/^(?:on|href$|xlink:href$|action$|formaction$|autofocus$|target$|ping$)/i.test(attr.name)) {
        el.removeAttribute(attr.name);
      }
    }
  });
  return `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"><style>body{margin:0}</style>${template.innerHTML}`;
}

export function PreviewModal({ payload, onClose }: PreviewModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const [zoom, setZoom] = useState<number | null>(null);
  const [space, setSpace] = useState({ w: 0, h: 0 });
  const [naturalSize, setNaturalSize] = useState<{ w: number; h: number } | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (payload && !dialog.open) {
      setZoom(null);
      setNaturalSize(null);
      dialog.showModal();
    } else if (!payload && dialog.open) {
      dialog.close();
    }
  }, [payload]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const handleClose = () => {
      dialog.returnValue = "";
      onClose();
    };
    dialog.addEventListener("close", handleClose);

    let cleanupFallback: (() => void) | undefined;
    if (!("closedBy" in HTMLDialogElement.prototype)) {
      let pressedOutside = false;
      const isOutside = (e: PointerEvent) => {
        const r = dialog.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      const onDown = (e: PointerEvent) => {
        pressedOutside = isOutside(e);
      };
      const onUp = (e: PointerEvent) => {
        if (pressedOutside && isOutside(e)) dialog.close();
      };
      dialog.addEventListener("pointerdown", onDown);
      dialog.addEventListener("pointerup", onUp);
      cleanupFallback = () => {
        dialog.removeEventListener("pointerdown", onDown);
        dialog.removeEventListener("pointerup", onUp);
      };
    }

    return () => {
      dialog.removeEventListener("close", handleClose);
      cleanupFallback?.();
    };
  }, [onClose]);

  useLayoutEffect(() => {
    const board = stageRef.current;
    if (!board || !payload) return;
    const measure = () => {
      const { width: w, height: h } = board.getBoundingClientRect();
      if (w > 0 && h > 0) {
        setSpace((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
      }
    };
    measure();
    const resize = new ResizeObserver(measure);
    resize.observe(board);
    return () => resize.disconnect();
  }, [payload]);

  const safeHtml = useMemo(
    () => (payload?.kind === "capture" && payload.html ? staticPreview(payload.html) : ""),
    [payload],
  );

  const w = Math.max(
    1,
    payload?.kind === "figma"
      ? payload.node.width
      : payload?.width ?? naturalSize?.w ?? 960,
  );
  const h = Math.max(
    1,
    payload?.kind === "figma"
      ? payload.node.height
      : payload?.height ?? naturalSize?.h ?? 640,
  );
  const fit =
    space.w > 0 && space.h > 0
      ? Math.max(0.05, Math.min(1, (space.w - 64) / w, (space.h - 72) / h))
      : 1;
  const scale = zoom ?? fit;

  const heading =
    payload?.kind === "figma"
      ? `Referência Figma · ${payload.node.name}`
      : payload?.title ?? "Captura";

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      style={{ maxWidth: "min(1120px, calc(100vw - 32px))", width: "100%" }}
      className="figmify-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      {payload && (
        <div className="flex h-[min(82vh,760px)] flex-col overflow-hidden">
          <div className="flex items-center justify-between gap-3 border-b border-line bg-panel px-4 py-3">
            <div className="flex min-w-0 items-center gap-2">
              <Frame className="size-4 shrink-0 text-accent" aria-hidden="true" />
              <h2 id={titleId} className="truncate text-sm font-semibold text-ink">
                {heading}
              </h2>
              <span className="shrink-0 font-mono text-[11px] text-muted tabular-nums">
                {Math.round(w)} × {Math.round(h)} px
              </span>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                aria-label="Diminuir zoom"
                onClick={() => setZoom(Math.max(0.05, scale / 1.25))}
                className="flex h-7 w-7 items-center justify-center rounded-md text-body hover:bg-surface hover:text-ink"
              >
                <Minus size={14} />
              </button>
              <button
                type="button"
                title="Tamanho original"
                onClick={() => setZoom(1)}
                className="rounded-md px-2 py-1 text-xs font-medium text-body tabular-nums hover:bg-surface hover:text-ink"
              >
                {Math.round(scale * 100)}%
              </button>
              <button
                type="button"
                aria-label="Aumentar zoom"
                onClick={() => setZoom(Math.min(8, scale * 1.25))}
                className="flex h-7 w-7 items-center justify-center rounded-md text-body hover:bg-surface hover:text-ink"
              >
                <Plus size={14} />
              </button>
              <button
                type="button"
                aria-label="Ajustar zoom"
                title="Ajustar à área visível"
                onClick={() => setZoom(null)}
                className="flex h-7 w-7 items-center justify-center rounded-md text-body hover:bg-surface hover:text-ink"
              >
                <Maximize2 size={14} />
              </button>
              <button
                type="button"
                aria-label="Fechar prévia"
                onClick={() => dialogRef.current?.close()}
                className="ml-2 flex h-7 w-7 items-center justify-center rounded-md text-muted hover:bg-hover hover:text-ink"
              >
                <X size={15} />
              </button>
            </div>
          </div>

          {payload.kind === "capture" && payload.comparison && (
            <ComparisonDetails comparison={payload.comparison} />
          )}

          <div
            ref={stageRef}
            className="agent-board figmify-canvas-grid figmify-scroll min-h-0 flex-1"
          >
            {payload.kind === "figma" ? (
              <div
                className="agent-paper"
                style={{
                  width: w * scale,
                  height: h * scale,
                  borderRadius: payload.node.cornerRadius * scale,
                }}
              >
                <div className="absolute inset-0 isolate overflow-hidden">
                  <DomSvgRenderer
                    rootFrame={payload.node}
                    images={payload.images}
                    pan={{ x: 0, y: 0 }}
                    zoom={scale}
                    optimisticRect={null}
                    editingTextNodeId={null}
                  />
                </div>
              </div>
            ) : payload.png ? (
              <div
                className="agent-paper"
                style={{
                  width: w * scale,
                  height: h * scale,
                }}
              >
                <img
                  alt={payload.title}
                  src={payload.png}
                  className="h-full w-full bg-white object-contain"
                  onLoad={(e) => {
                    const { naturalWidth, naturalHeight } = e.currentTarget;
                    if (naturalWidth > 0 && naturalHeight > 0) {
                      setNaturalSize({ w: naturalWidth, h: naturalHeight });
                    }
                  }}
                />
              </div>
            ) : (
              <div
                className="agent-paper"
                style={{
                  width: w * scale,
                  height: h * scale,
                }}
              >
                <div
                  className="pointer-events-none absolute left-0 top-0 origin-top-left bg-white"
                  style={{ width: w, height: h, transform: `scale(${scale})` }}
                >
                  <iframe
                    sandbox=""
                    tabIndex={-1}
                    title={payload.title}
                    srcDoc={safeHtml}
                    className="h-full w-full border-0"
                  />
                </div>
              </div>
            )}
          </div>

          {payload.kind === "capture" && payload.screenshotPath && (
            <div className="border-t border-line bg-panel px-4 py-2 font-mono text-[11px] text-muted">
              Arquivo salvo em {payload.screenshotPath}
            </div>
          )}
        </div>
      )}
    </dialog>
  );
}
