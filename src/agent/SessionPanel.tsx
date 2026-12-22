import { useEffect, useState } from "react";
import { Check, ChevronDown, Cpu, Plug, RefreshCw, Settings2 } from "lucide-react";
import type { AcpHarnessConfig, AcpSessionInfo, AcpSetting, DevinInventory } from "../types";
import { api } from "../lib/tauri";
import { announcedMode, choiceName, contextWindow, launchOptions, modelName, modelOption, permissionModes } from "./session";

interface Props {
  session: AcpSessionInfo;
  config: AcpHarnessConfig;
}

export function SessionBar({ session, config, open, toggle }: Props & { open: boolean; toggle: () => void }) {
  const context = contextWindow(session);
  const requested = launchOptions(config).model;
  const label = session.connected
    ? modelName(session) ?? "Modelo não informado"
    : config.useMockAgent ? "Simulador local" : requested ? `Solicitado · ${requested}` : "Sessão ACP";
  return (
    <button className="session-bar" aria-expanded={open} onClick={toggle} title="Ver detalhes da sessão ACP">
      <Cpu />
      <span className="truncate">{label}</span>
      <span className="ml-auto shrink-0 text-muted">
        {context?.percent != null ? `Contexto ${context.percent}%` : "Detalhes"}
      </span>
      <ChevronDown className={open ? "rotate-180" : ""} />
    </button>
  );
}

const labels: Record<string, string> = {
  mode: "Modo do agente",
  model: "Modelo",
  speed: "Velocidade",
  thought_level: "Raciocínio",
  reasoning_effort: "Raciocínio",
  context_size: "Tamanho de contexto",
};

function OptionDetails({ option }: { option: AcpSetting }) {
  const [query, setQuery] = useState("");
  const current = option.choices.find((o) => o.value === option.current);
  const filtered = option.choices.filter((o) =>
    [o.name, o.value, o.group].join(" ").toLowerCase().includes(query.trim().toLowerCase()),
  );
  const label = Object.hasOwn(labels, option.id) ? labels[option.id] : option.name;
  return (
    <details>
      <summary>
        {label}
        <strong>{choiceName(option)}</strong>
      </summary>
      <div className="session-choices">
        <small>{option.id} · {option.current}</small>
        {current?.description && <p>{current.description}</p>}
        {current?.supportsImages != null && <p>{current.supportsImages ? "Aceita imagens" : "Sem suporte a imagens"}</p>}
        {option.choices.length > 8 && (
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            aria-label={`Buscar em ${label}`}
            placeholder={`Buscar entre ${option.choices.length} opções`}
          />
        )}
        {!!option.choices.length && !filtered.length && <p>Nenhuma opção encontrada.</p>}
        <ul className="figmify-scroll max-h-52 overflow-auto">
          {filtered.map((choice) => (
            <li key={choice.value}>
              <span>{choice.group && choice.group + " · "}{choice.name}</span>
              {choice.value === option.current && <Check aria-label="Atual" className="text-success" />}
              {choice.name !== choice.value && <small>{choice.value}</small>}
            </li>
          ))}
        </ul>
      </div>
    </details>
  );
}

function LocalResources({ sessionId }: { sessionId: string }) {
  const [inventory, setInventory] = useState<DevinInventory>();
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let active = true;
    // Defer until mounted so StrictMode doesn't start duplicate CLI processes.
    const timer = window.setTimeout(() => {
      void api.acpInventory(sessionId).then(
        (data) => { if (active) setInventory(data); },
        () => { if (active) setInventory({ skills: null, servers: null }); },
      );
    }, 100);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [sessionId, revision]);

  return (
    <section>
      <div className="flex items-center justify-between">
        <h3>Devin CLI local</h3>
        <button
          disabled={!inventory}
          onClick={() => { setInventory(undefined); setRevision(revision + 1); }}
          title="Atualizar recursos do Devin CLI"
        >
          <RefreshCw className={!inventory ? "animate-spin" : ""} /> Atualizar
        </button>
      </div>
      {!inventory ? <small role="status">Consultando skills e servidores MCP…</small> : (
        <>
          <small>Configuração local do projeto. O agente pode usar apenas parte desses recursos.</small>
          {inventory.servers ? (
            <details>
              <summary>Servidores MCP <strong>{inventory.servers.length}</strong></summary>
              <ul>
                {inventory.servers.map((s) => (
                  <li key={s.name}>
                    {s.name}
                    <small>{s.transport} · {s.enabled === null ? "Estado desconhecido" : s.enabled ? "Habilitado" : "Desativado"}</small>
                  </li>
                ))}
              </ul>
            </details>
          ) : <p>O CLI não retornou a lista de MCPs.</p>}
          {inventory.skills ? (
            <details>
              <summary>Skills locais <strong>{inventory.skills.length}</strong></summary>
              <ul>
                {inventory.skills.map((s) => (
                  <li key={s.provider + "/" + s.name}>
                    {s.name}
                    <small>{[s.provider, ...s.triggers].filter(Boolean).join(" · ")}</small>
                  </li>
                ))}
              </ul>
            </details>
          ) : <p>O CLI não retornou a lista de skills.</p>}
        </>
      )}
    </section>
  );
}

interface SessionProps extends Props {
  busy: boolean;
  connect: () => void;
  settings: () => void;
  projectSkills: string[] | null;
}

export function SessionPanel({ session, config, busy, connect, settings, projectSkills }: SessionProps) {
  const { connected, details, sessionId } = session;
  const { plugins, commands, options, capabilities, mcpTools } = details;
  const launch = launchOptions(config);
  const mock = connected ? session.isMock : config.useMockAgent;
  const context = contextWindow(session);
  const model = modelOption(session);
  const skills = commands?.filter((c) => c.category?.toLowerCase() === "skills");
  const mcp = connected ? session.mcpAttached : config.attachMcpServer;
  return (
    <div className="session-info">
      {!connected ? (
        <section>
          <p>Conecte para consultar o modelo e os recursos da sessão sem enviar um pedido.</p>
          <button className="primary mt-3" disabled={busy} onClick={connect}><Plug /> Conectar agente</button>
        </section>
      ) : (
        <>
          <section>
            <small>{session.agentName} {session.agentVersion} · ACP v{session.protocolVersion}</small>
            <h3 className="session-model">{modelName(session) ?? "Modelo não informado"}</h3>
            {model && <small>{model.current}</small>}
            <div className="session-line mt-4">
              Janela de contexto
              <strong>{context?.percent != null && context.percent + "%"}</strong>
            </div>
            {context?.percent != null && (
              <meter aria-label="Ocupação da janela de contexto" min={0} max={100} value={context.percent} />
            )}
            <small>{mock ? "O simulador não usa tokens." : context?.label ?? "O agente ainda não informou o tamanho nem o uso."}</small>
          </section>
          <section>
            <h3>Opções da sessão</h3>
            {options.length ? (
              <>
                <small>Valores atuais e alternativas anunciadas pelo agente.</small>
                {options.map((o) => <OptionDetails key={o.id} option={o} />)}
              </>
            ) : <small>Nenhuma opção anunciada pelo agente.</small>}
          </section>
          <section>
            <h3>Recursos da sessão</h3>
            {skills && skills.length > 0 && (
              <details>
                <summary>Skills por comando <strong>{skills.length}</strong></summary>
                <ul>{skills.map((c) => <li key={c.name}>/{c.name}</li>)}</ul>
              </details>
            )}
            {plugins && (
              <details>
                <summary>Plugins ativos <strong>{plugins.length}</strong></summary>
                <ul>{plugins.map((p) => (
                  <li key={p.name}>{p.name} {p.version}
                    {!!p.skills.length && <small>{p.skills.join(", ")}</small>}
                  </li>
                ))}</ul>
              </details>
            )}
            {commands ? (
              <details>
                <summary>Todos os comandos <strong>{commands.length}</strong></summary>
                <ul>{commands.map((c) => <li key={c.name}>/{c.name}<small>{c.category}</small></li>)}</ul>
              </details>
            ) : <small>Lista de comandos indisponível.</small>}
            <details>
              <summary>Capacidades ACP <strong>{capabilities.length}</strong></summary>
              <ul>{capabilities.map((c) => <li key={c}>{c}</li>)}</ul>
            </details>
          </section>
          {launch.devin && !launch.cloud && !mock && sessionId && (
            <LocalResources key={sessionId} sessionId={sessionId} />
          )}
        </>
      )}
      <section>
        <h3>Figmify</h3>
        <div className="session-line">MCP integrado <strong>
          {!mcp ? "Desativado" : !connected ? "Configurado" : session.mcpLive ? "Ponte ao vivo" : "Só leitura"}
        </strong></div>
        {session.devtoolsAttached && (
          <div className="session-line">Chrome DevTools MCP <strong>Enviado à sessão</strong></div>
        )}
        {mcp && connected && (
          <details>
            <summary>Ferramentas oferecidas <strong>{mcpTools.length}</strong></summary>
            <small>Servidor MCP integrado</small>
            {session.mcpLive && <small>Edição disponível apenas no chat de Canvas & IR.</small>}
            <ul>{mcpTools.map((t) => <li key={t}>{t}</li>)}</ul>
          </details>
        )}
        {projectSkills ? (
          <details>
            <summary>Skills do projeto habilitadas <strong>{projectSkills.length}</strong></summary>
            <small>O Figmify inclui as verificações relevantes ao anexar uma seleção.</small>
            <ul>{projectSkills.map((title) => <li key={title}>{title}</li>)}</ul>
          </details>
        ) : <small>Skills do projeto indisponíveis. Confira a aba Skills.</small>}
      </section>
      <section>
        <div className="flex items-center justify-between">
          <h3>Conexão</h3>
          <button onClick={settings} disabled={busy}><Settings2 /> Configurar</button>
        </div>
        <small>{mock ? "Simulador local" : config.binary}</small>
        {launch.devin && <div className="session-line">Devin <strong>{launch.cloud ? "Cloud" : "Local"}</strong></div>}
        {launch.model && <div className="session-line">Modelo solicitado <strong>{launch.model}</strong></div>}
        {launch.agentType && <div className="session-line">Tipo solicitado <strong>{launch.agentType}</strong></div>}
        {launch.process && <div className="session-line">Processo <strong>{launch.process}</strong></div>}
        {launch.permission && <div className="session-line">Permissão solicitada <strong>{permissionModes[launch.permission].label}</strong></div>}
        {launch.permission && connected && (
          <div className="session-line">Modo anunciado <strong>{announcedMode(session) ?? "Não informado"}</strong></div>
        )}
        {launch.permission === "manual" && (
          <small>O Figmify pede confirmação para gravações via ACP mesmo se o Devin anunciar Code.</small>
        )}
        {launch.sandbox && <div className="session-line">Sandbox <strong>Solicitado</strong></div>}
        {launch.fallback && <div className="session-line">Modelo alternativo <strong>{launch.fallback}</strong></div>}
        {sessionId && <><small className="mt-3">{session.cwd}</small><small>ID da sessão · {sessionId}</small></>}
      </section>
    </div>
  );
}
