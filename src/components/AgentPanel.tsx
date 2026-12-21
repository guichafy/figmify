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
import { SessionBar, SessionPanel } from "../agent/SessionPanel";
import { AgentPreview } from "../agent/AgentPreview";
import { responseText, type Turn } from "../agent/turn";
import type { AgentController } from "../agent/useAgent";
import { api } from "../lib/tauri";
import type {
  AgentMode,
  DesignIRDocument,
  FigNode,
  PermissionOption,
  ProjectSkill,
  VisualIssue,
  WorkspaceSnapshot,
} from "../types";
import "../agent/agent.css";

interface Props {
  workspace: WorkspaceSnapshot;
  agent: AgentController;
  docId: string | null;
  frame: FigNode | null;
  selection: FigNode | null;
  frameIr: DesignIRDocument | null;
  prefill: string | null;
  onClearPrefill: () => void;
  onSelect: (docId: string, frameId: string) => void;
  onOpenSettings: () => void;
  onSelectRepo: () => void;
  onOpenFig: () => void;
  onCanvas: () => void;
  onSave: () => void;
  onCopy: () => void;
  onUndo: () => void;
  onRedo: () => void;
  notify: (message: string) => void;
}

function PermissionActions({ options, respond }: {
  options: PermissionOption[];
  respond: (optionId: string | null) => Promise<void>;
}) {
  const [pending, setPending] = useState(false);
  const once = options.filter((o) => o.kind.endsWith("_once"));
  const other = options.filter((o) => !o.kind.endsWith("_once"));
  const choose = async (id: string | null) => {
    if (pending) return;
    setPending(true);
    try {
      await respond(id);
    } finally {
      setPending(false);
    }
  };
  const action = (option: PermissionOption) => (
    <button
      key={option.optionId}
      disabled={pending}
      data-permission={option.kind}
      className={option.kind === "allow_once" ? "primary" : "text-left"}
      onClick={() => void choose(option.optionId)}
    >
      {option.kind === "allow_once" && /^allow( once)?$/i.test(option.name)
        ? "Permitir uma vez"
        : option.kind === "reject_once" && /^(reject|deny)( once)?$/i.test(option.name)
          ? "Recusar"
          : option.name}
    </button>
  );

  return (
    <div className="mt-2 flex flex-wrap gap-1">
      {once.map(action)}
      {!options.some((o) => o.kind === "reject_once") && (
        <button disabled={pending} onClick={() => void choose(null)}>Recusar</button>
      )}
      {other.length > 0 && (
        <details className="w-full text-body">
          <summary className="py-1 text-xs">Outras opções de permissão</summary>
          <div className="flex flex-col items-start gap-1">{other.map(action)}</div>
        </details>
      )}
    </div>
  );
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

const review: Record<VisualIssue, string> = {
  layout: "Revise alinhamento, dimensões e espaçamentos do layout",
  typography: "Revise a família, o peso, o tamanho e as quebras de linha dos textos",
  color: "Confira as cores, opacidades e vínculos com os tokens do tema",
};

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
  onOpenFig,
  onCanvas,
  onSave,
  onCopy,
  onUndo,
  onRedo,
  notify,
}: Props) {
  const { turns, session, permissions, logs, phase, busy } = agent;
  const { acpConfig: config, documents, targetRepoPath } = workspace;
  const ds = workspace.designSystems.find((d) => d.id === workspace.activeDesignSystemId);
  const mock = session.connected ? session.isMock : config.useMockAgent;
  const binary = config.binary.split(/[\\/]/).pop();
  const agentName = mock
    ? "Simulador ACP"
    : binary === "devin"
      ? "Devin"
      : session.agentName || binary || "ACP";
  const mcp = session.connected ? session.mcpAttached : config.attachMcpServer;
  const [mode, setMode] = useState<AgentMode>("code");
  const design = mode === "design";
  const choices = design ? designSuggestions : suggestions;
  const history = docId ? workspace.history?.[docId] : undefined;
  const needsMcp = design && (!mcp || (session.connected && !session.mcpLive));
  const [drafts, setDrafts] = useState({ code: "", design: "" });
  const draft = drafts[mode];
  const setDraft = (text: string, which = mode) => setDrafts((prev) => ({ ...prev, [which]: text }));
  const [attach, setAttach] = useState(true);
  const [tab, setTab] = useState<"chat" | "skills" | "logs" | "session">("chat");
  const [skills, setSkills] = useState<ProjectSkill[]>([]);
  const [skillsError, setSkillsError] = useState("");
  const [childIr, setChildIr] = useState<DesignIRDocument | null>(null);
  const [presets, setPresets] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const stream = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const node = selection ?? frame;
  const doc = documents.find((d) => d.id === docId);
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
    if (local && docId && node)
      void api
        .getFrameIr(docId, node.id)
        .then((ir) => {
          if (active) setChildIr(ir);
        })
        .catch((e) => notify(String(e)));
    return () => {
      active = false;
    };
  }, [node, docId, local, workspace.codeConnect, notify]);

  useEffect(() => {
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
  }, [last?.result, tab, targetRepoPath, workspace.activeDesignSystemId]);

  useEffect(() => {
    if (follow.current && stream.current) stream.current.scrollTop = stream.current.scrollHeight;
  }, [turns, tab, permissions]);

  function edit(text: string, which = mode) {
    setMode(which);
    setTab("chat");
    setPresets(false);
    setContext(false);
    setDraft(text, which);
    requestAnimationFrame(() => input.current?.focus());
  }
  useEffect(() => {
    if (prefill) {
      setAttach(true);
      edit(prefill, "code");
      onClearPrefill();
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

  async function report(issue: VisualIssue) {
    try {
      setSkills(await api.reportVisualIssue(issue));
      setAttach(true);
      edit(
        `${review[issue]} em “${node?.name}” conforme o Figma. Corrija a implementação e capture outra prévia. `,
        "code",
      );
      notify("Revisão registrada nas skills. Complete o pedido antes de enviar.");
    } catch (e) {
      notify(String(e));
    }
  }

  function send() {
    if (!draft.trim() || busy || needsMcp) return;
    follow.current = true;
    setPresets(false);
    setContext(false);
    void agent.send(mode, draft.trim(), attach ? target : null, mock);
    setDraft("");
  }

  const frameKey = (doc: string, node: string) => JSON.stringify([doc, node]);
  return (
    <section className="agent-root" aria-label="Modo Agent">
      <section className="agent-chat" aria-label="Conversa com o agente">
        <div className="agent-bar">
          <button title="Configurar agente" onClick={onOpenSettings} disabled={busy}>
            <span className={session.connected ? "agent-dot online" : "agent-dot"} />
            <strong className="max-w-28 truncate">{agentName}</strong>
            <Settings2 />
          </button>
          <button
            className="ml-auto"
            title={session.connected ? "Desconectar agente" : "Conectar agente"}
            disabled={busy}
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
          <div className="ff-scroll flex-1 overflow-auto p-5">
            <div className="mb-3 flex items-center justify-between">
              <h2>{tab === "skills" ? "Skills do projeto" : tab === "session" ? "Sessão ACP" : "Eventos ACP"}</h2>
              <button onClick={() => setTab("chat")} title="Voltar à conversa">
                <X />
              </button>
            </div>
            {tab === "session" ? (
              <SessionPanel
                session={session}
                config={config}
                busy={busy}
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
                          disabled={busy}
                          onChange={() => updateSkills(api.setSkillEnabled(skill.id, !skill.enabled))}
                        />
                        {skill.title}
                      </label>
                      <button
                        title={"Excluir " + skill.title}
                        disabled={busy}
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
            <div className="agent-mode" role="group" aria-label="Modo de trabalho">
              <button aria-pressed={!design} disabled={busy} onClick={() => setMode("code")}>
                <CodeXml />
                Design para código
              </button>
              <button aria-pressed={design} disabled={busy} onClick={() => setMode("design")}>
                <Paintbrush />
                Criar no Figma
              </button>
            </div>
            <div
              ref={stream}
              className="agent-stream ff-scroll"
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
                      if (!busy) edit(text, turn.mode);
                    }}
                  />
                ))
              ) : (
                <div className="agent-welcome">
                  <svg className="agent-mark" viewBox="0 0 68 56" fill="none" aria-hidden="true">
                    <g stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
                      <path d="M4 12h47v34H4z" strokeDasharray="3 3" opacity=".5" />
                      <rect x="14" y="5" width="44" height="33" fill="var(--color-selected)" />
                      <path
                        d="M11 2h6v6h-6zm44 0h6v6h-6zM11 35h6v6h-6z"
                        fill="var(--color-panel)"
                      />
                      <path d="m49 30 17 9-7 2 4 8-4 2-4-8-5 5z" fill="currentColor" />
                    </g>
                    {design ? <Paintbrush x="26" y="11" size={20} /> : <CodeXml x="26" y="11" size={20} />}
                  </svg>
                  <h2>{design ? "O que vamos desenhar?" : "O que vamos construir?"}</h2>
                  <p>
                    {design
                      ? mock
                        ? "O simulador monta um rascunho editável com o tema ativo. Depois, abra no Canvas ou implemente em código."
                        : "Crie um frame editável no Canvas local. Revise o resultado e copie para o Figma ou gere o código."
                      : mock
                        ? "Teste o fluxo com a seleção do Figma. O simulador gera uma demonstração local."
                        : "O agente usa a seleção do Figma e as regras do Design System para gerar o código."}
                  </p>
                  {!presets && (
                    <div className="agent-suggestions">
                      {choices.map(([Icon, name, text]) => (
                        <button key={name} onClick={() => edit(text)}>
                          <Icon />
                          {name}
                          <ArrowUpRight />
                        </button>
                      ))}
                    </div>
                  )}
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
              <div role="alert" className="agent-permissions ff-scroll space-y-4">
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
                      options={p.options}
                      respond={(optionId) => agent.respond(p.request_id, optionId)}
                    />
                  </section>
                ))}
              </div>
            )}
            <div className="agent-compose">
              {presets && (
                <div className="agent-suggestions">
                  {choices.map(([Icon, name, text]) => (
                    <button key={name} onClick={() => edit(text)}>
                      <Icon />
                      {name}
                      <ArrowUpRight />
                    </button>
                  ))}
                </div>
              )}
              <div className="agent-context">
                <Frame />
                <select
                  aria-label="Seleção enviada ao agente"
                  disabled={busy}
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
                    disabled={!target || busy}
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
                <div className="agent-inspect ff-scroll">
                  <strong>Contexto da seleção</strong>
                  <p>
                    {ds?.name} · {ds?.styling} · {ds?.primitives}
                  </p>
                  <p>
                    {ir.audit.unmappedInstances} sem vínculo · {ir.audit.hardcodedValuesCount} valores fixos
                  </p>
                  <p className="text-muted">
                    A IR pode ser resumida no envio. Desmarcar Anexar retira a seleção do pedido e mantém o
                    MCP configurado.
                  </p>
                  <pre className="whitespace-pre-wrap">{ir.llmMarkdown.slice(0, 16000)}</pre>
                </div>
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
                    design ? "Descreva o frame que deseja criar…" : "Descreva a tela ou peça um ajuste…"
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
                    title="Servidor de contexto do Camadigo"
                    className={mcp ? "text-accent" : "text-muted"}
                  >
                    MCP{" "}
                    {mcp
                      ? session.connected && !session.mcpLive
                        ? "só leitura"
                        : session.connected ? "conectado" : "configurado"
                      : "desativado"}
                  </span>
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
                      disabled={!draft.trim() || needsMcp}
                      aria-label="Enviar pedido"
                      title="Enviar · Enter"
                    >
                      <ArrowUp />
                    </button>
                  )}
                </div>
              </div>
              <button
                className="agent-project"
                onClick={onSelectRepo}
                disabled={busy}
                title={targetRepoPath ?? "Escolher repositório"}
              >
                <FolderGit2 />
                <span className="truncate">
                  {targetRepoPath?.split(/[\\/]/).filter(Boolean).pop() || "Escolher repositório"}
                </span>
                <span className="truncate">· {ds?.name}</span>
              </button>
            </div>
          </>
        )}
      </section>
      <div className="agent-workspace">
        {design && (
          <div className="agent-bar">
            <button onClick={onCanvas}>
              <Layers />
              Canvas
            </button>
            <button
              onClick={onUndo}
              disabled={busy || !history?.canUndo}
              title={history?.undoLabel || undefined}
            >
              Desfazer
            </button>
            <button
              onClick={onRedo}
              disabled={busy || !history?.canRedo}
              title={history?.redoLabel || undefined}
            >
              Refazer
            </button>
            <button className="ml-auto" onClick={onCopy} disabled={busy || !node}>
              Copiar para Figma
            </button>
            <button onClick={onSave} disabled={busy || !doc}>
              Salvar .fig
            </button>
            <button
              disabled={busy || !node}
              className="primary"
              onClick={() => {
                setAttach(true);
                edit(suggestions[0][2], "code");
              }}
            >
              <CodeXml />
              Implementar
            </button>
          </div>
        )}
        <AgentPreview
          design={design}
          key={frameKey(docId ?? "", node?.id ?? "")}
          node={node}
          images={doc?.images}
          target={attach ? target : null}
          turns={turns}
          busy={busy}
          onIssue={report}
          onOpenFig={onOpenFig}
          onCanvas={onCanvas}
          notify={notify}
        />
      </div>
    </section>
  );
}
