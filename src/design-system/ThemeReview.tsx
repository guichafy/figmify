import type { ShadcnThemePreview } from "../types";
import { ThemeChanges } from "./ThemeStudio";

export function ThemeReview({ preview, canvasOnly }: {
  preview: ShadcnThemePreview;
  canvasOnly: () => void;
}) {
  const review = preview.codeReview;
  return <div className="space-y-2">
    {review && <section aria-label="Revisão do código" className="space-y-2 rounded-lg border border-line bg-workspace p-3 text-xs text-body">
      <h3 className="font-semibold text-ink">
        {review.compatible ? `Arquivos do projeto (${review.files.length})` : "Sincronização indisponível"}
      </h3>
      {review.files.map(({ path, kind, changes }) => (
        <div key={path} className="border-t border-line pt-1.5">
          <div className="break-all">{kind === "create" ? "Criar" : "Atualizar"} · <code>{path}</code></div>
          <p className="break-words text-[11px] text-muted">{changes[0]}</p>
          {changes.length > 1 && <details className="mt-1 text-[11px]">
            <summary className="cursor-pointer text-accent">Ver detalhes ({changes.length - 1})</summary>
            <div className="figmify-scroll max-h-40 overflow-y-auto">
              {changes.slice(1).map((item) => <p key={item} className="break-words py-0.5">{item}</p>)}
            </div>
          </details>}
        </div>
      ))}
      {review.compatible && !review.files.length && <p>Nenhum arquivo será alterado.</p>}
      {review.warnings.map((item) => <p key={item} className="text-warning">{item}</p>)}
      {!review.compatible && <>
        <p>Você pode copiar o CSS ou desmarcar a sincronização para aplicar o tema no Canvas.</p>
        <button type="button" className="font-semibold text-accent underline" onClick={canvasOnly}>
          Manter apenas no Canvas
        </button>
      </>}
    </section>}
    {preview.changes.some(({ token }) => /^--(size-control-|spacing-)/.test(token)) && (
      <p className="text-xs text-muted">A densidade altera as medidas vinculadas ao estilo {preview.style} no Canvas. Desfaça no documento da biblioteca.</p>
    )}
    <ThemeChanges preview={preview} />
  </div>;
}
