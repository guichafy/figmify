import { useEffect, useState } from "react";
import { Activity, ArrowUpRight, RefreshCw } from "lucide-react";
import { api } from "../lib/tauri";
import type { McpSessionActivity } from "../types";

const source = { canvas: "Canvas", code: "Code", external: "Externo" };

export function McpActivity({ onInspect }: { onInspect: (docId: string, id: string) => void }) {
  const [activity, setActivity] = useState<McpSessionActivity | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    void api.mcpActivity().then((data) => { if (current) setActivity(data); },
      () => { if (current) setError("Não foi possível ler a atividade."); });
    return () => { current = false; };
  }, []);

  async function refresh(toggle = false) {
    setError("");
    setPending(true);
    try {
      if (toggle && activity) {
        const enabled = await api.setExternalMcp(!activity.enabled);
        setActivity({ ...activity, enabled });
      }
      setActivity(await api.mcpActivity());
    } catch {
      setError("Não foi possível atualizar a sessão. Abra um projeto e aguarde o fim do turno.");
    } finally {
      setPending(false);
    }
  }

  return (
    <details className="rounded-xl border border-line bg-workspace p-3">
      <summary className="cursor-pointer font-semibold text-ink">
        <Activity size={14} className="mx-1 inline text-accent" aria-hidden="true" />
        Atividade MCP
        <span className="ml-2 font-normal text-muted">{activity?.enabled ? "Acesso externo ativo" : "Acesso externo desligado"}</span>
      </summary>
      <div className="mt-3 flex items-center justify-between gap-3">
        <button type="button" disabled={!activity || pending} onClick={() => void refresh(true)}
          className="rounded-md border border-edge bg-panel px-2.5 py-1.5 font-medium text-body hover:bg-hover disabled:opacity-50">
          {activity?.enabled ? "Desligar MCP externo" : "Ativar MCP externo somente leitura"}
        </button>
        <button type="button" onClick={() => void refresh()} disabled={pending}
          className="flex items-center gap-1 rounded-md px-2 py-1.5 text-accent hover:bg-hover">
          <RefreshCw size={13} aria-hidden="true" /> Atualizar atividade
        </button>
      </div>
      <p className="mt-2 leading-relaxed text-muted">Ao ativar, clientes locais da sua conta podem ler os documentos abertos pelo comando <code>figmify-cli mcp</code>. O acesso termina ao desligar, trocar de projeto ou sair do aplicativo.</p>
      {error && <p role="alert" className="mt-2 text-danger">{error}</p>}
      <div className="figmify-scroll mt-3 max-h-64 overflow-auto rounded-lg border border-line bg-panel">
        {activity?.calls.length === 0 && <p className="p-3 text-muted">Nenhuma chamada no projeto atual.</p>}
        {activity?.calls.map((call, index) => (
          <details className="border-b border-line p-2.5 last:border-0" key={index + call.tool}>
            <summary className="cursor-pointer break-words">
              <span className={call.ok ? "text-success" : "text-danger"}>{call.ok ? "Concluída" : "Falhou"}</span>
              <code className="mx-2 text-body">{call.tool}</code>
              <span className="text-muted">{source[call.source]} · {call.durationMs} ms</span>
            </summary>
            <pre aria-label="Parâmetros filtrados" className="my-2 overflow-auto rounded bg-workspace p-2 text-[11px]">{JSON.stringify(call.payload, null, 2)}</pre>
            {call.docId && call.nodeIds.map((id) => (
              <button key={id} type="button" className="mr-2 inline-flex items-center gap-1 text-accent hover:underline"
                onClick={() => onInspect(call.docId!, id)}>Ver camada {id} <ArrowUpRight size={13} aria-hidden="true" /></button>
            ))}
          </details>
        ))}
      </div>
    </details>
  );
}
