import { useEffect, useRef, useState } from "react";
import { api } from "../lib/tauri";
import type { AcpHarnessConfig, AgentDiagnosticReport } from "../types";
import { PROVIDERS, resolveProvider } from "../agent/providers";

export function AgentDiagnostic({ config, disabled }: { config: AcpHarnessConfig; disabled: boolean }) {
  const [report, setReport] = useState<AgentDiagnosticReport | null>(null);
  const [status, setStatus] = useState<"idle" | "checking" | "failed">("idle");
  const revision = useRef(0);
  const provider = PROVIDERS[resolveProvider(config)];
  const signature = JSON.stringify(config);
  useEffect(() => {
    ++revision.current;
    setReport(null);
    setStatus("idle");
  }, [signature]);
  async function check() {
    const current = ++revision.current;
    setReport(null);
    setStatus("checking");
    try {
      const result = await api.diagnoseAgent(config);
      if (current !== revision.current) return;
      setReport(result);
      setStatus("idle");
    } catch {
      if (current === revision.current) setStatus("failed");
    }
  }

  return <section aria-label="Diagnóstico do agente" className="space-y-2 rounded-xl border border-line p-3 text-[11px] text-body">
    <div className="flex items-center justify-between gap-2">
      <strong>Configuração guiada · {config.useMockAgent ? "Simulador local" : provider.label}</strong>
      <button type="button" onClick={() => void check()} disabled={disabled || status === "checking"}
        className="rounded-md border border-edge bg-panel px-2 py-1 font-medium hover:bg-hover disabled:opacity-50">
        {status === "checking" ? "Testando…" : "Diagnóstico"}
      </button>
    </div>
    <p className="text-muted">Executa o adaptador em uma pasta temporária e testa a ponte local, sem enviar pedido ao modelo ou salvar alterações.</p>
    {status === "failed" && <p role="alert">Diagnóstico indisponível. Aguarde a execução atual e tente novamente.</p>}
    {report && <div role="status" className="space-y-1">
      <p>Executável · {report.executable ? "Encontrado" : report.needsApproval ? "Aprove o pacote npx e salve antes de testar." : "Verifique a instalação e o caminho informado."}</p>
      {report.directories.length > 0 && <p className="break-words text-muted">Pastas de busca · {report.directories.join(", ")}</p>}
      <p>Login da CLI · {config.useMockAgent ? "Dispensado" : report.login === null ? "Indisponível" : report.login ? "Ativo" : `Confira o login com ${provider.loginHint}`}</p>
      <p>ACP v1 · {report.acp ? "Sessão iniciada" : "Sem sessão. Confira o adaptador e a autenticação."}
        {report.version && ` · versão ${report.version}`}</p>
      <p>Ponte MCP · {report.mcpTools ? `${report.mcpTools} ferramentas e leitura confirmada` : "Falha na leitura local. Confira se o aplicativo pode abrir conexões locais."}</p>
    </div>}
  </section>;
}
