import { useEffect, useRef, useState } from "react";
import { api } from "../lib/tauri";
import type { DesignDiff, FigNode } from "../types";

interface Props {
  diff: DesignDiff;
  name: string;
  onClose: () => void;
  onSave: () => void;
  onImplement: (focused: boolean) => void;
}

function Changes({ diff, name, onClose, onSave, onImplement }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => { dialog.current?.showModal(); }, []);
  const total = diff.added.length + diff.removed.length + diff.changed.length;
  return (
    <dialog ref={dialog} onClose={onClose} aria-labelledby="design-changes-title"
      className="figmify-dialog w-[680px] max-w-[95vw] p-5 text-xs text-body">
      <h2 id="design-changes-title" className="text-base font-semibold text-ink">Comparar alterações</h2>
      <p className="mt-2 break-words">{name} · {total === 0 ? "Nenhuma alteração desde o baseline." :
        `${diff.added.length} inclusões · ${diff.removed.length} remoções · ${diff.changed.length} alterações`}</p>
      <ul className="figmify-scroll my-4 max-h-[50vh] space-y-2 overflow-auto break-words">
        {diff.added.map((node) => <li key={node.id} className="text-success">Incluída · {node.path}</li>)}
        {diff.removed.map((node) => <li key={node.id} className="text-warning">Removida · {node.path}</li>)}
        {diff.changed.map((node) => (
          <li key={node.id} className="rounded-lg bg-workspace p-2">
            <strong>{node.path}</strong>
            {node.fields.map((field) => (
              <div className="mt-1 break-all" key={field.field}>
                <code>{field.field}</code> · {JSON.stringify(field.before)} → {JSON.stringify(field.after)}
              </div>
            ))}
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap justify-end gap-2">
        <button type="button" className="rounded-lg p-2 hover:bg-hover" onClick={onClose}>Cancelar</button>
        <button type="button" className="rounded-lg p-2 hover:bg-hover" onClick={onSave}>Atualizar baseline</button>
        <button type="button" className="rounded-lg border border-line p-2" onClick={() => onImplement(false)}>Usar frame completo</button>
        <button type="button" disabled={!total} className="rounded-lg bg-action p-2 text-white disabled:opacity-45"
          onClick={() => onImplement(true)}>Usar só alterações</button>
      </div>
    </dialog>
  );
}

export function useDesignChanges(docId: string | null, node: FigNode | null, repo: string | null | undefined,
  notify: (message: string) => void, implement: (focused: boolean) => void) {
  const [diff, setDiff] = useState<DesignDiff | null>(null);
  const sequence = useRef(0);
  useEffect(() => {
    setDiff(null);
    return () => { sequence.current++; };
  }, [docId, node, repo]);

  async function save() {
    if (!docId || !node || !repo) return;
    const request = ++sequence.current;
    try {
      await api.saveDesignBaseline(docId, node.id);
      if (sequence.current !== request) return;
      setDiff(null);
      notify(`Baseline de “${node.name}” salvo no projeto.`);
    } catch (error) {
      notify(String(error));
    }
  }

  async function check(mark: boolean) {
    if (!docId || !node || !repo) return implement(false);
    const request = ++sequence.current;
    try {
      const result = await api.compareDesignBaseline(docId, node.id);
      if (sequence.current !== request) return;
      if (result) setDiff(result);
      else if (mark) await save();
      else implement(false);
    } catch (error) {
      notify(String(error));
      if (!mark && request === sequence.current) implement(false);
    }
  }

  return {
    mark: repo && node && docId ? () => void check(true) : undefined,
    implement: () => void check(false),
    dialog: diff && node && <Changes diff={diff} name={node.name} onSave={() => void save()}
      onClose={() => setDiff(null)} onImplement={(focused) => { setDiff(null); implement(focused); }} />,
  };
}
