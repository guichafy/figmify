import { useState } from "react";
import { ArrowUp, Plus, Trash2 } from "lucide-react";
import { emptyContext, providerKey, providerOptions, resolveContext, type PreviewContext } from "../lib/previewContext";
import type { ScannedComponent } from "../types";

const control = "inline-flex items-center gap-1.5 rounded-lg border border-line px-3 py-2 font-medium hover:bg-hover disabled:opacity-40";
const input = "w-full rounded-lg border border-line bg-workspace px-3 py-2 text-body";

export function PreviewContextForm({ initial, catalog, storageKey, onSave, onCancel }: {
  initial: PreviewContext | null;
  catalog: ScannedComponent[];
  storageKey: string;
  onSave: (config: PreviewContext) => void;
  onCancel: () => void;
}) {
  const [config, setConfig] = useState(initial ?? emptyContext);
  const [error, setError] = useState(initial ? "" : "Não foi possível ler o contexto salvo. Revise e salve novamente.");
  const options = providerOptions(catalog);
  const { providers } = config;
  function change(next: PreviewContext["providers"]) {
    setError("");
    setConfig({ ...config, providers: next });
  }
  function save() {
    try {
      resolveContext(config, catalog);
    } catch (err) {
      setError((err as Error).message);
      return;
    }
    try {
      localStorage.setItem(storageKey, JSON.stringify(config));
    } catch {
      setError("Não foi possível salvar o contexto neste dispositivo.");
      return;
    }
    onSave(config);
  }
  return <>
    <header className="border-b border-line px-5 py-4">
      <h2 id="linked-styles-title" className="text-sm font-semibold">Contexto das prévias isoladas</h2>
      <p className="mt-1 text-muted">Escolha os providers React do projeto, do mais externo ao mais interno. Cada um deve renderizar <code>children</code>.</p>
    </header>
    <div className="figmify-scroll min-h-0 space-y-4 overflow-y-auto px-5 py-4">
      <label className="flex items-start gap-2">
        <input type="checkbox" checked={config.isolated} className="mt-0.5 accent-action"
          onChange={(e) => setConfig({ ...config, isolated: e.target.checked })} />
        <span><strong>Isolar todos os vínculos</strong>
          <span className="mt-1 block text-muted">Use o mesmo contexto até para componentes visíveis. Desmarque para priorizar a página atual.</span>
        </span>
      </label>
      {providers.map((provider, index) => (
        <div key={index} className="space-y-3 rounded-xl border border-line bg-surface p-3">
          <div className="flex items-center gap-2">
            <span className="text-muted">{index + 1}</span>
            <select className={input + " min-w-0 flex-1"} aria-label={`Provider ${index + 1}`} value={provider.key}
              onChange={(e) => change(providers.map((p, i) => i === index ? { key: e.target.value, props: "" } : p))}>
              <option value="">Escolha um componente TSX</option>
              {provider.key && !options.some((item) => providerKey(item) === provider.key) &&
                <option value={provider.key}>Export indisponível no projeto</option>}
              {options.map((item) => <option key={item.id} value={providerKey(item)}>{item.name} · {item.filePath}</option>)}
            </select>
            <button type="button" className={control} aria-label={`Subir provider ${index + 1}`} disabled={!index}
              onClick={() => {
                const next = [...providers];
                [next[index - 1], next[index]] = [next[index], next[index - 1]];
                change(next);
              }}><ArrowUp size={14} /></button>
            <button type="button" className={control} aria-label={`Remover provider ${index + 1}`}
              onClick={() => change(providers.filter((_, i) => i !== index))}><Trash2 size={14} /></button>
          </div>
          <label className="block text-muted">Props do provider {index + 1} em JSON (opcional)
            <textarea className={input + " mt-1 font-mono"} rows={2} spellCheck={false} value={provider.props}
              placeholder={'{"theme":"dark","initialEntries":["/ofertas"],"initialState":{"cart":[]}}'}
              onChange={(e) => change(providers.map((p, i) => i === index ? { ...p, props: e.target.value } : p))} />
          </label>
        </div>
      ))}
      <button type="button" className={control} disabled={!options.length}
        onClick={() => change([...providers, { key: "", props: "" }])}><Plus size={14} /> Adicionar provider</button>
      <p className="text-muted">Para temas, roteadores ou stores que exigem objetos do app, exporte um componente TSX que prepare esses dados e envolva os filhos. O Vite executa esse componente a cada montagem.</p>
      <p className="text-muted">Configuração salva neste dispositivo por repositório e perfil. Use apenas dados de exemplo, sem credenciais.</p>
    </div>
    <footer className="flex flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-4">
      {error && <p className="w-full text-warning" role="alert">{error}</p>}
      <button type="button" className="mr-auto text-muted hover:text-ink" onClick={() => { setConfig(emptyContext); setError(""); }}>Restaurar padrão</button>
      <button type="button" className={control} onClick={onCancel}>Cancelar</button>
      <button type="button" className="rounded-lg bg-action px-4 py-2 font-semibold text-white hover:bg-action-hover" onClick={save}>Salvar e analisar</button>
    </footer>
  </>;
}
