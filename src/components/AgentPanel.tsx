import { useEffect, useMemo, useState } from "react";
import {
  Bot,
  CheckCircle2,
  Copy,
  Cpu,
  FileCheck2,
  Play,
  Plug,
  Save,
  ShieldAlert,
  Square,
  Terminal,
  Unplug,
  Wrench,
} from "lucide-react";
import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  DesignIRDocument,
  DesignSystemProfile,
  PermissionOption,
} from "../types";

export interface AgentTimelineItem {
  id: string;
  kind: "user" | "thought" | "plan" | "tool" | "assistant" | "system" | "file";
  title?: string;
  status?: string;
  text: string;
  timestamp: string;
}

export interface PendingPermission {
  requestId: string;
  sessionId: string;
  toolCallId: string | null;
  title: string;
  description: string | null;
  options: PermissionOption[];
}

export interface WireLogEntry {
  id: string;
  direction: string;
  payload: string;
}

interface AgentPanelProps {
  activeDesignSystem: DesignSystemProfile | null;
  session: AcpSessionInfo;
  config: AcpHarnessConfig;
  devinDetected: boolean;
  frameIr: DesignIRDocument | null;
  timeline: AgentTimelineItem[];
  pendingPermissions: PendingPermission[];
  wireLogs: WireLogEntry[];
  busy: boolean;
  prefillPrompt?: string | null;
  onClearPrefill?: () => void;
  onConnect: () => Promise<void>;
  onDisconnect: () => Promise<void>;
  onSendPrompt: (prompt: string, attachIr: boolean) => Promise<void>;
  onCancelTurn: () => Promise<void>;
  onRespondPermission: (requestId: string, optionId: string | null) => Promise<void>;
  onSaveExtractedCode: (relativePath: string, code: string) => Promise<void>;
  onOpenSettings: () => void;
}

function extractTsxBlocks(text: string): string[] {
  const matches: string[] = [];
  const regex = /```(?:tsx|typescript|jsx|ts)\n([\s\S]*?)```/g;
  let m: RegExpExecArray | null;
  while ((m = regex.exec(text)) !== null) {
    matches.push(m[1].trim());
  }
  return matches;
}

export function AgentPanel({
  activeDesignSystem,
  session,
  config,
  devinDetected,
  frameIr,
  timeline,
  pendingPermissions,
  wireLogs,
  busy,
  prefillPrompt,
  onClearPrefill,
  onConnect,
  onDisconnect,
  onSendPrompt,
  onCancelTurn,
  onRespondPermission,
  onSaveExtractedCode,
  onOpenSettings,
}: AgentPanelProps) {
  const stackPromptHint = useMemo(() => {
    if (!activeDesignSystem) return "React 19 + TypeScript seguindo o Design System ativo";
    if (activeDesignSystem.styling === "tokens_css") {
      return `React 19 + TypeScript usando a stack proprietária de ${activeDesignSystem.name} (${activeDesignSystem.packageScope} + CSS Custom Properties/Tokens, SEM Tailwind/shadcn/Radix)`;
    }
    if (activeDesignSystem.styling === "mui_sx") {
      return `React 19 + TypeScript usando ${activeDesignSystem.name} (${activeDesignSystem.packageScope} + sx prop, SEM Tailwind/shadcn)`;
    }
    const prim =
      activeDesignSystem.primitives === "base-ui"
        ? "Base UI (use prop `render`, NÃO `asChild`)"
        : activeDesignSystem.primitives === "radix-ui"
          ? "Radix UI"
          : activeDesignSystem.primitives;
    return `React 19 + TypeScript + Tailwind CSS v4 usando ${activeDesignSystem.name} (${prim})`;
  }, [activeDesignSystem]);

  const [promptInput, setPromptInput] = useState(
    "Converta o frame selecionado em um componente reutilizando rigorosamente os componentes do Design System ativo mapeados no Code Connect."
  );

  // Keep default prompt aligned when switching Design System (only if user hasn't customized or pressed a preset)
  const [userEditedPrompt, setUserEditedPrompt] = useState(false);
  useEffect(() => {
    if (!userEditedPrompt && !prefillPrompt) {
      setPromptInput(
        `Converta o frame selecionado em ${stackPromptHint}, reutilizando rigorosamente os componentes mapeados no Code Connect.`
      );
    }
  }, [stackPromptHint, userEditedPrompt, prefillPrompt]);
  const [attachIr, setAttachIr] = useState(true);
  const [showWire, setShowWire] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    if (prefillPrompt) {
      setPromptInput(prefillPrompt);
      onClearPrefill?.();
    }
  }, [prefillPrompt, onClearPrefill]);

  const latestCode = useMemo(() => {
    for (let i = timeline.length - 1; i >= 0; i--) {
      if (timeline[i].kind === "assistant") {
        const blocks = extractTsxBlocks(timeline[i].text);
        if (blocks.length > 0) return blocks[blocks.length - 1];
      }
    }
    return null;
  }, [timeline]);

  const handleSend = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!promptInput.trim() || busy) return;
    await onSendPrompt(promptInput.trim(), attachIr);
  };

  const applyPreset = (text: string) => {
    setUserEditedPrompt(true);
    setPromptInput(text);
  };

  const copyCode = async (id: string, code: string) => {
    await navigator.clipboard.writeText(code);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  return (
    <section
      aria-label="Console do Agente Devin CLI via ACP"
      className="flex flex-1 flex-col overflow-hidden"
    >
      {/* ACP Connection Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--ff-border)] bg-[var(--ff-panel)] px-5 py-3">
        <div className="flex flex-wrap items-center gap-3">
          <div className="flex items-center gap-2">
            <Bot className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            <h1 className="text-sm font-semibold text-slate-100">
              ACP Harness — Devin CLI
            </h1>
          </div>

          {activeDesignSystem && (
            <span className="flex items-center gap-1.5 rounded-full border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-0.5 text-[11px] font-medium text-slate-200">
              <span
                className="h-2 w-2 rounded-full"
                style={{ backgroundColor: activeDesignSystem.brandColor }}
                aria-hidden="true"
              />
              <span>{activeDesignSystem.name}</span>
              <span className="font-mono text-[10px] text-slate-400">
                ({activeDesignSystem.spec} · {activeDesignSystem.primitives})
              </span>
            </span>
          )}

          <span
            className={`rounded-full px-2.5 py-0.5 font-mono text-[11px] font-medium ${
              session.connected
                ? "bg-emerald-500/15 text-emerald-300"
                : "bg-slate-800 text-slate-400"
            }`}
          >
            {session.connected
              ? `${session.agentName ?? "devin"} · ACP v${session.protocolVersion ?? 1}`
              : config.useMockAgent
                ? "Modo: Simulador ACP v1 (stdio)"
                : `Comando: ${config.binary} ${config.args.join(" ")}`}
          </span>

          {session.mcpAttached && (
            <span className="flex items-center gap-1 rounded-full bg-violet-500/15 px-2.5 py-0.5 font-mono text-[11px] text-violet-300">
              <Cpu className="h-3 w-3" aria-hidden="true" />
              MCP: figforge-design-context
            </span>
          )}

          {!devinDetected && !session.connected && (
            <span className="text-[11px] text-amber-300">
              Binário <code>devin</code> não detectado no PATH — simulador ACP habilitado por padrão.
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            aria-pressed={showWire}
            onClick={() => setShowWire((v) => !v)}
            className={`flex min-h-8 items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs ${
              showWire
                ? "border-sky-500/50 bg-sky-500/15 text-sky-200"
                : "border-[var(--ff-border)] bg-[var(--ff-surface)] text-slate-300"
            }`}
          >
            <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
            <span>ACP Wire ({wireLogs.length})</span>
          </button>

          <button
            type="button"
            onClick={onOpenSettings}
            className="min-h-8 rounded-lg border border-[var(--ff-border)] bg-[var(--ff-surface)] px-2.5 py-1 text-xs text-slate-300 hover:text-white"
          >
            Configurar Harness
          </button>

          {session.connected ? (
            <button
              type="button"
              onClick={onDisconnect}
              className="flex min-h-8 items-center gap-1.5 rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-xs font-semibold text-rose-200 hover:bg-rose-500/25"
            >
              <Unplug className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Desconectar</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={onConnect}
              className="flex min-h-8 items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500"
            >
              <Plug className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Conectar Sessão ACP</span>
            </button>
          )}
        </div>
      </div>

      {/* Main Split: Agent Stream + Optional Wire Inspector / Extracted Code */}
      <div className="flex flex-1 overflow-hidden">
        <div className="flex flex-1 flex-col overflow-hidden">
          {/* Pending ACP Permission Requests (Interactive Security Gate) */}
          {pendingPermissions.length > 0 && (
            <div
              role="alert"
              className="space-y-2 border-b border-amber-500/40 bg-amber-500/10 px-5 py-3"
            >
              {pendingPermissions.map((perm) => (
                <div
                  key={perm.requestId}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-400/40 bg-[#10131e] p-3"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2 text-xs font-semibold text-amber-200">
                      <ShieldAlert className="h-4 w-4 shrink-0" aria-hidden="true" />
                      <span>Solicitação de Permissão ACP: {perm.title}</span>
                    </div>
                    {perm.description && (
                      <pre className="mt-1.5 max-h-24 overflow-auto rounded bg-[#080a10] p-2 font-mono text-[10px] text-slate-300">
                        {perm.description}
                      </pre>
                    )}
                  </div>
                  <div className="flex items-center gap-2">
                    {perm.options.map((opt) => {
                      const isAllow = opt.kind.startsWith("allow");
                      return (
                        <button
                          key={opt.optionId}
                          type="button"
                          onClick={() =>
                            onRespondPermission(perm.requestId, opt.optionId)
                          }
                          className={`min-h-8 rounded-lg px-3 py-1.5 text-xs font-semibold ${
                            isAllow
                              ? "bg-emerald-600 text-white hover:bg-emerald-500"
                              : "border border-rose-500/40 bg-rose-500/15 text-rose-200 hover:bg-rose-500/25"
                          }`}
                        >
                          {opt.name}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          )}

          {/* Timeline Output */}
          <div className="ff-scroll flex-1 space-y-3 overflow-y-auto p-5">
            {timeline.length === 0 ? (
              <div className="mx-auto mt-10 max-w-xl rounded-2xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-6 text-center">
                <Bot className="mx-auto h-9 w-9 text-indigo-400" aria-hidden="true" />
                <h2 className="mt-3 text-sm font-semibold text-slate-100">
                  Pronto para gerar código via ACP + MCP
                </h2>
                <p className="mt-1.5 text-xs leading-relaxed text-slate-400">
                  Conecte a sessão ACP ao <code>devin acp</code> (ou use o Simulador ACP embutido para testar o fluxo completo de JSON-RPC 2.0, MCP e permissões agora mesmo). O FigForge injeta automaticamente a IR semântica, o registro local do Code Connect e os Design Tokens.
                </p>
              </div>
            ) : (
              timeline.map((item) => (
                <div
                  key={item.id}
                  className={`rounded-xl border p-3.5 text-xs ${
                    item.kind === "user"
                      ? "ml-auto max-w-2xl border-indigo-500/40 bg-indigo-600/15 text-slate-100"
                      : item.kind === "thought"
                        ? "border-slate-800 bg-[#0d1019] italic text-slate-400"
                        : item.kind === "tool"
                          ? "border-sky-500/30 bg-sky-500/10 text-sky-200"
                          : item.kind === "file"
                            ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-200"
                            : item.kind === "plan"
                              ? "border-violet-500/30 bg-violet-500/10 text-violet-200"
                              : "border-[var(--ff-border)] bg-[var(--ff-panel)] text-slate-200"
                  }`}
                >
                  <div className="mb-1.5 flex items-center justify-between text-[10px] uppercase tracking-wider opacity-75">
                    <span className="flex items-center gap-1.5 font-semibold">
                      {item.kind === "tool" && <Wrench className="h-3 w-3" aria-hidden="true" />}
                      {item.kind === "file" && <FileCheck2 className="h-3 w-3" aria-hidden="true" />}
                      {item.kind === "assistant" && (
                        <CheckCircle2 className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                      )}
                      {item.title ?? item.kind}
                    </span>
                    <span className="font-mono">{item.timestamp}</span>
                  </div>
                  <pre className="whitespace-pre-wrap break-words font-sans leading-relaxed">
                    {item.text}
                  </pre>
                </div>
              ))
            )}
          </div>

          {/* Prompt Composer */}
          <form
            onSubmit={handleSend}
            className="border-t border-[var(--ff-border)] bg-[var(--ff-panel)] p-4"
          >
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() =>
                    applyPreset(
                      `Converta o frame selecionado em ${stackPromptHint} usando rigorosamente os imports do Code Connect.`
                    )
                  }
                  className="rounded-md bg-slate-800 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-700"
                >
                  Gerar Componente React
                </button>
                <button
                  type="button"
                  onClick={() =>
                    applyPreset(
                      "Audite o frame selecionado, substitua cores hardcoded pelos Design Tokens W3C e crie uma story Storybook para o componente gerado."
                    )
                  }
                  className="rounded-md bg-slate-800 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-700"
                >
                  Gerar + Story Storybook
                </button>
                <button
                  type="button"
                  onClick={() =>
                    applyPreset(
                      `Use as ferramentas MCP de escrita (create_document, apply_auto_layout, create_frame, create_element, insert_ds_component, bind_design_token) para desenhar uma nova tela completa no Canvas usando rigorosamente os componentes e tokens do Design System "${activeDesignSystem?.name ?? "ativo"}".`
                    )
                  }
                  className="rounded-md border border-violet-500/40 bg-violet-500/15 px-2 py-1 text-[11px] font-medium text-violet-200 hover:bg-violet-500/25"
                >
                  ✦ Desenhar tela no Canvas (MCP)
                </button>
                <button
                  type="button"
                  onClick={() =>
                    applyPreset(
                      "Analise os componentes não mapeados no Design IR e proponha entradas de figforge.connect.json compatíveis com o repositório."
                    )
                  }
                  className="rounded-md bg-slate-800 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-700"
                >
                  Sugerir Code Connect
                </button>
              </div>

              <label className="flex items-center gap-1.5 text-xs text-slate-300">
                <input
                  type="checkbox"
                  checked={attachIr}
                  onChange={(e) => setAttachIr(e.target.checked)}
                  className="h-3.5 w-3.5 rounded"
                />
                <span>
                  Anexar IR de <strong>{frameIr?.frameName ?? "nenhum frame"}</strong>
                </span>
              </label>
            </div>

            <div className="flex gap-2">
              <label htmlFor="acp-prompt-box" className="visually-hidden">
                Instrução para o agente Devin via ACP
              </label>
              <textarea
                id="acp-prompt-box"
                rows={2}
                value={promptInput}
                onChange={(e) => {
                  setUserEditedPrompt(true);
                  setPromptInput(e.target.value);
                }}
                placeholder="Descreva como o Devin deve gerar ou refatorar o componente com seu Design System..."
                className="ff-scroll flex-1 resize-none rounded-xl border border-[var(--ff-border)] bg-[#0b0d14] px-3 py-2 text-xs text-slate-100"
              />
              {busy ? (
                <button
                  type="button"
                  onClick={onCancelTurn}
                  className="flex items-center gap-1.5 rounded-xl bg-rose-600 px-4 text-xs font-semibold text-white hover:bg-rose-500"
                >
                  <Square className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Cancelar</span>
                </button>
              ) : (
                <button
                  type="submit"
                  className="flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 text-xs font-semibold text-white hover:bg-indigo-500"
                >
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Enviar via ACP</span>
                </button>
              )}
            </div>
          </form>
        </div>

        {/* Right Side Panel: Extracted TSX Preview or Raw ACP JSON-RPC Wire Log */}
        {(showWire || latestCode) && (
          <aside
            aria-label={showWire ? "ACP JSON-RPC Wire Inspector" : "Código TSX gerado"}
            className="ff-scroll flex w-[420px] shrink-0 flex-col border-l border-[var(--ff-border)] bg-[#0c0f18]"
          >
            {showWire ? (
              <>
                <div className="border-b border-[var(--ff-border)] px-3.5 py-2.5 text-xs font-semibold text-sky-300">
                  ACP JSON-RPC 2.0 Wire Inspector (stdio)
                </div>
                <div className="ff-scroll flex-1 space-y-1.5 overflow-y-auto p-3 font-mono text-[10px]">
                  {wireLogs.map((w) => (
                    <div
                      key={w.id}
                      className="rounded border border-[var(--ff-border)] bg-[#080a10] p-2"
                    >
                      <div
                        className={`mb-1 font-semibold ${
                          w.direction === "client->agent"
                            ? "text-indigo-300"
                            : w.direction === "stderr"
                              ? "text-amber-300"
                              : "text-emerald-300"
                        }`}
                      >
                        {w.direction}
                      </div>
                      <div className="break-all text-slate-300">{w.payload}</div>
                    </div>
                  ))}
                </div>
              </>
            ) : (
              latestCode && (
                <>
                  <div className="flex items-center justify-between border-b border-[var(--ff-border)] px-3.5 py-2.5">
                    <span className="text-xs font-semibold text-emerald-300">
                      Último TSX Gerado
                    </span>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => copyCode("latest", latestCode)}
                        className="flex items-center gap-1 rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
                      >
                        <Copy className="h-3 w-3" aria-hidden="true" />
                        <span>{copiedId === "latest" ? "Copiado" : "Copiar"}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          onSaveExtractedCode(
                            `generated/${(frameIr?.frameName ?? "GeneratedScreen").replace(/[^A-Za-z0-9]/g, "")}.tsx`,
                            latestCode
                          )
                        }
                        className="flex items-center gap-1 rounded bg-emerald-600 px-2 py-1 text-[11px] font-semibold text-white hover:bg-emerald-500"
                      >
                        <Save className="h-3 w-3" aria-hidden="true" />
                        <span>Salvar .tsx</span>
                      </button>
                    </div>
                  </div>
                  <pre className="ff-scroll flex-1 overflow-auto p-3.5 font-mono text-[11px] leading-relaxed text-slate-200">
                    {latestCode}
                  </pre>
                </>
              )
            )}
          </aside>
        )}
      </div>
    </section>
  );
}
