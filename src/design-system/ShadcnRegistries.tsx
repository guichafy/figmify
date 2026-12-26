import { useEffect, useState } from "react";
import { Plus, Settings2 } from "lucide-react";
import { api } from "../lib/tauri";
import type { ComponentCatalog, DetectedShadcnConfig, ShadcnAddPlan, ShadcnProject, ShadcnRegistry } from "../types";
import { PlanFiles, RegistryCatalog, styleImports } from "./RegistryCatalog";
import { RegistryDirectory } from "./RegistryDirectory";
import { RegistryProject } from "./RegistryProject";
import { button, consent, primary, useAction } from "./registryUi";

const official = "@shadcn";

type View = { page: "start" | "directory" | "project" } | { page: "items"; source: string | null };

interface Props {
  project: DetectedShadcnConfig | null;
  hasRepo: boolean;
  busy: boolean;
  onDraft: (text: string) => void;
  onUpdate: (project: DetectedShadcnConfig | null, catalog?: ComponentCatalog) => void;
}

export function ShadcnRegistries({ project, hasRepo, busy, onDraft, onUpdate }: Props) {
  const [view, setView] = useState<View>({ page: "start" });
  const [listings, setListings] = useState<ShadcnRegistry[]>();
  const [chosen, setChosen] = useState<string[]>([]);
  const [plan, setPlan] = useState<{ items: string[]; data: ShadcnAddPlan }>();
  const [installs, setInstalls] = useState(0);
  const [overwrite, setOverwrite] = useState(false);
  const [removing, setRemoving] = useState<string>();
  const [cli, setCli] = useState<ShadcnProject>();
  const action = useAction();
  const { pending, run, message } = action;
  // Reading registries is fine while the agent works. Changing the project is not.
  const disabled = busy || !!pending || !hasRepo;
  const source = view.page === "items" ? view.source : undefined;
  const existing = plan?.data.files.filter((file) => file.action === "overwrite").length ?? 0;

  useEffect(() => {
    if (!hasRepo) return;
    let current = true;
    // Without it, only the actions that depend on the CLI are missing.
    api.inspectShadcnProject().then((data) => current && setCli(data), () => {});
    return () => { current = false; };
  }, [hasRepo, project]);

  function show(next: View) {
    setPlan(undefined);
    setRemoving(undefined);
    setView(next);
  }

  const use = (name: string) => run("use", async () => {
    onUpdate(await api.useShadcnRegistry(name));
    return `${name} agora faz parte do projeto. Reconecte se o agente ainda usar a configuração anterior.`;
  });

  const remove = (name: string) => run("remove", async () => {
    onUpdate(await api.removeShadcnRegistry(name));
    show({ page: "start" });
    setChosen((ids) => ids.filter((id) => !id.startsWith(name + "/")));
    return `${name} saiu do projeto. Os componentes instalados foram mantidos.`;
  });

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
    setInstalls((count) => count + 1);
    const imports = styleImports(plan.data, project?.tailwindCss);
    return `Instalação concluída. Arquivos criados: ${done.created.length}. Substituídos: ${done.replaced.length}. Mantidos: ${done.kept.length}.` +
      (imports.length ? ` Falta acrescentar ${imports.join(" ")} em ${project?.tailwindCss ?? "sua folha de estilo principal"}.` : "");
  });

  if (!hasRepo) return <p className="p-5 text-xs text-body">Selecione o repositório do projeto.</p>;

  const projectPage = (
    <RegistryProject project={project} cli={cli} disabled={disabled} action={action} onCli={setCli} onDraft={onDraft} onUpdate={onUpdate} />
  );
  if (!project) {
    return (
      <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto text-xs text-body">
        {message && <div className="p-3 pb-0">{message}</div>}
        {projectPage}
      </div>
    );
  }

  const others = project.registries.filter((name) => name !== official);
  const entry = (label: string, value: string | null) => (
    <button key={label} aria-pressed={source === value} onClick={() => show({ page: "items", source: value })}
      className="w-full truncate rounded-lg px-2.5 py-2 text-left font-mono hover:bg-hover aria-pressed:bg-selected aria-pressed:text-accent">
      {label}
    </button>
  );

  return (
    <div className="flex min-h-0 flex-1 text-xs text-body">
      <aside className="flex w-48 shrink-0 flex-col gap-3 border-r border-line bg-panel p-3">
        <h2 className="font-semibold text-ink">Registries do projeto</h2>
        <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto" role="group" aria-label="Registries do projeto">
          {others.length > 0 && entry("Todos", null)}
          {entry(official, official)}
          {others.map((name) => entry(name, name))}
        </div>
        <button className={button} aria-pressed={view.page === "directory"} onClick={() => show({ page: "directory" })}>
          <Plus className="size-3.5" />Adicionar registry
        </button>
        <button className={button} aria-pressed={view.page === "project"} onClick={() => show({ page: "project" })}>
          <Settings2 className="size-3.5" />Configuração
        </button>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        {message && <div className="p-3 pb-0">{message}</div>}

        {source !== undefined && (
          <div className="flex flex-wrap items-center gap-2 border-b border-line p-3">
            <h2 className="mr-auto break-all font-mono text-sm font-semibold text-ink">{source ?? "Todos os registries"}</h2>
            {source && source !== official && (others.includes(source) ? (removing === source ? (
              <div role="group" aria-label={`Remover ${source}`} className="flex flex-wrap items-center gap-2">
                <span>Remover de components.json? Os componentes instalados ficam no projeto.</span>
                <button className={button} disabled={disabled} onClick={() => void remove(source)}>Remover registry</button>
                <button className={button} onClick={() => setRemoving(undefined)}>Cancelar</button>
              </div>
            ) : <button className={button} disabled={disabled} onClick={() => setRemoving(source)}>Remover</button>
            ) : <button className={primary} disabled={disabled} onClick={() => void use(source)}>{pending === "use" ? "Salvando…" : "Usar no projeto"}</button>)}
          </div>
        )}

        {chosen.length > 0 && !plan && (
          <div role="group" aria-label="Itens selecionados" className="flex flex-wrap items-center gap-2 border-b border-line p-3">
            <span className="min-w-0 flex-1 break-all font-mono">{chosen.join(" ")}</span>
            <button className={primary} disabled={!!pending} onClick={() => void review(chosen)}>
              {pending === "plan" ? "Analisando…" : `Revisar seleção (${chosen.length})`}
            </button>
            <button className={button} onClick={() => setChosen([])}>Limpar</button>
          </div>
        )}

        {plan && (
          <section aria-label="Revisão da instalação" className="figmify-scroll min-h-0 flex-1 space-y-3 overflow-y-auto p-5 leading-relaxed">
            <h2 className="text-sm font-semibold text-ink">Revisão da instalação</h2>
            <p><code className="break-all">{plan.data.command}</code></p>
            <PlanFiles plan={plan.data} stylesheet={project.tailwindCss} />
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

        {/* Hidden instead of removed: closing the review goes back to the same item. */}
        {source !== undefined && (
          <div className={plan ? "hidden" : "flex min-h-0 flex-1"}>
            <RegistryCatalog key={String(source)} source={source} project={project} chosen={chosen} reviewing={!!pending} installs={installs}
              onChoose={(id, on) => setChosen((ids) => on ? [...ids, id] : ids.filter((other) => other !== id))}
              onReview={(items) => void review(items)} onDraft={onDraft} />
          </div>
        )}
        {source === undefined && !plan && (
          <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto">
            {view.page === "start" && (
              <p className="p-5 leading-relaxed text-muted">Escolha um registry para ver os itens, ou adicione outros do diretório do shadcn.
                {" "}As consultas usam a CLI do shadcn, baixada pelo npx.</p>
            )}
            {view.page === "directory" && (
              <RegistryDirectory project={project} listings={listings} disabled={disabled} action={action} onList={setListings}
                onBrowse={(name) => show({ page: "items", source: name })} onUse={(name) => void use(name)}
                onSaved={(config, name) => { onUpdate(config); show({ page: "items", source: name }); }} />
            )}
            {view.page === "project" && projectPage}
          </div>
        )}
      </div>
    </div>
  );
}
