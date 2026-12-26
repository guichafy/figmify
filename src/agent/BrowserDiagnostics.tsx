import { useState } from "react";
import { AlertTriangle } from "lucide-react";
import type { BrowserAction, BrowserDiagnostic } from "./browser";

export function BrowserDiagnostics({ entries, send, sendToAgent, busy }: {
  entries: BrowserDiagnostic[];
  send: (action: BrowserAction) => void;
  sendToAgent: (prompt: string) => void;
  busy: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [include, setInclude] = useState(false);
  const lines = entries.slice().reverse().map(({ kind, line, column }) =>
    kind + (line ? ` · linha ${line}${column ? `, coluna ${column}` : ""}` : ""));
  return (
    <div className="relative shrink-0">
      <button type="button" aria-expanded={open} aria-label={`Diagnósticos da prévia (${entries.length})`}
        title="Erros de console, execução e Vite" onClick={() => setOpen(!open)}>
        <AlertTriangle className={entries.length ? "text-warning" : "text-muted"} /> {entries.length}
      </button>
      {open && (
        <div className="absolute top-full right-0 z-30 mt-2 w-80 space-y-3 rounded-xl border border-line bg-panel p-3 text-xs text-body shadow-lg"
          role="region" aria-label="Diagnósticos da prévia">
          <div className="flex items-center justify-between">
            <strong>Erros recentes</strong>
            <button type="button" onClick={() => setOpen(false)}>Fechar</button>
          </div>
          <ol className="figmify-scroll max-h-40 overflow-y-auto">
            {lines.map((line, index) => <li className="py-1" key={index}>{line}</li>)}
            {!lines.length && <li>Nenhum erro registrado.</li>}
          </ol>
          <p>Envie ao chat de Code até 12 erros recentes, sem mensagens, endereços ou seleção do Canvas.</p>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={include} onChange={(e) => {
              setInclude(e.target.checked);
              send({ kind: "diagnostics", include: e.target.checked, clear: false });
            }} />
            Resumir novos erros após edições no chat
          </label>
          <div className="flex items-center justify-between">
            <button type="button" disabled={!entries.length} onClick={() => send({ kind: "diagnostics", clear: true, include })}>Limpar</button>
            <button type="button" className="primary" disabled={!entries.length || busy} onClick={() => {
              sendToAgent(["Verifique estes erros da prévia com o Chrome DevTools MCP, corrija a causa no projeto e valide após o Fast Refresh. Preserve dados privados.", ...lines.slice(0, 12)].join("\n"));
              setOpen(false);
            }}>Enviar erros ao agente</button>
          </div>
        </div>
      )}
    </div>
  );
}
