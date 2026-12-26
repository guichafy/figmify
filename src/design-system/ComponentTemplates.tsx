import { useState } from "react";
import { ArrowUp, Copy, Plus, Trash2 } from "lucide-react";
import type { DesignSystemProfile, ScannedComponent } from "../types";
import { componentImport, componentJsx } from "../lib/componentSnippet";
import { DesignSystemPreview } from "./DesignSystemPreview";

export type Part = Pick<ScannedComponent, "name" | "importPath" | "exportType"> & { props: Record<string, string> };
type Template = { name: string; parts: Part[] };

function loadTemplates(key: string): Template[] {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? "[]");
    return saved.filter((item: Template) => typeof item?.name === "string" && Array.isArray(item.parts) &&
      item.parts.every((part) => typeof part?.name === "string" && typeof part.importPath === "string" && part.props &&
        Object.values(part.props).every((v) => typeof v === "string")));
  } catch {
    return [];
  }
}

const action = "inline-flex items-center gap-1.5 rounded-lg border border-line bg-panel px-3 py-2 text-xs font-medium text-body hover:border-accent disabled:opacity-50";

export function ComponentTemplates({ storageKey, components, profile, onUseInAgent, onAdd, name, setName, parts, setParts }: {
  storageKey: string;
  components: ScannedComponent[];
  profile: DesignSystemProfile | null;
  onUseInAgent: (text: string) => void;
  onAdd: () => void;
  name: string;
  setName: (name: string) => void;
  parts: Part[];
  setParts: (parts: Part[]) => void;
}) {
  const [saved, setSaved] = useState(() => loadTemplates(storageKey));
  const [message, setMessage] = useState("");
  const [chosen, setChosen] = useState("");
  const resolved = parts.map((part) => components.find((c) => c.name === part.name &&
    c.importPath === part.importPath && c.exportType === part.exportType));
  const imports = new Set(parts.map(componentImport));
  const conflict = imports.size !== new Set(parts.map((part) => part.name)).size;
  const valid = parts.length > 0 && resolved.every(Boolean) && !conflict;
  const jsx = valid ? [...imports].join("\n") + "\n\n<>\n" + parts.map((part, i) =>
    "  " + componentJsx(part.name, part.props, resolved[i]!.props)).join("\n") + "\n</>" : "";

  function persist(next: Template[], success: string) {
    try {
      localStorage.setItem(storageKey, JSON.stringify(next));
      setSaved(next);
      setMessage(success);
    } catch {
      setMessage("Não foi possível salvar os templates neste dispositivo.");
    }
  }

  function change(next: Part[]) {
    setParts(next);
    setMessage("");
  }

  const existing = saved.find((item) => item.name === name.trim());
  const selected = components.find((c) => c.id === chosen) ?? components[0];
  return (
    <div className="flex min-h-0 flex-1 text-xs text-body">
      <aside className="figmify-scroll w-64 shrink-0 overflow-auto border-r border-line bg-panel p-3">
        <button className={action} onClick={() => { setName(""); change([]); }}><Plus size={14} />Novo template</button>
        <h2 className="mb-2 mt-5 font-semibold text-muted">Salvos neste dispositivo ({saved.length})</h2>
        {saved.map((item) => (
          <div key={item.name} className="flex items-center gap-1">
            <button className="flex min-w-0 flex-1 justify-between rounded-lg p-2 hover:bg-hover aria-pressed:bg-selected"
              aria-pressed={existing === item} onClick={() => { setName(item.name); change(item.parts); }}>
              <span className="truncate">{item.name}</span><span className="text-muted">{item.parts.length}</span>
            </button>
            <button className="p-2 text-muted hover:text-danger" aria-label={`Excluir template ${item.name}`}
              onClick={() => {
                if (window.confirm(`Excluir o template “${item.name}” deste dispositivo?`)) {
                  persist(saved.filter((t) => t !== item), "Template excluído.");
                }
              }}><Trash2 size={14} /></button>
          </div>
        ))}
      </aside>
      <section aria-label="Composição do template" className="figmify-scroll min-w-0 flex-1 overflow-auto p-5">
        <div className="flex flex-wrap items-center gap-2">
          <input aria-label="Nome do template" placeholder="Nome do template" value={name} maxLength={80}
            className="min-w-36 flex-1 rounded-lg border border-line bg-panel px-3 py-2" onChange={(e) => { setName(e.target.value); setMessage(""); }} />
          <button className={action} disabled={!valid} onClick={async () => {
            try { await navigator.clipboard.writeText(jsx); setMessage("JSX copiado com os imports."); }
            catch { setMessage("Selecione o JSX abaixo e copie manualmente."); }
          }}><Copy size={14} />Copiar JSX</button>
          <button className={action} disabled={!valid} onClick={() => onUseInAgent(`Use a composição abaixo como referência. Confira as props e os imports no projeto.\n${jsx}`)}>Usar no agente</button>
          <button className="rounded-lg bg-action px-3 py-2 font-semibold text-white disabled:opacity-50" disabled={!valid || !name.trim()}
            onClick={() => persist([{ name: name.trim(), parts }, ...saved.filter((item) => item !== existing)], "Template salvo.")}>
            {existing ? "Atualizar template" : "Salvar template"}
          </button>
        </div>
        <div className="my-4 flex flex-wrap items-center gap-2">
          <select aria-label="Componente do template" value={selected?.id ?? ""} onChange={(e) => setChosen(e.target.value)}
            className="min-w-0 max-w-sm rounded-lg border border-line bg-panel p-2">
            {components.map((comp) => <option key={comp.id} value={comp.id}>{comp.name} · {comp.importPath}</option>)}
          </select>
          <button className={action} disabled={!selected} onClick={() => {
            if (!selected) return;
            const { name, importPath, exportType } = selected;
            const props = Object.fromEntries(selected.props.map((p) => [p.name, p.defaultValue ?? p.options[0] ?? ""]));
            change([...parts, { name, importPath, exportType, props }]);
          }}><Plus size={14} />Adicionar</button>
          <button className="ml-auto text-accent" onClick={onAdd}>Ver componentes</button>
        </div>
        {message && <p role="status" className="mb-3 text-accent">{message}</p>}
        {conflict && <p role="alert">Escolha uma única origem para cada nome de componente.</p>}
        <div className="figmify-canvas-grid space-y-3 rounded-xl border border-line p-4">
          <p className="text-muted">Prévia simulada · {parts.length} {parts.length === 1 ? "componente" : "componentes"}</p>
          {!parts.length && <p className="py-16 text-center">Adicione componentes para montar um conjunto reutilizável.</p>}
          {parts.map((part, i) => (
            <div key={i} className="grid grid-cols-2 items-center gap-4 rounded-xl border border-line bg-panel p-4">
              <div className="min-w-0 space-y-2">
                <div className="flex items-center gap-2">
                  <strong className="mr-auto truncate font-mono">{part.name}</strong>
                  <button aria-label={`Subir ${part.name}`} disabled={!i} className="disabled:opacity-30" onClick={() => {
                    const next = parts.slice();
                    [next[i - 1], next[i]] = [next[i], next[i - 1]];
                    change(next);
                  }}><ArrowUp size={15} /></button>
                  <button aria-label={`Remover ${part.name}`} onClick={() => change(parts.filter((_, j) => i !== j))}><Trash2 size={15} /></button>
                </div>
                <p className="truncate font-mono text-muted">{part.importPath}</p>
                {resolved[i]?.props.map((prop) => (
                  <label key={prop.name} className="flex items-center gap-2">{prop.name}
                    <input className="min-w-0 flex-1 rounded-md border border-line bg-workspace p-1.5"
                      value={part.props[prop.name] ?? ""} onChange={(e) => change(parts.map((p, j) => j !== i ? p :
                        { ...p, props: { ...p.props, [prop.name]: e.target.value } }))} />
                  </label>
                ))}
              </div>
              <div className="flex justify-center overflow-auto py-3">
                <DesignSystemPreview compact profile={profile} componentName={part.name} props={part.props} existsInCatalog={!!resolved[i]} />
              </div>
            </div>
          ))}
        </div>
        {jsx && <pre className="mt-4 overflow-auto rounded-xl border border-line bg-panel p-4 text-success">{jsx}</pre>}
      </section>
    </div>
  );
}
