import { useMemo, useState } from "react";
import {
  BookOpen,
  Code2,
  Copy,
  ExternalLink,
  Plug,
  Sliders,
  Unplug,
} from "lucide-react";
import { DesignSystemPreview } from "./DesignSystemPreview";
import type {
  DesignSystemProfile,
  ScannedComponent,
  StorybookCatalog,
  StorybookStoryEntry,
} from "../types";

interface StorybookViewProps {
  onUseInAgent: (text: string) => void;
  activeDesignSystem: DesignSystemProfile | null;
  catalog: StorybookCatalog;
  onConnectStorybook: (url: string) => Promise<void>;
  onDisconnectStorybook: () => Promise<void>;
}

export function StorybookView({
  onUseInAgent,
  activeDesignSystem,
  catalog,
  onConnectStorybook,
  onDisconnectStorybook,
}: StorybookViewProps) {
  const [urlInput, setUrlInput] = useState(
    catalog.connectedUrl ?? "http://localhost:6006"
  );
  const [connecting, setConnecting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [activeMode, setActiveMode] = useState<"workbench" | "external">(
    catalog.externalStories.length > 0 ? "external" : "workbench"
  );
  const [selectedCompId, setSelectedCompId] = useState<string | null>(
    catalog.localComponents[0]?.id ?? null
  );
  const [selectedStory, setSelectedStory] = useState<StorybookStoryEntry | null>(
    catalog.externalStories[0] ?? null
  );
  const [propValues, setPropValues] = useState<Record<string, string>>({});
  const [copiedJsx, setCopiedJsx] = useState(false);

  const selectedComp: ScannedComponent | null = useMemo(
    () =>
      catalog.localComponents.find((c) => c.id === selectedCompId) ??
      catalog.localComponents[0] ??
      null,
    [catalog.localComponents, selectedCompId]
  );

  const effectiveProps = useMemo(() => {
    const out: Record<string, string> = {};
    if (!selectedComp) return out;
    for (const p of selectedComp.props) {
      out[p.name] = propValues[p.name] ?? p.defaultValue ?? p.options[0] ?? "";
    }
    return out;
  }, [selectedComp, propValues]);

  const handleSelectComp = (comp: ScannedComponent) => {
    setSelectedCompId(comp.id);
    const defaults: Record<string, string> = {};
    for (const p of comp.props) {
      defaults[p.name] = p.defaultValue ?? p.options[0] ?? "";
    }
    setPropValues(defaults);
  };

  const handleConnect = async (e: React.FormEvent) => {
    e.preventDefault();
    setConnecting(true);
    setErrorMsg(null);
    try {
      await onConnectStorybook(urlInput);
      setActiveMode("external");
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setConnecting(false);
    }
  };

  const generatedJsx = useMemo(() => {
    if (!selectedComp) return "";
    const propsAttrs = selectedComp.props
      .filter((p) => p.name !== "children" && effectiveProps[p.name])
      .map((p) => {
        const val = effectiveProps[p.name];
        if (p.propType === "boolean") {
          return val === "true" ? p.name : "";
        }
        return `${p.name}="${val}"`;
      })
      .filter(Boolean)
      .join(" ");

    const children = effectiveProps["children"];
    const openTag = propsAttrs
      ? `<${selectedComp.name} ${propsAttrs}>`
      : `<${selectedComp.name}>`;
    return children
      ? `${openTag}${children}</${selectedComp.name}>`
      : propsAttrs
        ? `<${selectedComp.name} ${propsAttrs} />`
        : `<${selectedComp.name} />`;
  }, [selectedComp, effectiveProps]);

  const copySnippet = async () => {
    if (!selectedComp) return;
    const imp =
      selectedComp.exportType === "default"
        ? `import ${selectedComp.name} from '${selectedComp.importPath}';`
        : `import { ${selectedComp.name} } from '${selectedComp.importPath}';`;
    await navigator.clipboard.writeText(`${imp}\n\n${generatedJsx}`);
    setCopiedJsx(true);
    setTimeout(() => setCopiedJsx(false), 1500);
  };

  return (
    <section
      aria-label="Storybook híbrido e Component Workbench"
      className="flex flex-1 flex-col overflow-hidden"
    >
      {/* Hybrid Storybook Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--ff-border)] bg-[var(--ff-panel)] px-5 py-3">
        <div className="flex items-center gap-3">
          <h1 className="text-sm font-semibold text-slate-100">
            Storybook &amp; Component Workbench
          </h1>
          <div className="flex rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-0.5 text-xs">
            <button
              type="button"
              onClick={() => setActiveMode("workbench")}
              className={`rounded-md px-2.5 py-1 font-medium ${
                activeMode === "workbench"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              Workbench Embutido ({catalog.localComponents.length})
            </button>
            <button
              type="button"
              onClick={() => setActiveMode("external")}
              className={`rounded-md px-2.5 py-1 font-medium ${
                activeMode === "external"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              Storybook Externo ({catalog.externalStories.length})
            </button>
          </div>
        </div>

        <form onSubmit={handleConnect} className="flex items-center gap-2">
          <label htmlFor="sb-url-input" className="visually-hidden">
            URL do servidor Storybook
          </label>
          <input
            id="sb-url-input"
            type="url"
            value={urlInput}
            onChange={(e) => setUrlInput(e.target.value)}
            placeholder="http://localhost:6006"
            className="w-56 rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-slate-200"
          />
          <button
            type="submit"
            disabled={connecting}
            className="flex min-h-8 items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            <Plug className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{connecting ? "Conectando..." : "Conectar Storybook"}</span>
          </button>
          {catalog.connectedUrl && (
            <button
              type="button"
              onClick={() => {
                onDisconnectStorybook();
                setActiveMode("workbench");
              }}
              aria-label="Desconectar Storybook externo"
              className="flex min-h-8 items-center gap-1 rounded-lg border border-[var(--ff-border)] px-2.5 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
            >
              <Unplug className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </form>
      </div>

      {errorMsg && (
        <div
          role="alert"
          className="border-b border-rose-500/30 bg-rose-500/10 px-5 py-2 text-xs text-rose-200"
        >
          {errorMsg}
        </div>
      )}

      {/* Mode A: External Storybook Live Iframe + Index Tree */}
      {activeMode === "external" ? (
        <div className="flex flex-1 overflow-hidden">
          <aside className="ff-scroll w-72 shrink-0 overflow-y-auto border-r border-[var(--ff-border)] bg-[var(--ff-panel)] p-3">
            <h2 className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Stories ({catalog.externalStories.length})
            </h2>
            {catalog.externalStories.length === 0 ? (
              <p className="text-xs text-slate-400">
                Informe a URL do seu Storybook rodando (ex.: <code>http://localhost:6006</code>) acima para ingerir <code>index.json</code> e renderizar suas stories reais aqui.
              </p>
            ) : (
              <ul className="space-y-1">
                {catalog.externalStories.map((story) => {
                  const active = selectedStory?.id === story.id;
                  return (
                    <li key={story.id}>
                      <button
                        type="button"
                        onClick={() => setSelectedStory(story)}
                        className={`flex w-full flex-col rounded-lg px-2.5 py-2 text-left text-xs ${
                          active
                            ? "bg-indigo-600/25 text-white ring-1 ring-indigo-500/50"
                            : "text-slate-300 hover:bg-slate-800/60"
                        }`}
                      >
                        <span className="text-[10px] text-slate-400">{story.title}</span>
                        <span className="font-medium">{story.name}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </aside>

          <div className="flex flex-1 flex-col bg-[#080a10]">
            {selectedStory ? (
              <>
                <div className="flex items-center justify-between border-b border-[var(--ff-border)] px-4 py-2 text-xs">
                  <span className="font-mono text-slate-300">
                    {selectedStory.title} / {selectedStory.name} ({selectedStory.id})
                  </span>
                  <button className="rounded-lg bg-indigo-500/15 px-3 py-2 text-xs text-indigo-200"
                    onClick={() => onUseInAgent(`Implemente a seleção usando a story “${selectedStory.title} / ${selectedStory.name}” (ID ${selectedStory.id}) como referência. Valide as props no projeto.`)}>
                    Usar no Agent
                  </button>
                  <a
                    href={selectedStory.iframeUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center gap-1 text-indigo-300 hover:text-indigo-200"
                  >
                    <span>Abrir iframe</span>
                    <ExternalLink className="h-3 w-3" aria-hidden="true" />
                  </a>
                </div>
                <iframe
                  title={`Storybook preview: ${selectedStory.title} - ${selectedStory.name}`}
                  src={selectedStory.iframeUrl}
                  className="h-full w-full flex-1 border-0 bg-white"
                />
              </>
            ) : (
              <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
                <BookOpen className="h-10 w-10 text-slate-600" aria-hidden="true" />
                <p className="mt-3 text-sm font-medium text-slate-300">
                  Nenhum Storybook conectado ainda
                </p>
                <p className="mt-1 max-w-md text-xs text-slate-400">
                  Você pode conectar seu Storybook existente ou usar a aba{" "}
                  <strong>Workbench Embutido</strong> para explorar e testar os componentes escaneados do repositório sem precisar instalar Storybook.
                </p>
              </div>
            )}
          </div>
        </div>
      ) : (
        /* Mode B: Built-in Lightweight Component Workbench */
        <div className="flex flex-1 overflow-hidden">
          <aside className="ff-scroll w-68 shrink-0 overflow-y-auto border-r border-[var(--ff-border)] bg-[var(--ff-panel)] p-3">
            <h2 className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Componentes do Design System
            </h2>
            <ul className="space-y-1">
              {catalog.localComponents.map((comp) => {
                const active = selectedComp?.id === comp.id;
                return (
                  <li key={comp.id}>
                    <button
                      type="button"
                      onClick={() => handleSelectComp(comp)}
                      className={`flex w-full flex-col rounded-lg px-2.5 py-2 text-left text-xs ${
                        active
                          ? "bg-indigo-600/25 text-white ring-1 ring-indigo-500/60"
                          : "text-slate-300 hover:bg-slate-800/60"
                      }`}
                    >
                      <span className="font-mono font-semibold">{comp.name}</span>
                      <span className="truncate font-mono text-[10px] text-slate-400">
                        {comp.importPath}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </aside>

          {selectedComp && (
            <div className="ff-scroll flex flex-1 flex-col gap-5 overflow-y-auto p-6">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <h2 className="font-mono text-lg font-bold text-slate-100">
                    &lt;{selectedComp.name} /&gt;
                  </h2>
                  {selectedComp.description && (
                    <p className="mt-1 text-xs text-slate-400">
                      {selectedComp.description}
                    </p>
                  )}
                  <p className="mt-1 font-mono text-[11px] text-indigo-300">
                    {selectedComp.filePath}
                  </p>
                </div>

                <button className="rounded-lg bg-indigo-500/15 px-3 py-2 text-xs text-indigo-200"
                  onClick={() => onUseInAgent(`Implemente a seleção com o componente de ${selectedComp.importPath}. Confira a API local e utilize esta configuração do Workbench como referência.\n${generatedJsx}`)}>
                  Usar no Agent
                </button>
                <button
                  type="button"
                  onClick={copySnippet}
                  className="flex min-h-8 items-center gap-1.5 rounded-lg border border-[var(--ff-border)] bg-[var(--ff-surface)] px-3 py-1.5 text-xs text-slate-200 hover:border-indigo-500/60"
                >
                  <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{copiedJsx ? "Copiado!" : "Copiar JSX + Import"}</span>
                </button>
              </div>

              {/* Interactive Live Preview Stage */}
              <div className="ff-canvas-grid flex min-h-48 items-center justify-center rounded-2xl border border-[var(--ff-border)] p-8">
                <DesignSystemPreview
                  componentName={selectedComp.name}
                  props={effectiveProps}
                  profile={activeDesignSystem}
                  preferStorybookIframe={false}
                />
              </div>

              {/* Interactive Props Controls + JSX Snippet */}
              <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
                <div className="rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-4">
                  <div className="mb-3 flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-400">
                    <Sliders className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    <span>Controles de Props ({selectedComp.props.length})</span>
                  </div>

                  {selectedComp.props.length === 0 ? (
                    <p className="text-xs text-slate-400">
                      Nenhuma interface <code>{selectedComp.name}Props</code> detectada automaticamente.
                    </p>
                  ) : (
                    <div className="space-y-3">
                      {selectedComp.props.map((p) => {
                        const fieldId = `wb-prop-${p.name}`;
                        const value = effectiveProps[p.name] ?? "";
                        return (
                          <div key={p.name}>
                            <div className="flex items-center justify-between">
                              <label
                                htmlFor={fieldId}
                                className="font-mono text-xs font-medium text-slate-200"
                              >
                                {p.name}
                                {p.required && <span className="ml-1 text-rose-400">*</span>}
                              </label>
                              <span className="font-mono text-[10px] text-slate-500">
                                {p.propType}
                              </span>
                            </div>

                            {p.options.length > 0 ? (
                              <select
                                id={fieldId}
                                value={value}
                                onChange={(e) =>
                                  setPropValues((prev) => ({
                                    ...prev,
                                    [p.name]: e.target.value,
                                  }))
                                }
                                className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-slate-100"
                              >
                                {p.options.map((opt) => (
                                  <option key={opt} value={opt}>
                                    {opt}
                                  </option>
                                ))}
                              </select>
                            ) : p.propType === "boolean" ? (
                              <div className="mt-1 flex items-center gap-2">
                                <input
                                  id={fieldId}
                                  type="checkbox"
                                  checked={value === "true"}
                                  onChange={(e) =>
                                    setPropValues((prev) => ({
                                      ...prev,
                                      [p.name]: e.target.checked ? "true" : "false",
                                    }))
                                  }
                                  className="h-4 w-4 rounded"
                                />
                                <span className="text-xs text-slate-400">
                                  {value === "true" ? "true" : "false"}
                                </span>
                              </div>
                            ) : (
                              <input
                                id={fieldId}
                                type="text"
                                value={value}
                                onChange={(e) =>
                                  setPropValues((prev) => ({
                                    ...prev,
                                    [p.name]: e.target.value,
                                  }))
                                }
                                className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 text-xs text-slate-100"
                              />
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                <div className="flex flex-col gap-3 rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-4">
                  <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-400">
                    <Code2 className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
                    <span>Uso JSX &amp; Código-Fonte</span>
                  </div>

                  <pre className="ff-scroll overflow-x-auto rounded-lg border border-[var(--ff-border)] bg-[#080a10] p-3 font-mono text-xs text-emerald-300">
                    {generatedJsx}
                  </pre>

                  <pre className="ff-scroll max-h-56 overflow-auto rounded-lg border border-[var(--ff-border)] bg-[#080a10] p-3 font-mono text-[11px] text-slate-300">
                    {selectedComp.sourcePreview}
                  </pre>
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
