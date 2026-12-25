import { useState } from "react";
import { Globe2, Plug, RefreshCw } from "lucide-react";
import { isDevinCloud, isDevinSandbox, supportsLocalInventory } from "../agent/providers";
import { plainError } from "../agent/runProject";
import type { AgentController } from "../agent/useAgent";
import { api } from "../lib/tauri";
import type { AcpHarnessConfig, AgentInventory, ComponentCatalog, DetectedShadcnConfig, ShadcnRegistry } from "../types";

const shadcnPackage = "shadcn@4.24.1";
const field = "min-w-0 rounded-lg border border-line bg-workspace px-3 py-2 text-xs text-ink";
const button = "inline-flex items-center justify-center gap-1.5 rounded-lg border border-line bg-panel px-3 py-2 text-xs font-medium text-body hover:border-accent disabled:opacity-50";
const primary = "rounded-lg bg-action px-3 py-2 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50";

interface Props {
  project: DetectedShadcnConfig | null;
  hasRepo: boolean;
  config: AcpHarnessConfig;
  agent: AgentController;
  busy: boolean;
  onDraft: (text: string) => void;
  onUpdate: (project: DetectedShadcnConfig | null, catalog?: ComponentCatalog) => void;
}

export function ShadcnRegistries({ project, hasRepo, config, agent, busy, onDraft, onUpdate }: Props) {
  const [directory, setDirectory] = useState<ShadcnRegistry[]>([]);
  const [filter, setFilter] = useState("");
  const [selected, select] = useState("@shadcn");
  const [query, setQuery] = useState("");
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("");
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [inventory, setInventory] = useState<{ id: string; data: AgentInventory }>();
  const { session } = agent;
  const resources = inventory && inventory.id === session.sessionId ? inventory.data : null;
  const server = resources?.servers?.find((entry) => entry.name.toLowerCase() === "shadcn");
  const skill = resources?.skills?.some((entry) => entry.name.toLowerCase() === "shadcn");
  const local = !config.useMockAgent && !isDevinCloud(config) && !isDevinSandbox(config);
  const disabled = busy || !!pending || !hasRepo;
  const sources = [
    { name: "@shadcn", source: "Oficial", description: "Componentes, blocos e exemplos do shadcn/ui." },
    ...(project?.registries ?? []).filter((n) => n !== "@shadcn").map((n) => ({
      name: n, source: "Projeto", description: "Origem definida em components.json. O CLI do shadcn lê a configuração local.",
    })),
    ...directory.filter((entry) => !project?.registries.includes(entry.name)).map((entry) => ({
      ...entry, source: "Comunidade",
    })),
  ];
  const active = sources.find((entry) => entry.name === selected) ?? sources[0];
  const matches = sources.filter((s) =>
    [s.name, s.description, s.source].join(" ").toLowerCase().includes(filter.trim().toLowerCase())
  );
  const item = query.trim();
  const itemId = active.name + "/" + item;

  async function run(action: string, task: () => Promise<void>) {
    setPending(action);
    setError("");
    setStatus("");
    try {
      await task();
    } catch (err) {
      setError(plainError(err));
    } finally {
      setPending("");
    }
  }

  return (
    <div className="flex min-h-0 flex-1 text-xs text-body">
      <aside className="flex w-60 shrink-0 flex-col gap-3 border-r border-line bg-panel p-3">
        <input type="search" className={field} aria-label="Filtrar registries" placeholder="Filtrar registries…"
          value={filter} onChange={(e) => setFilter(e.target.value)} />
        <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto" role="group" aria-label="Origens de componentes">
          {matches.map((source) => (
            <button key={source.name} aria-pressed={source.name === active.name}
              onClick={() => select(source.name)}
              className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 hover:bg-hover aria-pressed:bg-selected aria-pressed:text-accent">
              <span className="truncate font-mono">{source.name}</span>
              <span className="text-[10px] text-muted">{source.source}</span>
            </button>
          ))}
          {!matches.length && <p className="p-2 text-muted">Nenhuma origem encontrada.</p>}
        </div>
        <button className={button} disabled={!!pending} onClick={() => void run("directory", async () => {
          const listings = await api.listShadcnRegistries();
          setDirectory(listings);
          setStatus("Origens no diretório do shadcn · " + listings.length);
        })}>
          <Globe2 className="size-3.5" />
          {pending === "directory" ? "Consultando…" : directory.length ? "Atualizar diretório" : "Consultar diretório"}
        </button>
        <p className="text-[11px] leading-relaxed text-muted">Consulta ui.shadcn.com. As origens públicas funcionam pelo nome, sem cadastro.</p>
      </aside>

      <div className="figmify-scroll min-w-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex max-w-3xl flex-col gap-5 p-5 leading-relaxed">
          {(error || status) && (
            <p role={error ? "alert" : "status"}
              className={"sticky top-0 z-10 rounded-lg border border-line bg-panel px-3 py-2 " + (error ? "text-danger" : "text-success")}>
              {error || status}
            </p>
          )}
          <section className="space-y-3">
            <h2 className="break-all font-mono text-base font-semibold text-ink">{active.name}</h2>
            <p className="break-words">{active.description}</p>
            <input className={field + " w-full"} aria-label="Componente ou descrição" placeholder="Ex. login ou formulário de acesso"
              maxLength={200} value={query} onChange={(e) => setQuery(e.target.value)} />
            <div className="flex flex-wrap gap-2">
              <button className={primary} disabled={disabled} onClick={() => onDraft(
                "Consulte o registry " + active.name + (item ? " e pesquise por " + JSON.stringify(item) : " e liste os itens disponíveis") +
                ". Mostre os identificadores completos, exemplos e dependências das melhores opções. Somente consulta, sem instalar ou editar arquivos."
              )}>Preparar busca no chat</button>
              <button className={button} disabled={disabled || !/^[a-zA-Z0-9][a-zA-Z0-9._-]*$/.test(item)}
                onClick={() => onDraft(
                  "Revise " + itemId + " no registry de origem. Verifique exemplos, código, dependências e conflitos com os componentes locais. " +
                  "Prepare o comando de instalação e uma prévia das mudanças com --dry-run. Aguarde minha aprovação antes de instalar ou sobrescrever arquivos."
                )}>Revisar item pelo nome</button>
            </div>
            <p className="text-muted">Revise o rascunho antes de enviar. Confira o código de terceiros antes de instalar.</p>
          </section>

          <section className="space-y-3 border-t border-line pt-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-semibold text-ink">MCP do shadcn</h2>
              {session.shadcnAttached ? (
                <button className={button} disabled={disabled} onClick={agent.toggleConnection}>Desconectar agente</button>
              ) : (
                <button className={button} disabled={disabled || !local} onClick={() => void agent.connectShadcn(shadcnPackage)}>
                  <Plug className="size-3.5" />{session.connected ? "Reconectar com shadcn" : "Conectar com shadcn"}
                </button>
              )}
            </div>
            {!hasRepo ? <p>Selecione o repositório do projeto.</p> : !local ? (
              <p>Disponível com um agente local, fora do simulador e dos modos cloud e sandbox do Devin.</p>
            ) : session.shadcnAttached ? (
              <p role="status" className="text-success">MCP shadcn enviado à sessão de Code. A disponibilidade depende do agente.</p>
            ) : (
              <p>Ao conectar, você autoriza o npx a baixar e executar <code>{shadcnPackage}</code> nesta sessão de Code.
                {" "}Se o agente já oferece o MCP shadcn, use a conexão existente.
                {session.connected && " Reconectar inicia uma nova sessão e mantém o chat visível."}</p>
            )}
            {session.connected && session.sessionId && supportsLocalInventory(config) && (
              <div className="flex flex-wrap items-center gap-2">
                <button className={button} disabled={disabled} onClick={() => void run("inventory", async () => {
                  const id = session.sessionId;
                  if (id) setInventory({ id, data: await api.acpInventory(id) });
                })}>Verificar recursos locais</button>
                {resources && (
                  <p role="status">
                    Skill shadcn {skill ? "encontrada" : resources.skills ? "não listada" : "sem informação"}
                    {" · "}MCP local {server ? server.enabled === false ? "desativado" : "configurado" : resources.servers ? "não listado" : "sem informação"}
                  </p>
                )}
              </div>
            )}
            <button className={button} disabled={disabled} onClick={() => onDraft(
              "Verifique se a skill oficial shadcn já está disponível neste projeto. Se faltar, revise a origem shadcn/ui e proponha a instalação local com npx skills add shadcn/ui. Aguarde minha confirmação antes de instalar. Não altere configurações globais."
            )}>Preparar configuração da skill</button>
          </section>

          <section className="space-y-3 border-t border-line pt-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-semibold text-ink">Projeto</h2>
              <button className={button} disabled={disabled} onClick={() => void run("refresh", async () => {
                const snapshot = await api.refreshShadcnProject();
                onUpdate(snapshot.detectedShadcn, snapshot.componentCatalog);
                setStatus("Configuração e catálogo local atualizados.");
              })}><RefreshCw className="size-3.5" />Atualizar projeto</button>
            </div>
            {project ? (
              <>
                <p className="break-all font-mono">{[project.uiAlias, project.style, project.base, project.iconLibrary, project.tailwindCss].filter(Boolean).join(" · ")}</p>
                <details>
                  <summary className="cursor-pointer font-medium text-accent">Cadastrar registry em components.json</summary>
                  <form className="mt-3 grid gap-2" onSubmit={(event) => {
                    event.preventDefault();
                    void run("save", async () => {
                      const next = await api.addShadcnRegistry(name.trim(), template.trim());
                      onUpdate(next);
                      select(name.trim());
                      setFilter(""); setName(""); setTemplate("");
                      setStatus("Origem cadastrada. Reconecte se o agente ainda usar a configuração anterior.");
                    });
                  }}>
                    <p>Use um endereço HTTPS público com <code>{"{name}"}</code>. Para autenticação, configure a origem diretamente no projeto.</p>
                    <input className={field} aria-label="Nome do registry" placeholder="@equipe" required
                      value={name} onChange={(e) => setName(e.target.value)} />
                    <input className={field} aria-label="Modelo de URL do registry" placeholder="https://exemplo.com/r/{name}.json" required
                      value={template} onChange={(e) => setTemplate(e.target.value)} />
                    <button className={button} disabled={disabled}>Salvar em components.json</button>
                  </form>
                </details>
              </>
            ) : (
              <>
                <p>Não foi possível detectar um components.json válido na raiz do projeto.</p>
                <button className={button} disabled={disabled} onClick={() => onDraft(
                  "Verifique se o projeto já usa shadcn/ui, inclusive em subpastas. Revise o framework, Tailwind, aliases e a base do perfil. Proponha a inicialização com shadcn init se necessário e aguarde minha autorização antes de alterar arquivos."
                )}>Preparar inicialização</button>
              </>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
