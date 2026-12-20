import { useEffect, useId, useRef, useState } from "react";
import { X } from "lucide-react";
import { contextWindow, launchOptions, modelName, modelOption } from "../agent/session";
import type { AcpHarnessConfig, AcpSessionInfo } from "../types";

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
  const [binary, setBinary] = useState(config.binary);
  const [argsText, setArgsText] = useState(config.args.join(" "));
  const [model, setModel] = useState(config.model ?? "");
  const [agentType, setAgentType] = useState(config.agentType ?? "");
  const [useMock, setUseMock] = useState(config.useMockAgent);
  const [attachMcp, setAttachMcp] = useState(config.attachMcpServer);
  const [apiKey, setApiKey] = useState(config.env["WINDSURF_API_KEY"] ?? "");

  const args = argsText.trim().split(/\s+/).filter(Boolean);
  const launch = launchOptions({ ...config, binary: binary.trim() || "devin", args, useMockAgent: useMock });
  const modelArg = args.some((arg) => arg === "--model" || arg.startsWith("--model="));
  const typeArg = args.some((arg) => arg === "--agent-type" || arg.startsWith("--agent-type="));
  const models = open && session.connected && !session.isMock && !launch.cloud && binary === config.binary
    ? modelOption(session)?.choices
    : undefined;

  useEffect(() => {
    setBinary(config.binary);
    setArgsText(config.args.join(" "));
    setModel(config.model ?? "");
    setAgentType(config.agentType ?? "");
    setUseMock(config.useMockAgent);
    setAttachMcp(config.attachMcpServer);
    setApiKey(config.env["WINDSURF_API_KEY"] ?? "");
  }, [config, open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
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
    const env: Record<string, string> = { ...config.env };
    if (apiKey.trim()) {
      env["WINDSURF_API_KEY"] = apiKey.trim();
    } else {
      delete env["WINDSURF_API_KEY"];
    }
    await onSave({
      binary: binary.trim() || "devin",
      args,
      model: modelArg ? null : model.trim() || null,
      agentType: typeArg ? null : agentType.trim() || null,
      useMockAgent: useMock,
      attachMcpServer: attachMcp,
      env,
    });
    dialogRef.current?.close();
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      className="ff-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex items-center justify-between border-b border-[var(--ff-border)] px-5 py-4">
        <h1 id={titleId} className="text-sm font-semibold text-slate-100">
          Agente e contexto do projeto
        </h1>
        <button
          type="button"
          aria-label="Fechar configurações"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-slate-800 hover:text-white"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="ff-scroll space-y-4 overflow-y-auto p-5 text-xs">
        {session.connected && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-indigo-500/10 px-3 py-2 text-indigo-200">
            <strong>Sessão atual · {modelName(session) ?? "Modelo não informado"}</strong>
            <span>{session.isMock ? "Sem inferência" : contextWindow(session)?.label ?? "Contexto não informado"}</span>
          </div>
        )}
        <div className="rounded-xl border border-[var(--ff-border)] bg-[#0b0d14] p-3">
          <div className="flex items-center justify-between">
            <span className="font-semibold text-slate-200">Status do Devin CLI</span>
            <span
              className={`rounded-full px-2 py-0.5 font-mono text-[10px] ${
                devinDetected
                  ? "bg-emerald-500/15 text-emerald-300"
                  : "bg-amber-500/15 text-amber-300"
              }`}
            >
              {devinDetected ? `Detectado: ${devinPath}` : "Não encontrado no PATH"}
            </span>
          </div>
          <p className="mt-1 text-[11px] text-slate-400">
            O FigForge conecta via <strong>Agent Client Protocol (ACP v1 / JSON-RPC 2.0 sobre stdio)</strong> usando <code>devin acp</code> por padrão. Para outro agente ACP, ajuste o executável e os argumentos. Salvar encerra a sessão atual.
          </p>
        </div>

        <label className="flex items-start gap-2.5 rounded-xl border border-[var(--ff-border)] bg-[#0b0d14] p-3">
          <input
            type="checkbox"
            autoFocus
            checked={useMock}
            onChange={(e) => setUseMock(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded"
          />
          <div>
            <div className="font-semibold text-slate-100">
              Usar Simulador ACP Local (<code>--acp-mock-agent</code>)
            </div>
            <p className="mt-0.5 text-[11px] text-slate-400">
              Executa um subprocesso ACP v1 real sobre stdio (com streaming, permissões e escrita de arquivos) para testar sem credenciais ou sem <code>devin-cli</code> instalado.
            </p>
          </div>
        </label>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="cfg-binary" className="block font-medium text-slate-300">
              Executável ACP
            </label>
            <input
              id="cfg-binary"
              value={binary}
              onChange={(e) => setBinary(e.target.value)}
              disabled={useMock}
              placeholder="devin"
              className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 font-mono text-xs text-slate-100 disabled:opacity-45"
            />
          </div>

          <div>
            <label htmlFor="cfg-args" className="block font-medium text-slate-300">
              Subcomando / Args
            </label>
            <input
              id="cfg-args"
              value={argsText}
              onChange={(e) => setArgsText(e.target.value)}
              disabled={useMock}
              placeholder="acp"
              className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 font-mono text-xs text-slate-100 disabled:opacity-45"
            />
          </div>

          <div>
            <label htmlFor="cfg-model" className="block font-medium text-slate-300">
              Modelo solicitado <code>--model</code>
            </label>
            <input
              id="cfg-model"
              list="cfg-models"
              value={modelArg || launch.cloud ? "" : model}
              onChange={(e) => setModel(e.target.value)}
              disabled={useMock || modelArg || launch.cloud}
              placeholder={modelArg ? "Definido nos argumentos" : "Padrão do agente"}
              className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 font-mono text-xs text-slate-100 disabled:opacity-45"
            />
            <datalist id="cfg-models">
              {models?.map((choice) => (
                <option key={choice.value} value={choice.value}>{choice.name}</option>
              ))}
            </datalist>
          </div>

          <div>
            <label htmlFor="cfg-agent-type" className="block font-medium text-slate-300">
              Tipo de agente <code>--agent-type</code>
            </label>
            <input
              id="cfg-agent-type"
              list="cfg-agent-types"
              value={typeArg || launch.cloud ? "" : agentType}
              onChange={(e) => setAgentType(e.target.value)}
              disabled={useMock || typeArg || launch.cloud}
              placeholder={typeArg ? "Definido nos argumentos" : "Padrão do agente"}
              className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 font-mono text-xs text-slate-100 disabled:opacity-45"
            />
            <datalist id="cfg-agent-types">
              {launch.devin && ["review", "summarizer", "codemap", "lister"].map((type) => <option key={type} value={type} />)}
            </datalist>
          </div>
        </div>

        {launch.cloud && (
          <p className="text-amber-200">O Devin Cloud ignora as opções locais de modelo e tipo de agente. Consulte os valores da sessão após conectar.</p>
        )}
        <div>
          <label htmlFor="cfg-apikey" className="block font-medium text-slate-300">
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
            className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 font-mono text-xs text-slate-100 disabled:opacity-45"
          />
        </div>

        <label className="flex items-start gap-2.5 rounded-xl border border-[var(--ff-border)] bg-[#0b0d14] p-3">
          <input
            type="checkbox"
            checked={attachMcp}
            onChange={(e) => setAttachMcp(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded"
          />
          <div>
            <div className="font-semibold text-slate-100">
              Anexar Servidor MCP Embutido (<code>session/new.mcpServers</code>)
            </div>
            <p className="mt-0.5 text-[11px] text-slate-400">
              Em Design para código, o agente consulta camadas, imagens, tokens, Code Connect e skills. Criar no Figma permite editar o Canvas pela ponte local. O executável externo mantém suas próprias permissões no computador.
            </p>
          </div>
        </label>

        <div className="flex items-center justify-end gap-2 border-t border-[var(--ff-border)] pt-4">
          <button
            type="button"
            onClick={() => dialogRef.current?.close()}
            className="min-h-8 rounded-lg border border-[var(--ff-border)] px-3.5 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
          >
            Cancelar
          </button>
          <button
            type="submit"
            className="min-h-8 rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            Salvar Configuração
          </button>
        </div>
      </form>
    </dialog>
  );
}
