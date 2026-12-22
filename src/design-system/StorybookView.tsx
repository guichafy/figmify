import { useMemo, useState } from "react";
import {
  BookOpen,
  Code2,
  Copy,
  Plug,
  Sliders,
  Unplug,
} from "lucide-react";
import { OpenStory, StoryPreview } from "./StoryPreview";
import { DesignSystemPreview } from "./DesignSystemPreview";
import { componentJsx, withImport } from "../lib/componentSnippet";
import type {
  DesignSystemProfile,
  ScannedComponent,
  StorybookCatalog,
} from "../types";

interface StorybookViewProps {
  onUseInAgent: (text: string) => void;
  activeDesignSystem: DesignSystemProfile | null;
  catalog: StorybookCatalog;
  onSelectRepo: () => void;
  onConnectStorybook: (url: string) => Promise<StorybookCatalog>;
  onDisconnectStorybook: () => Promise<void>;
}

export function StorybookView({
  onUseInAgent,
  activeDesignSystem,
  catalog,
  onSelectRepo,
  onConnectStorybook,
  onDisconnectStorybook,
}: StorybookViewProps) {
  const [urlInput, setUrlInput] = useState(
    catalog.connectedUrl ?? "http://localhost:6006"
  );
  const [pending, setPending] = useState<"connect" | "disconnect" | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [activeMode, setActiveMode] = useState<"workbench" | "external">(
    catalog.connectedUrl ? "external" : "workbench"
  );
  const [selectedCompId, setSelectedCompId] = useState<string | null>(
    catalog.localComponents[0]?.id ?? null
  );
  const [selectedStoryId, setSelectedStoryId] = useState<string | null>(null);
  const selectedStory = catalog.externalStories.find((story) => story.id === selectedStoryId)
    ?? catalog.externalStories[0];
  const [propValues, setPropValues] = useState<Record<string, string>>({});
  const [copiedJsx, setCopiedJsx] = useState(false);

  const selectedComp: ScannedComponent | null = useMemo(
    () =>
      catalog.localComponents.find((c) => c.id === selectedCompId) ??
      catalog.localComponents[0] ??
      null,
    [catalog.localComponents, selectedCompId]
  );

  const hasRepoComponents = catalog.localComponents.some((comp) => comp.id.startsWith("repo-"));
  const linkedStory = catalog.externalStories.find((story) => story.id === selectedComp?.storybookId);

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
    setPropValues({});
    setCopiedJsx(false);
  };

  const changeConnection = async (action: "connect" | "disconnect") => {
    if (pending) return;
    setPending(action);
    setErrorMsg(null);
    try {
      if (action === "connect") {
        const url = new URL(urlInput.trim());
        const previousUrl = catalog.connectedUrl;
        const connected = await onConnectStorybook(urlInput.trim());
        const storyId = url.searchParams.get("id") ??
          url.searchParams.get("path")?.match(/^\/(?:story|docs)\/([^/]+)/)?.[1];
        setSelectedStoryId(storyId ?? (connected.connectedUrl === previousUrl ? selectedStoryId : null));
        setUrlInput(connected.connectedUrl ?? urlInput);
        setActiveMode("external");
      } else {
        await onDisconnectStorybook();
        setSelectedStoryId(null);
        setActiveMode("workbench");
      }
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setPending(null);
    }
  };

  const generatedJsx = selectedComp
    ? componentJsx(selectedComp.name, effectiveProps, selectedComp.props)
    : "";

  const copySnippet = async () => {
    if (!selectedComp) return;
    setErrorMsg(null);
    try {
      await navigator.clipboard.writeText(withImport(selectedComp, generatedJsx));
      setCopiedJsx(true);
      setTimeout(() => setCopiedJsx(false), 1500);
    } catch {
      setErrorMsg("Não foi possível copiar o JSX. Selecione o código e copie manualmente.");
    }
  };

  return (
    <section
      aria-label="Storybook híbrido e Component Workbench"
      className="flex flex-1 flex-col overflow-hidden"
    >
      {/* Hybrid Storybook Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-panel px-5 py-3">
        <div className="flex items-center gap-3">
          <h1 className="text-sm font-semibold text-ink">
            Storybook
          </h1>
          <div className="flex rounded-lg bg-surface p-1 text-xs">
            <button
              type="button"
              aria-pressed={activeMode === "workbench"}
              onClick={() => setActiveMode("workbench")}
              className={`rounded-md px-2.5 py-1 font-medium ${
                activeMode === "workbench"
                  ? "bg-panel text-ink shadow-control"
                  : "text-muted hover:text-body"
              }`}
            >
              Componentes ({catalog.localComponents.length})
            </button>
            <button
              type="button"
              aria-pressed={activeMode === "external"}
              onClick={() => setActiveMode("external")}
              className={`rounded-md px-2.5 py-1 font-medium ${
                activeMode === "external"
                  ? "bg-panel text-ink shadow-control"
                  : "text-muted hover:text-body"
              }`}
            >
              Stories ({catalog.externalStories.length})
            </button>
          </div>
        </div>

        <form onSubmit={(e) => { e.preventDefault(); void changeConnection("connect"); }} className="flex items-center gap-2">
          <label htmlFor="sb-url-input" className="visually-hidden">
            URL do servidor Storybook
          </label>
          <input
            id="sb-url-input"
            required
            disabled={!!pending}
            type="url"
            value={urlInput}
            onChange={(e) => setUrlInput(e.target.value)}
            placeholder="http://localhost:6006"
            className="w-56 rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-body"
          />
          <button
            type="submit"
            disabled={!!pending || !urlInput.trim()}
            className="flex min-h-8 items-center gap-1.5 rounded-lg bg-action px-3 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50"
          >
            <Plug className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{pending === "connect" ? "Conectando…" : catalog.connectedUrl === urlInput.trim() ? "Atualizar" : "Conectar"}</span>
          </button>
          {catalog.connectedUrl && (
            <button
              type="button"
              onClick={() => void changeConnection("disconnect")}
              disabled={!!pending}
              title="Desconectar"
              aria-label="Desconectar Storybook externo"
              className="flex min-h-8 items-center gap-1 rounded-lg border border-line px-2.5 py-1.5 text-xs text-body hover:bg-surface"
            >
              <Unplug className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </form>
      </div>

      {errorMsg && (
        <div
          role="alert"
          className="border-b border-danger/30 bg-danger/8 px-5 py-2 text-xs text-danger"
        >
          {errorMsg}
        </div>
      )}

      {/* Mode A: External Storybook Live Iframe + Index Tree */}
      {activeMode === "external" ? (
        <div className="flex flex-1 overflow-hidden">
          <aside className="figmify-scroll w-72 shrink-0 overflow-y-auto border-r border-line bg-panel p-3">
            <h2 className="mb-2 text-[11px] font-semibold text-muted">
              Stories externas
            </h2>
            {catalog.externalStories.length === 0 ? (
              <p className="text-xs text-muted">
                Nenhuma story disponível.
              </p>
            ) : (
              <ul className="space-y-1">
                {catalog.externalStories.map((story) => {
                  const active = selectedStory?.id === story.id;
                  return (
                    <li key={story.id}>
                      <button
                        type="button"
                        aria-pressed={active}
                        onClick={() => setSelectedStoryId(story.id)}
                        className={`flex w-full flex-col rounded-lg px-2.5 py-2 text-left text-xs ${
                          active
                            ? "bg-selected text-accent"
                            : "text-body hover:bg-surface"
                        }`}
                      >
                        <span className="text-[10px] text-muted">{story.title}</span>
                        <span className="font-medium">{story.name}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </aside>

          <div className="flex min-w-0 flex-1 flex-col bg-workspace">
            {selectedStory ? (
              <>
                <div className="flex items-center gap-3 border-b border-line px-4 py-2 text-xs">
                  <span className="flex-1 truncate font-medium text-body" title={selectedStory.id}>
                    {selectedStory.title} / {selectedStory.name}
                  </span>
                  <button className="rounded-lg bg-selected px-3 py-2 text-xs text-accent"
                    onClick={() => onUseInAgent(`Implemente a seleção usando a story “${selectedStory.title} / ${selectedStory.name}” (ID ${selectedStory.id}) como referência. Valide as props no projeto.`)}>
                    Usar em Code
                  </button>
                  {!selectedStory.externalPreviewOnly && (
                    <OpenStory key={selectedStory.iframeUrl} story={selectedStory} />
                  )}
                </div>
                <StoryPreview
                  story={selectedStory}
                  className="h-full w-full flex-1 border-0 bg-white"
                />
              </>
            ) : (
              <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
                <BookOpen className="h-10 w-10 text-muted" aria-hidden="true" />
                <p className="mt-3 text-sm font-medium text-body">
                  {catalog.connectedUrl ? "O Storybook está vazio" : "Conecte seu Storybook"}
                </p>
                <p className="mt-1 max-w-md text-xs text-muted">
                  {catalog.connectedUrl
                    ? "Confira a publicação das stories e atualize o catálogo."
                    : "Informe o endereço do servidor acima ou explore os componentes locais."}
                </p>
              </div>
            )}
          </div>
        </div>
      ) : (
        /* Mode B: Built-in Lightweight Component Workbench */
        <div className="flex flex-1 overflow-hidden">
          <aside className="figmify-scroll w-68 shrink-0 overflow-y-auto border-r border-line bg-panel p-3">
            <h2 className="mb-2 text-[11px] font-semibold text-muted">
              Componentes do Design System
            </h2>
            <ul className="space-y-1">
              {catalog.localComponents.map((comp) => {
                const active = selectedComp?.id === comp.id;
                return (
                  <li key={comp.id}>
                    <button
                      type="button"
                      aria-pressed={active}
                      onClick={() => handleSelectComp(comp)}
                      className={`flex w-full flex-col rounded-lg px-2.5 py-2 text-left text-xs ${
                        active
                          ? "bg-selected text-accent"
                          : "text-body hover:bg-surface"
                      }`}
                    >
                      <span className="flex w-full items-center justify-between gap-2">
                        <span className="truncate font-mono font-semibold">{comp.name}</span>
                        {hasRepoComponents && !comp.id.startsWith("repo-") && (
                          <span className="text-[10px] text-muted">Perfil</span>
                        )}
                      </span>
                      <span className="max-w-full truncate font-mono text-[10px] text-muted">
                        {comp.importPath}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </aside>

          {!selectedComp ? (
            <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
              <Code2 className="mb-3 size-8 text-muted" aria-hidden="true" />
              <h2 className="text-sm font-medium text-ink">Nenhum componente local</h2>
              <p className="mt-1 text-xs text-muted">Selecione um projeto React para explorar e testar seus componentes.</p>
              <button type="button" onClick={onSelectRepo}
                className="mt-4 rounded-lg bg-action px-3 py-2 text-xs font-semibold text-white hover:bg-action-hover">
                Selecionar repositório
              </button>
            </div>
          ) : (
            <div className="figmify-scroll flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6">
              <div className="flex flex-wrap items-start gap-2">
                <div className="min-w-0 flex-1 break-words">
                  <h2 className="font-mono text-lg font-bold text-ink">
                    &lt;{selectedComp.name} /&gt;
                  </h2>
                  {selectedComp.description && (
                    <p className="mt-1 text-xs text-muted">
                      {selectedComp.description}
                    </p>
                  )}
                  <p className="mt-1 font-mono text-[11px] text-accent">
                    {selectedComp.filePath}
                  </p>
                </div>

                {linkedStory && (
                  <button
                    type="button"
                    className="rounded-lg px-3 py-2 text-xs text-accent hover:bg-selected"
                    onClick={() => {
                      setSelectedStoryId(linkedStory.id);
                      setActiveMode("external");
                    }}
                  >
                    Ver story
                  </button>
                )}
                <button className="rounded-lg bg-selected px-3 py-2 text-xs text-accent"
                  onClick={() => onUseInAgent(`Implemente a seleção com o componente de ${selectedComp.importPath}. Confira a API local e utilize esta configuração do Workbench como referência.\n${generatedJsx}`)}>
                  Usar em Code
                </button>
                <button
                  type="button"
                  onClick={copySnippet}
                  className="flex min-h-8 items-center gap-1.5 rounded-lg border border-line bg-surface px-3 py-1.5 text-xs text-body hover:border-accent/60"
                >
                  <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{copiedJsx ? "Copiado!" : "Copiar JSX"}</span>
                </button>
              </div>

              {/* Interactive Live Preview Stage */}
              <div className="figmify-canvas-grid flex min-h-48 items-center justify-center rounded-2xl border border-line p-8">
                <DesignSystemPreview
                  componentName={selectedComp.name}
                  props={effectiveProps}
                  profile={activeDesignSystem}
                  preferStorybookIframe={false}
                />
              </div>

              {/* Interactive Props Controls + JSX Snippet */}
              <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
                <div className="rounded-xl border border-line bg-panel p-4">
                  <div className="mb-3 flex items-center gap-1.5 text-xs font-semibold text-muted">
                    <Sliders className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                    <span>Props ({selectedComp.props.length})</span>
                  </div>

                  {selectedComp.props.length === 0 ? (
                    <p className="text-xs text-muted">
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
                                className="font-mono text-xs font-medium text-body"
                              >
                                {p.name}
                                {p.required && <span className="ml-1 text-danger">*</span>}
                              </label>
                              <span className="font-mono text-[10px] text-muted">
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
                                className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-ink"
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
                                <span className="text-xs text-muted">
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
                                className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                              />
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                <div className="flex flex-col gap-3 rounded-xl border border-line bg-panel p-4">
                  <div className="flex items-center gap-1.5 text-xs font-semibold text-muted">
                    <Code2 className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                    <span>JSX e código-fonte</span>
                  </div>

                  <pre className="figmify-scroll overflow-x-auto whitespace-pre-wrap [overflow-wrap:anywhere] rounded-lg border border-line bg-workspace p-3 font-mono text-xs text-success">
                    {generatedJsx}
                  </pre>

                  <pre className="figmify-scroll max-h-56 overflow-auto whitespace-pre-wrap [overflow-wrap:anywhere] rounded-lg border border-line bg-workspace p-3 font-mono text-[11px] text-body">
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
