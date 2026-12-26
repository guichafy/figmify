import { useEffect, useState } from "react";
import { ArrowUpRight } from "lucide-react";
import { api } from "../lib/tauri";
import type { DesignIRDocument, EditorOp, LintPreset, LintReport } from "../types";

export interface CheckActions {
  docId: string;
  onEdit: (label: string, ops: EditorOp[]) => Promise<string | null>;
}

export function FrameChecks({ docId, frameIr, onEdit, inspect }: CheckActions & {
  frameIr: DesignIRDocument;
  inspect: (id: string) => void;
}) {
  const [preset, setPreset] = useState<LintPreset>("recommended");
  const [report, setReport] = useState<LintReport | null>(null);
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let current = true;
    setReport(null);
    setError(false);
    void api.lintFrame(docId, frameIr.frameId, preset).then(
      (result) => { if (current) setReport(result); },
      () => { if (current) setError(true); },
    );
    return () => { current = false; };
  }, [docId, frameIr, preset]);

  async function snap(nodeId: string, [x, y]: [number, number]) {
    setBusy(true);
    try {
      await onEdit("Alinhar aos pixels", [{ op: "update_node", nodeId, patch: { x, y } }]);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-label="Qualidade do frame" className="flex min-h-0 flex-col bg-workspace">
      <header className="flex items-center justify-between gap-3 border-b border-line px-5 py-3">
        <select aria-label="Verificações" className="rounded-md border border-edge bg-panel px-2 py-1.5" value={preset}
          onChange={(e) => setPreset(e.target.value as LintPreset)}>
          <option value="recommended">Recomendadas</option>
          <option value="accessibility">Acessibilidade</option>
          <option value="strict">Rigorosas e sugestões visuais</option>
        </select>
        <span role="status" className="text-muted">{error ? "Não foi possível verificar o frame." : !report ? "Verificando…"
          : !report.total ? "Nenhuma pendência." : `Mostrando ${report.findings.length} de ${report.total}`}</span>
      </header>
      <ul className="figmify-scroll max-h-[380px] divide-y divide-line overflow-auto">
        {report?.findings.map((item) => (
          <li key={item.nodeId + item.rule} className="flex items-center gap-3 pr-5 hover:bg-surface">
            <button type="button" className="flex min-w-0 flex-1 items-center gap-3 px-5 py-3 text-left" onClick={() => inspect(item.nodeId)}>
              <span className={`w-16 shrink-0 font-medium ${item.severity === "error" ? "text-danger" : item.severity === "warning" ? "text-warning" : "text-muted"}`}>
                {{ error: "Erro", warning: "Aviso", info: "Sugestão" }[item.severity]}
              </span>
              <span className="min-w-0">
                <strong className="block truncate font-medium">{item.name}</strong>
                <span className="mt-1 block text-muted">{item.message}</span>
              </span>
              <ArrowUpRight className="ml-auto shrink-0 text-muted" size={14} aria-hidden="true" />
            </button>
            {item.snap && <button type="button" className="shrink-0 rounded-md border border-edge bg-panel px-2 py-1.5 text-accent hover:bg-hover"
              disabled={busy} onClick={() => void snap(item.nodeId, item.snap!)}>Alinhar aos pixels</button>}
          </li>
        ))}
      </ul>
    </section>
  );
}
