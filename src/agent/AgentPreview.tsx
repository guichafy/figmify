import { confirm } from "@tauri-apps/plugin-dialog";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Braces,
  Check,
  Copy,
  Download,
  Eye,
  Frame,
  ImagePlus,
  Layers2,
  Globe,
  RefreshCw,
  Maximize2,
  Minus,
  Plus,
  X,
} from "lucide-react";
import { DomSvgRenderer } from "../canvas/DomSvgRenderer";
import type { FigNode, VisualIssue } from "../types";
import { api } from "../lib/tauri";
import { localPreviewUrl, outputsFor, type Target, type Turn } from "./turn";

type View = "design" | "preview" | "compare" | "code";
const views = [
  ["design", "Figma", Frame],
  ["preview", "Preview", Eye],
  ["compare", "Comparar", Layers2],
  ["code", "Código", Braces],
] as const;

interface Props {
  design: boolean;
  node: FigNode | null;
  images?: Record<string, string>;
  target: Target | null;
  turns: Turn[];
  busy: boolean;
  onOpenFig: () => void;
  onCanvas: () => void;
  onIssue: (issue: VisualIssue) => void;
  notify: (message: string) => void;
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
      if (/^(?:on|href$|xlink:href$|action$|formaction$|autofocus$|target$|ping$)/i.test(attr.name))
        el.removeAttribute(attr.name);
    }
  });
  return `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"><style>body{margin:0}</style>${template.innerHTML}`;
}

function Code({
  blocks,
  name,
  notify,
}: {
  blocks: { code: string; language: string }[];
  name: string;
  notify: Props["notify"];
}) {
  const [index, setIndex] = useState(() =>
    Math.max(
      0,
      blocks.findIndex((b) => b.language === "tsx"),
    ),
  );
  const [copied, setCopied] = useState(false);
  const block = blocks[index] ?? blocks[0];
  const file = "generated/" + (name.replace(/[^a-z0-9]/gi, "") || "Screen") + ".tsx";
  const save = async () => {
    try {
      if (
        !(await confirm(
          `Salvar ${file} no repositório selecionado? Se existir, o arquivo será substituído.`,
        ))
      )
        return;
      notify("Salvo em " + (await api.writeGeneratedFile(file, block.code)));
    } catch (err) {
      notify(String(err));
    }
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="agent-bar">
        <select aria-label="Bloco de código" value={index} onChange={(e) => setIndex(+e.target.value)}>
          {blocks.map((b, i) => (
            <option key={i} value={i}>
              {i + 1} · {b.language}
            </option>
          ))}
        </select>
        <button
          className="ml-auto"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(block.code);
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            } catch (e) {
              notify(String(e));
            }
          }}
        >
          {copied ? <Check /> : <Copy />}Copiar
        </button>
        {block.language === "tsx" && (
          <button onClick={save}>
            <Download />
            Salvar TSX
          </button>
        )}
      </div>
      <pre className="ff-scroll flex-1 overflow-auto p-5 font-mono text-xs leading-5">{block.code}</pre>
    </div>
  );
}

export function AgentPreview({ design, node, target, images, turns, busy, onIssue, onOpenFig, onCanvas, notify }: Props) {
  const [view, setView] = useState<View>("design");
  const [version, setVersion] = useState("");
  const [address, setAddress] = useState("");
  const [live, setLive] = useState("");
  const [connect, setConnect] = useState(false);
  const [revision, setRevision] = useState(0);
  const [upload, setUpload] = useState("");
  const [opacity, setOpacity] = useState(50);
  const [diff, setDiff] = useState(false);
  const [zoom, setZoom] = useState<number | null>(null);
  const [space, setSpace] = useState({ w: 0, h: 0 });
  const [warning, setWarning] = useState("");
  const stage = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const outputs = useMemo(() => outputsFor(turns, target), [turns, target]);
  const latest = outputs.at(-1);
  const output = outputs.find((o) => o.turn.id === version) ?? latest;
  const png = live ? null : upload || output?.png;
  const html = useMemo(() => (output?.html ? staticPreview(output.html) : ""), [output?.html]);
  const visual = Boolean(live || png || html);
  const code = output?.code ?? [];
  const latestVisual = !!(latest?.png || latest?.html);

  useEffect(() => {
    setVersion("");
    if (live) {
      setView("preview");
      return;
    }
    if (latestVisual) {
      setUpload("");
      setView("preview");
    } else if (latest) setView("code");
    else setView("design");
  }, [latest?.turn.id, latestVisual]);

  useLayoutEffect(() => {
    const board = stage.current;
    if (!board) return;
    const measure = () => {
      const { width: w, height: h } = board.getBoundingClientRect();
      setSpace((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
    };
    measure();
    const resize = new ResizeObserver(measure);
    resize.observe(board);
    return () => resize.disconnect();
  }, [view, !!node, design]);
  useEffect(
    () => () => {
      if (upload) URL.revokeObjectURL(upload);
    },
    [upload],
  );
  useEffect(() => setWarning(""), [png]);

  const w = Math.max(1, node?.width ?? 1);
  const h = Math.max(1, node?.height ?? 1);
  const fit = Math.max(0.01, Math.min(1, (space.w - 72) / w, (space.h - 80) / h));
  const scale = zoom ?? fit;
  const label = live
    ? "Servidor local"
    : upload
      ? "Captura importada"
      : png
        ? "PNG do agente"
        : output?.turn.mock
          ? "Simulação HTML"
          : "Prévia HTML estática";
  const noOutput = view === "code" ? !code.length : !visual;
  const current = design || noOutput ? "design" : view;

  return (
    <section className="agent-stage" aria-label="Área de preview">
      {!design && (
        <div className="agent-bar">
          <div className="agent-tabs">
            {views.map(([id, title, Icon]) => {
              const disabled = id === "code" ? !code.length
                : id === "compare" ? !node || !visual
                : id === "preview" && !visual;
              return (
                <button
                  key={id}
                  aria-pressed={current === id}
                  disabled={disabled}
                  onClick={() => setView(id)}
                  title={
                    disabled
                      ? id === "code"
                        ? "Aguardando bloco de código"
                        : "Importe uma captura ou aguarde uma prévia do agente"
                      : title
                  }
                >
                  <Icon />
                  {title}
                </button>
              );
            })}
          </div>
          <div className="ml-auto flex items-center gap-1">
            {outputs.length > 0 && !live && (
              <select
                value={output?.turn.id}
                aria-label="Versão do agente"
                onChange={(e) => {
                  setLive("");
                  setUpload("");
                  setVersion(e.target.value);
                  const chosen = outputs.find((o) => o.turn.id === e.target.value);
                  setView(chosen?.html || chosen?.png ? "preview" : "code");
                }}
              >
                {outputs.map((o, i) => (
                  <option key={o.turn.id} value={o.turn.id}>
                    v{i + 1}
                  </option>
                ))}
              </select>
            )}
            <input
              type="file"
              hidden
              accept="image/png,image/jpeg"
              ref={input}
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = "";
                if (!file) return;
                if (!["image/png", "image/jpeg"].includes(file.type) || file.size > 16 * 1024 * 1024) {
                  notify("Selecione uma imagem PNG ou JPEG de até 16 MiB.");
                  return;
                }
                setLive("");
                setUpload(URL.createObjectURL(file));
                setView("compare");
              }}
            />
            <button
              aria-pressed={!!live || connect}
              disabled={!node}
              onClick={() => setConnect(!connect)}
              title="Conectar servidor local"
            >
              <Globe />
              Local
            </button>
            <button
              disabled={!node}
              onClick={() => input.current?.click()}
              title="Importar captura da implementação (PNG ou JPEG)"
            >
              <ImagePlus />
              <span className="hidden xl:inline">Importar captura</span>
            </button>
            {upload && (
              <button
                onClick={() => {
                  setUpload("");
                  setView("design");
                }}
                aria-label="Remover captura"
              >
                <X />
              </button>
            )}
          </div>
        </div>
      )}

      {!design && (connect || live) && (
        <form
          className="agent-bar flex-wrap"
          onSubmit={(e) => {
            e.preventDefault();
            const url = localPreviewUrl(address, location.origin);
            if (!url) {
              notify("Use http://localhost:porta ou 127.0.0.1 com a porta do projeto.");
              return;
            }
            setLive(url);
            setUpload("");
            setConnect(false);
            setView("preview");
            setRevision((r) => r + 1);
          }}
        >
          {connect ? (
            <>
              <input
                className="min-w-0 flex-1 rounded-md bg-surface px-3 py-1.5"
                type="url"
                required
                placeholder="http://localhost:5173/minha-tela"
                value={address}
                aria-label="URL do servidor local"
                onChange={(e) => setAddress(e.target.value)}
              />
              <button className="primary" type="submit">
                Abrir
              </button>
              <button type="button" onClick={() => setConnect(false)} aria-label="Fechar endereço">
                <X />
              </button>
              <span className="basis-full">
                Use um servidor local de confiança. A página executa scripts do projeto e precisa permitir
                iframe.
              </span>
            </>
          ) : (
            <>
              <span className="min-w-0 flex-1 truncate">{live}</span>
              <button
                type="button"
                onClick={() => setRevision((r) => r + 1)}
                aria-label="Recarregar preview"
              >
                <RefreshCw />
              </button>
              <button
                type="button"
                onClick={() => {
                  setLive("");
                  setView("design");
                }}
              >
                Fechar preview local
              </button>
            </>
          )}
        </form>
      )}
      {current === "code" ? (
        <Code key={output?.turn.id} blocks={code} name={target?.name ?? "Screen"} notify={notify} />
      ) : !node && current === "preview" && html ? (
        <iframe sandbox="" title={label} srcDoc={html} className="w-full flex-1 border-0" />
      ) : !node ? (
        <div className="m-auto text-center">
          <Frame className="mx-auto mb-3 text-accent" aria-hidden="true" />
          <p className="text-sm font-semibold text-ink">Selecione um frame para começar</p>
          <div className="mt-4 flex justify-center gap-2">
            <button className="primary" onClick={onOpenFig}>Abrir .fig</button>
            <button onClick={onCanvas}>Ir ao Canvas</button>
          </div>
        </div>
      ) : (
        <>
          <div className="agent-board ff-canvas-grid ff-scroll" ref={stage}>
            <div
              className="agent-paper"
              style={{
                width: w * scale,
                height: h * scale,
                borderRadius: current === "design" ? node.cornerRadius * scale : 0,
              }}
            >
              <div className="agent-caption">
                <Frame size={13} aria-hidden="true" />
                {current === "design" ? "Figma" : current === "compare" ? "Figma + " + label : label}
                <span>
                  {Math.round(w)} × {Math.round(h)}
                </span>
              </div>
              <div className="absolute inset-0 isolate overflow-hidden">
                {current !== "preview" && (
                  <DomSvgRenderer
                    rootFrame={node}
                    images={images}
                    pan={{ x: 0, y: 0 }}
                    zoom={scale}
                    optimisticRect={null}
                    editingTextNodeId={null}
                  />
                )}
                {current !== "design" && (
                  <div
                    className="pointer-events-none absolute left-0 top-0 origin-top-left bg-white"
                    style={{
                      width: w,
                      height: h,
                      pointerEvents: live && current === "preview" ? "auto" : "none",
                      transform: `scale(${scale})`,
                      opacity: current === "compare" && !diff ? opacity / 100 : 1,
                      mixBlendMode: current === "compare" && diff ? "difference" : "normal",
                    }}
                  >
                    {live ? (
                      <iframe
                        key={revision}
                        title={label}
                        sandbox="allow-scripts allow-same-origin"
                        referrerPolicy="no-referrer"
                        className="h-full w-full border-0"
                        src={live}
                      />
                    ) : png ? (
                      <img
                        alt={label}
                        src={png}
                        className="h-full w-full"
                        onError={() => setWarning("Não foi possível abrir a captura.")}
                        onLoad={(e) => {
                          const { naturalWidth: x, naturalHeight: y } = e.currentTarget;
                          if (x !== Math.round(w) || y !== Math.round(h))
                            setWarning(`Captura de ${x} × ${y} px redimensionada para o frame.`);
                        }}
                      />
                    ) : (
                      <iframe
                        sandbox=""
                        tabIndex={-1}
                        title={label}
                        srcDoc={html}
                        className="h-full w-full border-0"
                      />
                    )}
                  </div>
                )}
              </div>
            </div>
          </div>
          {current !== "design" && warning && (
            <p role="alert" className="px-4 py-2 text-xs text-warning">
              {warning}
            </p>
          )}
          {current === "compare" && (
            <div className="agent-bar flex-wrap">
              <span>Guardar ajuste nas skills</span>
              {(
                [
                  ["layout", "Layout"],
                  ["typography", "Tipografia"],
                  ["color", "Cor"],
                ] as const
              ).map(([id, text]) => (
                <button
                  key={id}
                  disabled={busy}
                  onClick={() => onIssue(id)}
                  title="Registrar esta revisão nas skills do projeto e preparar uma correção no chat"
                >
                  <Plus />
                  {text}
                </button>
              ))}
            </div>
          )}
          <div className="agent-bar">
            {current === "compare" ? (
              <>
                <button
                  aria-pressed={diff}
                  onClick={() => setDiff(!diff)}
                  title="Diferença visual. Áreas idênticas ficam pretas."
                >
                  Diferença
                </button>
                {!diff && (
                  <label className="flex items-center gap-2">
                    Figma
                    <input
                      type="range"
                      aria-label="Opacidade do preview"
                      value={opacity}
                      onChange={(e) => setOpacity(+e.target.value)}
                    />
                    Preview {opacity}%
                  </label>
                )}
                {diff && <span>Preto indica pixels iguais</span>}
              </>
            ) : (
              <span className="min-w-0 truncate">{node.name}</span>
            )}
            <div className="ml-auto flex shrink-0 items-center">
              <button aria-label="Diminuir zoom" onClick={() => setZoom(Math.max(0.01, scale / 1.25))}>
                <Minus />
              </button>
              <button className="tabular-nums" title="Tamanho original" onClick={() => setZoom(1)}>
                {Math.round(100 * scale)}%
              </button>
              <button aria-label="Aumentar zoom" onClick={() => setZoom(Math.min(8, scale * 1.25))}>
                <Plus />
              </button>
              <button
                title="Ajustar à área visível"
                aria-label="Ajustar zoom"
                onClick={() => setZoom(null)}
              >
                <Maximize2 />
              </button>
            </div>
          </div>
        </>
      )}
    </section>
  );
}
