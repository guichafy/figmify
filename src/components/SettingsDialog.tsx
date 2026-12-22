import { useEffect, useId, useRef, useState } from "react";
import { ShieldAlert, X } from "lucide-react";
import {
  announcedMode,
  contextWindow,
  launchOptions,
  modelName,
  modelOption,
  permissionModes,
  permissionSettings,
} from "../agent/session";
import type { AcpHarnessConfig, AcpSessionInfo, DevinPermissionMode } from "../types";

interface SettingsDialogProps {
  open: boolean;
  config: AcpHarnessConfig;
  session: AcpSessionInfo;
  devinDetected: boolean;
  devinPath: string | null;
  onClose: () => void;
  onSave: (config: AcpHarnessConfig) => Promise<void>;
}

export function SettingsDialog({
  open,
  config,
  session,
  devinDetected,
  devinPath,
  onClose,
  onSave,
}: SettingsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const formId = useId();
  const initial = permissionSettings(config);
  const [binary, setBinary] = useState(config.binary);
  const [argsText, setArgsText] = useState(initial.args.join(" "));
  const [permissionMode, setPermissionMode] = useState<DevinPermissionMode>(initial.permissionMode ?? "manual");
  const [bypassConfirmed, setBypassConfirmed] = useState(false);
  const [model, setModel] = useState(config.model ?? "");
  const [agentType, setAgentType] = useState(config.agentType ?? "");
  const [useMock, setUseMock] = useState(config.useMockAgent);
  const [attachMcp, setAttachMcp] = useState(config.attachMcpServer);
  const [apiKey, setApiKey] = useState(config.env["WINDSURF_API_KEY"] ?? "");

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const args = argsText === initial.args.join(" ") ? initial.args : argsText.trim().split(/\s+/).filter(Boolean);
  const draft = { ...config, binary: binary.trim() || "devin", args, useMockAgent: useMock, permissionMode };
  const launch = launchOptions(draft);
  const permissions = permissionSettings(draft);
  const permissionArg = permissions.args.length !== args.length;
  const mustConfirm = permissions.permissionMode === "bypass" && !bypassConfirmed;
  const currentMode = announcedMode(session);
  const modelArg = args.some((arg) => arg === "--model" || arg.startsWith("--model="));
  const typeArg = args.some((arg) => arg === "--agent-type" || arg.startsWith("--agent-type="));
  const models = open && session.connected && !session.isMock && !launch.cloud && binary === config.binary
    ? modelOption(session)?.choices
    : undefined;

  useEffect(() => {
    const saved = permissionSettings(config);
    setBinary(config.binary);
    setArgsText(saved.args.join(" "));
    setPermissionMode(saved.permissionMode ?? "manual");
    setBypassConfirmed(false);
    setModel(config.model ?? "");
    setAgentType(config.agentType ?? "");
    setUseMock(config.useMockAgent);
    setAttachMcp(config.attachMcpServer);
    setApiKey(config.env["WINDSURF_API_KEY"] ?? "");
  }, [config, open]);

  useEffect(() => {
    setBypassConfirmed(false);
  }, [argsText, binary, permissionMode, useMock]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      setError(null);
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Fallback for light-dismiss in engines (e.g. WebKit/Safari) without native closedby support
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    const handleClose = () => {
      dialog.returnValue = "";
      onClose();
    };
    dialog.addEventListener("close", handleClose);

    let cleanupFallback: (() => void) | undefined;
    if (!("closedBy" in HTMLDialogElement.prototype)) {
      let pressedOutside = false;
      const isOutside = (e: PointerEvent) => {
        const r = dialog.getBoundingClientRect();
        return (
          e.clientX < r.left ||
          e.clientX > r.right ||
          e.clientY < r.top ||
          e.clientY > r.bottom
        );
      };
      const onDown = (e: PointerEvent) => {
        pressedOutside = isOutside(e);
      };
      const onUp = (e: PointerEvent) => {
        if (pressedOutside && isOutside(e)) dialog.close();
      };
      dialog.addEventListener("pointerdown", onDown);
      dialog.addEventListener("pointerup", onUp);
      cleanupFallback = () => {
        dialog.removeEventListener("pointerdown", onDown);
        dialog.removeEventListener("pointerup", onUp);
      };
    }

    return () => {
      dialog.removeEventListener("close", handleClose);
      cleanupFallback?.();
    };
  }, [onClose]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving || mustConfirm || permissions.invalid) return;
    setSaving(true);
    setError(null);
    const env: Record<string, string> = { ...config.env };
    if (apiKey.trim()) {
      env["WINDSURF_API_KEY"] = apiKey.trim();
    } else {
      delete env["WINDSURF_API_KEY"];
    }
    try {
      await onSave({
        binary: draft.binary,
        args: permissions.args,
        ...(permissions.permissionMode && { permissionMode: permissions.permissionMode }),
        model: modelArg ? null : model.trim() || null,
        agentType: typeArg ? null : agentType.trim() || null,
        useMockAgent: useMock,
        attachMcpServer: attachMcp,
        env,
      });
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      className="figmify-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex shrink-0 items-center justify-between border-b border-line px-5 py-4">
        <h1 id={titleId} className="text-sm font-semibold text-ink">
          Agente e contexto do projeto
        </h1>
        <button
          type="button"
          aria-label="Fechar configurações"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-muted hover:bg-hover hover:text-ink"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <form id={formId} onSubmit={handleSubmit} className="figmify-scroll space-y-4 overflow-y-auto p-5 text-xs">
        {session.connected && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-selected px-3 py-2 text-accent">
            <strong>Sessão atual · {modelName(session) ?? "Modelo não informado"}</strong>
            <span>{session.isMock ? "Sem inferência" : contextWindow(session)?.label ?? "Contexto não informado"}</span>
            {currentMode && <span>Modo anunciado · {currentMode}</span>}
          </div>
        )}
        <div className="rounded-xl border border-line bg-workspace p-3">
          <div className="flex items-center justify-between">
            <span className="font-semibold text-body">Status do Devin CLI</span>
            <span
              title={devinPath ?? undefined}
              className={`max-w-[65%] truncate rounded-full px-2 py-0.5 font-mono text-[10px] ${
                devinDetected
                  ? "bg-success/8 text-success"
                  : "bg-warning/8 text-warning"
              }`}
            >
              {devinDetected ? `Detectado: ${devinPath}` : "Não encontrado no PATH"}
            </span>
          </div>
          <p className="mt-1 text-[11px] text-muted">
            O Figmify usa <code>devin acp</code> por padrão. Trocar de agente ou alterar os argumentos fecha o navegador local.
          </p>
        </div>

        <label className="flex items-start gap-2.5 rounded-xl border border-line bg-workspace p-3">
          <input
            type="checkbox"
            autoFocus
            checked={useMock}
            onChange={(e) => setUseMock(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded"
          />
          <div>
            <div className="font-semibold text-ink">
              Usar simulador local
            </div>
            <p className="mt-0.5 text-[11px] text-muted">
              Teste o fluxo sem credenciais do Devin. O simulador pode solicitar permissões e gravar arquivos.
            </p>
          </div>
        </label>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="cfg-binary" className="block font-medium text-body">
              Executável ACP
            </label>
            <input
              id="cfg-binary"
              value={binary}
              onChange={(e) => setBinary(e.target.value)}
              disabled={useMock}
              placeholder="devin"
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
          </div>

          <div>
            <label htmlFor="cfg-args" className="block font-medium text-body">
              Argumentos
            </label>
            <input
              id="cfg-args"
              value={argsText}
              onChange={(e) => setArgsText(e.target.value)}
              disabled={useMock}
              placeholder="acp"
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
          </div>

          <div>
            <label htmlFor="cfg-model" className="block font-medium text-body">
              Modelo solicitado <code>--model</code>
            </label>
            <input
              id="cfg-model"
              list="cfg-models"
              value={modelArg || launch.cloud ? "" : model}
              onChange={(e) => setModel(e.target.value)}
              disabled={useMock || modelArg || launch.cloud}
              placeholder={modelArg ? "Definido nos argumentos" : "Padrão do agente"}
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
            <datalist id="cfg-models">
              {models?.map((choice) => (
                <option key={choice.value} value={choice.value}>{choice.name}</option>
              ))}
            </datalist>
          </div>

          <div>
            <label htmlFor="cfg-agent-type" className="block font-medium text-body">
              Tipo de agente <code>--agent-type</code>
            </label>
            <input
              id="cfg-agent-type"
              list="cfg-agent-types"
              value={typeArg || launch.cloud ? "" : agentType}
              onChange={(e) => setAgentType(e.target.value)}
              disabled={useMock || typeArg || launch.cloud}
              placeholder={typeArg ? "Definido nos argumentos" : "Padrão do agente"}
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
            <datalist id="cfg-agent-types">
              {launch.devin && ["review", "summarizer", "codemap", "lister"].map((type) => <option key={type} value={type} />)}
            </datalist>
          </div>
        </div>

        {launch.cloud && (
          <p className="text-warning">O Devin Cloud ignora as opções locais de modelo e tipo de agente. Consulte os valores da sessão após conectar.</p>
        )}
        <section className="space-y-2 rounded-xl border border-line bg-workspace p-3">
          <div className="flex items-center justify-between gap-3">
            <label htmlFor="cfg-permission" className="font-semibold text-ink">Modo de permissão do Devin</label>
            <select
              id="cfg-permission"
              aria-describedby="cfg-permission-help"
              value={permissions.permissionMode ?? ""}
              disabled={!permissions.permissionMode || permissionArg}
              onChange={(event) => setPermissionMode(event.target.value as DevinPermissionMode)}
              className="min-w-32 rounded-lg border border-edge bg-panel px-2.5 py-1.5 font-medium text-ink disabled:opacity-60"
            >
              {!permissions.permissionMode && <option value="">Indisponível</option>}
              {Object.entries(permissionModes).map(([value, mode]) => (
                <option key={value} value={value}>{mode.label}</option>
              ))}
            </select>
          </div>
          <div id="cfg-permission-help" className="space-y-1 text-[11px] leading-relaxed text-muted">
            {permissions.invalid ? (
              <p role="alert" className="text-danger">Remova o argumento <code>--permission-mode</code> duplicado ou inválido para escolher o modo aqui.</p>
            ) : permissions.permissionMode ? (
              <>
                {permissionArg && (
                  <p>Modo definido em Argumentos. Ao salvar, o Figmify transfere <code>--permission-mode</code> para este seletor.</p>
                )}
                <p className={permissions.permissionMode === "bypass" ? "text-warning" : "text-body"}>
                  {permissionModes[permissions.permissionMode].description}
                </p>
                <p>Vale em Canvas &amp; IR e Code até fechar o Figmify. A configuração global do Devin permanece igual.</p>
                {permissions.permissionMode === "bypass" && (
                  <p className="font-medium text-warning">Ao trocar de repositório, a permissão volta a Manual.</p>
                )}
                {permissions.permissionMode !== initial.permissionMode && (
                  <p>Alterar só o modo mantém a página e o histórico visíveis. O próximo pedido de cada chat inicia uma nova sessão sem o contexto anterior.</p>
                )}
              </>
            ) : (
              <p>Disponível com <code>devin acp</code> local, sem simulador, <code>--cloud</code> ou <code>--sandbox</code>.</p>
            )}
          </div>
          {permissions.permissionMode === "bypass" && (
            <label className="flex cursor-pointer items-start gap-2 rounded-lg bg-warning/10 p-2.5 font-medium text-warning">
              <input type="checkbox" required checked={bypassConfirmed}
                onChange={(e) => setBypassConfirmed(e.target.checked)} className="mt-0.5 size-4 shrink-0" />
              <span>Confirmo o uso de Bypass em Canvas &amp; IR e Code, inclusive para comandos e alterações de arquivos sem aprovação prévia.</span>
              <ShieldAlert size={16} className="shrink-0" aria-hidden="true" />
            </label>
          )}
        </section>
        <div>
          <label htmlFor="cfg-apikey" className="block font-medium text-body">
            <code>WINDSURF_API_KEY</code> (opcional — usa <code>devin auth login</code> se vazio)
          </label>
          <input
            id="cfg-apikey"
            type="password"
            autoComplete="off"
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            disabled={useMock}
            placeholder="Deixe vazio para usar sessão autenticada do Devin CLI"
            className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
          />
        </div>

        <label className="flex items-start gap-2.5 rounded-xl border border-line bg-workspace p-3">
          <input
            type="checkbox"
            checked={attachMcp}
            onChange={(e) => setAttachMcp(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded"
          />
          <div>
            <div className="font-semibold text-ink">
              Conectar o servidor MCP do Figmify
            </div>
            <p className="mt-0.5 text-[11px] text-muted">
              Em Code, o agente consulta camadas, imagens, tokens, Code Connect e skills. Em Canvas & IR, o chat edita o documento pela ponte local. O executável externo mantém suas próprias permissões no computador.
            </p>
          </div>
        </label>
      </form>
      <footer className="flex shrink-0 items-center justify-end gap-2 border-t border-line px-5 py-3">
        {error && <p role="alert" className="mr-auto min-w-0 break-words text-xs text-danger">{error}</p>}
        <button
          type="button"
          onClick={() => dialogRef.current?.close()}
          className="min-h-8 shrink-0 rounded-lg border border-line px-3.5 py-1.5 text-xs text-body hover:bg-surface"
        >
          Cancelar
        </button>
        <button
          type="submit"
          form={formId}
          disabled={saving || mustConfirm || permissions.invalid}
          className="min-h-8 shrink-0 rounded-lg bg-action px-4 py-1.5 text-xs font-semibold text-white hover:bg-action-hover"
        >
          {saving ? "Salvando…" : "Salvar configuração"}
        </button>
      </footer>
    </dialog>
  );
}
