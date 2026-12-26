import { useState } from "react";
import { X } from "lucide-react";
import type { ImageLayer } from "../lib/figImages";

const strip = "flex flex-wrap items-center justify-center gap-3 border-b border-warning/25 bg-warning/10 px-4 py-1.5 text-xs text-body";
const main = "shrink-0 rounded-md bg-action px-2.5 py-1 text-[11px] font-medium text-white hover:bg-action-hover disabled:opacity-60";
const other = "shrink-0 rounded-md px-1.5 py-1 text-[11px] font-medium text-accent hover:underline disabled:opacity-60";

interface SourceProps {
  reading: boolean;
  onSource: () => void;
}

function SourceButton({ reading, onSource, className }: SourceProps & { className: string }) {
  return (
    <button type="button" className={className} disabled={reading} onClick={onSource}
      title="Escolha uma cópia local salva pelo Figma para recuperar as imagens sem abrir outro documento">
      {reading ? "Lendo arquivo…" : "Usar .fig de origem"}
    </button>
  );
}

/** A selection pasted from the Figma comes without its images, and the file it came from has them. */
export function PastedImagesNotice({ count, ...source }: SourceProps & { count: number }) {
  return (
    <div role="status" className={strip}>
      <span>{count === 1 ? "Falta uma imagem neste documento." : `Faltam ${count} imagens neste documento.`}</span>
      <SourceButton {...source} className={main} />
    </div>
  );
}

interface FileImagesProps extends SourceProps {
  layers: ImageLayer[];
  onReveal: (id: string) => void;
  onHide: () => void;
}

/** The file itself has no copy of the images, so the way out is to choose others. */
export function FileImagesNotice({ layers, onReveal, onHide, ...source }: FileImagesProps) {
  const [shown, setShown] = useState(-1);
  const count = new Set(layers.map((layer) => layer.hash)).size;
  const next = (shown + 1) % layers.length;
  return (
    <div role="status" className={strip}>
      <span>
        {count === 1 ? "Uma imagem desta página não foi incluída" : `${count} imagens desta página não foram incluídas`} no arquivo por quem o publicou.
        {shown >= 0 && " Para substituir, use Trocar imagem no painel Design."}
      </span>
      <button type="button" className={main} title={layers[next].name}
        onClick={() => {
          setShown(next);
          onReveal(layers[next].id);
        }}>
        {layers.length === 1 ? "Mostrar camada" : shown < 0 ? `Mostrar camadas (${layers.length})` : `Mostrar próxima (${next + 1} de ${layers.length})`}
      </button>
      <SourceButton {...source} className={other} />
      <button type="button" aria-label="Dispensar aviso de imagens" title="Não mostrar mais neste projeto" onClick={onHide}
        className="shrink-0 rounded-md p-1 text-muted hover:bg-hover hover:text-ink">
        <X size={14} aria-hidden="true" />
      </button>
    </div>
  );
}
