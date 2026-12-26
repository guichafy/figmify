import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { HighlightedCode } from "../agent/HighlightedCode";
import { plainError } from "../agent/runProject";
import { detectLanguageFromPath } from "../lib/codeHighlight";
import { api } from "../lib/tauri";
import type { DetectedShadcnConfig, ShadcnAddPlan, ShadcnItem, ShadcnItemDetail } from "../types";
import { button, field, literal, primary } from "./registryUi";

const kinds: Record<string, string> = {
  ui: "Componente de UI", component: "Componente", block: "Bloco", page: "Página",
  hook: "Hook", lib: "Biblioteca", file: "Arquivo", item: "Outro",
};
const bases: Record<string, string> = { radix: "Radix", base: "Base UI", aria: "React Aria" };

interface Props {
  /** `null` looks in every registry of the project. */
  source: string | null;
  project: DetectedShadcnConfig;
  chosen: string[];
  reviewing: boolean;
  /** Changes after each install, because the files of the project are not the same anymore. */
  installs: number;
  onChoose: (id: string, on: boolean) => void;
  onReview: (items: string[]) => void;
  onDraft: (text: string) => void;
}

/** Items of a registry. The parent remounts it for another one, so an old answer never shows. */
export function RegistryCatalog({ source, project, chosen, reviewing, installs, onChoose, onReview, onDraft }: Props) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("");
  const [items, setItems] = useState<ShadcnItem[]>([]);
  const [page, setPage] = useState<{ total: number; next: number | null; failed: string[] }>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [open, setOpen] = useState<string>();
  const latest = useRef(0);
  // The next page belongs to what was searched, not to what was typed since.
  const searched = useRef({ query: "", kind: "" });
  const text = query.trim();
  const place = source ?? "todos os registries do projeto";

  // Only the answer of the last request counts.
  async function load(offset = 0, search = { query: text, kind }) {
    searched.current = search;
    const request = ++latest.current;
    setLoading(true);
    setError("");
    if (!offset) {
      setItems([]);
      setPage(undefined);
      setOpen(undefined);
    }
    try {
      const { items: found, ...rest } = await api.searchShadcnItems(source, search.query, search.kind || null, offset);
      if (request !== latest.current) return;
      setItems((current) => offset ? [...current, ...found.filter((item) => !current.some(({ id }) => id === item.id))] : found);
      setPage(rest);
    } catch (err) {
      if (request === latest.current) setError(plainError(err));
    } finally {
      if (request === latest.current) setLoading(false);
    }
  }

  useEffect(() => {
    // Choosing a registry is the request.
    void load();
    return () => { latest.current++; };
  }, []);

  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      <div className="flex w-2/5 min-w-56 shrink-0 flex-col gap-3 border-r border-line p-3">
        <form className="flex flex-wrap gap-2" onSubmit={(event) => { event.preventDefault(); void load(); }}>
          <input className={field + " basis-full"} {...literal} aria-label="Componente ou descrição" placeholder="Ex. login ou sidebar"
            maxLength={200} value={query} onChange={(e) => setQuery(e.target.value)} />
          <select className={field + " flex-1"} aria-label="Tipo de item" value={kind}
            onChange={(e) => { setKind(e.target.value); void load(0, { query: text, kind: e.target.value }); }}>
            <option value="">Todos os tipos</option>
            {Object.entries(kinds).map(([id, label]) => <option key={id} value={id}>{label}</option>)}
          </select>
          <button className={primary} disabled={loading}><Search className="size-3.5" />Buscar</button>
        </form>
        {page && page.failed.length > 0 && (
          <p role="alert" className="break-words text-warning">Sem resposta de {page.failed.join(", ")}. Os outros registries aparecem abaixo.</p>
        )}
        {error && <p role="alert" className="break-words text-danger">{error}</p>}
        <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto">
          {items.length > 0 && (
            <ul aria-label="Itens encontrados" className="divide-y divide-line rounded-lg border border-line">
              {items.map((item) => (
                <li key={item.id} className="flex items-start gap-2.5 px-3 py-2 hover:bg-hover has-aria-pressed:bg-selected">
                  <input type="checkbox" className="mt-0.5" aria-label={`Selecionar ${item.id}`} checked={chosen.includes(item.id)}
                    onChange={(e) => onChoose(item.id, e.target.checked)} />
                  <button type="button" aria-pressed={open === item.id || undefined} className="min-w-0 flex-1 text-left" onClick={() => setOpen(item.id)}>
                    <span className="break-all font-mono text-ink">{source ? item.id.slice(item.id.lastIndexOf("/") + 1) : item.id}</span>
                    <span className="ml-2 text-[11px] text-muted">{kinds[item.kind] ?? item.kind}</span>
                    {item.description && <span className="line-clamp-2 break-words text-muted">{item.description}</span>}
                  </button>
                </li>
              ))}
            </ul>
          )}
          {loading && <p role="status" className="py-2">Consultando {place}…</p>}
          {page && !items.length && !loading && <p role="status">Nenhum item encontrado em {place}.</p>}
          {page && page.next !== null && !loading && (
            <button className={button + " mt-2 w-full"} onClick={() => void load(page.next!, searched.current)}>Carregar mais</button>
          )}
        </div>
        {page && <p className="text-muted">{items.length} de {page.total} itens</p>}
        <button className={button} onClick={() => onDraft(
          "Consulte " + (source ? "o registry " + source : "os registries do projeto") +
          (text ? " e pesquise por " + JSON.stringify(text) : " e liste os itens disponíveis") +
          ". Mostre os identificadores completos, exemplos e dependências das melhores opções. Somente consulta, sem instalar ou editar arquivos."
        )}>Pedir ao agente</button>
      </div>
      <div className="figmify-scroll min-w-0 flex-1 overflow-y-auto p-5">
        {open
          ? <ItemDetail key={`${open} ${installs}`} id={open} project={project} chosen={chosen.includes(open)} reviewing={reviewing}
              onChoose={(on) => onChoose(open, on)} onReview={() => onReview([open])} />
          : <p className="text-muted">Clique em um item para ver o código, os pacotes e os arquivos que ele grava. Nada é executado nem instalado.</p>}
      </div>
    </div>
  );
}

interface DetailProps {
  id: string;
  project: DetectedShadcnConfig;
  chosen: boolean;
  reviewing: boolean;
  onChoose: (on: boolean) => void;
  onReview: () => void;
}

function ItemDetail({ id, project, chosen, reviewing, onChoose, onReview }: DetailProps) {
  const [detail, setDetail] = useState<ShadcnItemDetail>();
  const [plan, setPlan] = useState<ShadcnAddPlan>();
  const [errors, setErrors] = useState<{ detail?: string; plan?: string }>({});
  const [shown, setShown] = useState(0);

  useEffect(() => {
    let current = true;
    const failed = (part: "detail" | "plan") => (err: unknown) =>
      current && setErrors((all) => ({ ...all, [part]: plainError(err) }));
    // The code may be there even when the CLI cannot tell what installing it would do.
    api.viewShadcnItem(id).then((data) => current && setDetail(data), failed("detail"));
    api.planShadcnAdd([id]).then((data) => current && setPlan(data), failed("plan"));
    return () => { current = false; };
  }, [id]);

  const file = detail?.files[shown];
  const mismatch = detail && project.base && detail.bases.length > 0 && !detail.bases.includes(project.base);

  return (
    <article aria-label={id} className="flex flex-col gap-4 leading-relaxed">
      <header>
        <h3 className="break-all font-mono text-base font-semibold text-ink">{id}</h3>
        {detail?.description && <p className="break-words">{detail.description}</p>}
      </header>
      <div className="flex flex-wrap gap-2">
        <button className={primary} disabled={reviewing} onClick={onReview}>{reviewing ? "Analisando…" : "Revisar instalação"}</button>
        <button className={button} onClick={() => onChoose(!chosen)}>{chosen ? "Tirar da seleção" : "Selecionar"}</button>
      </div>
      {errors.detail && <p role="alert" className="break-words text-danger">{errors.detail}</p>}
      {!detail && !errors.detail && <p role="status">Abrindo {id}…</p>}
      {detail && (
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5">
          <dt className="text-muted">Base</dt>
          <dd>{detail.bases.map((base) => bases[base] ?? base).join(" e ") || "Não declarada"}</dd>
          <dt className="text-muted">Pacotes</dt>
          <dd className="break-words font-mono">{detail.dependencies.join(", ") || "Nenhum"}</dd>
          <dt className="text-muted">Usa também</dt>
          <dd className="break-words font-mono">{detail.registryDependencies.join(", ") || "Nenhum item"}</dd>
        </dl>
      )}
      {detail?.docs && (
        <section aria-label="Instruções do registry" className="space-y-2">
          <h4 className="font-semibold text-ink">Instruções do registry</h4>
          <p className="whitespace-pre-wrap break-words">{detail.docs}</p>
        </section>
      )}
      {mismatch && (
        <p className="rounded-lg border border-line bg-panel px-3 py-2 text-warning">
          Este item usa {detail.bases.map((base) => bases[base] ?? base).join(" e ")}, e o projeto usa {bases[project.base!] ?? project.base}.
          {" "}Os dois podem conviver, mas o app terá mais de uma base, e as props de composição mudam entre elas.
        </p>
      )}
      <section aria-label="Arquivos no projeto" className="space-y-2">
        <h4 className="font-semibold text-ink">Arquivos no projeto</h4>
        {!plan && !errors.plan && <p role="status">Verificando o projeto…</p>}
        {errors.plan && <p className="break-words text-warning">Não foi possível simular a instalação. {errors.plan}</p>}
        {plan && <PlanFiles plan={plan} stylesheet={project.tailwindCss} />}
      </section>
      {detail && (
        <section aria-label="Código" className="space-y-2">
          <h4 className="font-semibold text-ink">Código</h4>
          {detail.files.length > 1 && (
            <select className={field + " w-full font-mono"} aria-label="Arquivo do item" value={shown} onChange={(e) => setShown(Number(e.target.value))}>
              {detail.files.map((entry, index) => <option key={index} value={index}>{entry.path}</option>)}
            </select>
          )}
          {file?.content
            ? <pre className="figmify-scroll max-h-[32rem] overflow-auto rounded-lg border border-line bg-panel p-3 text-[11px] leading-relaxed">
                <HighlightedCode code={file.content} language={detectLanguageFromPath(file.path)} />
              </pre>
            : <p>O registry não publicou código para este item.</p>}
        </section>
      )}
    </article>
  );
}

const actions = { create: "Criar", overwrite: "Já existe", skip: "Sem mudança" };

/** What an install does to the files, and what the person has to know about it. */
export function PlanFiles({ plan, stylesheet }: { plan: ShadcnAddPlan; stylesheet?: string | null }) {
  const imports = styleImports(plan, stylesheet);
  return (
    <>
      <ul aria-label="Arquivos" className="space-y-1">
        {plan.files.map((entry) => (
          <li key={entry.path} className="flex gap-2">
            <span className={"w-24 shrink-0 " + (entry.action === "overwrite" ? "text-warning" : "text-muted")}>{actions[entry.action]}</span>
            <span className="min-w-0 break-all font-mono">{entry.path}</span>
          </li>
        ))}
      </ul>
      {/* Registries share file names such as `ui/button.tsx`, so an item may land on another's component. */}
      {plan.files.some((entry) => entry.action === "overwrite") && (
        <p className="text-warning">
          O projeto já tem parte desses arquivos. Se forem mantidos, o item usa a versão do projeto, que pode ser diferente da que ele espera.
          {" "}Se forem substituídos, a mudança vale para todo o app.
        </p>
      )}
      {imports.length > 0 && (
        <div className="space-y-1 text-warning">
          <p>
            A instalação cria uma folha de estilo, e a CLI não a importa. Se o item não fizer isso, os componentes ficam sem os estilos do registry.
            {" "}Depois de instalar, acrescente em <code className="break-all">{stylesheet ?? "sua folha de estilo principal"}</code>, junto dos outros <code>@import</code>:
          </p>
          <pre className="overflow-x-auto font-mono">{imports.join("\n")}</pre>
          <p>Ela pode mudar as cores e as fontes de todo o app.</p>
        </div>
      )}
    </>
  );
}

/** The CLI creates style sheets but does not import them. CSS modules are always used by a component. */
export function styleImports(plan: ShadcnAddPlan, stylesheet?: string | null): string[] {
  const from = stylesheet?.split("/").slice(0, -1) ?? [];
  return plan.files
    .filter(({ action, path }) => action === "create" && path.endsWith(".css") && !path.endsWith(".module.css"))
    .map(({ path }) => {
      const to = path.split("/");
      let shared = 0;
      while (shared < from.length && shared < to.length - 1 && from[shared] === to[shared]) shared++;
      const up = "../".repeat(from.length - shared) || "./";
      return `@import "${up}${to.slice(shared).join("/")}";`;
    });
}
