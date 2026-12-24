import { useEffect, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Code2,
  Copy,
  Crosshair,
  Eye,
  EyeOff,
  FileCode2,
  LoaderCircle,
  Play,
  Plug,
  RotateCw,
  ShieldAlert,
  Sliders,
  Square,
  Terminal,
  Unplug,
  X,
} from "lucide-react";
import { OpenStory, StoryPreview } from "./StoryPreview";
import { DesignSystemPreview } from "./DesignSystemPreview";
import { LiveComponentPreview } from "./LiveComponentPreview";
import { componentJsx, withImport } from "../lib/componentSnippet";
import {
  classifyWorkbenchComponent,
  groupWorkbenchComponents,
  hasSimulatedPreview,
  isLivePreviewRunning,
  isRepoScannedComponent,
  resolveWorkbenchPreviewKind,
  type InspectorStateSnapshot,
  type WorkbenchInspectViewMode,
  type WorkbenchViewportPreset,
} from "../lib/storybookWorkbench";
import { api, isTauriRuntime } from "../lib/tauri";
import type {
  DesignSystemProfile,
  ScannedComponent,
  StorybookCatalog,
  WorkbenchPreviewSnapshot,
} from "../types";

interface StorybookViewProps {
  onUseInAgent: (text: string) => void;
  onOpenComponentCode?: (comp: ScannedComponent) => void | Promise<void>;
  activeDesignSystem: DesignSystemProfile | null;
  catalog: StorybookCatalog;
  onSelectRepo: () => void;
  onConnectStorybook: (url: string) => Promise<StorybookCatalog>;
  onDisconnectStorybook: () => Promise<void>;
}

const VIEWPORT_OPTIONS: { id: WorkbenchViewportPreset; label: string }[] = [
  { id: "desktop", label: "1440" },
  { id: "tablet", label: "768" },
  { id: "mobile", label: "390" },
];

export function StorybookView({
  onUseInAgent,
  onOpenComponentCode,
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

  const grouped = useMemo(
    () => groupWorkbenchComponents(catalog.localComponents, activeDesignSystem),
    [catalog.localComponents, activeDesignSystem]
  );
  const orderedComponents = useMemo(
    () => [...grouped.designSystem, ...grouped.project],
    [grouped]
  );

  const [selectedCompId, setSelectedCompId] = useState<string | null>(
    orderedComponents[0]?.id ?? null
  );
  const [selectedStoryId, setSelectedStoryId] = useState<string | null>(null);
  const selectedStory =
    catalog.externalStories.find((story) => story.id === selectedStoryId) ??
    catalog.externalStories[0];
  const [propValues, setPropValues] = useState<Record<string, string>>({});
  const [copiedJsx, setCopiedJsx] = useState(false);
  const [preferStorybook, setPreferStorybook] = useState(true);
  const [preferLiveForDs, setPreferLiveForDs] = useState(false);

  const [livePreview, setLivePreview] = useState<WorkbenchPreviewSnapshot | null>(null);
  const [liveActionPending, setLiveActionPending] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [confirmError, setConfirmError] = useState<string | null>(null);
  const [propsModalOpen, setPropsModalOpen] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);

  // React DevTools-style live inspector state
  const [inspectorState, setInspectorState] = useState<InspectorStateSnapshot | null>(null);
  const [instanceIndex, setInstanceIndex] = useState(0);
  const [viewport, setViewport] = useState<WorkbenchViewportPreset>("desktop");
  const [viewMode, setViewMode] = useState<WorkbenchInspectViewMode>("context");
  const [highlight, setHighlight] = useState(true);
  const [pickMode, setPickMode] = useState(false);
  const [rescanNonce, setRescanNonce] = useState(0);

  const trustDialogRef = useRef<HTMLDialogElement>(null);
  const propsDialogRef = useRef<HTMLDialogElement>(null);

  const selectedComp: ScannedComponent | null = useMemo(
    () =>
      orderedComponents.find((c) => c.id === selectedCompId) ??
      orderedComponents[0] ??
      null,
    [orderedComponents, selectedCompId]
  );

  const selectedGroup = useMemo(
    () =>
      selectedComp
        ? classifyWorkbenchComponent(selectedComp, activeDesignSystem)
        : "design-system",
    [selectedComp, activeDesignSystem]
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void api
      .workbenchPreviewState()
      .then((snap) => {
        if (active) setLivePreview(snap);
      })
      .catch(() => {});

    void api
      .listenWorkbenchPreviewUpdates((snap) => {
        if (active) {
          setLivePreview(snap);
          if (snap.status !== "running") {
            setInspectorState(null);
            setPickMode(false);
          }
        }
      })
      .then((fn) => {
        if (!active) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      active = false;
      unlisten?.();
    };
  }, [catalog.localComponents.length]);

  useEffect(() => {
    const dialog = trustDialogRef.current;
    if (!dialog) return;
    if (confirmOpen && !dialog.open) {
      dialog.showModal();
    } else if (!confirmOpen && dialog.open) {
      dialog.close();
    }
  }, [confirmOpen]);

  useEffect(() => {
    const dialog = propsDialogRef.current;
    if (!dialog) return;
    if (propsModalOpen && !dialog.open) {
      dialog.showModal();
    } else if (!propsModalOpen && dialog.open) {
      dialog.close();
    }
  }, [propsModalOpen]);

  const linkedStory = catalog.externalStories.find(
    (story) => story.id === selectedComp?.storybookId
  );

  const effectiveProps = useMemo(() => {
    const out: Record<string, string> = {};
    if (!selectedComp) return out;
    for (const p of selectedComp.props) {
      out[p.name] = propValues[p.name] ?? p.defaultValue ?? p.options[0] ?? "";
    }
    return out;
  }, [selectedComp, propValues]);

  const handleSelectComp = (
    comp: ScannedComponent,
    nextInstanceIndex = 0,
    keepLiveForDs = false
  ) => {
    setSelectedCompId(comp.id);
    setInstanceIndex(nextInstanceIndex);
    setPropValues({});
    setCopiedJsx(false);
    setPreferLiveForDs(keepLiveForDs);
  };

  const handlePickFromPreview = (componentId: string, pickedInstanceIndex: number) => {
    setPickMode(false);
    const comp = orderedComponents.find((c) => c.id === componentId);
    if (comp) {
      // User explicitly clicked this component inside the live app: keep live inspection active.
      handleSelectComp(comp, pickedInstanceIndex, true);
    }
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
        const storyId =
          url.searchParams.get("id") ??
          url.searchParams.get("path")?.match(/^\/(?:story|docs)\/([^/]+)/)?.[1];
        setSelectedStoryId(
          storyId ?? (connected.connectedUrl === previousUrl ? selectedStoryId : null)
        );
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

  const startLivePreview = async (trust: boolean) => {
    const plan = livePreview?.plan;
    if (!plan || liveActionPending) return;
    setLiveActionPending(true);
    setErrorMsg(null);
    setConfirmError(null);
    try {
      const snap = await api.startWorkbenchPreview(plan.revision, trust);
      setLivePreview(snap);
      setConfirmOpen(false);
      if (snap.status === "error") {
        setLogsOpen(true);
      }
    } catch (err) {
      const message = String(err);
      if (confirmOpen) {
        setConfirmError(message);
      } else {
        setErrorMsg(message);
      }
    } finally {
      setLiveActionPending(false);
    }
  };

  const requestStartLivePreview = () => {
    const plan = livePreview?.plan;
    if (!plan || liveActionPending) return;
    setConfirmError(null);
    if (!plan.trusted) {
      setConfirmOpen(true);
      return;
    }
    void startLivePreview(false);
  };

  const handleStopLivePreview = async () => {
    if (liveActionPending) return;
    setLiveActionPending(true);
    setErrorMsg(null);
    try {
      const snap = await api.stopWorkbenchPreview();
      setLivePreview(snap);
      setInspectorState(null);
      setPickMode(false);
      setPreferLiveForDs(false);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setLiveActionPending(false);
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

  const liveRunning = isLivePreviewRunning(livePreview);
  const liveBusy =
    liveActionPending ||
    livePreview?.status === "starting" ||
    livePreview?.status === "stopping";
  const selectedIsRepo = selectedComp ? isRepoScannedComponent(selectedComp) : false;

  const previewKind = selectedComp
    ? resolveWorkbenchPreviewKind({
        componentName: selectedComp.name,
        componentGroup: selectedGroup,
        isRepoComponent: selectedIsRepo,
        hasLinkedStory: Boolean(linkedStory),
        preferStorybook,
        livePreviewReady: liveRunning,
        preferLiveForDesignSystem: preferLiveForDs,
      })
    : "unavailable";

  const canToggleDsLive = Boolean(
    selectedComp &&
      selectedGroup === "design-system" &&
      selectedIsRepo &&
      liveRunning &&
      hasSimulatedPreview(selectedComp.name) &&
      previewKind !== "storybook"
  );

  const activeInspector =
    selectedComp && inspectorState && inspectorState.componentId === selectedComp.id
      ? inspectorState
      : null;
  const mountedCounts = inspectorState?.mountedCounts ?? {};
  const instanceCount = activeInspector?.instanceCount ?? 0;
  const safeInstanceIndex =
    instanceCount > 0 ? Math.min(instanceIndex, instanceCount - 1) : 0;
  const totalPropsCount =
    (selectedComp?.props.length ?? 0) ||
    (previewKind === "live" ? activeInspector?.runtimeProps.length ?? 0 : 0);

  const unavailableHint = selectedIsRepo
    ? livePreview?.plan
      ? "O Workbench estático não executa o app. Inicie a prévia real para rodar a aplicação e destacar este componente no DOM (estilo React DevTools) ou conecte um Storybook."
      : livePreview?.unsupportedReason ??
        "O Workbench estático não executa o código TSX/CSS deste componente. Conecte um Storybook externo para prévia real."
    : "Este item do perfil não possui renderização simulada no Workbench estático.";

  const renderSidebarGroup = (
    id: string,
    title: string,
    items: ScannedComponent[]
  ) => {
    if (items.length === 0) return null;
    return (
      <div className="mb-4 last:mb-0">
        <h2
          id={id}
          className="mb-2 flex items-center justify-between text-[11px] font-semibold text-muted"
        >
          <span>{title}</span>
          <span className="font-mono text-[10px] font-normal">{items.length}</span>
        </h2>
        <ul aria-labelledby={id} className="space-y-1">
          {items.map((comp) => {
            const active = selectedComp?.id === comp.id;
            const isProfileOnly = !isRepoScannedComponent(comp);
            const hasStory = catalog.externalStories.some(
              (story) => story.id === comp.storybookId
            );
            const domCount = liveRunning ? mountedCounts[comp.id] ?? 0 : 0;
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
                    <span className="truncate font-mono font-semibold">
                      {comp.name}
                    </span>
                    <span className="flex shrink-0 items-center gap-1">
                      {domCount > 0 && (
                        <span
                          title={`${domCount} instância(s) montada(s) na tela atual`}
                          className="rounded bg-success/12 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-success"
                        >
                          ×{domCount}
                        </span>
                      )}
                      {hasStory && (
                        <span className="rounded bg-accent/12 px-1.5 py-0.5 text-[9px] font-medium text-accent">
                          Story
                        </span>
                      )}
                      {isProfileOnly && (
                        <span className="text-[10px] text-muted">Perfil</span>
                      )}
                    </span>
                  </span>
                  <span className="max-w-full truncate font-mono text-[10px] text-muted">
                    {comp.importPath}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    );
  };

  return (
    <section
      aria-label="Storybook híbrido e Component Workbench"
      className="flex flex-1 flex-col overflow-hidden"
    >
      {/* Hybrid Storybook Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-panel px-5 py-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-sm font-semibold text-ink">Storybook</h1>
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

          {activeMode === "workbench" && livePreview?.plan && (
            <div className="flex items-center gap-1.5">
              {liveRunning ? (
                <>
                  <span className="inline-flex items-center gap-1.5 rounded-lg border border-success/35 bg-success/10 px-2.5 py-1 text-xs font-medium text-success">
                    <span
                      className="h-1.5 w-1.5 rounded-full bg-success"
                      aria-hidden="true"
                    />
                    Prévia real · :{livePreview.port}
                  </span>
                  <button
                    type="button"
                    disabled={liveBusy}
                    onClick={() => void handleStopLivePreview()}
                    className="flex min-h-7 items-center gap-1 rounded-lg border border-line bg-surface px-2.5 py-1 text-xs text-body hover:bg-hover disabled:opacity-50"
                  >
                    <Square className="h-3 w-3" aria-hidden="true" />
                    <span>Parar prévia</span>
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  disabled={liveBusy}
                  onClick={requestStartLivePreview}
                  className="flex min-h-7 items-center gap-1.5 rounded-lg border border-accent/40 bg-selected px-2.5 py-1 text-xs font-medium text-accent hover:border-accent disabled:opacity-50"
                >
                  {liveBusy ? (
                    <LoaderCircle className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                  ) : (
                    <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  )}
                  <span>
                    {liveBusy ? "Iniciando prévia…" : "Iniciar prévia real"}
                  </span>
                </button>
              )}
              {livePreview.logs.length > 0 && (
                <button
                  type="button"
                  aria-expanded={logsOpen}
                  onClick={() => setLogsOpen((open) => !open)}
                  className="flex min-h-7 items-center gap-1 rounded-lg border border-line px-2 py-1 text-xs text-muted hover:bg-surface hover:text-body"
                >
                  <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Saída</span>
                </button>
              )}
            </div>
          )}
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            void changeConnection("connect");
          }}
          className="flex items-center gap-2"
        >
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
            <span>
              {pending === "connect"
                ? "Conectando…"
                : catalog.connectedUrl === urlInput.trim()
                  ? "Atualizar"
                  : "Conectar"}
            </span>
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

      {activeMode === "workbench" && livePreview?.status === "error" && livePreview.error && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-2 border-b border-danger/30 bg-danger/8 px-5 py-2 text-xs text-danger"
        >
          <span>{livePreview.error}</span>
          {livePreview.logs.length > 0 && (
            <button
              type="button"
              onClick={() => setLogsOpen((open) => !open)}
              className="font-medium underline"
            >
              {logsOpen ? "Ocultar saída" : "Ver saída"}
            </button>
          )}
        </div>
      )}

      {activeMode === "workbench" && logsOpen && livePreview && (
        <div
          role="region"
          aria-label="Saída da prévia real"
          className="border-b border-line bg-panel px-5 py-3"
        >
          <div className="mb-1.5 flex items-center justify-between text-xs font-medium text-muted">
            <span>Saída da prévia real (Vite)</span>
            <button
              type="button"
              onClick={() => setLogsOpen(false)}
              className="text-xs text-body hover:underline"
            >
              Fechar
            </button>
          </div>
          <pre className="figmify-scroll max-h-36 overflow-auto rounded-lg border border-line bg-workspace p-2.5 font-mono text-[11px] leading-relaxed text-body">
            {livePreview.logs.length === 0
              ? "Nenhuma saída registrada."
              : livePreview.logs.map((line) => line.text).join("\n")}
          </pre>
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
              <p className="text-xs text-muted">Nenhuma story disponível.</p>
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
                  <span
                    className="flex-1 truncate font-medium text-body"
                    title={selectedStory.id}
                  >
                    {selectedStory.title} / {selectedStory.name}
                  </span>
                  <button
                    type="button"
                    className="rounded-lg bg-selected px-3 py-2 text-xs text-accent"
                    onClick={() =>
                      onUseInAgent(
                        `Implemente a seleção usando a story “${selectedStory.title} / ${selectedStory.name}” (ID ${selectedStory.id}) como referência. Valide as props no projeto.`
                      )
                    }
                  >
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
                  {catalog.connectedUrl
                    ? "O Storybook está vazio"
                    : "Conecte seu Storybook"}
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
        /* Mode B: Simplified full-canvas Workbench + Live React DOM Inspector */
        <div className="flex flex-1 overflow-hidden">
          <aside className="figmify-scroll w-68 shrink-0 overflow-y-auto border-r border-line bg-panel p-3">
            {renderSidebarGroup(
              "wb-group-ds",
              "Design System",
              grouped.designSystem
            )}
            {renderSidebarGroup(
              "wb-group-project",
              "Componentes do projeto",
              grouped.project
            )}
          </aside>

          {!selectedComp ? (
            <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
              <Code2 className="mb-3 size-8 text-muted" aria-hidden="true" />
              <h2 className="text-sm font-medium text-ink">
                Nenhum componente local
              </h2>
              <p className="mt-1 text-xs text-muted">
                Selecione um projeto React para explorar e testar seus componentes.
              </p>
              <button
                type="button"
                onClick={onSelectRepo}
                className="mt-4 rounded-lg bg-action px-3 py-2 text-xs font-semibold text-white hover:bg-action-hover"
              >
                Selecionar repositório
              </button>
            </div>
          ) : (
            <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-4 overflow-hidden p-5">
              <div className="flex shrink-0 flex-wrap items-center gap-2">
                <div className="min-w-0 flex-1 break-words">
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="font-mono text-lg font-bold text-ink">
                      &lt;{selectedComp.name} /&gt;
                    </h2>
                    <span className="rounded-full border border-line bg-surface px-2 py-0.5 text-[10px] font-medium text-muted">
                      {selectedGroup === "design-system"
                        ? selectedIsRepo
                          ? "Design System"
                          : "Perfil do Design System"
                        : "Componente do projeto"}
                    </span>
                  </div>
                  <p className="mt-0.5 truncate font-mono text-[11px] text-accent" title={selectedComp.filePath || selectedComp.importPath}>
                    {selectedComp.filePath || selectedComp.importPath}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    aria-label="Props do componente"
                    title="Inspecionar e configurar props"
                    onClick={() => setPropsModalOpen(true)}
                    className="relative flex min-h-8 items-center gap-1.5 rounded-lg border border-line bg-surface px-2.5 py-1.5 text-xs text-body hover:border-accent/60 hover:text-ink"
                  >
                    <Sliders className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                    {totalPropsCount > 0 && (
                      <span className="font-mono text-[11px] font-medium text-muted">
                        {totalPropsCount}
                      </span>
                    )}
                  </button>

                  {onOpenComponentCode && (
                    <button
                      type="button"
                      aria-label="Abrir código em Code"
                      title="Abrir código-fonte na aba Code (inclui dependências)"
                      onClick={() => void onOpenComponentCode(selectedComp)}
                      className="flex min-h-8 items-center justify-center rounded-lg border border-line bg-surface px-2.5 py-1.5 text-xs text-body hover:border-accent/60 hover:text-ink"
                    >
                      <FileCode2 className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                    </button>
                  )}

                  {linkedStory && (
                    <button
                      type="button"
                      className="rounded-lg px-2.5 py-1.5 text-xs text-accent hover:bg-selected"
                      onClick={() => {
                        setSelectedStoryId(linkedStory.id);
                        setActiveMode("external");
                      }}
                    >
                      Ver story
                    </button>
                  )}

                  <button
                    type="button"
                    className="rounded-lg bg-selected px-3 py-1.5 text-xs font-medium text-accent hover:brightness-95"
                    onClick={() =>
                      onUseInAgent(
                        `Implemente a seleção com o componente de ${selectedComp.importPath}. Confira a API local e utilize esta configuração do Workbench como referência.\n${generatedJsx}`
                      )
                    }
                  >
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
              </div>

              {/* Full-canvas Preview Stage */}
              <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-line bg-panel">
                <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-line bg-surface/60 px-4 py-2 text-xs">
                  <div className="flex flex-wrap items-center gap-2">
                    {previewKind === "live" && (
                      <>
                        <span className="inline-flex items-center gap-1.5 rounded-full bg-success/12 px-2.5 py-0.5 text-[11px] font-medium text-success">
                          <span
                            className="h-1.5 w-1.5 rounded-full bg-success"
                            aria-hidden="true"
                          />
                          Prévia real (App + Inspetor React)
                        </span>
                        {instanceCount > 1 && (
                          <div
                            role="group"
                            aria-label="Instância no DOM"
                            className="inline-flex items-center gap-0.5 rounded-md border border-line bg-workspace px-1 py-0.5 font-mono text-[11px] text-body"
                          >
                            <button
                              type="button"
                              aria-label="Instância anterior"
                              onClick={() =>
                                setInstanceIndex((idx) =>
                                  idx <= 0 ? instanceCount - 1 : idx - 1
                                )
                              }
                              className="rounded p-0.5 hover:bg-surface"
                            >
                              <ChevronLeft className="h-3 w-3" aria-hidden="true" />
                            </button>
                            <span className="px-1">
                              {safeInstanceIndex + 1} / {instanceCount}
                            </span>
                            <button
                              type="button"
                              aria-label="Próxima instância"
                              onClick={() =>
                                setInstanceIndex((idx) => (idx + 1) % instanceCount)
                              }
                              className="rounded p-0.5 hover:bg-surface"
                            >
                              <ChevronRight className="h-3 w-3" aria-hidden="true" />
                            </button>
                          </div>
                        )}
                        {activeInspector?.rect && (
                          <span className="font-mono text-[11px] text-muted">
                            {activeInspector.rect.width} × {activeInspector.rect.height} px
                          </span>
                        )}
                      </>
                    )}
                    {previewKind === "storybook" && (
                      <span className="inline-flex items-center gap-1.5 rounded-full bg-success/12 px-2.5 py-0.5 text-[11px] font-medium text-success">
                        <span
                          className="h-1.5 w-1.5 rounded-full bg-success"
                          aria-hidden="true"
                        />
                        Prévia real (Storybook)
                      </span>
                    )}
                    {previewKind === "simulated" && (
                      <>
                        <span className="inline-flex items-center gap-1.5 rounded-full bg-warning/12 px-2.5 py-0.5 text-[11px] font-medium text-warning">
                          Prévia simulada
                        </span>
                        <span className="text-[11px] text-muted">
                          {selectedIsRepo
                            ? "Simulação genérica do perfil — não executa o código do repositório."
                            : "Simulação genérica do perfil ativo."}
                        </span>
                      </>
                    )}
                    {previewKind === "unavailable" && (
                      <span className="inline-flex items-center gap-1.5 rounded-full bg-surface px-2.5 py-0.5 text-[11px] font-medium text-muted">
                        Sem prévia estática
                      </span>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5">
                    {linkedStory && (
                      <div
                        role="group"
                        aria-label="Origem da prévia"
                        className="flex rounded-md border border-line bg-workspace p-0.5 text-[11px]"
                      >
                        <button
                          type="button"
                          aria-pressed={preferStorybook}
                          onClick={() => setPreferStorybook(true)}
                          className={`rounded px-2 py-0.5 ${
                            preferStorybook
                              ? "bg-panel font-medium text-ink shadow-xs"
                              : "text-muted hover:text-body"
                          }`}
                        >
                          Storybook
                        </button>
                        <button
                          type="button"
                          aria-pressed={!preferStorybook}
                          onClick={() => setPreferStorybook(false)}
                          className={`rounded px-2 py-0.5 ${
                            !preferStorybook
                              ? "bg-panel font-medium text-ink shadow-xs"
                              : "text-muted hover:text-body"
                          }`}
                        >
                          Workbench
                        </button>
                      </div>
                    )}

                    {canToggleDsLive && (
                      <div
                        role="group"
                        aria-label="Prévia do Design System"
                        className="flex rounded-md border border-line bg-workspace p-0.5 text-[11px]"
                      >
                        <button
                          type="button"
                          aria-pressed={!preferLiveForDs}
                          onClick={() => setPreferLiveForDs(false)}
                          className={`rounded px-2 py-0.5 ${
                            !preferLiveForDs
                              ? "bg-panel font-medium text-ink shadow-xs"
                              : "text-muted hover:text-body"
                          }`}
                        >
                          Design System
                        </button>
                        <button
                          type="button"
                          aria-pressed={preferLiveForDs}
                          onClick={() => setPreferLiveForDs(true)}
                          className={`rounded px-2 py-0.5 ${
                            preferLiveForDs
                              ? "bg-panel font-medium text-ink shadow-xs"
                              : "text-muted hover:text-body"
                          }`}
                        >
                          No app
                        </button>
                      </div>
                    )}

                    {previewKind === "live" && (
                      <>
                        <button
                          type="button"
                          aria-pressed={pickMode}
                          onClick={() => setPickMode((v) => !v)}
                          title="Selecionar componente clicando no preview (estilo React DevTools)"
                          className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium ${
                            pickMode
                              ? "border-success/50 bg-success/12 text-success"
                              : "border-line bg-workspace text-body hover:bg-surface"
                          }`}
                        >
                          <Crosshair className="h-3 w-3" aria-hidden="true" />
                          <span>Inspecionar</span>
                        </button>

                        <div
                          role="group"
                          aria-label="Modo de visualização"
                          className="flex rounded-md border border-line bg-workspace p-0.5 text-[11px]"
                        >
                          <button
                            type="button"
                            aria-pressed={viewMode === "context"}
                            onClick={() => setViewMode("context")}
                            className={`rounded px-2 py-0.5 ${
                              viewMode === "context"
                                ? "bg-panel font-medium text-ink shadow-xs"
                                : "text-muted hover:text-body"
                            }`}
                          >
                            Na página
                          </button>
                          <button
                            type="button"
                            disabled={instanceCount === 0}
                            aria-pressed={viewMode === "focus"}
                            onClick={() => setViewMode("focus")}
                            className={`rounded px-2 py-0.5 disabled:opacity-40 ${
                              viewMode === "focus"
                                ? "bg-panel font-medium text-ink shadow-xs"
                                : "text-muted hover:text-body"
                            }`}
                          >
                            Focar
                          </button>
                        </div>

                        <button
                          type="button"
                          aria-pressed={highlight}
                          title={highlight ? "Ocultar destaque no DOM" : "Mostrar destaque no DOM"}
                          onClick={() => setHighlight((v) => !v)}
                          className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] ${
                            highlight
                              ? "border-accent/40 bg-selected text-accent"
                              : "border-line bg-workspace text-muted hover:text-body"
                          }`}
                        >
                          {highlight ? (
                            <Eye className="h-3 w-3" aria-hidden="true" />
                          ) : (
                            <EyeOff className="h-3 w-3" aria-hidden="true" />
                          )}
                          <span>Destaque</span>
                        </button>

                        <div
                          role="group"
                          aria-label="Viewport da prévia"
                          className="flex rounded-md border border-line bg-workspace p-0.5 text-[11px]"
                        >
                          {VIEWPORT_OPTIONS.map((opt) => (
                            <button
                              key={opt.id}
                              type="button"
                              aria-pressed={viewport === opt.id}
                              onClick={() => setViewport(opt.id)}
                              className={`rounded px-2 py-0.5 ${
                                viewport === opt.id
                                  ? "bg-panel font-medium text-ink shadow-xs"
                                  : "text-muted hover:text-body"
                              }`}
                            >
                              {opt.label}
                            </button>
                          ))}
                        </div>

                        <button
                          type="button"
                          title="Reescanear árvore React"
                          aria-label="Reescanear árvore React"
                          onClick={() => setRescanNonce((n) => n + 1)}
                          className="rounded-md border border-line bg-workspace p-1 text-body hover:bg-surface"
                        >
                          <RotateCw className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {previewKind === "storybook" && linkedStory ? (
                  <StoryPreview
                    story={linkedStory}
                    className="min-h-0 w-full flex-1 border-0 bg-white"
                  />
                ) : previewKind === "live" && liveRunning ? (
                  <LiveComponentPreview
                    baseUrl={livePreview.baseUrl}
                    token={livePreview.token}
                    component={selectedComp}
                    instanceIndex={safeInstanceIndex}
                    viewport={viewport}
                    viewMode={viewMode}
                    highlight={highlight}
                    pickMode={pickMode}
                    rescanNonce={rescanNonce}
                    inspectorState={inspectorState}
                    onInspectorState={setInspectorState}
                    onPickComponent={handlePickFromPreview}
                  />
                ) : (
                  <div className="figmify-canvas-grid flex min-h-0 flex-1 items-center justify-center p-8">
                    <DesignSystemPreview
                      componentName={selectedComp.name}
                      props={effectiveProps}
                      profile={activeDesignSystem}
                      preferStorybookIframe={false}
                      unavailableHint={unavailableHint}
                      onStartLivePreview={
                        selectedIsRepo && livePreview?.plan
                          ? requestStartLivePreview
                          : undefined
                      }
                      livePreviewPending={liveBusy}
                    />
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Props Modal triggered from header icon */}
      <dialog
        ref={propsDialogRef}
        className="figmify-dialog"
        aria-labelledby="workbench-props-title"
        onCancel={() => setPropsModalOpen(false)}
      >
        {selectedComp && (
          <>
            <div className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-6 py-4">
              <div className="min-w-0">
                <h2
                  id="workbench-props-title"
                  className="flex items-center gap-2 text-base font-semibold text-ink"
                >
                  <Sliders className="h-4 w-4 text-accent" aria-hidden="true" />
                  <span className="truncate font-mono">
                    Props · &lt;{selectedComp.name} /&gt;
                  </span>
                </h2>
                {selectedComp.description && (
                  <p className="mt-0.5 text-xs text-muted">
                    {selectedComp.description}
                  </p>
                )}
              </div>
              <button
                type="button"
                aria-label="Fechar props"
                onClick={() => setPropsModalOpen(false)}
                className="rounded-lg p-1.5 text-muted hover:bg-hover hover:text-ink"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="figmify-scroll space-y-4 overflow-y-auto p-6">
              {previewKind === "live" &&
                activeInspector &&
                activeInspector.runtimeProps.length > 0 && (
                  <div className="rounded-xl border border-line bg-surface/60 p-3.5">
                    <div className="mb-2 text-xs font-semibold text-body">
                      Props em execução no DOM
                      {instanceCount > 1 ? ` (instância #${safeInstanceIndex + 1})` : ""}
                    </div>
                    <dl className="space-y-1.5 font-mono text-xs">
                      {activeInspector.runtimeProps.map((rp) => (
                        <div
                          key={rp.name}
                          className="flex items-start justify-between gap-3"
                        >
                          <dt className="shrink-0 text-accent">{rp.name}</dt>
                          <dd className="truncate text-right text-body" title={rp.value}>
                            {rp.value}
                          </dd>
                        </div>
                      ))}
                    </dl>
                  </div>
                )}

              {selectedComp.props.length === 0 ? (
                <p className="text-xs text-muted">
                  Nenhuma interface <code>{selectedComp.name}Props</code> detectada
                  automaticamente.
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
                            {p.required && (
                              <span className="ml-1 text-danger">*</span>
                            )}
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

              <div>
                <div className="mb-1.5 text-[11px] font-medium text-muted">
                  JSX gerado
                </div>
                <pre className="figmify-scroll overflow-x-auto whitespace-pre-wrap [overflow-wrap:anywhere] rounded-lg border border-line bg-workspace p-3 font-mono text-xs text-success">
                  {generatedJsx}
                </pre>
              </div>
            </div>

            <div className="flex shrink-0 items-center justify-end gap-2 border-t border-line px-6 py-4 text-xs font-medium">
              <button
                type="button"
                onClick={copySnippet}
                className="flex items-center gap-1.5 rounded-lg border border-line bg-surface px-3 py-2 text-body hover:border-accent/60"
              >
                <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{copiedJsx ? "Copiado!" : "Copiar JSX"}</span>
              </button>
              <button
                type="button"
                onClick={() => setPropsModalOpen(false)}
                className="rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
              >
                Fechar
              </button>
            </div>
          </>
        )}
      </dialog>

      {/* First-time trust confirmation dialog for real Vite app + React inspector */}
      <dialog
        ref={trustDialogRef}
        className="figmify-dialog"
        aria-labelledby="workbench-preview-trust-title"
        onCancel={(event) => {
          if (liveActionPending) {
            event.preventDefault();
            return;
          }
          setConfirmOpen(false);
          setConfirmError(null);
        }}
      >
        {livePreview?.plan && (
          <>
            <div className="figmify-scroll space-y-4 overflow-y-auto p-6 text-[13px] leading-relaxed text-body">
              <div>
                <h2
                  id="workbench-preview-trust-title"
                  className="text-base font-semibold text-ink"
                >
                  Iniciar prévia real com inspetor React ({livePreview.plan.frameworkLabel})
                </h2>
                <p className="mt-1 wrap-anywhere text-muted">
                  {livePreview.plan.repoPath}
                  {livePreview.plan.projectRootRelative
                    ? ` / ${livePreview.plan.projectRootRelative}`
                    : ""}
                </p>
              </div>

              <p>
                A prévia real executa a aplicação completa (<code>{livePreview.plan.entryHtmlFile}</code>)
                com a configuração do Vite deste repositório em <code>127.0.0.1</code> e adiciona
                apenas um inspetor visual da árvore React (estilo React DevTools), sem criar ou
                alterar nenhum arquivo dentro do projeto. Confirme que você confia neste
                repositório antes da primeira execução.
              </p>

              <div className="space-y-2 rounded-lg bg-surface p-4">
                <div className="text-xs font-medium text-muted">Ambiente</div>
                <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
                  <code>{livePreview.plan.displayCommand}</code>
                </pre>
                {livePreview.plan.viteConfigFile && (
                  <p className="text-xs text-muted">
                    Configuração detectada:{" "}
                    <code>{livePreview.plan.viteConfigFile}</code>
                  </p>
                )}
                <p className="text-xs text-muted">
                  Entrada da aplicação: <code>{livePreview.plan.entryHtmlFile}</code>
                </p>
              </div>

              {livePreview.plan.warnings.length > 0 && (
                <div className="space-y-1.5 rounded-lg border border-warning/30 bg-warning/10 p-3 text-xs text-warning">
                  {livePreview.plan.warnings.map((warning, idx) => (
                    <p key={idx} className="flex items-start gap-2">
                      <ShieldAlert
                        size={14}
                        className="mt-0.5 shrink-0"
                        aria-hidden="true"
                      />
                      <span>{warning}</span>
                    </p>
                  ))}
                </div>
              )}

              {confirmError && (
                <p role="alert" className="text-xs text-danger">
                  {confirmError}
                </p>
              )}

              <p className="text-xs text-muted">
                O Figmify lembra esta aprovação neste computador enquanto{" "}
                <code>package.json</code> e a configuração do Vite não mudarem. Ao
                trocar de projeto ou fechar o aplicativo, o servidor da prévia é
                encerrado automaticamente.
              </p>
            </div>

            <div className="flex shrink-0 justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
              <button
                type="button"
                className="rounded-lg px-4 py-2 hover:bg-hover"
                disabled={liveActionPending}
                onClick={() => {
                  setConfirmOpen(false);
                  setConfirmError(null);
                }}
              >
                Cancelar
              </button>
              <button
                type="button"
                className="flex items-center gap-2 rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
                disabled={liveActionPending}
                onClick={() => void startLivePreview(true)}
              >
                {liveActionPending && (
                  <LoaderCircle
                    className="animate-spin"
                    size={15}
                    aria-hidden="true"
                  />
                )}
                {liveActionPending ? "Iniciando…" : "Confiar e iniciar"}
              </button>
            </div>
          </>
        )}
      </dialog>
    </section>
  );
}
