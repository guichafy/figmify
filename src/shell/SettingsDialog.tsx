import { AgentDiagnostic } from "./AgentDiagnostic";
import { useEffect, useId, useRef, useState } from "react";
import { McpActivity } from "./McpActivity";
import { ShieldAlert, X } from "lucide-react";
import {
  binaryMatchesProvider,
  presetConfig,
  PROVIDERS,
  resolveProvider,
} from "../agent/providers";
import {
  announcedMode,
  contextWindow,
  launchOptions,
  modelName,
  modelOption,
  permissionModesFor,
  permissionSettings,
} from "../agent/session";
import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  AgentPermissionMode,
  AgentProvider,
  DetectedAgent,
} from "../types";

interface SettingsDialogProps {
  open: boolean;
  config: AcpHarnessConfig;
  session: AcpSessionInfo;
  detectedAgents: DetectedAgent[];
  onInspect: (docId: string, id: string) => void;
  onClose: () => void;
  onSave: (config: AcpHarnessConfig) => Promise<void>;
}

const PROVIDER_ORDER: AgentProvider[] = ["devin", "claude_code", "codex", "custom"];

function installHint(provider: AgentProvider): string {
  switch (provider) {
    case "devin":
      return "Instale o Devin CLI ou informe o caminho do executável abaixo.";
    case "claude_code":
      return "Instale claude-agent-acp (ou Node.js/npx) ou informe o caminho do executável abaixo.";
    case "codex":
      return "Instale codex-acp (ou Node.js/npx) ou informe o caminho do executável abaixo.";
    case "custom":
      return "Informe o caminho de qualquer binário compatível com ACP v1.";
  }
}

export function SettingsDialog({
  open,
  config,
  session,
  detectedAgents,
  onClose,
  onInspect,
  onSave,
}: SettingsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const formId = useId();
  const initial = permissionSettings(config);
  const savedProvider = initial.provider;
  const savedApiKeyEnv = PROVIDERS[savedProvider].apiKeyEnv;

  const [provider, setProvider] = useState<AgentProvider>(savedProvider);
  const [binary, setBinary] = useState(config.binary);
  const [argsText, setArgsText] = useState(initial.args.join(" "));
  const [permissionMode, setPermissionMode] = useState<AgentPermissionMode>(initial.permissionMode ?? "manual");
  const [bypassConfirmed, setBypassConfirmed] = useState(false);
  const [npxConfirmed, setNpxConfirmed] = useState(false);
  const [model, setModel] = useState(config.model ?? "");
  const [agentType, setAgentType] = useState(config.agentType ?? "");
  const [useMock, setUseMock] = useState(config.useMockAgent);
  const [attachMcp, setAttachMcp] = useState(config.attachMcpServer);
  const [apiKey, setApiKey] = useState(savedApiKeyEnv ? config.env[savedApiKeyEnv] ?? "" : "");

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const initialArgsText = initial.args.join(" ");
  const args =
    provider === savedProvider && argsText === initialArgsText
      ? initial.args
      : argsText.trim().split(/\s+/).filter(Boolean);
  const draftBinary = provider === "devin" ? binary.trim() || "devin" : binary.trim();
  const draft: AcpHarnessConfig = {
    ...config,
    provider,
    binary: draftBinary,
    args,
    useMockAgent: useMock,
    permissionMode,
  };
  const launch = launchOptions(draft);
  const permissions = permissionSettings(draft);
  const permissionArg = permissions.args.length !== args.length;
  const providerMeta = PROVIDERS[provider];
  const modeMeta = permissionModesFor(provider);
  const detected = provider === "custom"
    ? undefined
    : detectedAgents.find((agent) => agent.provider === provider);
  const binaryOverride = binary.trim().length > 0;
  const requiresNpxApproval =
    !useMock && Boolean(detected?.usesNpxFallback) && !detected?.npxTrusted && !binaryOverride;
  const mustConfirmNpx = requiresNpxApproval && !npxConfirmed;
  const mustConfirm = permissions.permissionMode === "bypass" && !bypassConfirmed;
  const missingCustomBinary = !useMock && provider === "custom" && !binary.trim();
  const currentMode = announcedMode(session);
  const modelArg = launch.devin && args.some((arg) => arg === "--model" || arg.startsWith("--model="));
  const typeArg = launch.devin && args.some((arg) => arg === "--agent-type" || arg.startsWith("--agent-type="));
  const models =
    open &&
    session.connected &&
    !session.isMock &&
    !launch.cloud &&
    provider === resolveProvider(config) &&
    binary === config.binary
      ? modelOption(session)?.choices
      : undefined;

  useEffect(() => {
    const saved = permissionSettings(config);
    const keyEnv = PROVIDERS[saved.provider].apiKeyEnv;
    setProvider(saved.provider);
    setBinary(config.binary);
    setArgsText(saved.args.join(" "));
    setPermissionMode(saved.permissionMode ?? "manual");
    setBypassConfirmed(false);
    setNpxConfirmed(false);
    setModel(config.model ?? "");
    setAgentType(config.agentType ?? "");
    setUseMock(config.useMockAgent);
    setAttachMcp(config.attachMcpServer);
    setApiKey(keyEnv ? config.env[keyEnv] ?? "" : "");
  }, [config, open]);

  useEffect(() => {
    setBypassConfirmed(false);
  }, [provider, argsText, binary, permissionMode, useMock]);

  useEffect(() => {
    setNpxConfirmed(false);
  }, [provider, binary, useMock]);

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

  const handleProviderChange = (nextProvider: AgentProvider) => {
    if (nextProvider === provider) return;
    const nextDetected =
      nextProvider === "custom"
        ? undefined
        : detectedAgents.find((agent) => agent.provider === nextProvider);
    const currentDraft: AcpHarnessConfig = {
      ...config,
      provider,
      binary: draftBinary,
      args,
      permissionMode,
      model: model.trim() || null,
      agentType: provider === "devin" ? agentType.trim() || null : null,
      useMockAgent: useMock,
      attachMcpServer: attachMcp,
      env: {},
    };
    const next = presetConfig(nextProvider, currentDraft, nextDetected);
    setProvider(nextProvider);
    setBinary(next.binary);
    setArgsText(next.args.join(" "));
    setPermissionMode(next.permissionMode ?? "manual");
    setModel(next.model ?? "");
    setAgentType(next.agentType ?? "");
    // Never carry credentials across providers; only restore the saved key when returning to the saved provider.
    setApiKey(nextProvider === savedProvider && savedApiKeyEnv ? config.env[savedApiKeyEnv] ?? "" : "");
    setBypassConfirmed(false);
    setNpxConfirmed(false);
  };

  const handleBinaryChange = (nextBinary: string) => {
    setBinary(nextBinary);
    if (nextBinary.trim() && !binaryMatchesProvider(nextBinary, provider)) {
      setProvider("custom");
      setApiKey("");
      setAgentType("");
      setBypassConfirmed(false);
      setNpxConfirmed(false);
    }
  };

  function buildConfig(): AcpHarnessConfig {
    const switchedProvider = provider !== savedProvider;
    const env: Record<string, string> = switchedProvider ? {} : { ...config.env };
    const apiKeyEnv = providerMeta.apiKeyEnv;
    if (apiKeyEnv) {
      if (apiKey.trim()) {
        env[apiKeyEnv] = apiKey.trim();
      } else {
        delete env[apiKeyEnv];
      }
    }
    return {
        provider,
        binary: draft.binary,
        args: permissions.args,
        ...(permissions.permissionMode && { permissionMode: permissions.permissionMode }),
        model: modelArg || launch.cloud ? null : model.trim() || null,
        agentType: provider !== "devin" || typeArg || launch.cloud ? null : agentType.trim() || null,
        useMockAgent: useMock,
        attachMcpServer: attachMcp,
        env,
        ...(requiresNpxApproval && npxConfirmed && { approveNpxFallback: true }),
    };
  }

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving || mustConfirm || mustConfirmNpx || permissions.invalid || missingCustomBinary) {
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await onSave(buildConfig());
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

        <fieldset className="space-y-2">
          <legend className="font-semibold text-ink">Agente de código</legend>
          <div
            role="radiogroup"
            aria-label="Agente de código"
            className="grid grid-cols-1 gap-2 sm:grid-cols-2"
          >
            {PROVIDER_ORDER.map((id) => {
              const meta = PROVIDERS[id];
              const selected = provider === id;
              const info = id === "custom" ? undefined : detectedAgents.find((a) => a.provider === id);
              return (
                <label
                  key={id}
                  className={`flex cursor-pointer items-start gap-2.5 rounded-xl border p-3 transition-colors ${
                    selected
                      ? "border-accent/70 bg-selected/60 text-ink"
                      : "border-line bg-workspace text-body hover:border-edge"
                  }`}
                >
                  <input
                    type="radio"
                    name="acp-provider"
                    value={id}
                    checked={selected}
                    onChange={() => handleProviderChange(id)}
                    className="mt-0.5 size-4 shrink-0"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5 font-semibold">
                      <span className="truncate">{meta.label}</span>
                      {info && (
                        <span
                          aria-hidden="true"
                          className={`size-1.5 shrink-0 rounded-full ${
                            info.adapterPath
                              ? "bg-success"
                              : info.usesNpxFallback
                                ? "bg-accent"
                                : "bg-warning"
                          }`}
                        />
                      )}
                    </div>
                    <p className="mt-0.5 text-[11px] leading-snug text-muted">{meta.description}</p>
                  </div>
                </label>
              );
            })}
          </div>
        </fieldset>

        <div className="space-y-2 rounded-xl border border-line bg-workspace p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-body">Status · {providerMeta.label}</span>
            {provider === "custom" ? (
              <span
                className={`max-w-[65%] truncate rounded-full px-2 py-0.5 font-mono text-[10px] ${
                  binary.trim()
                    ? "bg-selected text-accent"
                    : "bg-warning/8 text-warning"
                }`}
              >
                {binary.trim() ? "Executável manual" : "Informe o executável"}
              </span>
            ) : detected?.adapterPath ? (
              <span
                title={detected.adapterPath}
                className="max-w-[65%] truncate rounded-full bg-success/8 px-2 py-0.5 font-mono text-[10px] text-success"
              >
                Detectado: {detected.adapterPath}
              </span>
            ) : binaryOverride && provider !== "devin" ? (
              <span
                title={binary.trim()}
                className="max-w-[65%] truncate rounded-full bg-selected px-2 py-0.5 font-mono text-[10px] text-accent"
              >
                Executável manual
              </span>
            ) : detected?.usesNpxFallback ? (
              <span
                title={detected.npxPackage ?? undefined}
                className="max-w-[65%] truncate rounded-full bg-selected px-2 py-0.5 font-mono text-[10px] text-accent"
              >
                Via npx ({detected.npxPackage})
              </span>
            ) : (
              <span className="max-w-[65%] truncate rounded-full bg-warning/8 px-2 py-0.5 font-mono text-[10px] text-warning">
                Não encontrado no PATH
              </span>
            )}
          </div>

          {detected?.usesNpxFallback && !detected.adapterPath && (
            <p className="text-[11px] text-body">
              {detected.cliPath ? "CLI local detectada" : "Sem CLI local — use chave de API ou faça login"}
            </p>
          )}

          <p className="text-[11px] text-muted">
            {provider === "devin"
              ? <>O Figmify usa <code>devin acp</code> por padrão. Trocar de agente ou alterar os argumentos fecha o navegador local.</>
              : provider === "custom"
                ? "Os argumentos são enviados literalmente ao binário informado. Trocar de agente ou alterar os argumentos fecha o navegador local."
                : detected?.adapterPath
                  ? "Adaptador ACP local pronto. Trocar de agente ou alterar os argumentos fecha o navegador local."
                  : detected?.usesNpxFallback
                    ? binaryOverride
                      ? "Executável ACP manual informado — substitui o fallback via npx. Trocar de agente ou alterar os argumentos fecha o navegador local."
                      : detected.npxTrusted
                        ? <>Pacote <code>{detected.npxPackage}</code> já aprovado para execução via npx. Trocar de agente ou alterar os argumentos fecha o navegador local.</>
                        : "O adaptador local não foi encontrado. Confirme o fallback via npx abaixo ou informe o caminho de um executável."
                    : `${installHint(provider)} Login: ${providerMeta.loginHint}.`}
          </p>

          {requiresNpxApproval && detected?.npxPackage && (
            <div className="space-y-2 rounded-lg border border-warning/35 bg-warning/10 p-2.5 text-warning">
              <p className="text-[11px]">
                O Figmify executará o comando:
              </p>
              <pre className="overflow-x-auto rounded bg-panel px-2 py-1.5 font-mono text-[11px] text-ink">
                <code>npx -y {detected.npxPackage}</code>
              </pre>
              <label className="flex cursor-pointer items-start gap-2 font-medium">
                <input
                  type="checkbox"
                  required
                  checked={npxConfirmed}
                  onChange={(e) => setNpxConfirmed(e.target.checked)}
                  className="mt-0.5 size-4 shrink-0"
                />
                <span>Confirmo executar {detected.npxPackage} via npx</span>
              </label>
            </div>
          )}
        </div>

        {open && <AgentDiagnostic config={buildConfig()} disabled={saving || missingCustomBinary || permissions.invalid || mustConfirm} />}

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
              Teste o fluxo sem credenciais do agente. O simulador pode solicitar permissões e gravar arquivos.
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
              onChange={(e) => handleBinaryChange(e.target.value)}
              disabled={useMock}
              placeholder={
                provider === "devin"
                  ? "devin"
                  : provider === "claude_code"
                    ? "Auto (claude-agent-acp / npx)"
                    : provider === "codex"
                      ? "Auto (codex-acp / npx)"
                      : "/caminho/para/agente-acp"
              }
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
            {missingCustomBinary && (
              <p className="mt-1 text-[11px] text-warning">
                Informe o caminho do executável ACP personalizado.
              </p>
            )}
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
              placeholder={provider === "devin" ? "acp" : "Opcional"}
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
          </div>

          <div className={provider === "devin" ? "" : "sm:col-span-2"}>
            <label htmlFor="cfg-model" className="block font-medium text-body">
              Modelo solicitado {provider === "devin" && <code>--model</code>}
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

          {provider === "devin" && (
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
          )}
        </div>

        {launch.cloud && (
          <p className="text-warning">O Devin Cloud ignora as opções locais de modelo e tipo de agente. Consulte os valores da sessão após conectar.</p>
        )}

        <section className="space-y-2 rounded-xl border border-line bg-workspace p-3">
          <div className="flex items-center justify-between gap-3">
            <label htmlFor="cfg-permission" className="font-semibold text-ink">Modo de permissão</label>
            <select
              id="cfg-permission"
              aria-describedby="cfg-permission-help"
              value={permissions.permissionMode ?? ""}
              disabled={!permissions.permissionMode || permissionArg}
              onChange={(event) => setPermissionMode(event.target.value as AgentPermissionMode)}
              className="min-w-32 rounded-lg border border-edge bg-panel px-2.5 py-1.5 font-medium text-ink disabled:opacity-60"
            >
              {!permissions.permissionMode && <option value="">Indisponível</option>}
              {Object.entries(modeMeta).map(([value, mode]) => (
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
                  {modeMeta[permissions.permissionMode].description}
                </p>
                <p>
                  {provider === "devin"
                    ? "Vale em Canvas & IR e Code até fechar o Figmify. A configuração global do Devin permanece igual."
                    : "Vale até fechar o Figmify. Em Canvas & IR, a escrita no repositório permanece bloqueada para isolar o design."}
                </p>
                {permissions.permissionMode === "bypass" && (
                  <p className="font-medium text-warning">Ao trocar de repositório, a permissão volta a Manual.</p>
                )}
                {permissions.permissionMode !== initial.permissionMode && (
                  <p>Alterar só o modo mantém a página e o histórico visíveis. O próximo pedido de cada chat inicia uma nova sessão sem o contexto anterior.</p>
                )}
              </>
            ) : provider === "custom" ? (
              <p>Indisponível para agentes personalizados. Configure as permissões diretamente na CLI.</p>
            ) : (
              <p>Disponível com agente local, sem simulador, <code>--cloud</code> ou <code>--sandbox</code>.</p>
            )}
          </div>
          {permissions.permissionMode === "bypass" && (
            <label className="flex cursor-pointer items-start gap-2 rounded-lg bg-warning/10 p-2.5 font-medium text-warning">
              <input
                type="checkbox"
                required
                checked={bypassConfirmed}
                onChange={(e) => setBypassConfirmed(e.target.checked)}
                className="mt-0.5 size-4 shrink-0"
              />
              <span>
                {provider === "devin"
                  ? "Confirmo o uso de Bypass em Canvas & IR e Code, inclusive para comandos e alterações de arquivos sem aprovação prévia."
                  : "Confirmo o uso de Bypass em Code, inclusive para comandos e alterações de arquivos sem aprovação prévia."}
              </span>
              <ShieldAlert size={16} className="shrink-0" aria-hidden="true" />
            </label>
          )}
        </section>

        {open && <McpActivity onInspect={onInspect} />}

        {providerMeta.apiKeyEnv && (
          <div>
            <label htmlFor="cfg-apikey" className="block font-medium text-body">
              <code>{providerMeta.apiKeyEnv}</code> (opcional — usa <code>{providerMeta.loginHint}</code> se vazio)
            </label>
            <input
              id="cfg-apikey"
              type="password"
              autoComplete="off"
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              disabled={useMock}
              placeholder={`Deixe vazio para usar sessão autenticada (${providerMeta.loginHint})`}
              className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 font-mono text-xs text-ink disabled:opacity-45"
            />
          </div>
        )}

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
          disabled={saving || mustConfirm || mustConfirmNpx || permissions.invalid || missingCustomBinary}
          className="min-h-8 shrink-0 rounded-lg bg-action px-4 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-45"
        >
          {saving ? "Salvando…" : "Salvar configuração"}
        </button>
      </footer>
    </dialog>
  );
}
