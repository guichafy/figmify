import { RefreshCw } from "lucide-react";
import { api } from "../lib/tauri";
import type { ComponentCatalog, DetectedShadcnConfig, ShadcnProject } from "../types";
import { button, consent, primary, type Action } from "./registryUi";

interface Props {
  project: DetectedShadcnConfig | null;
  cli: ShadcnProject | undefined;
  disabled: boolean;
  action: Action;
  onCli: (cli: ShadcnProject) => void;
  onDraft: (text: string) => void;
  onUpdate: (project: DetectedShadcnConfig | null, catalog?: ComponentCatalog) => void;
}

/** The configuration of the project, and the registry that it may publish. */
export function RegistryProject({ project, cli, disabled, action: { pending, run }, onCli, onDraft, onUpdate }: Props) {
  const registry = cli?.registry;
  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 p-5 leading-relaxed">
      {!project && (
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
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-sm font-semibold text-ink">Configuração do projeto</h2>
            <button className={button} disabled={disabled} onClick={() => void run("refresh", async () => {
              const snapshot = await api.refreshShadcnProject();
              onUpdate(snapshot.detectedShadcn, snapshot.componentCatalog);
              return "Configuração e catálogo local atualizados.";
            })}><RefreshCw className="size-3.5" />Atualizar projeto</button>
          </div>
          <p className="break-all font-mono">{[project.uiAlias, project.style, project.base, project.iconLibrary, project.tailwindCss].filter(Boolean).join(" · ")}</p>
          {cli && <p>Consultas e instalações usam <code>{cli.package}</code>, baixado pelo npx.</p>}
        </section>
      )}

      {cli && (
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
                onCli({ ...cli, registry: built });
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
  );
}
