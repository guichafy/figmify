import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  Check,
  ChevronDown,
  CircleAlert,
  Globe,
  LoaderCircle,
  Play,
  Plug,
  Unplug,
  RotateCw,
  ShieldAlert,
  Square,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import {
  formatPreparingLabel,
  formatRunningLabel,
  formatServerActionLabel,
  isPreparing,
} from "./devServer";
import type { DevServerController } from "./useDevServer";

interface ToolbarProps {
  controller: DevServerController;
  onOpenBrowser: () => void;
}

export function DevServerToolbar({ controller, onOpenBrowser }: ToolbarProps) {
  const {
    snapshot,
    selectedTarget,
    selectTarget,
    pending,
    logsOpen,
    setLogsOpen,
    requestStart,
    stop,
    restart,
  } = controller;
  const [menuOpen, setMenuOpen] = useState(false);
  const menuTrigger = useRef<HTMLButtonElement>(null);

  const targets = snapshot.plan?.targets ?? [];
  const { status, error } = snapshot;
  const hasLogs = useSyncExternalStore(controller.logs.subscribe, () => controller.logs.read().length > 0);

  if (!selectedTarget && status === "stopped" && !error) return null;

  const isRunning = status === "running";
  const stopLabel = status === "installing" ? "Cancelar instalação" : "Parar servidor local";
  const isStopping = status === "stopping";
  const isError = status === "error";
  const waiting = status === "stopped" && controller.remembered?.enabled;
  const showLogsToggle = hasLogs || status !== "stopped" || Boolean(error) || controller.remembered;

  return (
    <div
      className="relative flex shrink-0 items-center gap-1"
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) {
          setMenuOpen(false);
        }
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && menuOpen) {
          event.stopPropagation();
          setMenuOpen(false);
          menuTrigger.current?.focus();
        }
      }}
    >
      <div className="inline-flex shrink-0 items-center rounded-md border border-line bg-surface p-0.5 text-xs">
        {isRunning ? (
          <>
            <button
              type="button"
              onClick={() => {
                if (snapshot.url) onOpenBrowser();
                else setLogsOpen(true);
              }}
              className="flex items-center gap-1.5 rounded px-2 py-1 font-medium text-ink hover:bg-hover"
              title={
                snapshot.url
                  ? `Servidor em execução em ${snapshot.url} — clique para abrir a aba Navegador`
                  : error ?? "Servidor local em execução"
              }
            >
              <span
                className={`size-2 shrink-0 rounded-full ${error ? "bg-warning" : "bg-success"}`}
                aria-hidden="true"
              />
              <span className="whitespace-nowrap">{formatRunningLabel(snapshot, selectedTarget)}{snapshot.external && " · externo"}</span>
            </button>
            {snapshot.external ? (
              <button
                type="button"
                disabled={pending}
                onClick={() => void stop()}
                title="Desconectar e pausar a reconexão automática sem encerrar o Vite"
                aria-label="Desconectar do Vite"
                className="rounded p-1 text-body hover:bg-hover hover:text-ink"
              >
                <Unplug size={14} aria-hidden="true" />
              </button>
            ) : (
              <>
                <button
                  type="button"
                  disabled={pending}
                  onClick={() => void restart()}
                  title="Reiniciar servidor local"
                  aria-label="Reiniciar servidor local"
                  className="rounded p-1 text-body hover:bg-hover hover:text-ink"
                >
                  <RotateCw size={13} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  disabled={pending}
                  onClick={() => void stop()}
                  title="Parar servidor local"
                  aria-label="Parar servidor local"
                  className="rounded p-1 text-danger hover:bg-hover"
                >
                  <Square size={12} fill="currentColor" aria-hidden="true" />
                </button>
              </>
            )}
          </>
        ) : status === "available" ? (
          <button
            type="button"
            onClick={() => setLogsOpen(true)}
            className="flex items-center gap-1.5 rounded px-2 py-1 font-medium whitespace-nowrap text-accent hover:bg-hover"
          >
            <Plug size={14} aria-hidden="true" />
            {snapshot.candidates.length > 1 ? `Vite · ${snapshot.candidates.length} instâncias` : "Vite disponível"}
          </button>
        ) : isPreparing(status) ? (
          <>
            <span className="flex items-center gap-1.5 px-2 py-1 font-medium text-body">
              <LoaderCircle size={13} className="animate-spin text-accent" aria-hidden="true" />
              <span className="whitespace-nowrap">
                {formatPreparingLabel(status, selectedTarget)}
              </span>
            </span>
            <button
              type="button"
              disabled={pending}
              onClick={() => void stop()}
              title={stopLabel}
              aria-label={stopLabel}
              className="rounded p-1 text-danger hover:bg-hover"
            >
              <Square size={12} fill="currentColor" aria-hidden="true" />
            </button>
          </>
        ) : isStopping ? (
          <span className="flex items-center gap-1.5 px-2 py-1 font-medium text-muted">
            <LoaderCircle size={13} className="animate-spin" aria-hidden="true" />
            <span className="whitespace-nowrap">Parando…</span>
          </span>
        ) : selectedTarget ? (
          <>
            <button
              type="button"
              disabled={pending}
              onClick={() => requestStart(selectedTarget)}
              title={
                isError && error
                  ? `Última execução falhou: ${error}`
                  : `${selectedTarget.displayCommand} (${selectedTarget.frameworkLabel})`
              }
              className="flex items-center gap-1.5 rounded px-2 py-1 font-medium text-ink hover:bg-hover"
            >
              {isError ? (
                <CircleAlert size={13} className="shrink-0 text-danger" aria-hidden="true" />
              ) : (
                <Play size={12} fill="currentColor" className="shrink-0 text-success" aria-hidden="true" />
              )}
              <span className="whitespace-nowrap">{formatServerActionLabel(selectedTarget)}</span>
            </button>
            {targets.length > 1 && (
              <button
                ref={menuTrigger}
                type="button"
                disabled={pending}
                aria-label="Escolher servidor local"
                aria-haspopup="menu"
                aria-expanded={menuOpen}
                onClick={(event) => {
                  event.currentTarget.focus();
                  setMenuOpen((open) => !open);
                }}
                className="rounded border-l border-line px-1 py-1 text-muted hover:bg-hover hover:text-ink"
              >
                <ChevronDown size={13} aria-hidden="true" />
              </button>
            )}
          </>
        ) : null}

        {showLogsToggle && (
          <button
            type="button"
            aria-label="Saída do servidor local"
            aria-pressed={logsOpen}
            title={waiting ? `Aguardando o Vite na porta ${controller.remembered?.port}` : logsOpen ? "Ocultar saída do servidor" : "Exibir saída do servidor"}
            onClick={() => setLogsOpen(!logsOpen)}
            className="relative rounded border-l border-line px-1.5 py-1 text-muted hover:bg-hover hover:text-ink aria-pressed:bg-selected aria-pressed:text-accent"
          >
            {waiting ? (
              <span className="flex items-center gap-1 text-accent">
                <RotateCw size={13} aria-hidden="true" /> :{controller.remembered?.port}
              </span>
            ) : <Terminal size={13} aria-hidden="true" />}
            {isError && !logsOpen && (
              <span
                className="absolute top-0.5 right-0.5 size-1.5 rounded-full bg-danger"
                aria-hidden="true"
              />
            )}
          </button>
        )}
      </div>

      {menuOpen && targets.length > 1 && (
        <>
          <div
            aria-hidden="true"
            onClick={() => setMenuOpen(false)}
            className="fixed inset-0 z-40"
          />
          <div
            role="menu"
            aria-label="Servidores locais detectados"
            className="absolute top-10 right-0 z-50 w-72 rounded-xl border border-line bg-panel p-1.5 shadow-popover"
          >
            <div className="px-2.5 py-1.5 text-[10px] font-semibold text-muted">
              Servidores detectados ({targets.length})
            </div>
            <div className="max-h-64 space-y-0.5 overflow-y-auto">
              {targets.map((target) => {
                const selected = target.id === selectedTarget?.id;
                return (
                  <button
                    key={target.id}
                    type="button"
                    role="menuitemradio"
                    aria-checked={selected}
                    onClick={() => {
                      selectTarget(target.id);
                      setMenuOpen(false);
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs ${
                      selected ? "bg-selected text-accent" : "text-body hover:bg-surface"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5 font-semibold">
                        <span className="truncate">{target.name}</span>
                        <span className="shrink-0 rounded bg-surface px-1.5 py-0.5 text-[10px] font-medium text-muted">
                          {target.frameworkLabel}
                        </span>
                      </div>
                      <div className="truncate font-mono text-[10px] text-muted">
                        {target.displayCommand}
                      </div>
                    </div>
                    {selected && <Check size={14} className="shrink-0 text-success" aria-hidden="true" />}
                  </button>
                );
              })}
            </div>
          </div>
        </>
      )}
    </div>
  );
}

interface DialogProps {
  controller: DevServerController;
  repoPath: string;
}

export function DevServerTrustDialog({ controller, repoPath }: DialogProps) {
  const { confirmTarget, confirmError, pending, dismissConfirm, confirmAndStart, snapshot } = controller;
  const dialog = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const el = dialog.current;
    if (!el) return;
    if (confirmTarget && !el.open) el.showModal();
    if (!confirmTarget && el.open) el.close();
  }, [confirmTarget]);

  if (!confirmTarget) return null;

  const warnings = [
    ...(snapshot.plan?.warnings ?? []),
    ...(!confirmTarget.dependenciesInstalled
      ? ["A pasta node_modules não foi encontrada. Se o comando falhar, instale as dependências do projeto antes."]
      : []),
    ...(confirmTarget.portBlocked
      ? ["A porta 1420 é reservada ao Figmify. Configure outra porta para abrir o projeto no Navegador."]
      : []),
  ];

  return (
    <dialog
      ref={dialog}
      className="figmify-dialog"
      aria-labelledby="dev-server-trust-title"
      onCancel={(event) => {
        if (pending) {
          event.preventDefault();
          return;
        }
        dismissConfirm();
      }}
    >
      <div className="figmify-scroll space-y-4 overflow-y-auto p-6 text-[13px] leading-relaxed text-body">
        <div>
          <h2 id="dev-server-trust-title" className="text-base font-semibold text-ink">
            Iniciar servidor de desenvolvimento ({confirmTarget.frameworkLabel})
          </h2>
          <p className="mt-1 wrap-anywhere text-muted">
            {repoPath}
            {confirmTarget.cwdRelative ? ` / ${confirmTarget.cwdRelative}` : ""}
          </p>
        </div>

        <p>
          Iniciar o servidor executa o script configurado no <code>package.json</code> deste
          repositório. Confirme que você confia neste projeto antes da primeira execução.
        </p>

        <div className="space-y-2 rounded-lg bg-surface p-4">
          <div className="text-xs font-medium text-muted">Comando a executar</div>
          <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
            <code>{confirmTarget.displayCommand}</code>
          </pre>
          <div className="text-xs font-medium text-muted">
            Script <code>{confirmTarget.scriptName}</code> em <code>package.json</code>
          </div>
          <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
            <code>{confirmTarget.scriptCommand}</code>
          </pre>
          {confirmTarget.lifecycleCommands.length > 0 && (
            <>
              <div className="text-xs font-medium text-muted">Também executa</div>
              <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
                <code>{confirmTarget.lifecycleCommands.join("\n")}</code>
              </pre>
            </>
          )}
        </div>

        {warnings.length > 0 && (
          <div className="space-y-1.5 rounded-lg border border-warning/30 bg-warning/10 p-3 text-xs text-warning">
            {warnings.map((warning, idx) => (
              <p key={idx} className="flex items-start gap-2">
                <ShieldAlert size={14} className="mt-0.5 shrink-0" aria-hidden="true" />
                <span>{warning}</span>
              </p>
            ))}
          </div>
        )}

        {confirmError && (
          <p role="alert" className="text-xs text-danger">
            {confirmError}
          </p>
        )}

        <p className="text-xs text-muted">
          O Figmify lembra esta aprovação neste computador enquanto o script do projeto não mudar.
          Ao trocar de projeto ou fechar o aplicativo, o servidor é encerrado automaticamente.
        </p>
      </div>

      <div className="flex shrink-0 justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
        <button
          type="button"
          className="rounded-lg px-4 py-2 hover:bg-hover"
          disabled={pending}
          onClick={dismissConfirm}
        >
          Cancelar
        </button>
        <button
          type="button"
          className="flex items-center gap-2 rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
          disabled={pending}
          onClick={() => void confirmAndStart()}
        >
          {pending && <LoaderCircle className="animate-spin" size={15} aria-hidden="true" />}
          {pending ? "Iniciando…" : "Confiar e iniciar"}
        </button>
      </div>
    </dialog>
  );
}

interface OutputProps {
  controller: DevServerController;
  onOpenBrowser?: () => void;
}

export function DevServerOutputPanel({ controller, onOpenBrowser }: OutputProps) {
  const { snapshot, selectedTarget, logsOpen, setLogsOpen, clearLogs } = controller;
  const logs = useSyncExternalStore(controller.logs.subscribe, controller.logs.read);
  const scrollRef = useRef<HTMLDivElement>(null);
  const releaseDialog = useRef<HTMLDialogElement>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const candidates = snapshot.candidates;
  const conflict = candidates.find((item) => item.id === selectedId)
    ?? candidates.find((item) => item.id === controller.rememberedId) ?? candidates[0];
  const available = snapshot.status === "available";
  const multiple = available && candidates.length > 1;

  useEffect(() => {
    if (!available) setSelectedId(null);
  }, [available]);

  async function refreshInstances() {
    setRefreshing(true);
    try {
      await controller.refresh();
    } finally {
      setRefreshing(false);
    }
  }

  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !logsOpen) return;
    el.scrollTop = el.scrollHeight;
  }, [logs.length, logsOpen]);

  if (!logsOpen) return null;

  return (
    <section
      aria-label="Saída do servidor local"
      className={`flex shrink-0 flex-col border-t border-line bg-panel text-xs ${available ? "" : "h-48"}`}
    >
      <div className="flex shrink-0 items-center gap-2 border-b border-line px-3 py-1.5">
        <Terminal size={14} className="shrink-0 text-muted" aria-hidden="true" />
        <span className="font-semibold text-ink">{
          available ? "Instâncias do Vite" : snapshot.status === "installing" ? "Saída do projeto" : "Saída do servidor"
        }</span>
        {selectedTarget && (
          <span className="truncate font-mono text-[11px] text-muted">
            {selectedTarget.frameworkLabel} · {snapshot.external ? "servidor externo" : selectedTarget.displayCommand}
          </span>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {snapshot.status === "running" && snapshot.url && onOpenBrowser && (
            <button
              type="button"
              onClick={onOpenBrowser}
              className="flex items-center gap-1.5 rounded-md bg-selected px-2.5 py-1 font-medium text-accent hover:underline"
            >
              <Globe size={13} aria-hidden="true" />
              Abrir no Navegador
            </button>
          )}
          {available ? (
            <button
              type="button"
              disabled={controller.pending || refreshing}
              onClick={() => void refreshInstances()}
              aria-label="Atualizar instâncias do Vite"
              className="flex items-center gap-1.5 rounded-md px-2 py-1.5 text-body hover:bg-hover"
            >
              <RotateCw size={13} className={refreshing ? "animate-spin" : ""} aria-hidden="true" />
              Atualizar
            </button>
          ) : (
            <button
              type="button"
              disabled={logs.length === 0}
              onClick={() => void clearLogs()}
              title="Limpar saída"
              aria-label="Limpar saída do servidor"
              className="rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink"
            >
              <Trash2 size={13} aria-hidden="true" />
            </button>
          )}
          <button
            type="button"
            onClick={() => setLogsOpen(false)}
            title="Fechar saída"
            aria-label="Fechar saída do servidor"
            className="rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink"
          >
            <X size={14} aria-hidden="true" />
          </button>
        </div>
      </div>

      {controller.remembered && (snapshot.external || available || snapshot.status === "stopped") && (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line px-4 py-2">
          <label className="flex cursor-pointer items-center gap-2 text-ink">
            <input
              type="checkbox"
              checked={controller.remembered.enabled}
              disabled={controller.pending || refreshing}
              onChange={(event) => controller.setReconnect(event.target.checked)}
              className="accent-action"
            />
            Reconectar automaticamente à porta {controller.remembered.port}
          </label>
          <span className="text-muted">
            {controller.remembered.enabled && !snapshot.external && !controller.rememberedId
              ? "Aguardando o Vite deste projeto."
              : "Preferência deste projeto."}
          </span>
        </div>
      )}

      {available && conflict?.url && (
        <div className="flex flex-wrap items-center justify-between gap-4 bg-workspace px-4 py-3">
          <div className="min-w-0 flex-1 basis-96 space-y-2">
            {multiple ? (
              <fieldset disabled={controller.pending || refreshing}>
                <legend className="mb-1.5 font-semibold text-ink">
                  Escolha uma das {candidates.length} instâncias deste projeto
                </legend>
                <div className="figmify-scroll max-h-32 space-y-1 overflow-y-auto">
                  {candidates.map((item) => (
                    <label
                      key={item.id}
                      className="flex cursor-pointer items-center gap-2 rounded-md border border-line bg-panel px-3 py-2 hover:bg-hover has-checked:border-accent has-checked:bg-selected"
                    >
                      <input
                        type="radio"
                        name="vite-instance"
                        checked={item.id === conflict.id}
                        onChange={() => setSelectedId(item.id)}
                        className="accent-action"
                      />
                      <span className="font-mono text-ink">{item.url}</span>
                      {item.id === controller.rememberedId && (
                        <span className="text-[11px] font-medium text-accent">Última conexão</span>
                      )}
                      {item.port === selectedTarget?.defaultPort && (
                        <span className="text-[11px] font-medium text-accent">Porta configurada</span>
                      )}
                      <span className="ml-auto font-mono text-[11px] text-muted">PID {item.pid}</span>
                    </label>
                  ))}
                </div>
              </fieldset>
            ) : (
              <>
                <p className="font-semibold text-ink">O Vite deste projeto já está em execução</p>
                <p className="font-mono text-[11px] text-muted">{conflict.url} · PID {conflict.pid}</p>
              </>
            )}
            <p className="text-body">Ao conectar, o Figmify lembrará esta instância e ativará a reconexão automática. O terminal mantém o controle do Vite.</p>
          </div>
          <div className="flex items-center gap-2 font-medium">
            <button
              type="button"
              disabled={controller.pending || refreshing}
              onClick={() => void controller.stop()}
              className="rounded-md px-3 py-2 text-muted hover:bg-hover"
            >
              Cancelar
            </button>
            <button
              type="button"
              disabled={controller.pending || refreshing}
              className="rounded-md border border-line bg-panel px-3 py-2 text-body hover:bg-hover"
              onClick={() => releaseDialog.current?.showModal()}
            >
              Encerrar e iniciar…
            </button>
            <button
              type="button"
              disabled={controller.pending || refreshing}
              onClick={() => void controller.resolveConflict(conflict.id, "connect")}
              className="flex items-center gap-1.5 rounded-md bg-action px-3 py-2 text-white hover:bg-action-hover"
            >
              <Plug size={14} aria-hidden="true" />
              Conectar ao servidor
            </button>
          </div>
        </div>
      )}

      {snapshot.error && (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 border-b border-danger/25 bg-danger/10 px-3 py-2 text-xs text-danger"
        >
          <span>{snapshot.error}</span>
          {conflict && (
            <button
              type="button"
              disabled={controller.pending}
              className="shrink-0 rounded-md border border-danger/40 px-3 py-1.5 font-medium hover:bg-danger/10"
              onClick={() => releaseDialog.current?.showModal()}
            >
              Liberar porta…
            </button>
          )}
        </div>
      )}

      {conflict && (
        <dialog
          key={conflict.id}
          ref={releaseDialog}
          className="figmify-dialog"
          aria-labelledby="release-port-title"
          aria-describedby="release-port-description"
          onCancel={(event) => { if (controller.pending) event.preventDefault(); }}
        >
          <div className="space-y-3 p-6 text-[13px] leading-relaxed text-body">
            <h2 id="release-port-title" className="flex items-center gap-2 text-base font-semibold text-ink">
              <ShieldAlert className="text-warning" size={18} aria-hidden="true" />
              Liberar a porta {conflict.port}?
            </h2>
            <p id="release-port-description">
              O Figmify vai encerrar o processo Node.js <strong>(PID {conflict.pid})</strong> deste
              projeto e executar <code>{selectedTarget?.displayCommand}</code> novamente.
              Outras abas e ferramentas que usam esse servidor perderão a conexão.
            </p>
            {multiple && (
              <p className="text-xs text-muted">
                As outras instâncias continuarão em execução. O novo servidor usará a configuração de porta do projeto.
              </p>
            )}
            <p className="font-mono text-xs wrap-anywhere text-muted">
              {snapshot.repoPath}{selectedTarget?.cwdRelative && `/${selectedTarget.cwdRelative}`}
            </p>
          </div>
          <div className="flex justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
            <button
              type="button"
              className="rounded-lg px-4 py-2 hover:bg-hover"
              disabled={controller.pending}
              onClick={() => releaseDialog.current?.close()}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="flex items-center gap-2 rounded-lg border border-danger/40 bg-danger/10 px-4 py-2 text-danger hover:bg-danger/20"
              disabled={controller.pending}
              onClick={() => void controller.resolveConflict(conflict.id, "restart")}
            >
              {controller.pending && <LoaderCircle className="animate-spin" size={15} aria-hidden="true" />}
              {controller.pending ? "Liberando porta…" : "Encerrar e iniciar"}
            </button>
          </div>
        </dialog>
      )}

      <div
        ref={scrollRef}
        tabIndex={0}
        hidden={available}
        aria-label="Logs do servidor local"
        className="figmify-scroll min-h-0 flex-1 overflow-y-auto bg-workspace px-3 py-2 font-mono text-[11px] leading-relaxed"
      >
        {logs.length === 0 ? (
          <p className="text-muted">Nenhuma saída registrada ainda.</p>
        ) : (
          logs.map((line) => (
            <div
              key={line.id}
              className={`whitespace-pre-wrap wrap-anywhere ${
                line.stream === "stderr"
                  ? "text-warning"
                  : line.stream === "system"
                    ? "text-muted"
                    : "text-body"
              }`}
            >
              {line.text}
            </div>
          ))
        )}
      </div>
    </section>
  );
}
