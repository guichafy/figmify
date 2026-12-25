import { useEffect, useState } from "react";
import { Globe2, RefreshCw, Search } from "lucide-react";
import { plainError } from "../agent/runProject";
import { api } from "../lib/tauri";
import type { ComponentCatalog, DetectedShadcnConfig, PendingInstall, ShadcnAddPlan, ShadcnItem, ShadcnProject, ShadcnRegistry } from "../types";

export const field = "min-w-0 rounded-lg border border-line bg-workspace px-3 py-2 text-xs text-ink";
export const button = "inline-flex items-center justify-center gap-1.5 rounded-lg border border-line bg-panel px-3 py-2 text-xs font-medium text-body hover:border-accent disabled:opacity-50";
export const primary = "inline-flex items-center justify-center gap-1.5 rounded-lg bg-action px-3 py-2 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50";

const actions = { create: "Criar", overwrite: "Já existe", skip: "Sem mudança" };

/** One command at a time, with its outcome in a message. */
export function useAction() {
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  async function run(action: string, task: () => Promise<string | void>) {
    setPending(action);
    setError("");
    setStatus("");
    try {
      setStatus((await task()) ?? "");
    } catch (err) {
      setError(plainError(err));
    } finally {
      setPending("");
    }
  }
  const message = (error || status) && (
    <p role={error ? "alert" : "status"}
      className={"sticky top-0 z-10 break-words rounded-lg border border-line bg-panel px-3 py-2 " + (error ? "text-danger" : "text-success")}>
      {error || status}
    </p>
  );
  return { pending, run, message };
}

const consent = (install: PendingInstall | null) => install && (
  <p className="text-danger">
    A CLI usa <code>{install.command}</code> neste projeto. A instalação dos pacotes executa código neste computador.
    {" "}Continue se você confia na origem do projeto e dos pacotes.
  </p>
);

interface Props {
  project: DetectedShadcnConfig | null;
  hasRepo: boolean;
  busy: boolean;
  onDraft: (text: string) => void;
  onUpdate: (project: DetectedShadcnConfig | null, catalog?: ComponentCatalog) => void;
}

export function ShadcnRegistries({ project, hasRepo, busy, onDraft, onUpdate }: Props) {
  const [directory, setDirectory] = useState<ShadcnRegistry[]>([]);
  const [filter, setFilter] = useState("");
  const [selected, select] = useState("@shadcn");
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ source: string; items: ShadcnItem[] }>();
  const [chosen, setChosen] = useState<string[]>([]);
  const [plan, setPlan] = useState<{ items: string[]; data: ShadcnAddPlan }>();
  const [overwrite, setOverwrite] = useState(false);
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("");
  const [cli, setCli] = useState<ShadcnProject>();
  const { pending, run, message } = useAction();
  const disabled = busy || !!pending || !hasRepo;
  const sources = [
    { name: "@shadcn", source: "Oficial", description: "Componentes, blocos e exemplos do shadcn/ui." },
    ...(project?.registries ?? []).filter((n) => n !== "@shadcn").map((n) => ({
      name: n, source: "Projeto", description: "Origem definida em components.json. A CLI do shadcn lê a configuração local.",
    })),
    ...directory.filter((entry) => !project?.registries.includes(entry.name)).map((entry) => ({
      ...entry, source: "Comunidade",
    })),
  ];
  const active = sources.find((entry) => entry.name === selected) ?? sources[0];
  const matches = sources.filter((s) =>
    [s.name, s.description, s.source].join(" ").toLowerCase().includes(filter.trim().toLowerCase())
  );
  const text = query.trim();
  const results = found?.source === active.name ? found.items : null;
  const existing = plan?.data.files.filter((file) => file.action === "overwrite").length ?? 0;
  const registry = cli?.registry;

  useEffect(() => {
    if (!hasRepo) return;
    let current = true;
    // Without it, only the actions that depend on the CLI are missing.
    api.inspectShadcnProject().then((data) => current && setCli(data), () => {});
    return () => { current = false; };
  }, [hasRepo, project]);

  const review = (items: string[]) => run("plan", async () => {
    setPlan(undefined);
    setOverwrite(false);
    setPlan({ items, data: await api.planShadcnAdd(items) });
  });

  const install = () => plan && run("add", async () => {
    const done = await api.addShadcnItems(plan.items, overwrite, plan.data.revision, plan.data.pendingInstall?.revision);
    onUpdate(done.workspace.detectedShadcn, done.workspace.componentCatalog);
    setPlan(undefined);
    setChosen([]);
    return `Instalação concluída. Arquivos criados: ${done.created.length}. Substituídos: ${done.replaced.length}. Mantidos: ${done.kept.length}.`;
  });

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
          return "Origens no diretório do shadcn · " + listings.length;
        })}>
          <Globe2 className="size-3.5" />
          {pending === "directory" ? "Consultando…" : directory.length ? "Atualizar diretório" : "Consultar diretório"}
        </button>
        <p className="text-[11px] leading-relaxed text-muted">Consulta ui.shadcn.com. As origens públicas funcionam pelo nome, sem cadastro.</p>
      </aside>

      <div className="figmify-scroll min-w-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex max-w-3xl flex-col gap-5 p-5 leading-relaxed">
          {message}
          {!hasRepo && <p>Selecione o repositório do projeto.</p>}

          {hasRepo && !project && (
            <section className="flex flex-col items-start gap-3">
              <h2 className="text-sm font-semibold text-ink">Inicializar o shadcn/ui</h2>
              <p>O projeto não tem um <code>components.json</code> válido na raiz. Ele define onde a CLI grava os componentes.</p>
              {cli?.initBlocked ? <p>{cli.initBlocked}</p> : cli && (
                <>
                  <p>O Figmify executa <code className="break-all">{cli.initCommand}</code>. O comando instala pacotes e
                    {" "}<strong>reescreve a folha de estilo principal</strong>. Salve seu trabalho no Git antes.</p>
                  {consent(cli.pendingInstall)}
                  <button className={primary} disabled={disabled} onClick={() => void run("init", async () => {
                    const snapshot = await api.initShadcnProject(cli.pendingInstall?.revision);
                    onUpdate(snapshot.detectedShadcn, snapshot.componentCatalog);
                    return "shadcn/ui inicializado. Confira as mudanças na folha de estilo.";
                  })}>{pending === "init" ? "Inicializando…" : cli.pendingInstall ? "Confiar e inicializar" : "Inicializar"}</button>
                </>
              )}
              <button className={button} disabled={disabled} onClick={() => onDraft(
                "Verifique se o projeto já usa shadcn/ui, inclusive em subpastas. Revise o framework, Tailwind, aliases e a base do perfil. Proponha a inicialização com shadcn init se necessário e aguarde minha autorização antes de alterar arquivos."
              )}>Pedir análise ao agente</button>
            </section>
          )}

          {project && (
            <section className="space-y-3">
              <h2 className="break-all font-mono text-base font-semibold text-ink">{active.name}</h2>
              <p className="break-words">{active.description}</p>
              <form className="flex flex-wrap gap-2" onSubmit={(event) => {
                event.preventDefault();
                void run("search", async () => {
                  setFound({ source: active.name, items: await api.searchShadcnItems(active.name, text) });
                });
              }}>
                <input className={field + " flex-1"} aria-label="Componente ou descrição" placeholder="Ex. login ou sidebar"
                  maxLength={200} value={query} onChange={(e) => setQuery(e.target.value)} />
                <button className={primary} disabled={disabled}>
                  <Search className="size-3.5" />{pending === "search" ? "Buscando…" : "Buscar"}
                </button>
                <button type="button" className={button} disabled={disabled} onClick={() => onDraft(
                  "Consulte o registry " + active.name + (text ? " e pesquise por " + JSON.stringify(text) : " e liste os itens disponíveis") +
                  ". Mostre os identificadores completos, exemplos e dependências das melhores opções. Somente consulta, sem instalar ou editar arquivos."
                )}>Pedir ao agente</button>
              </form>
              {results && (results.length ? (
                <ul aria-label="Itens encontrados" className="figmify-scroll max-h-72 divide-y divide-line overflow-y-auto rounded-lg border border-line">
                  {results.map((item) => (
                    <li key={item.id}>
                      <label className="flex cursor-pointer items-start gap-2.5 px-3 py-2 hover:bg-hover">
                        <input type="checkbox" className="mt-0.5" checked={chosen.includes(item.id)}
                          onChange={(e) => setChosen((ids) => e.target.checked ? [...ids, item.id] : ids.filter((id) => id !== item.id))} />
                        <span className="min-w-0">
                          <span className="break-all font-mono text-ink">{item.id}</span>
                          <span className="ml-2 text-[10px] text-muted">{item.kind}</span>
                          {item.description && <span className="block break-words text-muted">{item.description}</span>}
                        </span>
                      </label>
                    </li>
                  ))}
                </ul>
              ) : <p role="status">Nenhum item encontrado em {active.name}.</p>)}
              {chosen.length > 0 && (
                <div className="flex flex-wrap items-center gap-2">
                  <button className={primary} disabled={disabled} onClick={() => void review(chosen)}>
                    {pending === "plan" ? "Analisando…" : "Revisar instalação"}
                  </button>
                  <span className="min-w-0 break-all font-mono">{chosen.join(" ")}</span>
                  <button className={button} onClick={() => { setChosen([]); setPlan(undefined); }}>Limpar</button>
                </div>
              )}
            </section>
          )}

          {plan && (
            <section aria-label="Revisão da instalação" className="space-y-3 rounded-lg border border-line bg-panel p-4">
              <h2 className="text-sm font-semibold text-ink">Revisão da instalação</h2>
              <p><code className="break-all">{plan.data.command}</code></p>
              <ul aria-label="Arquivos" className="space-y-1">
                {plan.data.files.map((file) => (
                  <li key={file.path} className="flex gap-2">
                    <span className={"w-24 shrink-0 " + (file.action === "overwrite" ? "text-danger" : "text-muted")}>{actions[file.action]}</span>
                    <span className="min-w-0 break-all font-mono">{file.path}</span>
                  </li>
                ))}
              </ul>
              {plan.data.dependencies.length > 0 && (
                <p className="break-words">Pacotes: <span className="font-mono">{plan.data.dependencies.join(", ")}</span></p>
              )}
              {plan.data.other.map((line) => <p key={line} className="break-words">{line}</p>)}
              {existing > 0 && (
                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={overwrite} onChange={(e) => setOverwrite(e.target.checked)} />
                  Substituir os arquivos que já existem ({existing}). Desmarcado, eles são mantidos.
                </label>
              )}
              <p className="text-muted">O código vem de terceiros e passa a fazer parte do projeto. Confira a origem antes de instalar.</p>
              {consent(plan.data.pendingInstall)}
              <div className="flex gap-2">
                <button className={primary} disabled={disabled} onClick={() => void install()}>
                  {pending === "add" ? "Instalando…" : plan.data.pendingInstall ? "Confiar e instalar" : "Instalar no projeto"}
                </button>
                <button className={button} disabled={pending === "add"} onClick={() => setPlan(undefined)}>Cancelar</button>
              </div>
            </section>
          )}

          {project && (
            <section className="space-y-3 border-t border-line pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-sm font-semibold text-ink">Projeto</h2>
                <button className={button} disabled={disabled} onClick={() => void run("refresh", async () => {
                  const snapshot = await api.refreshShadcnProject();
                  onUpdate(snapshot.detectedShadcn, snapshot.componentCatalog);
                  return "Configuração e catálogo local atualizados.";
                })}><RefreshCw className="size-3.5" />Atualizar projeto</button>
              </div>
              <p className="break-all font-mono">{[project.uiAlias, project.style, project.base, project.iconLibrary, project.tailwindCss].filter(Boolean).join(" · ")}</p>
              {cli && <p>Buscas e instalações usam <code>{cli.package}</code>, baixado pelo npx.</p>}
              <details>
                <summary className="cursor-pointer font-medium text-accent">Cadastrar registry em components.json</summary>
                <form className="mt-3 grid gap-2" onSubmit={(event) => {
                  event.preventDefault();
                  void run("save", async () => {
                    const next = await api.addShadcnRegistry(name.trim(), template.trim());
                    onUpdate(next);
                    select(name.trim());
                    setFilter(""); setName(""); setTemplate("");
                    return "Origem cadastrada. Reconecte se o agente ainda usar a configuração anterior.";
                  });
                }}>
                  <p>Use um endereço HTTPS com <code>{"{name}"}</code> e, se a origem tiver variações, <code>{"{style}"}</code>.
                    {" "}Para testar um registry local, use <code>http://localhost:3000/r/{"{name}"}.json</code>.
                    {" "}Para autenticação, configure a origem diretamente no projeto.</p>
                  <input className={field} aria-label="Nome do registry" placeholder="@equipe" required
                    value={name} onChange={(e) => setName(e.target.value)} />
                  <input className={field} aria-label="Modelo de URL do registry" placeholder="https://exemplo.com/r/{name}.json" required
                    value={template} onChange={(e) => setTemplate(e.target.value)} />
                  <button className={button} disabled={disabled}>Salvar em components.json</button>
                </form>
              </details>
            </section>
          )}

          {hasRepo && cli && (
            <section aria-label="Registry deste projeto" className="space-y-3 border-t border-line pt-4">
              <h2 className="text-sm font-semibold text-ink">Registry deste projeto</h2>
              {registry ? (
                <>
                  <p className="break-words"><strong>{registry.name ?? "Sem nome"}</strong> · Itens: {registry.items.length}
                    {" · "}{registry.built ? "Arquivos em public/r" : "Arquivos ainda não gerados"}</p>
                  {registry.items.length > 0 && (
                    <ul className="flex flex-wrap gap-1.5">
                      {registry.items.map((item, index) => (
                        <li key={index} title={item.kind} className="rounded bg-workspace px-2 py-1 font-mono">{item.name}</li>
                      ))}
                    </ul>
                  )}
                  {registry.problems.length > 0 && (
                    <ul aria-label="Problemas do registry" className="list-disc space-y-1 pl-4 text-danger">
                      {registry.problems.map((problem) => <li key={problem} className="break-words">{problem}</li>)}
                    </ul>
                  )}
                  <p>Gerar arquivos executa <code className="break-all">{cli.buildCommand}</code>. Depois, publique o app para que outros projetos usem os itens.</p>
                  <button className={button} disabled={disabled || registry.problems.length > 0} onClick={() => void run("build", async () => {
                    const built = await api.buildShadcnRegistry();
                    setCli({ ...cli, registry: built });
                    return "Arquivos gerados em public/r.";
                  })}>{pending === "build" ? "Gerando…" : "Gerar arquivos"}</button>
                </>
              ) : (
                <>
                  <p>Publique os componentes deste projeto para outros times instalarem com a CLI. O projeto precisa de um <code>registry.json</code> na raiz.</p>
                  <button className={button} disabled={disabled} onClick={() => onDraft(
                    "Quero publicar componentes deste projeto como um registry do shadcn, conforme https://ui.shadcn.com/docs/registry/getting-started. " +
                    "Liste os componentes reutilizáveis e proponha um registry.json na raiz com name, homepage e items, incluindo files, dependencies e registryDependencies de cada um. " +
                    "Aguarde minha confirmação dos itens e do endereço de publicação antes de gravar. Não gere public/r: eu faço isso no Figmify."
                  )}>Preparar registry com o agente</button>
                </>
              )}
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
