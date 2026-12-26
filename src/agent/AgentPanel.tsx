import { CheckpointCard } from "./CodeHistory";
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
  Cpu,
  Eye,
  FileCheck2,
  FolderGit2,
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
import { AgentMarkdown } from "./AgentMarkdown";
import { ContextPicker } from "./ContextPicker";
import { ChatHistoryView } from "./ChatHistoryView";
import { PermissionActions } from "./PermissionActions";
import { PreviewModal, type PreviewModalPayload } from "./PreviewModal";
import { agentDisplayName } from "./providers";
import { contextWindow, launchOptions, modelWithLevel, permissionModesFor, permissionSettings } from "./session";
import { SessionPanel } from "./SessionPanel";
import { artifacts, CONTINUE_REQUEST, formatElapsed, NO_ANSWER, type Turn } from "./turn";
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
  /** The Canvas chat shown beside Canvas & IR → Tokens. */
  tokensContext?: boolean;
  /** Hands to Code a request that writes to the repository. */
  onCodeTask?: (text: string, options: AgentPrefillOptions) => void;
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

/** Outside the status text, so that screen readers do not announce every second. */
function Elapsed({ since }: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return <span className="tabular-nums text-muted" title="Tempo desde o envio">{formatElapsed(now - since)}</span>;
}

function TurnMessage({
  turn,
  streaming,
  name,
  edit,
  onContinue,
  notify,
  onOpenPreview,
  onOpenTokens,
}: {
  turn: Turn;
  streaming: boolean;
  name: string;
  edit: (text: string, taskKind?: AgentTaskKind) => void;
  /** Only when the session can still go on from this turn. */
  onContinue?: () => void;
  notify: (message: string) => void;
  onOpenPreview: (payload: PreviewModalPayload) => void;
  onOpenTokens?: () => void;
}) {
  const { result, error } = turn;
  // The result has the links that complete the proposal, so there is no card before it.
  const proposal = useMemo(
    () => (result ? extractTokenProposal(turn.response, result.tokenBaseline) : null),
    [result, turn.response],
  );
  const reuse = () => edit(turn.request, turn.taskKind ?? "general");
  const htmlPreview = useMemo(() => (turn.mock ? artifacts(turn.response).html : undefined), [turn.mock, turn.response]);
  const screenshot = result?.screenshot ?? null;

  return (
    <article className="agent-turn">
      <button className="agent-question" onClick={reuse} title="Reutilizar pedido">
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
      {turn.response && <AgentMarkdown content={turn.response} streaming={streaming} notify={notify} />}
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
          {error} <button onClick={reuse}>Editar pedido</button>
        </div>
      )}
      {result?.stopReason === "empty_response" && (
        <div role="alert" className="my-2 text-warning">
          <p>
            {NO_ANSWER}
            {onContinue && " A sessão guarda o que ele já leu: continue para pedir a conclusão."}
          </p>
          {onContinue && <button type="button" className="primary" onClick={onContinue}>Continuar</button>}{" "}
          <button type="button" onClick={reuse}>Editar pedido</button>
        </div>
      )}
      {turn.mode === "code" && result?.checkpoint && <CheckpointCard point={result.checkpoint} />}
      {result && (
        <small>
          {result.stopReason === "end_turn"
            ? result.activity.failedTools
              ? "Concluído com falhas em ferramentas"
              : "Concluído"
            : result.stopReason === "cancelled"
              ? "Cancelado"
              : result.stopReason === "empty_response"
                ? "Sem resposta"
              : "Interrompido · " + result.stopReason}
          {result.model && !turn.mock && <span> · Modelo ao enviar · {result.model}{result.thoughtLevel && ` · raciocínio ${result.thoughtLevel}`}</span>}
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
  tokensContext = false,
  onCodeTask,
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
    thinking,
    startedAt,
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
  const [draft, setDraft] = useState("");
  const [attach, updateAttach] = useState(true);
  const [pendingTaskKind, setPendingTaskKind] = useState<AgentTaskKind>("general");
  // Reading the repository for tokens does not edit the Canvas, so it needs no live MCP.
  const lacksMcp = (kind: AgentTaskKind) =>
    design && kind !== "tokens_suggest" && (!mcp || (session.connected && !session.mcpLive));
  const needsMcp = lacksMcp(pendingTaskKind);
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
  const scrollTop = useRef(0);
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
  // A single layer, such as a background, is not worth a request of its own.
  const parts = ir?.sections?.filter((section) => section.layers > 1) ?? [];
  const largeScreen = !design && !tokensContext && attach && ir?.frameId === node?.id && parts.length > 1 ? parts : null;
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
    if (visible && stream.current) {
      const log = stream.current;
      log.scrollTop = !turns.length ? 0 : follow.current ? log.scrollHeight : scrollTop.current;
    }
  }, [turns, tab, permissions, visible]);

  function edit(text: string, taskKind: AgentTaskKind = "general") {
    // An update of the baseline needs a frame, which may not be selected anymore.
    if (taskKind === "design_diff" && !target) taskKind = "general";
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
    follow.current = true;
    setPendingTaskKind("general");
    setPresets(false);
    setContext(false);
    returnToChat();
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

  function referenceFor(kind: AgentTaskKind) {
    const visual = kind === "general" || kind === "design_diff" || kind === "multi_pass";
    if (design || !visual || !browserOpen || !docId || !node || !selectionSize(node)) return undefined;
    return makeReference(docId, node, docImages);
  }

  function continueTurn(turn: Turn) {
    const kind = turn.taskKind ?? "general";
    if (locked || blocked || lacksMcp(kind)) return;
    const selected = target && turn.target?.docId === target.docId && turn.target.nodeId === target.nodeId;
    try {
      const reference = selected ? referenceFor(kind) : undefined;
      follow.current = true;
      // The same kind of request, so that a token task still gets its data and completes its answer.
      void agent.send(CONTINUE_REQUEST, turn.target, mock, reference, kind);
    } catch (error) {
      notify(String(error));
    }
  }

  function send() {
    if (!draft.trim() || locked || blocked || needsMcp) return;
    let reference;
    try {
      reference = attach ? referenceFor(pendingTaskKind) : undefined;
    } catch (error) {
      notify(String(error));
      return;
    }
    follow.current = true;
    setPresets(false);
    setContext(false);
    const kind = pendingTaskKind === "multi_pass" && !tokensContext ? "multi_pass"
      : (design && pendingTaskKind !== "tokens_suggest") || pendingTaskKind === "multi_pass" || (!attach && pendingTaskKind === "design_diff") ? "general" : pendingTaskKind;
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
      writes?: boolean;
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
        name: "Configurar tokens no repositório (em Code)",
        writes: true,
        text: `Configure os tokens do Figma nos arquivos reais de estilo/tema do repositório para o Design System ${dsName}, respeitando a stack e os modos do projeto. Preserve a compatibilidade do app e devolva a proposta estruturada atualizada ao final.`,
        attach: false,
        taskKind: "tokens_configure",
      },
    ];
    if (node) {
      list.push({
        Icon: Layers,
        name: "Revisar cores sem token no frame (em Code)",
        writes: true,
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
        ? tokenChoices.map(({ Icon, name, text, attach: attachOpt, taskKind, writes }) => (
            <button
              key={name}
              onClick={() => {
                if (writes) {
                  setPresets(false);
                  onCodeTask?.(text, { attach: attachOpt, taskKind });
                  return;
                }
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
      {!tokensContext && (
        <button onClick={() => {
          setAttach(true);
          edit(draft.trim() || (design ? "Crie uma tela com Auto Layout e componentes do Design System para " : "Implemente a seleção em blocos reutilizáveis e confira o resultado visual."), "multi_pass");
        }}>
          <WandSparkles />{design ? "Criar em três etapas" : "Implementar em três etapas"}<ArrowUpRight />
        </button>
      )}
      {!tokensContext && onBrowse && (
        <button onClick={onBrowse}>
          <ScanEye />
          {browserOpen ? "Inspecionar e corrigir" : "Abrir site local"}
          <ArrowUpRight />
        </button>
      )}
    </div>
  );

  function returnToChat() {
    setTab("chat");
    requestAnimationFrame(() => input.current?.focus());
  }

  const requestedModel = launchOptions(config).model;
  const model = session.connected
    ? modelWithLevel(session) ?? "Modelo não informado"
    : requestedModel ? `Solicitado · ${requestedModel}` : null;
  const usage = contextWindow(session)?.percent;
  const area = design ? "Canvas & IR" : "Code";
  return (
    <section
      className="agent-root agent-chat"
      aria-label={design ? "Chat do Canvas" : "Chat de Code"}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || tab === "chat" || event.defaultPrevented) return;
        event.stopPropagation();
        returnToChat();
      }}
    >
      <header className="agent-header" aria-label={`Conversas de ${area}`}>
        <button
          className="chat-history-toggle"
          aria-pressed={tab === "history"}
          title={`Histórico de chats de ${area}`}
          aria-label={`Histórico de chats de ${area}${activeChatTitle ? ", " + activeChatTitle : ""}`}
          onClick={() => setTab(tab === "history" ? "chat" : "history")}
        >
          <History />
          <span className="truncate" title={activeChatTitle || undefined}>{activeChatTitle || "Histórico"}</span>
          <ChevronDown />
        </button>
        <button
          className="chat-new-btn"
          disabled={locked || (!turns.length && !activeChatId && tab === "chat")}
          title="Novo chat"
          aria-label="Novo chat"
          onClick={() => void handleNewChat()}
        >
          <MessageSquarePlus />
          <span>Novo chat</span>
        </button>
        <span className="mx-1 h-4 w-px bg-line" />
        <button
          title={session.connected ? "Desconectar agente" : "Conectar agente"}
          disabled={locked}
          onClick={agent.toggleConnection}
        >
          {session.connected ? <Unplug className="text-success" /> : <Plug />}
        </button>
        <button
          title="Ver detalhes da sessão ACP"
          aria-label="Sessão ACP"
          aria-pressed={tab === "session"}
          onClick={() => setTab(tab === "session" ? "chat" : "session")}
        >
          <Cpu />
          {usage != null && <span title="Contexto utilizado">{usage}%</span>}
        </button>
        <button
          title="Eventos ACP"
          aria-pressed={tab === "logs"}
          onClick={() => setTab(tab === "logs" ? "chat" : "logs")}
        >
          <Terminal />
        </button>
        <button
          title={`Skills do projeto · ${skills.filter((s) => s.enabled).length} ativas`}
          aria-pressed={tab === "skills"}
          onClick={() => setTab(tab === "skills" ? "chat" : "skills")}
        >
          <BookOpen />
        </button>
        {onClosePanel && (
          <button title="Ocultar painel do agente" onClick={onClosePanel}>
            <X />
          </button>
        )}
      </header>
      {tokensContext && (
        <div
          role="note"
          className="flex shrink-0 items-center gap-1.5 border-b border-line bg-selected/60 px-3 py-1.5 text-[11px] font-medium text-accent"
        >
          <CodeXml className="size-3.5 shrink-0" aria-hidden="true" />
          <span className="truncate">Canvas & IR · repositório somente para leitura</span>
        </div>
      )}
      {tab === "history" ? (
        <ChatHistoryView
          mode={mode}
          history={history}
          loading={historyLoading}
          activeChatId={activeChatId}
          locked={locked}
          onSelect={(id) => void handleSelectChat(id)}
          onRename={agent.renameChat}
          onDelete={agent.deleteChat}
          onClose={returnToChat}
        />
      ) : tab !== "chat" ? (
        <div className="figmify-scroll flex-1 overflow-auto p-5">
          <div className="mb-3 flex items-center justify-between">
            <h2>
              {tab === "skills" ? "Skills do projeto" : tab === "session" ? "Sessão ACP" : "Eventos ACP"}
            </h2>
            <button onClick={returnToChat} title="Voltar à conversa">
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
              if (!turns.length) return;
              scrollTop.current = el.scrollTop;
              follow.current = el.scrollHeight - el.clientHeight - el.scrollTop < 50;
            }}
          >
            {turns.length ? (
              turns.map((turn, index) => (
                <TurnMessage
                  key={turn.id}
                  name={agentName}
                  turn={turn}
                  streaming={busy && index === turns.length - 1 && !turn.result && !turn.error}
                  notify={notify}
                  onOpenPreview={setPreviewModal}
                  onOpenTokens={onOpenTokens}
                  edit={(text, taskKind) => {
                    if (!locked) edit(text, taskKind);
                  }}
                  onContinue={
                    index === turns.length - 1 && !locked && !blocked && !lacksMcp(turn.taskKind ?? "general") &&
                    (session.connected || needsHistoryContext)
                      ? () => continueTurn(turn)
                      : undefined
                  }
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
                  {tokensContext ? (
                    <SwatchBook x="26" y="11" size={20} />
                  ) : design ? (
                    <Paintbrush x="26" y="11" size={20} />
                  ) : (
                    <CodeXml x="26" y="11" size={20} />
                  )}
                </svg>
                <h2>
                  {tokensContext
                    ? "Configure tokens com o agente"
                    : design
                      ? "Crie e edite no Canvas"
                      : browserOpen
                        ? "Revise o site em execução"
                        : node
                          ? "Do Figma para o projeto"
                          : "Explore o projeto"}
                </h2>
                <p>
                  {tokensContext ? (
                    <>
                      {agentName} analisa o repositório via ACP e sugere os vínculos dos tokens do Figma para{" "}
                      <strong>{ds?.name ?? "o Design System ativo"}</strong>. Para gravar no projeto, use{" "}
                      <strong>Configurar tokens no repositório (em Code)</strong>, que leva o pedido ao chat de Code.
                    </>
                  ) : design ? (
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
                          <span className="min-w-0 flex-1 truncate text-left">{item.title}</span>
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
              <div className="agent-tool">
                <LoaderCircle className="animate-spin" />
                <span role="status">{permissions.length
                  ? "Aguardando permissão"
                  : phase === "connecting"
                    ? "Conectando…"
                    : phase === "cancelling"
                      ? "Cancelando…"
                      : thinking
                        ? "Pensando…"
                        : "Em execução…"}</span>
                {startedAt != null && <Elapsed since={startedAt} />}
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
              <ContextPicker
                documents={documents}
                sets={workspace.componentSets}
                docId={docId}
                frame={frame}
                selection={node}
                disabled={locked || !visible}
                onSelect={(doc, id) => {
                  if (doc !== docId || id !== node?.id) onSelect(doc, id);
                  setAttach(true);
                }}
              />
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
                  disabled={!target || locked || pendingTaskKind === "design_diff"}
                  checked={attach && !!target}
                  onChange={(e) => setAttach(e.target.checked)}
                />
                Anexar
              </label>
            </div>
            {(!design || pendingTaskKind === "tokens_suggest") && pendingTaskKind !== "general" && pendingTaskKind !== "multi_pass" && (
              <div className="mb-1.5 flex items-center justify-between gap-2 rounded-md bg-selected px-2.5 py-1 text-[11px] text-accent">
                <span className="flex items-center gap-1.5 font-medium">
                  <SwatchBook size={13} aria-hidden="true" />
                  {pendingTaskKind === "design_diff" ? "Atualizar só alterações do baseline" : pendingTaskKind === "tokens_suggest"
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
                  {audit.totalNodes} {audit.totalNodes === 1 ? "camada" : "camadas"}
                </span>
                <span title="Instâncias mapeadas no Code Connect">
                  <Link2 />
                  {audit.mappedInstances}/{audit.totalInstances} {audit.totalInstances === 1 ? "mapeada" : "mapeadas"}
                </span>
                <span>{audit.boundTokensCount} {audit.boundTokensCount === 1 ? "token" : "tokens"}</span>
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
                  {ir.sections?.length ? "No envio, a IR é resumida: as repetições são descritas uma vez." : "A IR vai inteira no envio."} Desmarcar Anexar retira a seleção do pedido e mantém o
                  MCP configurado.
                </p>
                {onMappings && (
                  <button onClick={onMappings}>
                    <Link2 />
                    Abrir Code Connect
                  </button>
                )}
                <pre className="whitespace-pre-wrap">{ir.llmMarkdown}</pre>
              </div>
            )}
            {largeScreen && docId && (
              <div role="note" aria-label="Tela grande" className="mb-2 rounded-md border border-line bg-surface px-2.5 py-2 text-[11px] text-body">
                <p>
                  <strong>Esta tela é grande para um pedido só.</strong> O agente recebe a estrutura resumida
                  {mcp ? " e consulta as medidas por MCP." : ", sem todas as medidas."} Por seções, ele recebe mais detalhes de cada parte.
                </p>
                <select
                  aria-label="Implementar uma seção"
                  className="mt-1.5 min-h-7 w-full rounded-md border border-line bg-panel px-2 text-[11px]"
                  disabled={locked}
                  value=""
                  onChange={(e) => {
                    const section = largeScreen.find((item) => item.id === e.target.value);
                    if (!section) return;
                    onSelect(docId, section.id);
                    setAttach(true);
                    edit(`Implemente a seção “${section.name}” da tela “${ir?.frameName}” em React e TypeScript usando os componentes e tokens do Design System ativo. Preserve as seções que já existem na página e confira o resultado nas dimensões originais.`);
                  }}
                >
                  <option value="" disabled>Implementar uma seção…</option>
                  {largeScreen.map((section) => (
                    <option key={section.id} value={section.id}>{section.name} · {section.layers} camadas</option>
                  ))}
                </select>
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
            {!tokensContext && pendingTaskKind === "multi_pass" && (
              <div className="mb-1 flex items-center justify-between gap-2 text-[11px] text-muted">
                <span>{design ? "Estrutura → Conteúdo → Refinamento" : "Plano → Blocos → Verificação 1×"}</span>
                <button type="button" className="text-accent" onClick={() => setPendingTaskKind("general")}>Remover etapas</button>
              </div>
            )}
            <div className="agent-input">
              <textarea
                rows={2}
                aria-label="Pedido ao agente"
                ref={input}
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                placeholder={
                  tokensContext
                    ? "Descreva o ajuste de tokens no Canvas ou escolha uma sugestão…"
                    : design
                      ? "Descreva uma tela ou um ajuste na seleção…"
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
              <div className="agent-input-tools">
                <button className="agent-provider" title="Configurar agente" onClick={onOpenSettings} disabled={locked}>
                  <span className={session.connected ? "agent-dot online" : "agent-dot"} />
                  <span className="min-w-0 text-left">
                    <strong className="block truncate">{agentName}</strong>
                    {model && <small className="truncate" title={model}>{model}</small>}
                  </span>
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
                  title="Sugestões de pedido"
                  aria-pressed={presets}
                  onClick={() => setPresets(!presets)}
                >
                  <WandSparkles />
                </button>
                <div className="agent-connections">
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
                      DevTools
                    </span>
                  )}
                </div>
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
