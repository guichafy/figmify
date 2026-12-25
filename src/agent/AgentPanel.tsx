import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUp,
  ArrowUpRight,
  BookOpen,
  Bot,
  Box,
  Check,
  ChevronDown,
  CircleAlert,
  CodeXml,
  Copy,
  Eye,
  FileCheck2,
  FolderGit2,
  Frame,
  History,
  Layers,
  Link2,
  LoaderCircle,
  MessageSquarePlus,
  Paintbrush,
  Plug,
  ScanEye,
  Settings2,
  ShieldAlert,
  Square,
  SwatchBook,
  Terminal,
  Trash2,
  Unplug,
  WandSparkles,
  X,
} from "lucide-react";
import { ChatHistoryView } from "./ChatHistoryView";
import { PermissionActions } from "./PermissionActions";
import { PreviewModal, type PreviewModalPayload } from "./PreviewModal";
import { agentDisplayName } from "./providers";
import { permissionModesFor, permissionSettings } from "./session";
import { SessionBar, SessionPanel } from "./SessionPanel";
import { artifacts, messageParts, type Turn } from "./turn";
import type { AgentController } from "./useAgent";
import { api } from "../lib/tauri";
import { extractTokenProposal } from "../lib/tokenConfig";
import type { AgentTaskKind, DesignIRDocument, FigNode, ProjectSkill, WorkspaceSnapshot } from "../types";
import "./agent.css";
import { ComparisonDetails, makeReference, selectionSize, visualChange } from "./visualReview";

export interface AgentPrefillOptions {
  attach?: boolean;
  taskKind?: AgentTaskKind;
}

interface Props {
  workspace: WorkspaceSnapshot;
  agent: AgentController;
  contextArea?: "code" | "tokens";
  docId: string | null;
  frame: FigNode | null;
  selection: FigNode | null;
  frameIr: DesignIRDocument | null;
  prefill?: string | null;
  prefillOptions?: AgentPrefillOptions | null;
  onClearPrefill?: () => void;
  onSelect: (docId: string, frameId: string) => void;
  onOpenSettings: () => void;
  onSelectRepo: () => void;
  onImplement?: () => void;
  onMappings?: () => void;
  onOpenTokens?: () => void;
  onClosePanel?: () => void;
  onBrowse?: () => void;
  onAttach?: (value: boolean) => void;
  busyElsewhere: boolean;
  // Why nothing can be sent now, for a reason that is not an agent. The rest of the panel works.
  blocked?: string;
  browserOpen?: boolean;
  visible: boolean;
  notify: (message: string) => void;
}

const suggestions = [
  [
    CodeXml,
    "Implementar tela",
    "Implemente a seleção em React e TypeScript usando os componentes e tokens do Design System ativo. Confira o resultado nas dimensões originais.",
  ],
  [
    Link2,
    "Revisar mapeamentos",
    "Audite Code Connect e tokens da seleção. Liste lacunas, procure equivalentes no projeto e sugira os mapeamentos sem editar arquivos.",
  ],
  [
    Box,
    "Criar componente",
    "Crie um componente reutilizável a partir da seleção com as variações do Design System. Valide a renderização.",
  ],
] as const;

const designSuggestions = [
  [Paintbrush, "Criar uma tela", "Crie uma nova tela de "],
  [
    Layers,
    "Explorar uma variação",
    "Crie uma variação da seleção em um novo frame. Preserve a hierarquia e os tokens. Quero mudar ",
  ],
  [Box, "Ajustar a seleção", "No frame selecionado, ajuste "],
] as const;

function InlineCodeBlock({
  language,
  code,
  notify,
}: {
  language: string;
  code: string;
  notify: (message: string) => void;
}) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="agent-code-block">
      <div className="agent-code-head">
        <span>{language}</span>
        <button
          type="button"
          className="min-h-6 px-2 py-0.5 text-[11px]"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(code);
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            } catch (err) {
              notify(String(err));
            }
          }}
        >
          {copied ? <Check size={12} /> : <Copy size={12} />}
          {copied ? "Copiado" : "Copiar"}
        </button>
      </div>
      <pre className="figmify-scroll">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function TurnMessage({
  turn,
  name,
  edit,
  notify,
  onOpenPreview,
  onOpenTokens,
}: {
  turn: Turn;
  name: string;
  edit: (text: string) => void;
  notify: (message: string) => void;
  onOpenPreview: (payload: PreviewModalPayload) => void;
  onOpenTokens?: () => void;
}) {
  const { result, error } = turn;
  const parts = useMemo(() => messageParts(turn.response), [turn.response]);
  const proposal = useMemo(() => extractTokenProposal(turn.response), [turn.response]);
  const htmlPreview = useMemo(() => (turn.mock ? artifacts(turn.response).html : undefined), [turn.mock, turn.response]);
  const screenshot = result?.screenshot ?? null;

  return (
    <article className="agent-turn">
      <button className="agent-question" onClick={() => edit(turn.request)} title="Reutilizar pedido">
        <small>
          {turn.mode === "design" ? <Paintbrush /> : <CodeXml />}
          {turn.mode === "design" ? "Design" : "Código"}
          {turn.target && " · " + turn.target.name}
        </small>
        {turn.request}
      </button>
      <h3>
        <Bot />
        {turn.mock ? "Simulador" : name}
      </h3>
      {!!turn.plan.length && (
        <details open={!result && !error}>
          <summary>
            Plano · {turn.plan.filter((e) => e.status === "completed").length}/{turn.plan.length}
          </summary>
          {turn.plan.map((e, i) => (
            <div key={i}>
              {e.status === "completed" ? "✓" : "·"} {e.content}
            </div>
          ))}
        </details>
      )}
      {turn.tools.map((tool) => (
        <div className="agent-tool" key={tool.id}>
          {tool.status === "completed" ? (
            <Check className="text-success" />
          ) : tool.status === "failed" ? (
            <CircleAlert className="text-warning" />
          ) : !result && !error ? (
            <LoaderCircle className="animate-spin" />
          ) : (
            <Square />
          )}
          {tool.title}
        </div>
      ))}
      {turn.files.map((file) => (
        <div className="agent-tool text-success" key={file}>
          <FileCheck2 />
          {file}
        </div>
      ))}
      {parts.map((part, idx) =>
        part.kind === "text" ? (
          <p key={idx}>{part.text}</p>
        ) : (
          <InlineCodeBlock key={idx} language={part.language} code={part.code} notify={notify} />
        ),
      )}
      {proposal && (
        <div className="agent-proposal-card">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 font-semibold text-accent">
              <SwatchBook size={14} aria-hidden="true" />
              Proposta de tokens pronta
            </span>
            <span className="font-mono text-[11px] text-muted">
              {proposal.mappings.length} vínculo{proposal.mappings.length === 1 ? "" : "s"}
            </span>
          </div>
          {proposal.summary && <p className="my-1.5 text-xs text-body">{proposal.summary}</p>}
          {proposal.targetFiles.length > 0 && (
            <div className="font-mono text-[11px] text-muted">
              Alvo: {proposal.targetFiles.join(", ")}
            </div>
          )}
          {onOpenTokens && (
            <button
              type="button"
              onClick={onOpenTokens}
              className="primary mt-2 min-h-7 px-2.5 py-1 text-[11px]"
            >
              <SwatchBook size={13} aria-hidden="true" />
              Revisar em Tokens
            </button>
          )}
        </div>
      )}
      {result?.comparison && (
        <div className="agent-turn-comparison">
          <ComparisonDetails comparison={result.comparison} />
        </div>
      )}
      {screenshot && (
        <button
          type="button"
          className="agent-capture-card"
          onClick={() =>
            onOpenPreview({
              kind: "capture",
              title: "Captura do Chrome",
              png: screenshot,
              width: result?.comparison?.final.width,
              height: result?.comparison?.final.height,
              screenshotPath: result?.screenshotPath,
              comparison: result?.comparison,
            })
          }
          title="Ampliar captura salva do Chrome"
        >
          <img alt="Captura do Chrome" src={screenshot} />
          <span className="agent-capture-meta">
            <Eye size={13} aria-hidden="true" />
            <span>Ampliar captura do Chrome</span>
            {result?.screenshotPath && (
              <span className="ml-auto truncate font-mono text-[10px] text-muted">
                {result.screenshotPath}
              </span>
            )}
          </span>
        </button>
      )}
      {!screenshot && htmlPreview && (
        <button
          type="button"
          className="my-2 border border-line bg-workspace"
          onClick={() =>
            onOpenPreview({
              kind: "capture",
              title: "Prévia HTML do simulador",
              html: htmlPreview,
            })
          }
        >
          <Eye size={14} aria-hidden="true" />
          Ver prévia HTML do simulador
        </button>
      )}
      {error && (
        <div role="alert" className="text-danger">
          {error} <button onClick={() => edit(turn.request)}>Editar pedido</button>
        </div>
      )}
      {result && (
        <small>
          {result.stopReason === "end_turn"
            ? result.activity.failedTools
              ? "Concluído com falhas em ferramentas"
              : "Concluído"
            : result.stopReason === "cancelled"
              ? "Cancelado"
              : "Interrompido · " + result.stopReason}
          {result.model && !turn.mock && <span> · Modelo ao enviar · {result.model}</span>}
          {result.comparison && (
            <span className="block font-medium text-ink">
              Diferença visual{result.comparison.comparisonImage && " no início da página"} ·{" "}
              {visualChange(result.comparison)} · {result.comparison.checks} consultas MCP
            </span>
          )}
          {result.screenshotPath && (
            <span className="block break-all">Captura do Chrome salva em {result.screenshotPath}</span>
          )}
          {(result.inputTokens != null || result.outputTokens != null) && (
            <span className="block">
              {result.inputTokens?.toLocaleString("pt-BR") ?? "–"} tokens de entrada ·{" "}
              {result.outputTokens?.toLocaleString("pt-BR") ?? "–"} de saída
            </span>
          )}
          {!!result.appliedSkills?.length && (
            <span className="block">Skills no pedido · {result.appliedSkills.join(", ")}</span>
          )}
          {result.warnings.map((w) => (
            <span key={w} className="text-warning">
              {w}
            </span>
          ))}
        </small>
      )}
    </article>
  );
}

export function AgentPanel({
  workspace,
  agent,
  contextArea = "code",
  docId,
  frame,
  selection,
  frameIr,
  prefill,
  prefillOptions,
  onClearPrefill,
  onSelect,
  onOpenSettings,
  onSelectRepo,
  onImplement,
  onMappings,
  onOpenTokens,
  onClosePanel,
  onBrowse,
  onAttach,
  busyElsewhere,
  blocked = "",
  browserOpen,
  visible,
  notify,
}: Props) {
  const {
    mode,
    turns,
    session,
    permissions,
    logs,
    phase,
    busy,
    history,
    historyLoading,
    activeChatId,
    activeChatTitle,
    needsHistoryContext,
  } = agent;
  const locked = busy || busyElsewhere;
  const { acpConfig: config, documents, targetRepoPath } = workspace;
  const ds = workspace.designSystems.find((d) => d.id === workspace.activeDesignSystemId);
  const mock = session.connected ? session.isMock : config.useMockAgent;
  const permissionInfo = permissionSettings(config);
  const permission = permissionInfo.permissionMode;
  const permissionsMeta = permissionModesFor(permissionInfo.provider);
  const agentName = agentDisplayName(config, session);
  const mcp = session.connected ? session.mcpAttached : config.attachMcpServer;
  const design = mode === "design";
  const tokensContext = !design && contextArea === "tokens";
  const needsMcp = design && (!mcp || (session.connected && !session.mcpLive));
  const [draft, setDraft] = useState("");
  const [attach, updateAttach] = useState(true);
  const [pendingTaskKind, setPendingTaskKind] = useState<AgentTaskKind>("general");
  const [previewModal, setPreviewModal] = useState<PreviewModalPayload | null>(null);
  function setAttach(value: boolean) {
    updateAttach(value);
    onAttach?.(value);
  }
  const [tab, setTab] = useState<"chat" | "history" | "skills" | "logs" | "session">("chat");
  const [skills, setSkills] = useState<ProjectSkill[]>([]);
  const [skillsError, setSkillsError] = useState("");
  const [childIr, setChildIr] = useState<DesignIRDocument | null>(null);
  const [presets, setPresets] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const stream = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const node = selection ?? frame;
  const docImages = useMemo(
    () => documents.find((doc) => doc.id === docId)?.images,
    [documents, docId],
  );
  const target = useMemo(
    () => (node && docId ? { docId, nodeId: node.id, name: node.name } : null),
    [docId, node],
  );
  const local = node?.id !== frame?.id;
  const ir = local ? childIr : frameIr;
  const audit = ir?.audit;
  const [context, setContext] = useState(false);
  const last = turns.at(-1);

  useEffect(() => {
    let active = true;
    setChildIr(null);
    if (visible && local && docId && node) {
      void api
        .getFrameIr(docId, node.id)
        .then((ir) => {
          if (active) setChildIr(ir);
        })
        .catch((e) => notify(String(e)));
    }
    return () => {
      active = false;
    };
  }, [node, docId, local, workspace.codeConnect, notify, visible]);

  useEffect(() => {
    if (!visible) return;
    let active = true;
    void api
      .listSkills()
      .then((s) => {
        if (active) {
          setSkills(s);
          setSkillsError("");
        }
      })
      .catch((e) => {
        if (active) setSkillsError(String(e));
      });
    return () => {
      active = false;
    };
  }, [last?.result, tab, targetRepoPath, workspace.activeDesignSystemId, visible]);

  useEffect(() => {
    if (follow.current && stream.current) stream.current.scrollTop = stream.current.scrollHeight;
  }, [turns, tab, permissions, visible]);

  function edit(text: string, taskKind: AgentTaskKind = "general") {
    setTab("chat");
    setPresets(false);
    setContext(false);
    setDraft(text);
    setPendingTaskKind(taskKind);
    requestAnimationFrame(() => {
      input.current?.focus();
      if (input.current && input.current.scrollHeight > input.current.clientHeight) {
        input.current.setSelectionRange(0, 0);
      }
    });
  }
  useEffect(() => {
    if (prefill) {
      setAttach(prefillOptions?.attach ?? true);
      edit(prefill, prefillOptions?.taskKind ?? "general");
      onClearPrefill?.();
    }
  }, [prefill, prefillOptions, onClearPrefill]);
  useEffect(() => {
    if (permissions.length) setTab("chat");
  }, [permissions]);

  async function updateSkills(action: Promise<ProjectSkill[]>) {
    try {
      setSkills(await action);
      setSkillsError("");
    } catch (e) {
      notify(String(e));
    }
  }

  async function handleNewChat() {
    if (locked) return;
    if (turns.length || activeChatId) {
      await agent.startNewChat();
    }
    setPendingTaskKind("general");
    setPresets(false);
    setContext(false);
    setTab("chat");
    requestAnimationFrame(() => input.current?.focus());
  }

  async function handleSelectChat(chatId: string) {
    const ok = await agent.selectChat(chatId);
    if (ok) {
      follow.current = true;
      setPresets(false);
      setContext(false);
      setTab("chat");
    }
  }

  function send() {
    if (!draft.trim() || locked || blocked || needsMcp) return;
    let reference;
    if (!design && pendingTaskKind === "general" && browserOpen && attach && docId && node && selectionSize(node)) {
      try {
        reference = makeReference(docId, node, docImages);
      } catch (error) {
        notify(String(error));
        return;
      }
    }
    follow.current = true;
    setPresets(false);
    setContext(false);
    const kind = design ? "general" : pendingTaskKind;
    setPendingTaskKind("general");
    void agent.send(draft.trim(), attach ? target : null, mock, reference, kind);
    setDraft("");
  }

  const tokenChoices = useMemo(() => {
    const dsName = ds?.name ?? "o Design System ativo";
    const list: {
      Icon: typeof WandSparkles;
      name: string;
      text: string;
      attach: boolean;
      taskKind: AgentTaskKind;
    }[] = [
      {
        Icon: WandSparkles,
        name: "Analisar e sugerir mapeamento (somente leitura)",
        text: `Analise os tokens do Figma e o repositório atual para ${dsName} sem editar arquivos. Identifique os arquivos reais de estilo/tema, a estratégia de modos e proponha os mapeamentos entre os tokens do Figma e o Design System.`,
        attach: false,
        taskKind: "tokens_suggest",
      },
      {
        Icon: SwatchBook,
        name: "Configurar tokens no repositório",
        text: `Configure os tokens do Figma nos arquivos reais de estilo/tema do repositório para o Design System ${dsName}, respeitando a stack e os modos do projeto. Preserve a compatibilidade do app e devolva a proposta estruturada atualizada ao final.`,
        attach: false,
        taskKind: "tokens_configure",
      },
    ];
    if (node) {
      list.push({
        Icon: Layers,
        name: "Revisar cores sem token no frame",
        text: "Revise os desvios de cor do frame em audit_ds_coverage. Aplique os tokens corretos à implementação, preserve os valores visuais e sinalize cores sem correspondência.",
        attach: true,
        taskKind: "general",
      });
    }
    return list;
  }, [ds?.name, node]);

  const choices = design
    ? node
      ? designSuggestions
      : [designSuggestions[0]]
    : node
      ? suggestions
      : ([
          [
            CodeXml,
            "Explorar projeto",
            "Examine a estrutura do repositório, identifique as rotas e explique como iniciar o site localmente. Não edite arquivos.",
          ],
          [
            Link2,
            "Revisar mapeamentos",
            "Confira os imports do Code Connect do Design System ativo no projeto e indique vínculos que precisam de revisão. Não edite arquivos.",
          ],
        ] as const);
  const quickActions = (
    <div className="agent-suggestions">
      {tokensContext
        ? tokenChoices.map(({ Icon, name, text, attach: attachOpt, taskKind }) => (
            <button
              key={name}
              onClick={() => {
                setAttach(attachOpt);
                edit(text, taskKind);
              }}
            >
              <Icon />
              {name}
              <ArrowUpRight />
            </button>
          ))
        : choices.map(([Icon, name, text]) => (
            <button
              key={name}
              onClick={() => {
                setAttach(true);
                edit(text);
              }}
            >
              <Icon />
              {name}
              <ArrowUpRight />
            </button>
          ))}
      {!tokensContext && onBrowse && (
        <button onClick={onBrowse}>
          <ScanEye />
          {browserOpen ? "Inspecionar e corrigir" : "Abrir site local"}
          <ArrowUpRight />
        </button>
      )}
    </div>
  );

  const frameKey = (doc: string, node: string) => JSON.stringify([doc, node]);
  return (
    <section className="agent-root agent-chat" aria-label={design ? "Chat do Canvas" : "Chat de Code"}>
      <div className="agent-bar">
        <button title="Configurar agente" onClick={onOpenSettings} disabled={locked}>
          <span className={session.connected ? "agent-dot online" : "agent-dot"} />
          <strong className="max-w-28 truncate">{agentName}</strong>
          {permission && (
            <span
              className={permission === "bypass" ? "text-warning font-semibold" : "text-muted"}
              title={permissionsMeta[permission].description}
            >
              {permissionsMeta[permission].label}
            </span>
          )}
          <Settings2 />
        </button>
        <button
          className="ml-auto"
          title={session.connected ? "Desconectar agente" : "Conectar agente"}
          disabled={locked}
          onClick={agent.toggleConnection}
        >
          {session.connected ? <Unplug /> : <Plug />}
        </button>
        <button
          title="Eventos ACP"
          aria-pressed={tab === "logs"}
          onClick={() => setTab(tab === "logs" ? "chat" : "logs")}
        >
          <Terminal />
        </button>
        <button
          aria-pressed={tab === "skills"}
          onClick={() => setTab(tab === "skills" ? "chat" : "skills")}
        >
          <BookOpen />
          Skills {skills.filter((s) => s.enabled).length || ""}
        </button>
        {onClosePanel && (
          <button
            type="button"
            title="Ocultar painel do agente"
            aria-label="Ocultar painel do agente"
            onClick={onClosePanel}
          >
            <X />
          </button>
        )}
      </div>
      <SessionBar
        session={session}
        config={config}
        open={tab === "session"}
        toggle={() => setTab(tab === "session" ? "chat" : "session")}
      />
      <div
        className="chat-history-bar"
        aria-label={design ? "Conversas de Canvas & IR" : "Conversas de Code"}
      >
        <button
          type="button"
          className="chat-history-toggle"
          aria-expanded={tab === "history"}
          title={
            design
              ? "Histórico de chats de Canvas & IR"
              : "Histórico de chats de Code"
          }
          onClick={() => setTab(tab === "history" ? "chat" : "history")}
        >
          <History size={14} aria-hidden="true" />
          <span className="min-w-0 truncate">
            {activeChatTitle || "Histórico"}
          </span>
          {history.length > 0 && (
            <span className="chat-history-count" aria-label={`${history.length} conversas salvas`}>
              {history.length}
            </span>
          )}
          <ChevronDown
            size={13}
            className={tab === "history" ? "shrink-0 rotate-180" : "shrink-0"}
            aria-hidden="true"
          />
        </button>
        <button
          type="button"
          className="chat-new-btn"
          disabled={locked || (!turns.length && !activeChatId && tab !== "history")}
          title={design ? "Iniciar novo chat em Canvas & IR" : "Iniciar novo chat em Code"}
          onClick={() => void handleNewChat()}
        >
          <MessageSquarePlus size={14} aria-hidden="true" />
          Novo chat
        </button>
      </div>
      {tab === "history" ? (
        <ChatHistoryView
          mode={mode}
          history={history}
          loading={historyLoading}
          activeChatId={activeChatId}
          locked={locked}
          onSelect={(id) => void handleSelectChat(id)}
          onNewChat={() => void handleNewChat()}
          onRename={agent.renameChat}
          onDelete={agent.deleteChat}
          onClose={() => setTab("chat")}
        />
      ) : tab !== "chat" ? (
        <div className="figmify-scroll flex-1 overflow-auto p-5">
          <div className="mb-3 flex items-center justify-between">
            <h2>
              {tab === "skills" ? "Skills do projeto" : tab === "session" ? "Sessão ACP" : "Eventos ACP"}
            </h2>
            <button onClick={() => setTab("chat")} title="Voltar à conversa">
              <X />
            </button>
          </div>
          {tab === "session" ? (
            <SessionPanel
              session={session}
              config={config}
              busy={locked}
              connect={agent.toggleConnection}
              settings={onOpenSettings}
              setConfigOption={agent.setConfigOption}
              projectSkills={skillsError ? null : skills.filter((s) => s.enabled).map((s) => s.title)}
            />
          ) : tab === "skills" ? (
            <>
              <p className="mb-5 text-muted">
                {ds?.name} · {targetRepoPath?.split("/").pop()}
              </p>
              <p>
                Execuções reais com ferramentas ou arquivos e sem falhas reforçam verificações da
                auditoria. Revisões feitas no modo comparação do Navegador ficam salvas de imediato.
              </p>
              <p className="mt-3 text-muted">
                Só contagens e preferências ficam no computador. Desative para impedir o uso. Uma skill
                excluída pode ser aprendida novamente.
              </p>
              {skillsError && <p role="alert">{skillsError}</p>}
              {!skills.length && <p className="mt-6">Nenhuma skill registrada neste contexto.</p>}
              {skills.map((skill) => (
                <div key={skill.id} className="agent-rule">
                  <div className="flex items-center gap-2">
                    <label className="flex flex-1 items-center gap-2">
                      <input
                        type="checkbox"
                        checked={skill.enabled}
                        disabled={locked}
                        onChange={() => updateSkills(api.setSkillEnabled(skill.id, !skill.enabled))}
                      />
                      {skill.title}
                    </label>
                    <button
                      title={"Excluir " + skill.title}
                      disabled={locked}
                      onClick={() => updateSkills(api.removeSkill(skill.id))}
                    >
                      <Trash2 />
                    </button>
                  </div>
                  <p>{skill.instruction}</p>
                  <small>
                    {skill.reason} · {skill.runs} {skill.source === "audit" ? "execuções" : "revisões"} ·{" "}
                    {new Date(skill.lastSeen).toLocaleDateString("pt-BR")}
                  </small>
                </div>
              ))}
            </>
          ) : logs.length ? (
            logs.map((log, i) => (
              <div className="agent-rule" key={i}>
                <small>{log.direction}</small>
                <code>{log.payload}</code>
              </div>
            ))
          ) : (
            <p className="text-muted">Conecte o agente para acompanhar a sessão.</p>
          )}
        </div>
      ) : (
        <>
          <div
            ref={stream}
            className="agent-stream figmify-scroll"
            role="log"
            onScroll={(e) => {
              const el = e.currentTarget;
              follow.current = el.scrollHeight - el.clientHeight - el.scrollTop < 50;
            }}
          >
            {turns.length ? (
              turns.map((turn) => (
                <TurnMessage
                  key={turn.id}
                  name={agentName}
                  turn={turn}
                  notify={notify}
                  onOpenPreview={setPreviewModal}
                  onOpenTokens={onOpenTokens}
                  edit={(text) => {
                    if (!locked) edit(text);
                  }}
                />
              ))
            ) : (
              <div className="agent-welcome">
                <svg className="agent-mark" viewBox="0 0 68 56" fill="none" aria-hidden="true">
                  <g stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
                    <path d="M4 12h47v34H4z" strokeDasharray="3 3" opacity=".5" />
                    <rect x="14" y="5" width="44" height="33" fill="var(--color-selected)" />
                    <path d="M11 2h6v6h-6zm44 0h6v6h-6zM11 35h6v6h-6z" fill="var(--color-panel)" />
                    <path d="m49 30 17 9-7 2 4 8-4 2-4-8-5 5z" fill="currentColor" />
                  </g>
                  {design ? (
                    <Paintbrush x="26" y="11" size={20} />
                  ) : tokensContext ? (
                    <SwatchBook x="26" y="11" size={20} />
                  ) : (
                    <CodeXml x="26" y="11" size={20} />
                  )}
                </svg>
                <h2>
                  {design
                    ? "Crie e edite no Canvas"
                    : tokensContext
                      ? "Configure tokens com o agente"
                      : browserOpen
                        ? "Revise o site em execução"
                        : node
                          ? "Do Figma para o projeto"
                          : "Explore o projeto"}
                </h2>
                <p>
                  {design ? (
                    mock ? (
                      "O simulador cria um frame de exemplo com o tema ativo. Você pode editá-lo e salvar o .fig."
                    ) : node ? (
                      <>
                        Peça ajustes em <strong>{node.name}</strong> ou crie uma tela com{" "}
                        {ds?.name ?? "o Design System ativo"}.
                      </>
                    ) : (
                      "Descreva uma tela para criar um frame editável neste projeto."
                    )
                  ) : tokensContext ? (
                    <>
                      {agentName} analisa o repositório via ACP e sugere ou configura os tokens do Figma
                      para <strong>{ds?.name ?? "o Design System ativo"}</strong> sem preenchimento manual.
                    </>
                  ) : mock ? (
                    "O simulador gera uma prévia de exemplo. Para inspecionar o site com DevTools, conecte um agente local."
                  ) : browserOpen ? (
                    "Peça ao agente para conferir o layout, o console e as requisições na página aberta."
                  ) : !node ? (
                    "Consulte os arquivos do repositório, configure tokens ou abra o site para revisar a implementação."
                  ) : (
                    <>
                      Use os componentes de {ds?.name ?? "seu Design System"}, os tokens configurados e os
                      vínculos do Code Connect para implementar a seleção.
                    </>
                  )}
                </p>
                {!presets && quickActions}
                {!presets && history.length > 0 && (
                  <div className="chat-recent-box">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11px] font-medium text-muted">
                        Conversas recentes ({design ? "Canvas & IR" : "Code"})
                      </span>
                      {history.length > 3 && (
                        <button
                          type="button"
                          className="min-h-6 px-1.5 py-0.5 text-[11px] text-accent"
                          onClick={() => setTab("history")}
                        >
                          Ver todas ({history.length})
                        </button>
                      )}
                    </div>
                    <div className="mt-1.5 space-y-1">
                      {history.slice(0, 3).map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          disabled={locked}
                          className="chat-recent-item"
                          onClick={() => void handleSelectChat(item.id)}
                        >
                          <History size={13} className="shrink-0 text-muted" aria-hidden="true" />
                          <span className="min-w-0 flex-1 truncate">{item.title}</span>
                          <span className="shrink-0 text-[10px] text-muted">
                            {item.turnCount} {item.turnCount === 1 ? "turno" : "turnos"}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
            {needsHistoryContext && turns.length > 0 && !busy && (
              <p className="chat-reopened-note" role="status">
                Conversa recuperada do histórico · Ao enviar, o agente inicia uma nova sessão com o
                resumo das mensagens anteriores.
              </p>
            )}
            {busy && (
              <div className="agent-tool" role="status">
                <LoaderCircle className="animate-spin" />
                {permissions.length
                  ? "Aguardando permissão"
                  : phase === "connecting"
                    ? "Conectando…"
                    : phase === "cancelling"
                      ? "Cancelando…"
                      : "Em execução…"}
              </div>
            )}
          </div>
          {permissions.length > 0 && (
            <div role="alert" className="agent-permissions figmify-scroll space-y-4">
              {permissions.map((p) => (
                <section key={p.request_id}>
                  <strong className="flex items-center gap-2">
                    <ShieldAlert />
                    {p.title}
                  </strong>
                  {p.description && (
                    <pre className="my-2 max-h-24 overflow-auto text-xs whitespace-pre-wrap">
                      {p.description}
                    </pre>
                  )}
                  <PermissionActions
                    permission={p}
                    respond={(optionId) => agent.respond(p.request_id, optionId)}
                  />
                </section>
              ))}
            </div>
          )}
          <div className="agent-compose">
            {presets && quickActions}
            <div className="agent-context">
              <Frame />
              <select
                aria-label="Seleção enviada ao agente"
                disabled={locked}
                value={target ? frameKey(target.docId, target.nodeId) : ""}
                onChange={(e) => {
                  const [doc, node] = JSON.parse(e.target.value);
                  onSelect(doc, node);
                  setAttach(true);
                }}
              >
                {!target && (
                  <option disabled value="">
                    Escolher frame
                  </option>
                )}
                {local && target && (
                  <option value={frameKey(target.docId, target.nodeId)}>Camada · {target.name}</option>
                )}
                {documents.map((d) => (
                  <optgroup key={d.id} label={d.name}>
                    {d.pages.flatMap((p) =>
                      p.children.map((f) => (
                        <option value={frameKey(d.id, f.id)} key={f.id}>
                          {f.name}
                        </option>
                      )),
                    )}
                  </optgroup>
                ))}
              </select>
              <ChevronDown />
              {!design && node && (
                <button
                  type="button"
                  title="Ver referência do Figma"
                  aria-label="Ver referência do Figma"
                  onClick={() => setPreviewModal({ kind: "figma", node, images: docImages })}
                >
                  <Eye />
                </button>
              )}
              <label title="Incluir a IR da seleção no pedido. O MCP é configurado separadamente.">
                <input
                  type="checkbox"
                  disabled={!target || locked}
                  checked={attach && !!target}
                  onChange={(e) => setAttach(e.target.checked)}
                />
                Anexar
              </label>
            </div>
            {!design && pendingTaskKind !== "general" && (
              <div className="mb-1.5 flex items-center justify-between gap-2 rounded-md bg-selected px-2.5 py-1 text-[11px] text-accent">
                <span className="flex items-center gap-1.5 font-medium">
                  <SwatchBook size={13} aria-hidden="true" />
                  {pendingTaskKind === "tokens_suggest"
                    ? "Modo Tokens · Sugestão somente leitura"
                    : "Modo Tokens · Configurar no repositório"}
                </span>
                <button
                  type="button"
                  onClick={() => setPendingTaskKind("general")}
                  className="min-h-5 px-1 text-[10px]"
                  title="Voltar ao modo geral"
                >
                  <X size={12} />
                </button>
              </div>
            )}
            {attach && audit && audit.frameId === node?.id && (
              <button
                className="agent-facts"
                aria-expanded={context}
                title="Revisar contexto da seleção"
                onClick={() => setContext(!context)}
              >
                <span>
                  <Layers />
                  {audit.totalNodes} camadas
                </span>
                <span title="Instâncias mapeadas no Code Connect">
                  <Link2 />
                  {audit.mappedInstances}/{audit.totalInstances} mapeadas
                </span>
                <span>{audit.boundTokensCount} tokens</span>
                <ChevronDown />
              </button>
            )}
            {context && attach && ir && ir.frameId === node?.id && (
              <div className="agent-inspect figmify-scroll">
                <strong>Contexto da seleção</strong>
                <p>
                  {ds?.name} · {ds?.styling} · {ds?.primitives}
                </p>
                <p>
                  {ir.audit.unmappedInstances} sem vínculo · {ir.audit.hardcodedValuesCount} valores
                  fixos
                </p>
                <p className="text-muted">
                  A IR pode ser resumida no envio. Desmarcar Anexar retira a seleção do pedido e mantém o
                  MCP configurado.
                </p>
                {onMappings && (
                  <button onClick={onMappings}>
                    <Link2 />
                    Abrir Code Connect
                  </button>
                )}
                <pre className="whitespace-pre-wrap">{ir.llmMarkdown.slice(0, 16000)}</pre>
              </div>
            )}
            {busyElsewhere && (
              <p className="mb-2 text-xs text-muted" role="status">
                Aguarde a execução em {design ? "Code" : "Canvas & IR"} para enviar.
              </p>
            )}
            {blocked && !busyElsewhere && <p className="mb-2 text-xs text-muted" role="status">{blocked}</p>}
            {needsMcp && (
              <button onClick={onOpenSettings}>Ative o MCP e reconecte para editar o Canvas</button>
            )}
            <div className="agent-input">
              <textarea
                rows={3}
                aria-label="Pedido ao agente"
                ref={input}
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                placeholder={
                  design
                    ? "Descreva uma tela ou um ajuste na seleção…"
                    : tokensContext
                      ? "Descreva o ajuste de tokens ou escolha um passo acima…"
                      : browserOpen
                        ? "O que precisa de correção no site?"
                        : "Peça uma implementação ou revisão…"
                }
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                    e.preventDefault();
                    send();
                  }
                }}
              />
              <div className="flex items-center gap-1">
                <button
                  title="Sugestões de pedido"
                  aria-pressed={presets}
                  onClick={() => setPresets(!presets)}
                >
                  <WandSparkles />
                </button>
                <span
                  title="Servidor de contexto do Figmify"
                  className={mcp ? "text-accent" : "text-muted"}
                >
                  {design ? "MCP" : "Figma"}{" "}
                  {mcp
                    ? session.connected && !session.mcpLive
                      ? "só leitura"
                      : session.connected
                        ? "conectado"
                        : "configurado"
                    : "desativado"}
                </span>
                {session.devtoolsAttached && (
                  <span title="Chrome DevTools MCP enviado à sessão ACP" className="text-accent">
                    · DevTools
                  </span>
                )}
                {busy ? (
                  <button
                    className="primary ml-auto"
                    aria-label="Cancelar"
                    disabled={phase !== "working"}
                    onClick={agent.cancel}
                  >
                    <Square />
                  </button>
                ) : (
                  <button
                    className="primary ml-auto"
                    onClick={send}
                    disabled={!draft.trim() || needsMcp || locked || !!blocked}
                    aria-label="Enviar pedido"
                    title={blocked || "Enviar · Enter"}
                  >
                    <ArrowUp />
                  </button>
                )}
              </div>
            </div>
            <div className="flex items-center justify-between gap-2">
              <button
                className="agent-project min-w-0"
                onClick={onSelectRepo}
                disabled={locked}
                title={targetRepoPath ?? "Escolher repositório"}
              >
                <FolderGit2 />
                <span className="truncate">
                  {targetRepoPath?.split(/[\\/]/).filter(Boolean).pop() || "Escolher repositório"}
                </span>
                <span className="truncate">· {ds?.name}</span>
              </button>
              {design && node && (
                <button
                  className="shrink-0"
                  disabled={locked}
                  onClick={onImplement}
                  title="Preparar implementação da seleção em Code"
                >
                  <CodeXml />
                  Implementar
                </button>
              )}
            </div>
          </div>
        </>
      )}
      <PreviewModal payload={previewModal} onClose={() => setPreviewModal(null)} />
    </section>
  );
}
