import { useEffect, useState } from "react";
import { ExternalLink, RefreshCw } from "lucide-react";
import { api } from "../lib/tauri";
import type { DetectedShadcnConfig, ShadcnRegistry } from "../types";
import { type Action, button, field, literal, primary } from "./registryUi";

interface Props {
  project: DetectedShadcnConfig;
  listings: ShadcnRegistry[] | undefined;
  disabled: boolean;
  action: Action;
  onList: (listings: ShadcnRegistry[]) => void;
  onBrowse: (name: string) => void;
  onUse: (name: string) => void;
  onSaved: (config: DetectedShadcnConfig, name: string) => void;
}

/** The public directory of shadcn, and the form for an address that is not in it. */
export function RegistryDirectory({ project, listings, disabled, action, onList, onBrowse, onUse, onSaved }: Props) {
  const [filter, setFilter] = useState("");
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("");
  const { pending, run } = action;
  const load = () => run("directory", async () => onList(await api.listShadcnRegistries()));
  const text = filter.trim().toLowerCase();
  const matches = (listings ?? []).filter((entry) => `${entry.name} ${entry.description}`.toLowerCase().includes(text));

  useEffect(() => {
    // Opening this page is the request. A list that was already read stays until it is updated.
    if (!listings) void load();
  }, []);

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-4 p-5 leading-relaxed">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm font-semibold text-ink">Adicionar registry</h2>
        <button className={button} disabled={!!pending} onClick={() => void load()}>
          <RefreshCw className="size-3.5" />{pending === "directory" ? "Consultando…" : "Atualizar diretório"}
        </button>
      </div>
      <p>O diretório vem de ui.shadcn.com, com uma seleção inicial do Figmify no topo e os demais em ordem alfabética. Os registries são mantidos por terceiros.
        {" "}<strong>Usar no projeto</strong> grava a origem em <code>components.json</code>, sem instalar nada.</p>
      <details>
        <summary className="cursor-pointer font-medium text-accent">Cadastrar outro endereço</summary>
        <form className="mt-3 grid gap-2" onSubmit={(event) => {
          event.preventDefault();
          void run("save", async () => {
            const saved = name.trim();
            onSaved(await api.addShadcnRegistry(saved, template.trim()), saved);
            return "Origem cadastrada. Reconecte se o agente ainda usar a configuração anterior.";
          });
        }}>
          <p>Use um endereço HTTPS com <code>{"{name}"}</code> e, se a origem tiver variações, <code>{"{style}"}</code>.
            {" "}Para testar um registry local, use <code>http://localhost:3000/r/{"{name}"}.json</code>.
            {" "}Para autenticação, configure a origem diretamente no projeto.</p>
          <input className={field} {...literal} aria-label="Nome do registry" placeholder="@equipe" required
            value={name} onChange={(e) => setName(e.target.value)} />
          <input className={field} {...literal} aria-label="Modelo de URL do registry" placeholder="https://exemplo.com/r/{name}.json" required
            value={template} onChange={(e) => setTemplate(e.target.value)} />
          <button className={button} disabled={disabled}>Salvar em components.json</button>
        </form>
      </details>
      {listings && (
        <>
          <input type="search" className={field} {...literal} aria-label="Filtrar registries" placeholder="Filtrar por nome ou descrição…"
            value={filter} onChange={(e) => setFilter(e.target.value)} />
          <p className="text-muted">{matches.length} de {listings.length} registries</p>
          <ul aria-label="Diretório de registries" className="divide-y divide-line rounded-lg border border-line">
            {matches.map((entry) => {
              const chosen = project.registries.includes(entry.name);
              return (
                <li key={entry.name} aria-label={entry.name} className="flex flex-wrap items-start justify-between gap-3 px-3 py-2.5 [contain-intrinsic-size:auto_4rem] [content-visibility:auto]">
                  <div className="min-w-0 flex-1 basis-60">
                    <span className="break-all font-mono text-ink">{entry.name}</span>
                    {entry.featured && <span className="ml-2 text-[11px] font-medium text-accent">Seleção inicial</span>}
                    {entry.items !== null && <span className="ml-2 text-[11px] text-muted">{entry.items} itens</span>}
                    {entry.unavailable && <span className="ml-2 text-[11px] text-warning">Indisponível na última checagem</span>}
                    {entry.description && <span className="block break-words text-muted">{entry.description}</span>}
                    {entry.homepage && (
                      <button type="button" title={entry.homepage} className="mt-1 inline-flex items-center gap-1 text-accent hover:underline"
                        onClick={() => void run("open", () => api.openExternalPage(entry.homepage!))}>
                        Abrir site<ExternalLink className="size-3" aria-hidden="true" />
                      </button>
                    )}
                  </div>
                  <div className="flex gap-2">
                    <button className={button} onClick={() => onBrowse(entry.name)}>Ver itens</button>
                    {chosen
                      ? <span className="px-3 py-2 text-success">No projeto</span>
                      : <button className={primary} disabled={disabled} onClick={() => onUse(entry.name)}>Usar no projeto</button>}
                  </div>
                </li>
              );
            })}
          </ul>
          {!matches.length && <p role="status">Nenhum registry encontrado.</p>}
        </>
      )}
    </div>
  );
}
