import { useEffect, useRef, useState } from "react";
import { ArrowUpRight, Type, X } from "lucide-react";
import { replacementOf, type FontUse } from "../lib/fonts";

interface MissingFontsProps {
  fonts: FontUse[];
  onInspectNode: (id: string) => void;
}

export function MissingFontsButton({ fonts, onInspectNode }: MissingFontsProps) {
  const [open, setOpen] = useState(false);
  if (!fonts.length) return null;
  const label = fonts.length === 1 ? "1 fonte ausente" : `${fonts.length} fontes ausentes`;
  return (
    <>
      <button
        type="button"
        aria-haspopup="dialog"
        aria-label={label}
        title={`${label}: ${fonts.map((font) => font.family).join(", ")}`}
        onClick={() => setOpen(true)}
        className="flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium text-warning hover:bg-hover"
      >
        <Type size={14} aria-hidden="true" />
        <span className="@max-[1000px]:hidden">{label}</span>
        <span className="tabular-nums @min-[1000px]:hidden">{fonts.length}</span>
      </button>
      {open && <MissingFontsDialog fonts={fonts} onInspectNode={onInspectNode} onClose={() => setOpen(false)} />}
    </>
  );
}

function MissingFontsDialog({ fonts, onInspectNode, onClose }: MissingFontsProps & { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog ref={dialog} aria-labelledby="missing-fonts-title" className="figmify-dialog text-xs" style={{ maxWidth: "min(520px, calc(100vw - 32px))" }} onClose={onClose}>
      <div className="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <Type className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <div className="min-w-0 space-y-1.5">
          <h2 id="missing-fonts-title" className="text-base font-semibold">Fontes que faltam neste computador</h2>
          <p className="leading-relaxed text-muted">
            O Canvas usa as substituições abaixo. A largura das palavras pode mudar. O arquivo mantém as fontes originais.
          </p>
        </div>
        <button type="button" aria-label="Fechar" onClick={() => dialog.current?.close()}
          className="ml-auto rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink">
          <X size={16} aria-hidden="true" />
        </button>
      </div>
      <ul className="figmify-scroll min-h-0 overflow-y-auto border-y border-line">
        {fonts.map((font) => (
          <li key={font.family} className="border-b border-line last:border-b-0">
            <button type="button" title="Mostrar um dos textos no Canvas"
              onClick={() => {
                dialog.current?.close();
                onInspectNode(font.layerId);
              }}
              className="group flex w-full items-center gap-3 px-5 py-3 text-left text-body hover:bg-surface focus-visible:-outline-offset-2">
              <span className="min-w-0">
                <span className="block truncate font-medium">{font.family}</span>
                <span className="mt-1 block break-words text-[11px] text-muted">
                  {font.layers === 1 ? "1 texto" : `${font.layers.toLocaleString("pt-BR")} textos`} · usa {replacementOf(font.family, font.sources)}
                </span>
              </span>
              <ArrowUpRight size={15} aria-hidden="true" className="ml-auto shrink-0 text-muted group-hover:text-accent" />
            </button>
          </li>
        ))}
      </ul>
      <p className="shrink-0 px-5 py-4 leading-relaxed text-muted">
        Para ver o desenho original, instale as fontes no computador e reabra o Figmify. O agente também recebe esta lista e sugere os pacotes para o app, sem instalar nada sem a sua autorização.
      </p>
    </dialog>
  );
}
