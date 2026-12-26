import { useEffect, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { api } from "../lib/tauri";
import type { BrowserFrame } from "./browser";

const labels = ["Celular", "Tablet", "Desktop"];

export function ViewportGrid({ id, active, url, sizes, onSizes, close }: {
  id: string;
  active: boolean;
  url: string;
  sizes: number[];
  onSizes: (next: number[]) => void;
  close: () => void;
}) {
  const [widths, setWidths] = useState(sizes);
  const [frames, setFrames] = useState<BrowserFrame[]>([]);
  const [error, setError] = useState("");
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    if (!active) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const dimensions = sizes.map((width, i) => ({ width, height: i ? 900 : 844 }));
    async function update() {
      if (disposed) return;
      if (!document.hidden && !document.querySelector("dialog[open]")) {
        try {
          const next = await api.codeBrowserViewports(id, dimensions);
          if (disposed) return;
          setFrames(next);
        } catch (err) {
          if (!disposed) setError(String(err));
          return;
        }
      }
      timer = setTimeout(update, 800);
    }
    setFrames([]);
    setError("");
    void update();
    return () => {
      disposed = true;
      clearTimeout(timer);
      void api.codeBrowserViewports(id, []).catch(() => {});
    };
  }, [id, active, url, sizes, retry]);

  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label="Prévias lado a lado">
      <form className="agent-bar flex-wrap" onSubmit={(event) => { event.preventDefault(); onSizes(widths); }}>
        {labels.map((name, i) => (
          <label key={name} className="flex items-center gap-1">
            {name}
            <input type="number" min={240} max={1920} required className="w-16 rounded border border-line bg-surface px-1 py-1 text-ink"
              aria-label={`Largura · ${name}`} value={widths[i] || ""}
              onChange={(e) => setWidths(widths.map((n, j) => i === j ? Number(e.target.value) : n))} />
          </label>
        ))}
        <button type="submit" disabled={widths.every((w, i) => w === sizes[i])}>Aplicar</button>
        <button type="button" className="ml-auto" onClick={close}>Tela única</button>
      </form>
      <div className="figmify-scroll flex min-h-0 flex-1 items-start gap-3 overflow-auto bg-canvas p-3">
        {error ? (
          <div className="flex items-center gap-3 text-warning" role="alert">
            {error} <button onClick={() => setRetry(retry + 1)}>Tentar novamente</button>
          </div>
        ) : frames.length ? frames.map((frame, i) => (
          <figure key={i} className="min-w-36 overflow-hidden rounded-lg border border-line bg-panel"
            style={{ flex: `${frame.width} 0 0` }}>
            <figcaption className="border-b border-line px-2 py-2 text-xs text-body">
              <strong className="text-ink">{labels[i]}</strong> · {frame.width} × {frame.height}
            </figcaption>
            <img className="w-full" src={frame.image} alt={`Prévia em ${labels[i]} com ${frame.width} px`} />
          </figure>
        )) : <span role="status" className="m-auto flex gap-2 text-body"><LoaderCircle className="animate-spin" /> Abrindo prévias…</span>}
      </div>
      <p className="border-t border-line bg-panel px-3 py-2 text-xs text-muted">
        Prévia ao vivo com sessões independentes. Volte à tela única para interagir, capturar ou comparar em 1×.
      </p>
    </section>
  );
}
