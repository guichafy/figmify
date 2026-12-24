import { useEffect, useRef, useState } from "react";
import { CheckCircle2, CircleAlert, LoaderCircle, RotateCw, X, Zap } from "lucide-react";
import { api, type FastRefreshPlan } from "../lib/tauri";

interface Props {
  repoPath: string;
  visible: boolean;
  busy: boolean;
  canRestartServer?: boolean;
  restartingServer?: boolean;
  onRestartServer?: () => void;
  onConfigured: () => void;
}

type Notice = { plan: FastRefreshPlan } | { error: string } | { success: true };

export function FastRefresh({
  repoPath,
  visible,
  busy,
  canRestartServer,
  restartingServer,
  onRestartServer,
  onConfigured,
}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const [checking, setChecking] = useState(false);
  const [retry, setRetry] = useState(0);
  const [applying, setApplying] = useState(false);

  // Keep the current offer disabled during an edit and until its replacement arrives.
  useEffect(() => {
    if (dismissed) return;
    setChecking(true);
    if (busy) return;
    let current = true;
    api.inspectFastRefresh().then(
      (plan) => { if (current) setNotice(plan ? { plan } : null); },
      (error) => { if (current) setNotice({ error: String(error) }); },
    ).finally(() => { if (current) setChecking(false); });
    return () => { current = false; };
  }, [busy, dismissed, retry]);

  async function configure(plan: FastRefreshPlan) {
    if (busy || applying || checking) return;
    setApplying(true);
    try {
      await api.configureFastRefresh(plan.revision);
      setNotice({ success: true });
      onConfigured();
    } catch (error) {
      setNotice({ error: String(error) });
    } finally {
      dialog.current?.close();
      setApplying(false);
    }
  }

  if (!visible || !notice || dismissed) return null;
  const plan = "plan" in notice ? notice.plan : null;
  const error = "error" in notice ? notice.error || "Confira os arquivos do Vite." : null;
  const Icon = plan ? Zap : error ? CircleAlert : CheckCircle2;
  return (
    <div className="flex shrink-0 items-center gap-3 border-b border-line bg-panel px-4 py-2 text-xs text-body">
      <Icon
        size={16}
        className={`shrink-0 ${plan ? "text-accent" : error ? "text-warning" : "text-success"}`}
      />
      <p role={error ? "alert" : "status"} className="min-w-0 flex-1 wrap-anywhere">
        {plan && <><strong>React com Vite sem Fast Refresh.</strong> Preserve a rolagem e as animações durante as edições do agente.</>}
        {error && <><strong>Fast Refresh</strong> · {error}</>}
        {"success" in notice && (
          <><strong>Fast Refresh configurado.</strong> Se o Vite não aplicar a mudança, reinicie o servidor de desenvolvimento.</>
        )}
      </p>
      {plan && (
        <button
          disabled={busy || checking}
          className="shrink-0 rounded-md bg-selected px-3 py-1.5 font-medium text-accent hover:underline"
          onClick={() => dialog.current?.showModal()}
        >
          Configurar Fast Refresh
        </button>
      )}
      {error && (
        <button
          disabled={busy || checking}
          className="shrink-0 rounded-md px-3 py-1.5 font-medium text-accent hover:bg-hover"
          onClick={() => setRetry((n) => n + 1)}
        >
          Verificar novamente
        </button>
      )}
      {"success" in notice && canRestartServer && onRestartServer && (
        <button
          disabled={restartingServer}
          className="flex shrink-0 items-center gap-1.5 rounded-md bg-selected px-3 py-1.5 font-medium text-accent hover:underline"
          onClick={onRestartServer}
        >
          {restartingServer ? (
            <LoaderCircle size={13} className="animate-spin" aria-hidden="true" />
          ) : (
            <RotateCw size={13} aria-hidden="true" />
          )}
          {restartingServer ? "Reiniciando…" : "Reiniciar servidor"}
        </button>
      )}
      <button
        className="rounded-md p-1.5 text-muted hover:bg-hover"
        title="Dispensar até voltar a Code"
        aria-label="Dispensar aviso de Fast Refresh"
        onClick={() => setDismissed(true)}
      >
        <X size={15} />
      </button>
      {plan && (
        <dialog
          ref={dialog}
          className="figmify-dialog"
          aria-labelledby="fast-refresh-title"
          onCancel={(e) => { if (applying) e.preventDefault(); }}
        >
          <div className="figmify-scroll space-y-4 overflow-y-auto p-6 text-[13px] leading-relaxed text-body">
            <div>
              <h2 id="fast-refresh-title" className="text-base font-semibold text-ink">
                Configurar Fast Refresh
              </h2>
              <p className="mt-1 wrap-anywhere text-muted">{repoPath}</p>
            </div>
            <p>
              Nas edições compatíveis, o Vite atualiza os componentes React na mesma página.
              Isso ajuda a preservar a rolagem e as animações durante os ajustes do agente.
            </p>
            <div className="space-y-2 rounded-lg bg-surface p-4">
              <p>
                {plan.createConfig ? "Criar" : "Atualizar"} <code>{plan.configFile}</code> para usar <code>{plan.plugin}</code>.
              </p>
              {plan.command && (
                <>
                  <p>
                    Instalar o plugin e atualizar <code>package.json</code>
                    {plan.lockFile && <> e <code className="whitespace-nowrap">{plan.lockFile}</code></>}.
                  </p>
                  <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
                    <code>{plan.command}</code>
                  </pre>
                </>
              )}
            </div>
            <p className="text-muted">
              {plan.command && "O gerenciador local pode acessar o registro de pacotes. Os scripts de instalação ficam desativados. "}
              O Vite pode precisar de um reinício e recarregar a página ao aplicar a configuração.
            </p>
          </div>
          <div className="flex shrink-0 justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
            <button
              className="rounded-lg px-4 py-2 hover:bg-hover"
              disabled={applying}
              onClick={() => dialog.current?.close()}
            >
              Cancelar
            </button>
            <button
              className="flex items-center gap-2 rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
              disabled={applying || busy || checking}
              onClick={() => configure(plan)}
            >
              {applying && <LoaderCircle className="animate-spin" size={15} />}
              {applying ? "Configurando…" : "Aplicar configuração"}
            </button>
          </div>
        </dialog>
      )}
    </div>
  );
}
