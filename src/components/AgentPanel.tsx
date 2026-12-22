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
  FileCheck2,
  FolderGit2,
  Frame,
  ScanEye,
  Layers,
  Link2,
  LoaderCircle,
  Paintbrush,
  Plug,
  Settings2,
  ShieldAlert,
  Square,
  Terminal,
  Trash2,
  Unplug,
  WandSparkles,
  X,
} from "lucide-react";
import { PermissionActions } from "../agent/PermissionActions";
import { permissionModes, permissionSettings } from "../agent/session";
import { SessionBar, SessionPanel } from "../agent/SessionPanel";
import { responseText, type Turn } from "../agent/turn";
import type { AgentController } from "../agent/useAgent";
import { api } from "../lib/tauri";
import type { DesignIRDocument, FigNode, ProjectSkill, WorkspaceSnapshot } from "../types";
import "../agent/agent.css";
import { makeReference, selectionSize, visualChange } from "../agent/visualReview";

interface Props {
  workspace: WorkspaceSnapshot;
  agent: AgentController;
  docId: string | null;
  frame: FigNode | null;
  selection: FigNode | null;
  frameIr: DesignIRDocument | null;
  prefill?: string | null;
  onClearPrefill?: () => void;
  onSelect: (docId: string, frameId: string) => void;
  onOpenSettings: () => void;
  onSelectRepo: () => void;
  onImplement?: () => void;
  onMappings?: () => void;
  onBrowse?: () => void;
  onAttach?: (value: boolean) => void;
  busyElsewhere: boolean;
  browserOpen?: boolean;
  visible: boolean;
  notify: (message: string) => void;
}

const suggestions = [
  [
    CodeXml,
    "Implementar tela",
    "Implemente a seleção em React e TypeScript usando os componentes e tokens do Design System ativo. Confira o resultado nas dimensões originais e mostre a prévia.",
  ],
  [
    Link2,
    "Revisar mapeamentos",
    "Audite Code Connect e tokens da seleção. Liste lacunas, procure equivalentes no projeto e sugira os mapeamentos sem editar arquivos.",
  ],
  [
    Box,
    "Criar componente e story",
    "Crie um componente reutilizável a partir da seleção e uma story com as variações do Design System. Valide a renderização e mostre a prévia.",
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

function TurnMessage({ turn, name, edit }: { turn: Turn; name: string; edit: (text: string) => void }) {
  const { result, error } = turn;
  const text = responseText(turn.response);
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
      {text && <p>{text}</p>}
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
  docId,
  frame,
  selection,
  frameIr,
  prefill,
  onClearPrefill,
  onSelect,
  onOpenSettings,
  onSelectRepo,
  onImplement,
  onMappings,
  onBrowse,
  onAttach,
  busyElsewhere,
  browserOpen,
  visible,
  notify,
}: Props) {
  const { mode, turns, session, permissions, logs, phase, busy } = agent;
  const locked = busy || busyElsewhere;
  const { acpConfig: config, documents, targetRepoPath } = workspace;
  const ds = workspace.designSystems.find((d) => d.id === workspace.activeDesignSystemId);
  const mock = session.connected ? session.isMock : config.useMockAgent;
  const binary = config.binary.split(/[\\/]/).pop();
  const permission = permissionSettings(config).permissionMode;
  const agentName = mock
    ? "Simulador ACP"
    : binary === "devin"
      ? "Devin"
      : session.agentName || binary || "ACP";
  const mcp = session.connected ? session.mcpAttached : config.attachMcpServer;
  const design = mode === "design";
  const needsMcp = design && (!mcp || (session.connected && !session.mcpLive));
  const [draft, setDraft] = useState("");
  const [attach, updateAttach] = useState(true);
  function setAttach(value: boolean) {
    updateAttach(value);
    onAttach?.(value);
  }
  const [tab, setTab] = useState<"chat" | "skills" | "logs" | "session">("chat");
  const [skills, setSkills] = useState<ProjectSkill[]>([]);
  const [skillsError, setSkillsError] = useState("");
  const [childIr, setChildIr] = useState<DesignIRDocument | null>(null);
  const [presets, setPresets] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const stream = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const node = selection ?? frame;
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
    if (visible && local && docId && node)
      void api
        .getFrameIr(docId, node.id)
        .then((ir) => {
          if (active) setChildIr(ir);
        })
        .catch((e) => notify(String(e)));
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

  function edit(text: string) {
    setTab("chat");
    setPresets(false);
    setContext(false);
    setDraft(text);
    requestAnimationFrame(() => {
      input.current?.focus();
      if (input.current && input.current.scrollHeight > input.current.clientHeight)
        input.current.setSelectionRange(0, 0);
    });
  }
  useEffect(() => {
    if (prefill) {
      setAttach(true);
      edit(prefill);
      onClearPrefill?.();
    }
  }, [prefill, onClearPrefill]);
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

  function send() {
    if (!draft.trim() || locked || needsMcp) return;
    let reference;
    if (!design && browserOpen && attach && docId && node && selectionSize(node)) {
      try {
        reference = makeReference(docId, node, documents.find((doc) => doc.id === docId)?.images);
      } catch (error) {
        notify(String(error));
        return;
      }
    }
    follow.current = true;
    setPresets(false);
    setContext(false);
    void agent.send(draft.trim(), attach ? target : null, mock, reference);
    setDraft("");
  }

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
      {choices.map(([Icon, name, text]) => (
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
      {onBrowse && (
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
            <span className={permission === "bypass" ? "text-warning font-semibold" : "text-muted"}
              title={permissionModes[permission].description}>
              {permissionModes[permission].label}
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
      </div>
      <SessionBar
        session={session}
        config={config}
        open={tab === "session"}
        toggle={() => setTab(tab === "session" ? "chat" : "session")}
      />
      {tab !== "chat" ? (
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
              projectSkills={skillsError ? null : skills.filter((s) => s.enabled).map((s) => s.title)}
            />
          ) : tab === "skills" ? (
            <>
              <p className="mb-5 text-muted">
                {ds?.name} · {targetRepoPath?.split("/").pop()}
              </p>
              <p>
                Execuções reais com ferramentas ou arquivos e sem falhas reforçam verificações da
                auditoria. Revisões feitas em Comparar ficam salvas de imediato.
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
                  {design ? <Paintbrush x="26" y="11" size={20} /> : <CodeXml x="26" y="11" size={20} />}
                </svg>
                <h2>
                  {design
                    ? "Crie e edite no Canvas"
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
                  ) : mock ? (
                    "O simulador gera uma prévia de exemplo. Para inspecionar o site com DevTools, conecte um agente local."
                  ) : browserOpen ? (
                    "Peça ao agente para conferir o layout, o console e as requisições na página aberta."
                  ) : !node ? (
                    "Consulte os arquivos do repositório ou abra o site para revisar a implementação."
                  ) : (
                    <>
                      Use os componentes de {ds?.name ?? "seu Design System"} e os vínculos do Code
                      Connect para implementar a seleção.
                    </>
                  )}
                </p>
                {!presets && quickActions}
              </div>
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
                    disabled={!draft.trim() || needsMcp || locked}
                    aria-label="Enviar pedido"
                    title="Enviar · Enter"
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
    </section>
  );
}
