import { useRef, useState } from "react";
import { ArrowRight, ListChecks, X } from "lucide-react";
import type { Correction, StyleChanges, StyleFixes } from "./ComponentStyleFix";

type Review = {
  signature: string;
  path: string;
  items: Correction[];
  pending: string[];
  selected: Set<number>;
};

function Value({ value }: { value: string }) {
  return <code className="inline-flex items-center gap-1 break-all text-ink">
    {value.startsWith("#") && <span className="size-3 shrink-0 rounded-sm border border-line" style={{ backgroundColor: value }} />}
    {value}
  </code>;
}

export function StyleBatchReview({ changes, fixes, component }: {
  changes: StyleChanges;
  fixes: StyleFixes;
  component: string;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [review, setReview] = useState<Review | null>(null);
  const { ready, pending } = fixes;
  const { plan, instance, busy } = changes;
  const signature = JSON.stringify([instance, plan?.revision, ready, pending]);
  const stale = review && review.signature !== signature;
  const selected = review?.items.filter((item) => review.selected.has(item.edit)) ?? [];

  const dependent = selected.some((item) => item.channel === "fontSize")
    ? selected.filter((item) => item.fontRelative) : [];
  const blocked = !!stale || !!dependent.length || !selected.length || busy;

  function open() {
    if (!plan || !ready.length) return;
    setReview({ signature, path: plan.filePath, items: ready, pending, selected: new Set(ready.map((item) => item.edit)) });
    dialog.current?.showModal();
  }

  function confirm() {
    if (!review || blocked) return;
    dialog.current?.close();
    changes.apply(selected, true);
  }

  if (!review && !ready.length) return null;
  return (
    <>
      {ready.length > 0 && (
        <div className="flex flex-wrap items-center gap-3 rounded-xl border border-line bg-panel px-4 py-3 text-xs">
          <ListChecks size={17} className="text-accent" />
          <span className="mr-auto font-semibold text-ink">
            {ready.length === 1 ? "1 correção disponível" : ready.length + " correções disponíveis"}
            {pending.length > 0 && <span className="ml-2 font-normal text-muted">· {pending.length} para revisar manualmente</span>}
          </span>
          <button type="button" className="rounded-lg bg-action px-3 py-2 font-semibold text-white hover:bg-action-hover disabled:opacity-50"
            disabled={busy} onClick={open}>Revisar lote</button>
        </div>
      )}
      <dialog ref={dialog} className="figmify-dialog text-xs" aria-labelledby="batch-review-title" onClose={() => setReview(null)}>
        {review && <>
          <header className="shrink-0 border-b border-line px-5 py-4">
            <div className="flex items-center justify-between gap-4">
              <h2 id="batch-review-title" className="truncate text-sm font-semibold">Revisar correções de {component}</h2>
              <button type="button" aria-label="Fechar revisão" onClick={() => dialog.current?.close()} className="rounded p-1 text-muted hover:bg-hover"><X size={16} /></button>
            </div>
            <code className="break-all text-muted">{review.path}</code>
            <div className="mt-3 flex items-center justify-between gap-3">
              <span className="font-medium text-body">{selected.length} de {review.items.length} selecionadas</span>
              <button className="font-medium text-accent" type="button" onClick={() => setReview({ ...review,
                selected: new Set(selected.length === review.items.length ? [] : review.items.map((item) => item.edit)) })}>
                {selected.length === review.items.length ? "Limpar seleção" : "Selecionar todas"}
              </button>
            </div>
          </header>
          <div className="figmify-scroll min-h-0 divide-y divide-line overflow-y-auto">
            {review.items.map((item) => (
              <label key={item.edit} className="flex cursor-pointer items-start gap-3 px-5 py-3 hover:bg-hover">
                <input className="mt-0.5 size-4 shrink-0 accent-action" type="checkbox" aria-label={item.label}
                  checked={review.selected.has(item.edit)} onChange={(event) => {
                    const next = new Set(review.selected);
                    if (event.target.checked) next.add(item.edit);
                    else next.delete(item.edit);
                    setReview({ ...review, selected: next });
                  }} />
                <span className="min-w-0 flex-1 space-y-1.5">
                  <span className="flex flex-wrap items-center justify-between gap-1.5">
                    <strong className="font-semibold">{item.label}</strong>
                    <span className="inline-flex flex-wrap items-center gap-1.5 text-muted">
                      React <Value value={item.actual} /><ArrowRight size={12} /> Figma <Value value={item.target} />
                    </span>
                  </span>
                  <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-muted">
                    <span>Linha {item.line} · <code>{item.property}</code></span>
                    <code className="break-all line-through">{item.before}</code>
                    <ArrowRight size={12} />
                    <code className="break-all font-medium text-success">{item.after}</code>
                  </span>
                </span>
              </label>
            ))}
            {review.pending.length > 0 && <p className="px-5 py-3 text-muted">
              Sem correção automática neste lote — {review.pending.join(", ")}.
            </p>}
          </div>
          <footer className="shrink-0 space-y-3 border-t border-line px-5 py-4">
            {stale ? <p role="alert" className="text-warning">A prévia mudou. Feche e abra a revisão novamente.</p>
              : dependent.length > 0 ? <p role="alert" className="text-warning">
                A mudança de tamanho da fonte altera o valor de {dependent.map((item) => item.token).join(", ")}.
                Desmarque as medidas relativas e confira-as após aplicar a fonte.
              </p>
              : <p className="text-muted">As trocas afetam todos os usos das declarações selecionadas. Você pode desfazer o lote inteiro até a próxima edição.</p>}
            <div className="flex justify-end gap-2">
              <button type="button" onClick={() => dialog.current?.close()} className="rounded-lg border border-line px-3 py-2 text-body hover:bg-hover">Cancelar</button>
              <button type="button" disabled={blocked} onClick={confirm}
                className="rounded-lg bg-action px-4 py-2 font-semibold text-white hover:bg-action-hover disabled:opacity-50">
                Aplicar {selected.length} {selected.length === 1 ? "correção" : "correções"}
              </button>
            </div>
          </footer>
        </>}
      </dialog>
    </>
  );
}
