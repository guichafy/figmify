import { CommandPalette } from "./shell/CommandPalette";
import type { CommandHandlers } from "./lib/commands";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { AgentPanel, type AgentPrefillOptions } from "./agent/AgentPanel";
import { CodeSidebar } from "./agent/CodeSidebar";
import { CodeToolbar, CodeWorkspace, type CodePage } from "./agent/CodeWorkspace";
import type { RequestedRepositoryFile } from "./agent/RepositoryFiles";
import { agentDisplayName } from "./agent/providers";
import { ScreenQueueBar } from "./agent/ScreenQueueBar";
import { useAgent } from "./agent/useAgent";
import { useScreenQueue } from "./agent/useScreenQueue";
import { buildInspectPrompt, type InspectedElement } from "./agent/browser";
import { useDevServer } from "./agent/useDevServer";
import { useRunProject } from "./agent/useRunProject";
import { selectionSize } from "./agent/visualReview";
import { exportNodeToSvg, renderNodeToDataUrl } from "./canvas/exporter";
import { CodeConnectView, type CodeConnectViewMode } from "./design-system/CodeConnectView";
import { DesignSystemsDialog, type ProfileSwitch } from "./design-system/DesignSystemsDialog";
import { AgentToolkit } from "./design-system/AgentToolkit";
import { ShadcnRegistries } from "./design-system/ShadcnRegistries";
import { ComponentCatalogView } from "./design-system/ComponentCatalogView";
import type { Part } from "./design-system/ComponentTemplates";
import { ShadcnThemeDialog } from "./design-system/ShadcnThemeDialog";
import { TokensView, type FigmaVariableEditInput } from "./design-system/TokensView";
import { CanvasViewport } from "./editor/CanvasViewport";
import { embedImages, layersWithoutImage } from "./lib/figImages";
import { fontsOfPages, isFontMissing, textBatches } from "./lib/fonts";
import { listenToTypography, registerTypography, typographyRevision } from "./lib/textLayout";
import { findFigmaNodeForPreview } from "./lib/figmaGeometry";
import { readImageFile, type ImportImages } from "./editor/ImagePicker";
import { CanvasToolbar } from "./editor/CanvasToolbar";
import { useDesignChanges } from "./editor/DesignChanges";
import { InspectorPanel } from "./editor/InspectorPanel";
import { FileImagesNotice, PastedImagesNotice } from "./editor/MissingImagesNotice";
import { LayerTree, type CanvasSidebarTab } from "./editor/LayerTree";
import { clipboardError, clipboardSource, figmaSelection, hasMissingImages, missingImageCount, unlinkedImageCount } from "./lib/figmaClipboard";
import { hideImageNotice, isImageNoticeHidden, unsavedDocuments } from "./lib/projects";
import { nextScreenX, screenOf, screenParent, startingScreen } from "./lib/prototype";
import { lastScreen, pickInitialSelection, rememberScreen, startFrame } from "./lib/startScreen";
import { DesignStart } from "./projects/DesignStart";
import { ProjectHome } from "./projects/ProjectHome";
import { PrototypePanel } from "./prototype/PrototypePanel";
import { PrototypePlayer } from "./prototype/PrototypePlayer";
import { ClipboardDialog } from "./shell/ClipboardDialog";
import { RunProject } from "./shell/RunProject";
import { SettingsDialog } from "./shell/SettingsDialog";
import { useProfileSwitch } from "./shell/SwitchProfile";
import { ThemeSwitch } from "./shell/ThemeSwitch";
import { FigmifyBrand, TopBar } from "./shell/TopBar";
import { useLanding, type ProjectEntry } from "./shell/useLanding";
import {
  api,
  isTauriRuntime,
  pickDirectoryDialog,
  pickExportAssetDialog,
  pickFigFileDialog,
  pickSaveFigDialog,
} from "./lib/tauri";
import { suggestTokenMappings } from "./lib/tokenConfig";
import type {
  AcpHarnessConfig,
  AgentTaskKind,
  CanvasPage,
  CodeConnectEntry,
  DesignIRDocument,
  DesignPlan,
  EditorOp,
  FigNode,
  ParsedFigDocument,
  ScannedComponent,
  StudioTab,
  TokenExportBundle,
  TokenMappingEntry,
  UpdateDsTokenConfigInput,
  VisualIssue,
  WorkspaceSnapshot,
} from "./types";

function findNodeInTree(node: FigNode, id: string): FigNode | null {
  if (node.id === id) return node;
  for (const child of node.children) {
    const found = findNodeInTree(child, id);
    if (found) return found;
  }
  return null;
}

function findParentInTree(node: FigNode, childId: string): FigNode | null {
  for (const child of node.children) {
    if (child.id === childId) return node;
    const found = findParentInTree(child, childId);
    if (found) return found;
  }
  return null;
}

function findRootFrameForNode(doc: ParsedFigDocument, nodeId: string): FigNode | null {
  for (const page of doc.pages) {
    for (const frame of page.children) {
      if (findNodeInTree(frame, nodeId)) {
        return frame;
      }
    }
  }
  return null;
}

interface ComponentState {
  key: string;
  view: CodeConnectViewMode;
  exploredId: string | null;
  section: string | null;
  templateName: string;
  parts: Part[];
  unsavedLink: CodeConnectEntry | null;
}

const freshComponentState = (key: string): ComponentState =>
  ({ key, view: "figma", exploredId: null, section: null, templateName: "", parts: [], unsavedLink: null });

export default function App() {
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [showProjects, setShowProjects] = useState(true);
  const [projectPath, setProjectPath] = useState<string | null>(null);
  const [designStart, setDesignStart] = useState<{ path: string | null; plan: DesignPlan; mappings: TokenMappingEntry[] } | null>(null);
  const [activeTab, setActiveTab] = useState<StudioTab>("canvas");
  const [canvasPage, setCanvasPage] = useState<CanvasPage>("canvas");
  const [canvasSidebarTab, setCanvasSidebarTab] = useState<CanvasSidebarTab>("chat");
  const [inspectorOpen, setInspectorOpen] = useState({ canvas: true, prototype: true });
  const [codePage, setCodePage] = useState<CodePage>("files");
  // Code Connect stays mounted behind the chat it sent a request to, keeping its preview and instance.
  const [connectHeld, setConnectHeld] = useState(false);
  useEffect(() => {
    if (codePage === "connect") setConnectHeld(false);
  }, [codePage]);
  const [projectRevision, setProjectRevision] = useState(0);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);
  const [selectedDocId, setSelectedDocId] = useState<string | null>(null);
  const [selectedFrameId, setSelectedFrameId] = useState<string | null>(null);
  const [reveal, setReveal] = useState<{ id: string } | null>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [hoveredNodeId, setHoveredNodeId] = useState<string | null>(null);
  const [irResult, setIrResult] = useState<{ docId: string; ir: DesignIRDocument } | null>(null);
  const frameIr = irResult?.docId === selectedDocId && irResult.ir.frameId === selectedFrameId ? irResult.ir : null;
  const [startupError, setStartupError] = useState<string | null>(null);
  const [tokenError, setTokenError] = useState<string | null>(null);
  const tokenRequest = useRef(0);
  const [tokensBundle, setTokensBundle] = useState<TokenExportBundle | null>(null);
  const [draftCodeConnect, setDraftCodeConnect] = useState<CodeConnectEntry | null>(null);
  const [selectedCodeConnectId, setSelectedCodeConnectId] = useState<string | null>(null);
  const [agentPrefillPrompt, setAgentPrefillPrompt] = useState<string | null>(null);
  const [agentPrefillOptions, setAgentPrefillOptions] = useState<AgentPrefillOptions | null>(null);
  const [codeAttached, setCodeAttached] = useState(true);
  const [canvasPrefill, setCanvasPrefill] = useState<{ text: string; options: AgentPrefillOptions } | null>(null);
  const [codeBrowserShared, setCodeBrowserShared] = useState(false);
  const [inspectRequestNonce, setInspectRequestNonce] = useState(0);
  const [tokensChatOpen, setTokensChatOpen] = useState(false);
  const [lastTokenEditedDocId, setLastTokenEditedDocId] = useState<string | null>(null);
  const [tokensPendingCodeSync, setTokensPendingCodeSync] = useState(false);
  const [colorRevision, setColorRevision] = useState(0);
  const [requestedCodeFile, setRequestedCodeFile] = useState<RequestedRepositoryFile | null>(null);
  const [designSystemsOpen, setDesignSystemsOpen] = useState(false);
  const [themeScope, setThemeScope] = useState<string>();
  const themeCloseState = useRef<"editing" | "applying" | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [clipboardOpen, setClipboardOpen] = useState(false);
  const [playFrom, setPlayFrom] = useState<string | null>(null);
  const [clipboardSourcePath, setClipboardSourcePath] = useState<string | null>(null);
  const [readingSource, setReadingSource] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((curr) => (curr === msg ? null : curr));
    }, 3500);
  }, []);

  const catalogKey = JSON.stringify([workspace?.targetRepoPath, workspace?.activeDesignSystemId]);
  // Code Connect and Componentes share this, and each repository and profile starts over.
  const [componentState, setComponentState] = useState(() => freshComponentState(""));
  const components = componentState.key === catalogKey ? componentState : freshComponentState(catalogKey);
  const patchComponents = (patch: (current: ComponentState) => Partial<ComponentState>) =>
    setComponentState((previous) => {
      const current = previous.key === catalogKey ? previous : freshComponentState(catalogKey);
      return { ...current, ...patch(current) };
    });
  const projectScope = JSON.stringify([projectRevision, projectPath, workspace?.targetRepoPath]);
  useEffect(() => { setThemeScope(undefined); }, [projectScope]);
  const sessionScope = JSON.stringify([
    workspace?.acpConfig.provider,
    workspace?.acpConfig.binary,
    workspace?.acpConfig.args,
    workspace?.acpConfig.useMockAgent,
  ]);
  const handleAcpConfigChange = useCallback((updated: AcpHarnessConfig) => {
    setWorkspace((prev) => (prev ? { ...prev, acpConfig: updated } : prev));
  }, []);
  const scope = JSON.stringify([projectScope, workspace?.activeDesignSystemId, sessionScope]);
  const canvas = useAgent(
    "design",
    projectScope,
    sessionScope,
    workspace?.targetRepoPath ?? null,
    notify,
    handleAcpConfigChange,
  );
  const code = useAgent(
    "code",
    projectScope,
    sessionScope,
    workspace?.targetRepoPath ?? null,
    notify,
    handleAcpConfigChange,
  );
  const agentBusy = canvas.busy || code.busy;
  const inTokens = activeTab === "canvas" && canvasPage === "tokens";
  const inCanvasEditor = activeTab === "canvas" && canvasPage !== "tokens";
  const showInspector = canvasPage !== "tokens" && inspectorOpen[canvasPage];
  const activeAgent = activeTab === "code" ? code : canvas;
  // A proposal can come from either chat; the one asked for last wins.
  const tokenTurns = useMemo(
    () => [...canvas.turns, ...code.turns].sort((a, b) => (a.sentAt ?? 0) - (b.sentAt ?? 0)),
    [canvas.turns, code.turns],
  );
  const lastCodeTurn = code.turns.filter((turn) => turn.result || turn.error).at(-1)?.id ?? "";
  const devServer = useDevServer(projectPath, workspace?.targetRepoPath ?? null, activeTab === "code", lastCodeTurn, notify);
  const [entry, setEntry] = useState<ProjectEntry | null>(null);
  const runner = useRunProject(devServer, code, notify, (page) => {
    openArea("code");
    if (page) setCodePage(page);
  }, entry?.created ? entry : null);
  const installing = devServer.snapshot.status === "installing" || (devServer.pending && !!devServer.pendingInstall());
  const screenQueue = useScreenQueue(
    code,
    projectScope,
    installing ? "Aguardando a instalação" : canvas.busy ? "Aguardando o agente do Canvas" : "",
    code.session.connected ? code.session.isMock : workspace?.acpConfig.useMockAgent ?? false,
  );
  const moved = showProjects || activeTab !== "canvas" || canvasPage !== "canvas" || codePage !== "files";
  useLanding(entry, devServer, workspace?.documents.length ?? 0, moved, () => {
    openArea("code");
    setCodePage("browser");
  });

  const showCodeChat = activeTab === "code" && (codePage === "files" || codePage === "browser");
  // Tokens belongs to Canvas & IR: its side panel is the Canvas chat, never the Code one.
  const showTokensChat = inTokens && tokensChatOpen;
  const [tokenFilter, setTokenFilter] = useState("");
  function openTokens(filter = "") {
    setTokenFilter(filter);
    setCanvasPage("tokens");
    setActiveTab("canvas");
  }

  /** Tokens has the Canvas chat of its own, so a request for permission stays there. */
  function showCanvasPermission(page: CanvasPage) {
    if (page === "tokens") {
      setTokensChatOpen(true);
      return;
    }
    setCanvasPage("canvas");
    setCanvasSidebarTab("chat");
  }

  // A sub-tab passes its own page, which the state does not hold yet.
  function openArea(tab: StudioTab, page: CanvasPage = canvasPage) {
    if (tab === "canvas" && canvas.permissions.length) showCanvasPermission(page);
    if (tab === "code" && code.permissions.length && (codePage === "connect" || codePage === "components")) setCodePage("files");
    setActiveTab(tab);
  }

  // A link opened or saved earlier must not win over a layer chosen since then.
  useEffect(() => {
    setSelectedCodeConnectId(null);
  }, [selectedDocId, selectedNodeId]);

  useEffect(() => {
    setCodeBrowserShared(false);
  }, [scope]);

  useEffect(() => {
    if (canvas.permissions.length) showCanvasPermission(canvasPage);
  }, [canvas.permissions.length]);
  useEffect(() => {
    if (inTokens && canvas.permissions.length) setTokensChatOpen(true);
  }, [inTokens]);
  useEffect(() => {
    if (code.permissions.length) {
      setCodePage((page) => (page === "connect" || page === "components" ? "files" : page));
    }
  }, [code.permissions.length]);

  const refreshTokens = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const request = ++tokenRequest.current;
    setTokenError(null);
    setTokensBundle(null);
    try {
      const bundle = await api.getDesignTokens();
      if (request === tokenRequest.current) setTokensBundle(bundle);
    } catch (err) {
      if (request === tokenRequest.current) setTokenError(String(err));
    }
  }, []);

  const loadWorkspace = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setStartupError(null);
    try {
      const snap = await api.getWorkspaceState();
      setWorkspace(snap);
      setProjectPath(snap.targetRepoPath);
      const init = pickInitialSelection(snap.documents, lastScreen(snap.targetRepoPath));
      setSelectedDocId(init.docId);
      setSelectedFrameId(init.frameId);
      setSelectedNodeId(init.nodeId);
      await refreshTokens();
    } catch (err) {
      setStartupError(String(err));
    }
  }, [refreshTokens]);

  useEffect(() => { void loadWorkspace(); }, [loadWorkspace]);

  // Subscribe to real-time workspace updates pushed by Rust (e.g., Devin live MCP canvas writes!)
  useEffect(() => {
    let disposed = false;
    const subscription = api.listenWorkspaceUpdates((snap) => {
      if (disposed) return;
      setWorkspace(snap);
      void refreshTokens();
    });
    return () => {
      disposed = true;
      void subscription.then(unlisten => unlisten());
    };
  }, [refreshTokens]);

  useEffect(() => {
    let disposed = false;
    const subscription = api.listenCatalogUpdates((update) => {
      if (disposed) return;
      setWorkspace((current) => {
        if (!current || current.targetRepoPath !== update.targetRepoPath ||
            current.activeDesignSystemId !== update.activeDesignSystemId) return current;
        return {
          ...current,
          componentCatalog: update.componentCatalog,
          detectedShadcn: update.detectedShadcn,
        };
      });
    });
    return () => {
      disposed = true;
      void subscription.then(unlisten => unlisten());
    };
  }, []);

  // Read when the window closes, so changes made meanwhile (by the agent, too) count.
  const latestWorkspace = useRef(workspace);
  latestWorkspace.current = workspace;
  useEffect(() => {
    let asking = false;
    const subscription = api.listenCloseRequested(async () => {
      const theme = themeCloseState.current;
      if (asking || theme === "applying") return false;
      const unsaved = latestWorkspace.current ? unsavedDocuments(latestWorkspace.current) : [];
      if (!unsaved.length && !theme) return true;
      asking = true;
      try {
        const confirmed = await api.confirmDiscard(unsaved.map((d) => d.name), "Fechar o Figmify?", "Descartar e fechar", theme === "editing");
        return confirmed && themeCloseState.current === theme;
      } finally {
        asking = false;
      }
    });
    return () => { void subscription.then(unlisten => unlisten()); };
  }, []);

  /** `false` when the person keeps the unsaved changes of a document `matches` picks. */
  const mayDiscard = async (matches: (doc: ParsedFigDocument) => boolean, title: string, okLabel: string) => {
    const current = latestWorkspace.current;
    const unsaved = current ? unsavedDocuments(current).filter(matches) : [];
    return !unsaved.length || api.confirmDiscard(unsaved.map((d) => d.name), title, okLabel);
  };

  const fontRevision = useSyncExternalStore(listenToTypography, typographyRevision, typographyRevision);
  useEffect(() => {
    if (!workspace || !isTauriRuntime()) return;
    let cancelled = false;
    const read = async () => {
      for (const boxes of textBatches(workspace.documents.flatMap((doc) => doc.pages))) {
        if (cancelled) return;
        const result = await api.layoutCanvasText(boxes);
        if (result.families.some((font) => font.bundled)) {
          await document.fonts.load('16px "Figmify Inter"').catch(() => {});
        }
        if (!cancelled) registerTypography(boxes, result);
      }
    };
    // Keep browser measurement available if a native font cannot be read.
    void read().catch(() => {});
    return () => { cancelled = true; };
  }, [workspace?.documents]);

  // Every open document, because the agent may read any of them.
  const missingFamilies = useMemo(() =>
    fontsOfPages((workspace?.documents ?? []).flatMap((doc) => doc.pages)).map((font) => font.family).filter(isFontMissing).sort().join("\n"),
  [workspace?.documents, fontRevision]);
  // Before the IR below, which lists them.
  useEffect(() => {
    if (isTauriRuntime()) void api.setMissingFonts(missingFamilies ? missingFamilies.split("\n") : []).catch(() => {});
  }, [missingFamilies]);

  const revealLayer = useCallback((docId: string, nodeId: string) => {
    const doc = workspace?.documents.find((d) => d.id === docId);
    const frame = doc && findRootFrameForNode(doc, nodeId);
    if (!frame) return false;
    setReveal({ id: nodeId });
    setSelectedDocId(docId);
    setSelectedFrameId(frame.id);
    setSelectedNodeId(nodeId);
    setCanvasPage("canvas");
    setInspectorOpen((open) => ({ ...open, canvas: true }));
    return true;
  }, [workspace?.documents]);

  // Refresh Semantic Design IR whenever selected frame or Code Connect registry changes
  useEffect(() => {
    if (!isTauriRuntime() || !selectedDocId || !selectedFrameId) {
      setIrResult(null);
      return;
    }
    let cancelled = false;
    api
      .getFrameIr(selectedDocId, selectedFrameId)
      .then((ir) => {
        if (!cancelled) setIrResult({ docId: selectedDocId, ir });
      })
      .catch(() => {
        if (!cancelled) setIrResult(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedDocId, selectedFrameId, workspace?.codeConnect, workspace?.documents, missingFamilies]);

  const handleImportClipboard = useCallback(async (payload: string, name?: string) => {
    const { workspace: snap, sourceImages } = await api.importFigmaClipboard(payload, name, clipboardSourcePath);
    setWorkspace(snap);
    const added = snap.documents[snap.documents.length - 1];
    const firstFrame = added?.pages.flatMap((p) => p.children)[0];
    if (added && firstFrame) {
      setActiveTab((tab) => tab === "code" ? tab : "canvas");
      setSelectedDocId(added.id);
      setSelectedFrameId(firstFrame.id);
      setSelectedNodeId(firstFrame.id);
    }
    await refreshTokens();
    const source = clipboardSource(payload);
    if (added && hasMissingImages(added)) {
      notify("Faltam imagens na seleção. Escolha o .fig de origem para recuperá-las.");
    } else if (sourceImages > 0) {
      const count = sourceImages === 1 ? "1 imagem recuperada" : `${sourceImages} imagens recuperadas`;
      notify(`Seleção colada · ${count} ${clipboardSourcePath ? "do .fig de origem" : "dos .fig abertos"}.`);
    } else {
      notify(`Seleção colada${source ? ` do ${source}` : ""} · ${added?.name ?? "Novo documento"}`);
    }
  }, [notify, refreshTokens, clipboardSourcePath]);

  // Global Figma Clipboard Paste listener (Cmd+V anywhere when not focused on an input)
  useEffect(() => {
    const onPaste = async (e: ClipboardEvent) => {
      if (e.defaultPrevented || document.querySelector("dialog[open]")) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable)
      ) {
        return;
      }
      if (!isTauriRuntime()) return;
      const selection = figmaSelection(e.clipboardData);
      if (selection) e.preventDefault();
      try {
        const payload = selection ?? (e.isTrusted ? await api.readFigmaSelection() : null);
        if (payload) await handleImportClipboard(payload);
      } catch (err) {
        notify(`Erro ao colar do Figma. ${clipboardError(err)}`);
      }
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [notify, handleImportClipboard]);

  const selectedDoc = useMemo(
    () => workspace?.documents.find((d) => d.id === selectedDocId) ?? null,
    [workspace, selectedDocId]
  );

  const missingFonts = useMemo(() => fontsOfPages(selectedDoc?.pages ?? []).filter((font) => isFontMissing(font.family)),
    [selectedDoc?.pages, fontRevision]);
  const missingImages = useMemo(() => selectedDoc ? missingImageCount(selectedDoc) : 0, [selectedDoc]);
  const unlinkedImages = useMemo(() => selectedDoc ? unlinkedImageCount(selectedDoc) : 0, [selectedDoc]);
  const [hiddenNotices, setHiddenNotices] = useState(0);
  const imageNoticeHidden = useMemo(() => !!selectedDoc?.filePath && isImageNoticeHidden(projectPath ?? "", selectedDoc.filePath),
    [projectPath, selectedDoc?.filePath, hiddenNotices]);
  // Only what the person sees. A library inside the file may miss many images that no screen uses.
  const imagePage = useMemo(() => selectedDoc?.pages.find((page) => page.children.some((frame) => frame.id === selectedFrameId)),
    [selectedDoc, selectedFrameId]);
  const layersMissingImage = useMemo(() => imagePage && selectedDoc ? layersWithoutImage(imagePage, selectedDoc.images) : [],
    [imagePage, selectedDoc]);
  const reportRecovery = (snap: WorkspaceSnapshot) => {
    setWorkspace(snap);
    const doc = snap.documents.find(d => d.id === selectedDoc?.id);
    if (!doc) return;
    const restored = missingImages - missingImageCount(doc);
    if (restored <= 0) {
      notify("Nenhuma imagem correspondente. Escolha outra cópia local do .fig de origem.");
    } else {
      notify(missingImages === 1 ? "Imagem recuperada." : `${restored} de ${missingImages} imagens recuperadas.`);
    }
  };
  const handleImageSource = async () => {
    if (!selectedDoc || readingSource) return;
    setReadingSource(true);
    try {
      const path = await pickFigFileDialog("Recuperar imagens do .fig de origem");
      if (path) reportRecovery(await api.recoverFigImages(selectedDoc.id, path));
    } catch (err) {
      notify(`Não foi possível ler o .fig de origem. ${String(err)}`);
    } finally {
      setReadingSource(false);
    }
  };
  const handleImageFiles: ImportImages = async (nodeId, files) => {
    if (!selectedDoc || !nodeId) return;
    try {
      const encoded = [];
      for (const file of files) encoded.push(await readImageFile(file));
      const snap = await api.importImageFiles(selectedDoc.id, nodeId, encoded);
      setWorkspace(snap);
      notify("Imagem aplicada à camada.");
    } catch (err) {
      notify(`Falha ao carregar imagem. ${String(err)}`);
    }
  };

  const rootFrame = useMemo(() => {
    if (!selectedDoc || !selectedFrameId) return null;
    return findRootFrameForNode(selectedDoc, selectedFrameId);
  }, [selectedDoc, selectedFrameId]);

  const screenFile = selectedDoc?.role === "design_system" ? null : selectedDoc?.filePath;
  const screenId = rootFrame?.id;
  useEffect(() => {
    if (!showProjects && projectPath && screenFile && screenId) {
      rememberScreen({ project: projectPath, file: screenFile, frameId: screenId });
    }
  }, [showProjects, projectPath, screenFile, screenId]);

  // A design turn can create a new page/frame in one MCP transaction.
  // Keep subsequent edits focused on that frame, including undo/redo.
  const previousDocuments = useRef<ParsedFigDocument[]>([]);
  const hasDesigned = canvas.turns.length > 0;
  useEffect(() => {
    if (!workspace) return;
    const before = previousDocuments.current;
    previousDocuments.current = workspace.documents;
    if (!hasDesigned || before === workspace.documents) return;
    const previous = new Map(before.map(doc => [doc.id, new Set(doc.pages.flatMap(p => p.children.map(f => f.id)))]));
    const newFrame = workspace.documents.flatMap(doc =>
      doc.pages.flatMap(p => p.children.filter(f => !previous.get(doc.id)?.has(f.id))
        .map(frame => ({ docId: doc.id, frameId: frame.id })))
    ).at(-1);
    const focus = newFrame ?? (!rootFrame ? pickInitialSelection(workspace.documents) : null);
    if (focus) {
      setSelectedDocId(focus.docId);
      setSelectedFrameId(focus.frameId);
      setSelectedNodeId(focus.frameId);
    }
  }, [workspace, hasDesigned, rootFrame]);

  const selectedNode = useMemo(() => {
    if (!rootFrame || !selectedNodeId) return rootFrame;
    return findNodeInTree(rootFrame, selectedNodeId) ?? rootFrame;
  }, [rootFrame, selectedNodeId]);

  const activeDesignSystem = useMemo(
    () =>
      workspace?.designSystems.find(
        (d) => d.id === workspace.activeDesignSystemId
      ) ??
      workspace?.designSystems[0] ??
      null,
    [workspace]
  );

  const profileSwitch = useProfileSwitch(projectScope);
  const handleSelectDesignSystem = async (profileId: string): Promise<ProfileSwitch> => {
    if (workspace?.activeDesignSystemId === profileId) {
      profileSwitch.keep();
      return { switched: true, warning: "" };
    }
    const profile = workspace?.designSystems.find((d) => d.id === profileId);
    if (!profile) return { switched: false, warning: "" };
    const { allowed, warning } = await profileSwitch.allow(profile);
    if (!allowed) return { switched: false, warning };
    const snap = await api.setActiveDesignSystem(profileId);
    setWorkspace(snap);
    setDraftCodeConnect(null);
    setSelectedCodeConnectId(null);
    await refreshTokens();
    notify(`Design System ativo: ${profile.name}${warning && `. ${warning}`}`);
    return { switched: true, warning };
  };

  // Creating and deleting a profile also change the active one, without a question.
  const activated = async (snap: WorkspaceSnapshot) => {
    const profile = snap.designSystems.find((d) => d.id === snap.activeDesignSystemId);
    return { name: profile?.name ?? "", warning: profile ? await profileSwitch.lacks(profile) : "" };
  };

  // Actions
  const handleOpenFig = async (role: "screen" | "design_system") => {
    const path = await pickFigFileDialog(
      role === "design_system"
        ? "Abrir arquivo .fig do Design System"
        : "Abrir arquivo .fig de Tela"
    );
    if (!path) return;
    try {
      if (!await mayDiscard((d) => d.filePath === path, "Reabrir arquivo?", "Descartar e reabrir")) return;
      const snap = await api.openFigFile(path, role);
      setWorkspace(snap);
      const added = snap.documents.find((d) => d.filePath === path);
      const firstFrame = added && startFrame(added);
      if (added && firstFrame) {
        setSelectedDocId(added.id);
        setSelectedFrameId(firstFrame.id);
        setSelectedNodeId(firstFrame.id);
      }
      await refreshTokens();
      notify(`Arquivo ${added?.name ?? path} decodificado offline.`);
    } catch (err) {
      notify(`Falha ao abrir .fig: ${String(err)}`);
    }
  };

  const handleRemoveDoc = async (docId: string) => {
    try {
      if (!await mayDiscard((d) => d.id === docId, "Remover documento?", "Descartar e remover")) return;
      const snap = await api.removeFigDocument(docId);
      setWorkspace(snap);
      if (selectedDocId === docId) {
        const next = pickInitialSelection(snap.documents);
        setSelectedDocId(next.docId);
        setSelectedFrameId(next.frameId);
        setSelectedNodeId(next.nodeId);
      }
      await refreshTokens();
    } catch (err) {
      notify(`Erro ao fechar documento: ${String(err)}`);
    }
  };

  const handleCreateNewDocument = async (preset: "desktop" | "mobile" = "desktop") => {
    try {
      const count = (workspace?.documents.length ?? 0) + 1;
      const snap = await api.createNewDocument(`NewScreen_${count}.fig`, "screen", preset);
      setWorkspace(snap);
      const created = snap.documents[snap.documents.length - 1];
      const firstFrame = created?.pages.flatMap((p) => p.children)[0];
      if (created && firstFrame) {
        setSelectedDocId(created.id);
        setSelectedFrameId(firstFrame.id);
        setSelectedNodeId(firstFrame.id);
      }
      notify(`Documento "${created?.name}" criado!`);
    } catch (err) {
      notify(`Erro ao criar documento: ${String(err)}`);
    }
  };

  /** Offers the pages and the colors of the design that was just imported. */
  const planDesignStart = async (snap: WorkspaceSnapshot) => {
    try {
      const { tokens } = await api.getDesignTokens(false);
      const profile = snap.designSystems.find((ds) => ds.id === snap.activeDesignSystemId);
      const mappings = suggestTokenMappings(tokens, profile?.tokenConfig?.mappings ?? []);
      const plan = await api.planDesignStart(mappings);
      if (plan) setDesignStart({ path: snap.targetRepoPath, plan, mappings });
    } catch (err) {
      // The project is ready, and this step is optional.
      notify(`Não foi possível ler as telas e as cores do design: ${String(err)}`);
    }
  };

  const enterProject = (snap: WorkspaceSnapshot, isNew: boolean, imported = false) => {
    const init = pickInitialSelection(snap.documents, isNew ? null : lastScreen(snap.targetRepoPath));
    previousDocuments.current = [];
    setWorkspace(snap);
    setProjectPath(snap.targetRepoPath);
    setProjectRevision((revision) => revision + 1);
    setEntry(snap.targetRepoPath ? { path: snap.targetRepoPath, created: isNew } : null);
    setCodePage("files");
    setCanvasPage("canvas");
    setCanvasSidebarTab("chat");
    setInspectorOpen({ canvas: true, prototype: true });
    setSelectedDocId(init.docId);
    setSelectedFrameId(init.frameId);
    setSelectedNodeId(init.nodeId);
    setHoveredNodeId(null);
    setIrResult(null);
    setClipboardSourcePath(null);
    setDraftCodeConnect(null);
    setSelectedCodeConnectId(null);
    setAgentPrefillPrompt(null);
    setAgentPrefillOptions(null);
    setCanvasPrefill(null);
    setConnectHeld(false);
    setTokensChatOpen(false);
    setLastTokenEditedDocId(null);
    setTokensPendingCodeSync(false);
    setToast(null);
    setActiveTab("canvas");
    setShowProjects(false);
    setDesignStart(null);
    void refreshTokens();
    if (imported) void planDesignStart(snap);
  };

  const handleDispatchOps = useCallback(
    async (
      label: string,
      ops: EditorOp[],
      coalesceKey?: string
    ): Promise<string | null> => {
      if (!selectedDocId) return null;
      try {
        const res = await api.dispatchEditorOps({
          docId: selectedDocId,
          label,
          source: "user",
          coalesceKey: coalesceKey ?? null,
          ops,
        });
        setWorkspace(res.workspace);
        const primary = res.transaction.outcome.primarySelectedId;
        if (primary && res.transaction.outcome.createdNodeIds.length > 0) {
          setSelectedNodeId(primary);
        }
        return primary ?? null;
      } catch (err) {
        notify(`Erro ao editar layout: ${String(err)}`);
        return null;
      }
    },
    [selectedDocId, notify]
  );

  const handleAddScreen = async (duplicate: boolean) => {
    const screen = selectedDoc && selectedNode && screenOf(selectedDoc, selectedNode.id);
    const parent = screen && screenParent(selectedDoc, screen.id);
    if (!screen || !parent) return;
    const x = nextScreenX(selectedDoc, screen.id);
    const white = { paintType: "SOLID", visible: true, opacity: 1, color: { r: 1, g: 1, b: 1, a: 1 }, imageHash: null, boundVariable: null };
    const id = await handleDispatchOps(duplicate ? "Duplicar tela" : "Criar tela", [duplicate
      ? { op: "duplicate_nodes", nodeIds: [screen.id], offsetX: x - screen.x, offsetY: 0 }
      : { op: "create_node", parentId: parent.id, spec: {
          nodeType: "FRAME", name: `Tela ${parent.children.length + 1}`, x, y: screen.y,
          width: screen.width, height: screen.height, clipsContent: true,
          fills: screen.fills.every((fill) => fill.paintType === "SOLID") ? screen.fills : [white],
        } }]);
    if (id) {
      setSelectedFrameId(id);
      setSelectedNodeId(id);
    }
  };

  const handleUndoDoc = useCallback(async (docId: string) => {
    try {
      const snap = await api.undoDocumentEdit(docId);
      setWorkspace(snap);
      await refreshTokens();
    } catch {
      // nothing to undo
    }
  }, [refreshTokens]);

  const handleRedoDoc = useCallback(async (docId: string) => {
    try {
      const snap = await api.redoDocumentEdit(docId);
      setWorkspace(snap);
      await refreshTokens();
    } catch {
      // nothing to redo
    }
  }, [refreshTokens]);

  const handleUndo = useCallback(async () => {
    if (!selectedDocId) return;
    await handleUndoDoc(selectedDocId);
  }, [selectedDocId, handleUndoDoc]);

  const handleRedo = useCallback(async () => {
    if (!selectedDocId) return;
    await handleRedoDoc(selectedDocId);
  }, [selectedDocId, handleRedoDoc]);

  const handleUpdateFigmaVariable = useCallback(
    async (input: FigmaVariableEditInput) => {
      const res = await api.dispatchEditorOps({
        docId: input.docId,
        label: `Atualizar token ${input.variableName}`,
        source: "user",
        coalesceKey: null,
        ops: [
          {
            op: "update_document_variables",
            createMissing: false,
            updates: [
              {
                collectionName: input.collection,
                variableName: input.variableName,
                valueType: input.valueType,
                modeValues: { [input.mode]: input.value },
              },
            ],
          },
        ],
      });
      setWorkspace(res.workspace);
      setLastTokenEditedDocId(input.docId);
      setTokensPendingCodeSync(true);
      await refreshTokens();
    },
    [refreshTokens],
  );

  const handleSaveFig = useCallback(async (saveAs = false) => {
    if (!selectedDocId) return;
    const currDoc = workspace?.documents.find((d) => d.id === selectedDocId);
    if (!currDoc) return;
    try {
      let targetPath = saveAs ? null : currDoc.filePath;
      if (!targetPath) {
        const filename = currDoc.name.split(/[/\\]/).pop() || "Telas.fig";
        targetPath = await pickSaveFigDialog(projectPath ? `${projectPath}/${filename}` : filename);
        if (!targetPath) return;
      }
      // Generate a real 400x240 rendered thumbnail.png to embed inside the .fig archive!
      let thumbB64: string | null = null;
      const thumbFrame = currDoc.pages.flatMap((p) => p.children)[0];
      if (thumbFrame) {
        try {
          const rendered = await renderNodeToDataUrl(
            thumbFrame,
            currDoc.images,
            1,
            "image/png",
            { width: 400, height: 240 }
          );
          thumbB64 = rendered.base64;
        } catch {
          thumbB64 = null;
        }
      }
      const res = await api.saveFigFile(selectedDocId, targetPath, thumbB64);
      setWorkspace(res.workspace);
      notify(
        `Salvo em ${res.result.path} (${(res.result.bytesWritten / 1024).toFixed(1)} KB${
          res.result.roundtripPreserved ? " · Round-Trip Kiwi + thumbnail.png" : " · thumbnail.png"
        })${res.warning ? ` · ${res.warning}` : ""}`
      );
    } catch (err) {
      notify(`Erro ao salvar .fig: ${String(err)}`);
    }
  }, [projectPath, selectedDocId, workspace?.documents, notify]);

  const handleExportAsset = useCallback(
    async (node: FigNode, format: "png" | "svg" | "pdf", scale = 2) => {
      const currDoc = workspace?.documents.find((d) => d.id === selectedDocId);
      try {
        const dest = await pickExportAssetDialog(node.name, format);
        if (!dest) return;
        let payload = "";
        let pixelWidth = Math.max(Math.round(node.width * scale), 1);
        let pixelHeight = Math.max(Math.round(node.height * scale), 1);

        if (format === "svg") {
          payload = exportNodeToSvg(node, await embedImages(node, currDoc?.images));
        } else if (format === "png") {
          const r = await renderNodeToDataUrl(node, currDoc?.images, scale, "image/png");
          payload = r.base64;
          pixelWidth = r.pixelWidth;
          pixelHeight = r.pixelHeight;
        } else {
          const r = await renderNodeToDataUrl(node, currDoc?.images, scale, "image/jpeg");
          payload = r.base64;
          pixelWidth = r.pixelWidth;
          pixelHeight = r.pixelHeight;
        }

        const res = await api.exportAssetFile({
          path: dest,
          format,
          payload,
          widthPt: Math.max(node.width, 16),
          heightPt: Math.max(node.height, 16),
          pixelWidth,
          pixelHeight,
        });
        notify(
          `Exportado ${res.format.toUpperCase()} em ${res.path} (${(res.bytesWritten / 1024).toFixed(1)} KB)`
        );
      } catch (err) {
        notify(`Erro ao exportar ${format.toUpperCase()}: ${String(err)}`);
      }
    },
    [selectedDocId, workspace?.documents, notify]
  );

  const handleSwitchVariant = useCallback(
    async (nodeId: string, variantProps: Record<string, string>) => {
      if (!selectedDocId) return;
      try {
        const snap = await api.switchVariant(selectedDocId, nodeId, variantProps);
        setWorkspace(snap);
        notify("Variante trocada (overrides preservados).");
      } catch (err) {
        notify(`Erro ao trocar variante: ${String(err)}`);
      }
    },
    [selectedDocId, notify]
  );

  const handleApplyVariableMode = useCallback(
    async (nodeId: string, modeId: string) => {
      if (!selectedDocId) return;
      try {
        const snap = await api.applyVariableMode(selectedDocId, nodeId, modeId);
        setWorkspace(snap);
        await refreshTokens();
        notify(`Variable Mode alterado para "${modeId}".`);
      } catch (err) {
        notify(`Erro ao aplicar Variable Mode: ${String(err)}`);
      }
    },
    [selectedDocId, refreshTokens, notify]
  );

  const handleApplyCollectionMode = useCallback(
    async (nodeId: string, collectionId: string, modeId: string) => {
      if (!selectedDocId) return;
      try {
        const snap = await api.applyCollectionMode(
          selectedDocId,
          nodeId,
          collectionId,
          modeId
        );
        setWorkspace(snap);
        await refreshTokens();
        notify("Modo da coleção atualizado.");
      } catch (err) {
        notify(`Erro ao aplicar modo da coleção: ${String(err)}`);
      }
    },
    [selectedDocId, refreshTokens, notify]
  );

  const handleSetInstanceProperty = useCallback(
    async (nodeId: string, propName: string, value: unknown) => {
      if (!selectedDocId) return;
      try {
        const snap = await api.setInstanceProperty(
          selectedDocId,
          nodeId,
          propName,
          value
        );
        setWorkspace(snap);
        notify(`Propriedade "${propName}" atualizada.`);
      } catch (err) {
        notify(`Erro ao atualizar propriedade "${propName}": ${String(err)}`);
      }
    },
    [selectedDocId, notify]
  );

  const handleAttachShadcnLibrary = useCallback(async () => {
    try {
      const snap = await api.attachShadcnLibrary();
      setWorkspace(snap);
      await refreshTokens();
      notify("Biblioteca shadcn/ui adicionada ao projeto!");
    } catch (err) {
      notify(`Erro ao anexar biblioteca shadcn/ui: ${String(err)}`);
    }
  }, [refreshTokens, notify]);

  const handleInstantiateComponentAt = useCallback(
    async (
      symbolDocId: string,
      symbolNodeId: string,
      parentId: string,
      x: number,
      y: number
    ) => {
      if (!selectedDocId) return;
      try {
        const snap = await api.instantiateComponent(
          selectedDocId,
          parentId,
          symbolDocId,
          symbolNodeId,
          x,
          y
        );
        setWorkspace(snap);
        notify("Instância do componente criada no Canvas!");
      } catch (err) {
        notify(`Erro ao instanciar componente: ${String(err)}`);
      }
    },
    [selectedDocId, notify]
  );

  const handleInstantiateComponent = useCallback(
    async (symbolDocId: string, symbolNodeId: string) => {
      if (!selectedFrameId) return;
      await handleInstantiateComponentAt(
        symbolDocId,
        symbolNodeId,
        selectedFrameId,
        48,
        48
      );
    },
    [selectedFrameId, handleInstantiateComponentAt]
  );

  const handleCopyAsFigma = useCallback(
    async (selection: string | { docId: string; nodeIds: string[] }) => {
      const { docId, nodeIds } = typeof selection === "string"
        ? { docId: selectedDocId, nodeIds: [selection] }
        : selection;
      const doc = workspace?.documents.find(d => d.id === docId);
      if (!doc || !nodeIds.length) return;
      try {
        const pending = api.exportFigmaClipboard(doc.id, nodeIds);
        if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
          // Start writing within the click gesture. WebKit can drop user
          // activation while waiting for the native export to finish.
          const asBlob = (type: string) => pending.then(({ html }) => new Blob([html], { type }));
          const item = new ClipboardItem({
            "text/html": asBlob("text/html"),
            "text/plain": asBlob("text/plain"),
          });
          await navigator.clipboard.write([item]);
        } else {
          await navigator.clipboard.writeText((await pending).html);
        }
        const exp = await pending;
        const ids = new Set(nodeIds);
        const roots = typeof selection === "string"
          ? doc.pages.map(page => findNodeInTree(page, selection)).filter((n): n is FigNode => !!n)
          : doc.pages.flatMap(page => page.children.filter(child => ids.has(child.id)));
        if (hasMissingImages({ pages: roots, images: doc.images })) {
          notify("Faltam imagens na seleção copiada. Use o .fig de origem e copie novamente.");
          return;
        }
        notify(
          `${exp.nodeCount === 1 ? "1 camada copiada" : `${exp.nodeCount} camadas copiadas`} para colar no Figma ou no Figmify.`
        );
      } catch (err) {
        notify(`Erro ao copiar como Figma: ${String(err)}`);
      }
    },
    [selectedDocId, workspace?.documents, notify]
  );

  const handleSelectRepo = async () => {
    if (agentBusy) { notify("Aguarde o agente antes de trocar de projeto."); return; }
    try {
      const dir = await pickDirectoryDialog("Selecionar repositório React / Design System");
      if (!dir) return;
      const snap = await api.setTargetRepository(dir);
      setProjectRevision((revision) => revision + 1);
      void refreshTokens();
      setDraftCodeConnect(null);
      setSelectedCodeConnectId(null);
      setRequestedCodeFile(null);
      setWorkspace(snap);
      // Another folder is discovered by itself. Choosing the same one means looking again.
      if (snap.targetRepoPath === workspace?.targetRepoPath) void devServer.refresh();
      const count = snap.componentCatalog.localComponents.filter((comp) => comp.id.startsWith("repo-")).length;
      notify(`Repositório conectado · ${count} ${count === 1 ? "componente encontrado" : "componentes encontrados"} no código.`);
    } catch (err) {
      notify(`Erro ao escanear repositório: ${String(err)}`);
    }
  };

  const handleSaveAcpConfig = async (cfg: AcpHarnessConfig) => {
    if (agentBusy) throw new Error("Aguarde o agente antes de reconfigurar a sessão.");
    const { config: updated, detectedAgents, reconnect, resetPreview } = await api.updateAcpConfig(cfg);
    if (resetPreview) setProjectRevision((revision) => revision + 1);
    setWorkspace((prev) => (prev ? { ...prev, acpConfig: updated, detectedAgents } : prev));
    notify(reconnect && !resetPreview
      ? "Permissões atualizadas. O agente usará uma nova sessão no próximo pedido."
      : "Configuração ACP atualizada.");
  };

  const openMappings = () => {
    patchComponents(() => ({ view: "figma" }));
    setCodePage("connect");
    setActiveTab("code");
  };

  const handleCreateMappingForNode = (node: FigNode) => {
    // A link for the set covers every variant, so the key of this one stays out.
    const set = node.instanceRef?.setName;
    const name = set ?? node.instanceRef?.componentName ?? node.name;
    patchComponents(() => ({ unsavedLink: null }));
    setSelectedCodeConnectId(null);
    setDraftCodeConnect({
      id: "",
      figmaComponentKey: set ? "" : node.componentKey ?? node.instanceRef?.componentKey ?? "",
      figmaNamePattern: name,
      componentName: "",
      importPath: "",
      exportType: "named",
      storybookId: "",
      propMappings: [],
      slots: [],
      notes: "",
      source: "manual",
    });
    openMappings();
  };

  const prepareCodePrompt = (
    text: string,
    options?: {
      page?: CodePage;
      attach?: boolean;
      taskKind?: AgentTaskKind;
    },
  ) => {
    setAgentPrefillPrompt(text);
    setAgentPrefillOptions({
      attach: options?.attach ?? true,
      taskKind: options?.taskKind ?? "general",
    });
    setCodePage(options?.page ?? (codeBrowserShared ? "browser" : "files"));
    setActiveTab("code");
  };

  const requestImplementation = (text: string) => {
    prepareCodePrompt(text);
  };

  const handleInspectSite = (element?: InspectedElement | null) => {
    setCodePage("browser");
    setActiveTab("code");
    if (codeBrowserShared) {
      const live = code.session.connected
        ? code.session.mcpLive
        : workspace?.acpConfig.attachMcpServer;
      const measure = Boolean(live && codeAttached && selectionSize(selectedNode));
      setAgentPrefillOptions({ attach: true, taskKind: "general" });
      setAgentPrefillPrompt(buildInspectPrompt({ measure, element }));
    }
  };

  const handleOpenBrowserOrInspect = () => {
    setCodePage("browser");
    setActiveTab("code");
    if (codeBrowserShared) {
      setInspectRequestNonce((n) => n + 1);
    }
  };

  const handleReportVisualIssue = async (issue: VisualIssue) => {
    const review: Record<VisualIssue, string> = {
      layout: "Revise alinhamento, dimensões e espaçamentos do layout",
      typography: "Revise a família, o peso, o tamanho e as quebras de linha dos textos",
      color: "Confira as cores, opacidades e vínculos com os tokens do tema",
    };
    try {
      await api.reportVisualIssue(issue);
      setAgentPrefillOptions({ attach: true, taskKind: "general" });
      setAgentPrefillPrompt(
        `${review[issue]} em “${selectedNode?.name}” conforme o Figma. Corrija a implementação e confira no navegador. `,
      );
      notify("Revisão registrada nas skills. Confira o pedido antes de enviar.");
    } catch (error) {
      notify(String(error));
    }
  };

  const handleSaveTokenConfig = async (input: UpdateDsTokenConfigInput) => {
    const snap = await api.updateDsTokenConfig(input);
    setWorkspace(snap);
    await refreshTokens();
  };

  const handleSyncFigmaTokensToDs = async () => {
    const snap = await api.syncFigmaTokensToDs();
    setWorkspace(snap);
    await refreshTokens();
    notify("Tokens do Figma salvos como referência no Design System ativo.");
  };

  const handleOpenComponentCode = async (comp: ScannedComponent) => {
    const fallbackPath = comp.filePath || comp.importPath || `${comp.name}.tsx`;
    if (!workspace?.targetRepoPath) {
      setRequestedCodeFile({
        path: fallbackPath,
        sourceKind: "profile",
        content: comp.sourcePreview,
        nonce: Date.now(),
      });
      setCodePage("files");
      setActiveTab("code");
      return;
    }
    try {
      const resolved = await api.resolveComponentSource(
        comp.name,
        comp.filePath,
        comp.importPath,
      );
      setRequestedCodeFile({
        path: resolved.displayPath,
        sourceKind: resolved.sourceKind,
        content:
          resolved.sourceKind === "profile"
            ? comp.sourcePreview
            : resolved.content,
        nonce: Date.now(),
      });
      setCodePage("files");
      setActiveTab("code");
    } catch (err) {
      notify(`Não foi possível abrir o código de <${comp.name} />: ${String(err)}`);
    }
  };

  const handleAskDevinToCreateComponent = (
    figmaName: string,
    componentKey: string | null
  ) => {
    const match = findFigmaNodeForPreview(workspace?.documents ?? [], componentKey, figmaName);
    if (match) {
      const source = workspace?.documents.find(d => d.name === match.docName && findRootFrameForNode(d, match.node.id));
      if (source) {
        setSelectedDocId(source.id);
        setSelectedFrameId(findRootFrameForNode(source, match.node.id)!.id);
        setSelectedNodeId(match.node.id);
      }
    }
    const suggestedComp =
      figmaName.split("/")[0].replace(/[^A-Za-z0-9]/g, "") || "NewComponent";
    const ds = activeDesignSystem;
    const stackDesc = ds
      ? `${ds.name} (${ds.spec}, ${ds.packageScope}, ${ds.primitives}, ${ds.styling})`
      : "o Design System ativo";
    requestImplementation(
      `Confira no projeto se existe um componente para "${figmaName}"${componentKey ? ` (key: ${componentKey})` : ""} em ${stackDesc}. Use o export real se já existir. Caso contrário, crie <${suggestedComp} /> em React e TypeScript com os tokens do projeto. Sugira o vínculo no Code Connect com o caminho de importação e as propriedades verificadas.`
    );
  };

  const changes = useDesignChanges(selectedDocId, selectedNode, workspace?.targetRepoPath, notify, (focused) => {
    if (focused) {
      prepareCodePrompt(`Atualize “${selectedNode?.name}” apenas com as alterações desde o baseline. Confira a referência atual.`, { taskKind: "design_diff" });
    } else {
      requestImplementation(`Implemente “${selectedNode?.name ?? "a seleção"}” com o Design System ativo. Valide as medidas e os tokens.`);
    }
  });
  const handleGenerateFromInspector = changes.implement;

  if (!isTauriRuntime()) {
    return (
      <main className="figmify-canvas-grid flex h-full items-center justify-center p-6">
        <div className="absolute top-5 right-5"><ThemeSwitch /></div>
        <section className="max-w-md rounded-2xl border border-line bg-panel p-8 shadow-popover">
          <FigmifyBrand />
          <h1 className="mt-8 text-xl font-semibold tracking-tight">Abra o aplicativo desktop</h1>
          <p className="mt-2 text-sm leading-relaxed text-muted">
            O editor de arquivos .fig e a conexão com o agente usam o ambiente nativo do Tauri.
            Para iniciar o Figmify, execute este comando na pasta do projeto.
          </p>
          <pre className="mt-5 rounded-lg bg-surface px-4 py-3 text-sm text-body"><code>pnpm tauri:dev</code></pre>
        </section>
      </main>
    );
  }

  if (!workspace) {
    return (
      <main className="flex h-screen flex-col items-center justify-center gap-4 bg-workspace text-sm text-body">
        <FigmifyBrand />
        {startupError ? (
          <>
            <p className="max-w-lg break-words text-center text-danger" role="alert">
              Não foi possível iniciar o Figmify. {startupError}
            </p>
            <button onClick={loadWorkspace} className="rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover">
              Tentar novamente
            </button>
          </>
        ) : <p role="status">Iniciando o Figmify…</p>}
      </main>
    );
  }

  const inProject = Boolean(projectPath) && !showProjects;
  const canEdit = inProject && inCanvasEditor && Boolean(selectedDocId) && !agentBusy;
  const canvasView = (page: CanvasPage) => {
    if (page === "tokens") setTokenFilter("");
    setCanvasPage(page);
    openArea("canvas", page);
  };
  const codeView = (page: CodePage) => {
    setTokenFilter("");
    setCodePage(page);
    openArea("code");
  };
  const commands: CommandHandlers = {
    canvas: inProject && (() => canvasView("canvas")),
    prototype: inProject && (() => canvasView("prototype")),
    tokens: inProject && (() => canvasView("tokens")),
    files: inProject && (() => codeView("files")),
    browser: inProject && (() => codeView("browser")),
    components: inProject && (() => codeView("components")),
    connect: inProject && (() => codeView("connect")),
    inspect: inProject && codeBrowserShared && handleOpenBrowserOrInspect,
    projects: inProject && !agentBusy && (() => setShowProjects(true)),
    resume: showProjects && Boolean(projectPath) && (() => setShowProjects(false)),
    settings: !agentBusy && (() => setSettingsOpen(true)),
    systems: !agentBusy && (() => setDesignSystemsOpen(true)),
    theme: inProject && !agentBusy && activeDesignSystem?.spec === "shadcn-registry" && (() => setThemeScope(projectScope)),
    play: inProject && !!selectedDoc && !!selectedNode && (() => setPlayFrom(startingScreen(selectedDoc, selectedNode.id))),
    open: inProject && !agentBusy && (() => void handleOpenFig("screen")),
    library: inProject && !agentBusy && (() => void handleOpenFig("design_system")),
    paste: inProject && !agentBusy && (() => setClipboardOpen(true)),
    save: canEdit && (() => void handleSaveFig()),
    undo: canEdit && (() => void handleUndo()),
    redo: canEdit && (() => void handleRedo()),
  };

  const chat = {
    workspace, docId: selectedDocId, frame: rootFrame, selection: selectedNode, frameIr, notify,
    onSelectRepo: handleSelectRepo,
    onSelect: (docId: string, frameId: string) => {
      setSelectedDocId(docId);
      setSelectedFrameId(frameId);
      setSelectedNodeId(frameId);
    },
    onOpenSettings: () => setSettingsOpen(true),
    onMappings: openMappings,
  };

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-workspace text-ink">
      <CommandPalette open={paletteOpen} setOpen={setPaletteOpen} handlers={commands} />
      {showProjects ? (
        <ProjectHome
          workspace={workspace}
          currentPath={projectPath}
          onResume={() => setShowProjects(false)}
          onStarted={enterProject}
          onSettings={() => setSettingsOpen(true)}
          onManageProfiles={() => setDesignSystemsOpen(true)}
        />
      ) : (
        <TopBar
          onCommands={() => setPaletteOpen(true)}
          onProjects={() => setShowProjects(true)}
          activeTab={activeTab}
          onSelectTab={openArea}
          designSystems={workspace?.designSystems ?? []}
          activeDesignSystem={activeDesignSystem}
          onSelectDesignSystem={(id) => {
            void handleSelectDesignSystem(id).catch((err) => notify(`Erro ao trocar Design System: ${String(err)}`));
          }}
          onOpenDesignSystemsManager={() => setDesignSystemsOpen(true)}
          targetRepoPath={workspace?.targetRepoPath ?? null}
          canvas={canvas}
          code={code}
          runProject={<RunProject controller={runner} devServer={devServer} notify={notify} />}
          onOpenScreenFig={() => handleOpenFig("screen")}
          onOpenDsFig={() => handleOpenFig("design_system")}
          onOpenClipboardModal={() => setClipboardOpen(true)}
          onSelectRepo={handleSelectRepo}
          onOpenSettings={() => setSettingsOpen(true)}
        />
      )}

      {/* Centralized Polite Live Region for notifications */}
      <div aria-live="polite" className="pointer-events-none fixed right-4 bottom-4 z-50 max-w-lg break-words">
        {toast && (
          <div className="rounded-xl border border-accent/50 bg-panel px-4 py-2.5 text-xs font-medium text-ink shadow-popover">
            {toast}
          </div>
        )}
      </div>

      {clipboardSourcePath && (
        <div className="flex items-center justify-center gap-2 border-b border-line bg-selected px-4 py-1.5 text-xs text-body">
          <span className="truncate" title={clipboardSourcePath}>
            Imagens das colagens · Somente {clipboardSourcePath.split(/[/\\]/).pop()}
          </span>
          <button type="button" className="shrink-0 font-medium text-accent hover:underline"
            onClick={() => setClipboardOpen(true)}>Trocar origem</button>
          <button type="button" className="shrink-0 text-muted hover:underline"
            onClick={() => setClipboardSourcePath(null)}>Voltar ao automático</button>
        </div>
      )}
      {activeTab === "canvas" && (selectedDoc?.filePath ? (
        !imageNoticeHidden && !!layersMissingImage.length && (
          <FileImagesNotice key={imagePage?.id} layers={layersMissingImage} reading={readingSource} onSource={handleImageSource}
            onReveal={(id) => revealLayer(selectedDoc.id, id)}
            onHide={() => {
              hideImageNotice(projectPath ?? "", selectedDoc.filePath!);
              setHiddenNotices((count) => count + 1);
            }} />
        )
      ) : missingImages + unlinkedImages > 0 && (
        <PastedImagesNotice count={missingImages + unlinkedImages} reading={readingSource} onSource={handleImageSource} />
      ))}
      {activeTab === "canvas" && !!selectedDoc?.closedInstances && (
        <p role="status" className="border-b border-warning/25 bg-warning/10 px-4 py-1.5 text-center text-xs text-body">
          {selectedDoc.closedInstances === 1 ? "Um componente aparece" : `${selectedDoc.closedInstances.toLocaleString("pt-BR")} componentes aparecem`} em branco, porque o arquivo tem mais camadas do que o editor consegue abrir. O arquivo salvo não perde nada.
        </p>
      )}
      {projectPath && <main key={projectPath} className="flex flex-1 flex-col overflow-hidden">
        {activeTab === "canvas" && (
          <CanvasToolbar
            page={canvasPage}
            onPage={canvasView}
            profile={activeDesignSystem}
            tokenCount={tokensBundle?.tokens.length ?? activeDesignSystem?.referenceTokens.length ?? 0}
            onOpenDesignSystems={() => setDesignSystemsOpen(true)}
            inspectorOpen={showInspector}
            onToggleInspector={() => {
              if (canvasPage !== "tokens") {
                setInspectorOpen((open) => ({ ...open, [canvasPage]: !open[canvasPage] }));
              }
            }}
            frameIr={frameIr}
            missingFonts={missingFonts}
            onRevealLayer={(id) => selectedDocId && revealLayer(selectedDocId, id)}
            checks={selectedDocId ? { docId: selectedDocId, onEdit: handleDispatchOps } : null}
            onInspectNode={(id) => selectedDocId && revealLayer(selectedDocId, id)}
          />
        )}
        <CodeToolbar
          workspace={workspace}
          devServer={devServer}
          visible={activeTab === "code"}
          page={codePage}
          shared={codeBrowserShared}
          onPage={codeView}
          onLinks={() => {
            setTokenFilter("");
            openMappings();
          }}
        />
        <div className="flex min-h-0 flex-1 overflow-hidden">
          <LayerTree
            visible={inCanvasEditor || showTokensChat}
            chatOnly={inTokens}
            tab={canvasSidebarTab}
            onTabChange={setCanvasSidebarTab}
            needsPermission={!!canvas.permissions.length}
            chat={
              <AgentPanel
                key={projectScope}
                {...chat}
                agent={canvas}
                busyElsewhere={code.busy}
                visible={showTokensChat || (inCanvasEditor && canvasSidebarTab === "chat")}
                onImplement={handleGenerateFromInspector}
                tokensContext={inTokens}
                prefill={canvasPrefill?.text}
                prefillOptions={canvasPrefill?.options}
                onClearPrefill={() => setCanvasPrefill(null)}
                onCodeTask={(text, options) => {
                  if (options.attach) setSelectedNodeId(selectedFrameId);
                  prepareCodePrompt(text, options);
                }}
                onOpenTokens={inTokens ? undefined : () => openTokens()}
                onClosePanel={inTokens ? () => setTokensChatOpen(false) : undefined}
              />
            }
            documents={workspace.documents}
            historyByDoc={workspace.history ?? {}}
            codeConnect={workspace.codeConnect}
            activeDesignSystem={activeDesignSystem}
            componentCatalog={workspace.componentCatalog}
            componentSets={workspace.componentSets ?? []}
            selectedDocId={selectedDocId}
            selectedFrameId={selectedFrameId}
            selectedNodeId={selectedNodeId}
            hoveredNodeId={hoveredNodeId}
            onSelectNode={(docId, nodeId, rootId) => {
              setSelectedDocId(docId);
              setSelectedNodeId(nodeId);
              setHoveredNodeId(null);
              if (rootId) setSelectedFrameId(rootId);
            }}
            onHoverNode={setHoveredNodeId}
            onRemoveDocument={handleRemoveDoc}
            onCopyPage={handleCopyAsFigma}
            onCreateNewDocument={(preset) => void handleCreateNewDocument(preset)}
            onInstantiateComponent={(sdoc, snode) =>
              void handleInstantiateComponent(sdoc, snode)
            }
            onAttachShadcnLibrary={() => void handleAttachShadcnLibrary()}
            onDispatchOps={handleDispatchOps}
          />
          <CodeSidebar visible={showCodeChat}>
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
            <ScreenQueueBar controller={screenQueue} />
            <AgentPanel
              key={projectScope}
              {...chat}
              agent={code}
              busyElsewhere={canvas.busy}
              blocked={installing ? "Aguarde a instalação das dependências." : ""}
              visible={showCodeChat}
              prefill={agentPrefillPrompt}
              prefillOptions={agentPrefillOptions}
              onClearPrefill={() => {
                setAgentPrefillPrompt(null);
                setAgentPrefillOptions(null);
              }}
              onAttach={setCodeAttached}
              onBrowse={activeTab === "code" && codePage === "browser" ? undefined : handleOpenBrowserOrInspect}
              browserOpen={codeBrowserShared}
              onMappings={openMappings}
              onOpenTokens={() => openTokens()}
            />
            </div>
          </CodeSidebar>
          {inCanvasEditor && workspace && (
            <CanvasViewport
              reveal={reveal}
              docId={selectedDocId}
              docName={selectedDoc?.name ?? null}
              docImages={selectedDoc?.images}
              rootFrame={rootFrame}
              selectedNodeId={selectedNodeId}
              hoveredNodeId={hoveredNodeId}
              codeConnect={workspace.codeConnect}
              activeDesignSystem={activeDesignSystem}
              availableModes={workspace.availableModes ?? []}
              variableCollections={workspace.variableCollections ?? []}
              historyStatus={selectedDocId ? workspace.history?.[selectedDocId] ?? null : null}
              onSelectNode={(nid) => setSelectedNodeId(nid)}
              onHoverNode={setHoveredNodeId}
              onDispatchOps={handleDispatchOps}
              onUndo={() => void handleUndo()}
              onRedo={() => void handleRedo()}
              onSaveFig={() => void handleSaveFig()}
              onCopyAsFigma={(nid) => void handleCopyAsFigma(nid)}
              onCreateNewDocument={() => void handleCreateNewDocument("desktop")}
              onOpenFig={() => void handleOpenFig("screen")}
              onApplyVariableMode={(nid, mid) => void handleApplyVariableMode(nid, mid)}
              onApplyCollectionMode={(nid, cid, mid) =>
                void handleApplyCollectionMode(nid, cid, mid)
              }
              onOpenShadcnTheme={() => setThemeScope(projectScope)}
              onInstantiateComponentAt={(sdoc, snode, pid, x, y) =>
                handleInstantiateComponentAt(sdoc, snode, pid, x, y)
              }
              onExportAsset={(node, fmt, scale) => void handleExportAsset(node, fmt, scale)}
            />
          )}
          <div
            aria-hidden={!showInspector}
            inert={!showInspector}
            className={inCanvasEditor
              ? `flex shrink-0 overflow-clip motion-safe:transition-[max-width] ${showInspector ? "max-w-80" : "max-w-0"}`
              : "hidden"}
          >
            <InspectorPanel
              prototype={canvasPage === "prototype" && selectedDoc && selectedNode && (
                <PrototypePanel doc={selectedDoc} node={selectedNode} onDispatchOps={handleDispatchOps}
                  onSelectNode={setSelectedNodeId} onAddScreen={(duplicate) => void handleAddScreen(duplicate)}
                  onPlay={() => setPlayFrom(startingScreen(selectedDoc, selectedNode.id))} />
              )}
              onImportImages={handleImageFiles}
              notify={notify}
              activeDesignSystem={activeDesignSystem}
              documents={workspace?.documents ?? []}
              selectedNode={selectedNode}
              isRootFrame={!!selectedNode && selectedNode.id === rootFrame?.id}
              parentHasAutoLayout={
                !!selectedNode &&
                !!rootFrame &&
                !!findParentInTree(rootFrame, selectedNode.id)?.autoLayout
              }
              tokens={tokensBundle?.tokens ?? activeDesignSystem?.referenceTokens ?? []}
              componentSets={workspace.componentSets ?? []}
              availableModes={workspace.availableModes ?? []}
              variableCollections={workspace.variableCollections ?? []}
              canImplement={!!frameIr}
              codeConnect={workspace.codeConnect}
              onCreateMappingForNode={handleCreateMappingForNode}
              onGenerateWithDevin={handleGenerateFromInspector}
              onBaseline={changes.mark}
              onJumpToCodeConnect={(entryId) => {
                if (entryId) patchComponents(({ unsavedLink }) =>
                  ({ unsavedLink: unsavedLink?.id === entryId ? unsavedLink : null }));
                setDraftCodeConnect(null);
                setSelectedCodeConnectId(entryId ?? null);
                openMappings();
              }}
              onDispatchOps={handleDispatchOps}
              onSwitchVariant={(nid, props) => void handleSwitchVariant(nid, props)}
              onSetInstanceProperty={(nid, prop, val) =>
                void handleSetInstanceProperty(nid, prop, val)
              }
              onApplyVariableMode={(nid, mid) => void handleApplyVariableMode(nid, mid)}
              onApplyCollectionMode={(nid, cid, mid) =>
                void handleApplyCollectionMode(nid, cid, mid)
              }
              onOpenShadcnTheme={() => setThemeScope(projectScope)}
              onInstantiateComponent={(sdoc, snode) =>
                void handleInstantiateComponent(sdoc, snode)
              }
              onExportAsset={(node, fmt, scale) => void handleExportAsset(node, fmt, scale)}
            />
          </div>

          {inTokens && (
            <TokensView
              initialFilter={tokenFilter}
              error={tokenError}
              onRetry={refreshTokens}
              notify={notify}
              onUseInAgent={() => {
                setSelectedNodeId(selectedFrameId);
                prepareCodePrompt(
                  "Revise os desvios de cor do frame em audit_ds_coverage. Aplique os tokens corretos à implementação, preserve os valores visuais e sinalize cores sem correspondência.",
                );
              }}
              onAskDevinTokens={(kind, text) => {
                // The Canvas session cannot write files, so configuring is Code's work.
                if (kind === "tokens_configure") {
                  prepareCodePrompt(text, { attach: false, taskKind: kind });
                  return;
                }
                setCanvasPrefill({ text, options: { attach: false, taskKind: kind } });
                setTokensChatOpen(true);
              }}
              onToggleAgent={() => setTokensChatOpen((open) => !open)}
              onSelectRepo={handleSelectRepo}
              onOpenDesignSystems={() => setDesignSystemsOpen(true)}
              onOpenShadcnTheme={() => setThemeScope(projectScope)}
              onSaveTokenConfig={handleSaveTokenConfig}
              onSyncFigmaToDs={handleSyncFigmaTokensToDs}
              onUpdateVariable={handleUpdateFigmaVariable}
              onUndoDoc={handleUndoDoc}
              onRedoDoc={handleRedoDoc}
              documents={workspace.documents}
              historyByDoc={workspace.history ?? {}}
              lastEditedDocId={lastTokenEditedDocId}
              pendingCodeSync={tokensPendingCodeSync}
              activeDesignSystem={activeDesignSystem}
              targetRepoPath={workspace.targetRepoPath}
              bundle={tokensBundle}
              frameIr={frameIr}
              agentTurns={tokenTurns}
              agentOpen={tokensChatOpen}
              agentBusy={agentBusy}
              onExportTokensFile={async (rel, content) => {
                const written = await api.writeGeneratedFile(rel, content);
                setTokensPendingCodeSync(false);
                notify(`Tokens salvos em ${written}`);
              }}
            />
          )}

          <CodeWorkspace
            contentKey={scope}
            workspace={workspace}
            agent={code}
            devServer={devServer}
            runner={runner}
            docId={selectedDocId}
            selection={selectedNode}
            busyElsewhere={canvas.busy}
            visible={activeTab === "code"}
            page={codePage}
            shared={codeBrowserShared}
            onShared={setCodeBrowserShared}
            onPage={(page) => {
              setTokenFilter("");
              setCodePage(page);
            }}
            onPrepare={(text) => {
              setAgentPrefillOptions({ attach: true, taskKind: "general" });
              setAgentPrefillPrompt(text);
            }}
            onSelectRepo={handleSelectRepo}
            onSwitchRepository={(snapshot, warning) => {
              if (warning) notify(warning);
              setProjectRevision((revision) => revision + 1);
              setRequestedCodeFile(null);
              setDraftCodeConnect(null);
              setSelectedCodeConnectId(null);
              setAgentPrefillPrompt(null);
              setWorkspace(snapshot);
              void refreshTokens();
            }}
            onCapture={({ workspace, docId, frameId, truncated }) => {
              setWorkspace(workspace);
              setSelectedDocId(docId);
              setSelectedFrameId(frameId);
              setSelectedNodeId(frameId);
              setCanvasPage("canvas");
              setCanvasSidebarTab("layers");
              setActiveTab("canvas");
              notify(truncated ? "Captura parcial. A página excedeu o limite de camadas ou profundidade." : "Tela capturada em um novo arquivo editável.");
            }}
            onInspectSite={handleInspectSite}
            inspectRequestNonce={inspectRequestNonce}
            onReportIssue={(issue) => void handleReportVisualIssue(issue)}
            colorRevision={colorRevision}
            requestedFile={requestedCodeFile}
          >
            {(codePage === "connect" || connectHeld) && (
              <div className={activeTab === "code" && codePage === "connect" ? "flex min-h-0 min-w-0 flex-1" : "hidden"}>
                <CodeConnectView
                  key={catalogKey}
                  contextKey={`figmify.previewContext.${catalogKey}`}
                  onOpenComponentCode={handleOpenComponentCode}
                  tokens={tokensBundle?.tokens ?? activeDesignSystem?.referenceTokens ?? []}
                  active={activeTab === "code" && codePage === "connect"}
                  onCodeChanged={() => setColorRevision((n) => n + 1)}
                  onOpenTokens={openTokens}
                  onSaveTokenConfig={handleSaveTokenConfig}
                  onAdjustColor={(text) => {
                    setConnectHeld(true);
                    prepareCodePrompt(text, { attach: false, taskKind: "tokens_configure" });
                  }}
                  selection={selectedNode}
                  onSelectRepo={handleSelectRepo}
                  onOpenLibrary={() => handleOpenFig("design_system")}
                  notify={notify}
                  activeDesignSystem={activeDesignSystem}
                  documents={workspace.documents}
                  registry={workspace.codeConnect}
                  componentCatalog={workspace.componentCatalog}
                  frameIr={frameIr}
                  draftEntry={draftCodeConnect}
                  selectedEntryId={selectedCodeConnectId}
                  onClearDraft={() => {
                    setDraftCodeConnect(null);
                    setSelectedCodeConnectId(null);
                  }}
                  onUpsert={async (entry) => {
                    const [snap, saved] = await api.upsertCodeConnect(entry);
                    setWorkspace(snap);
                    setDraftCodeConnect(null);
                    setSelectedCodeConnectId(saved.id);
                    return saved;
                  }}
                  onDelete={async (id) => {
                    const snap = await api.deleteCodeConnect(id);
                    setWorkspace(snap);
                  }}
                  onSaveToRepo={async () => {
                    const savedPath = await api.saveCodeConnectToRepo();
                    notify(`Salvo em ${savedPath}`);
                  }}
                  onAutoDiscover={() => api.autoDiscoverCodeConnect()}
                  onAskDevinToCreateComponent={handleAskDevinToCreateComponent}
                  unsavedEntry={components.unsavedLink}
                  onUnsavedEntry={(unsavedLink) => patchComponents(() => ({ unsavedLink }))}
                  view={components.view}
                  onView={(view) => patchComponents(() => ({ view }))}
                  exploredId={components.exploredId}
                  onExplore={(exploredId) => patchComponents(() => ({ exploredId }))}
                  onUseInAgent={requestImplementation}
                  onAddToTemplate={(part: Part) => {
                    patchComponents((current) => ({ parts: [...current.parts, part], section: "Templates" }));
                    notify(`${part.name} adicionado ao template. Abra Componentes para montá-lo.`);
                  }}
                />
              </div>
            )}
            {activeTab === "code" && codePage === "components" && (
              <ComponentCatalogView
                key={catalogKey}
                onUseInAgent={requestImplementation}
                section={components.section}
                onSection={(section) => patchComponents(() => ({ section }))}
                templateName={components.templateName}
                onTemplateName={(templateName) => patchComponents(() => ({ templateName }))}
                parts={components.parts}
                onParts={(parts) => patchComponents(() => ({ parts }))}
                onBrowseComponents={() => {
                  patchComponents(() => ({ view: "react" }));
                  setCodePage("connect");
                }}
                activeDesignSystem={activeDesignSystem}
                catalog={workspace.componentCatalog}
                registries={activeDesignSystem?.spec === "shadcn-registry" && (
                  <ShadcnRegistries
                    project={workspace.detectedShadcn}
                    hasRepo={!!workspace.targetRepoPath}
                    busy={agentBusy}
                    onDraft={(text) => prepareCodePrompt(text, { attach: false })}
                    onUpdate={(detectedShadcn, componentCatalog) => setWorkspace((current) =>
                      current && current.targetRepoPath === workspace.targetRepoPath
                        ? { ...current, detectedShadcn, componentCatalog: componentCatalog ?? current.componentCatalog }
                        : current
                    )}
                  />
                )}
                toolkit={activeDesignSystem && (
                  <AgentToolkit
                    profile={activeDesignSystem.name}
                    hasRepo={!!workspace.targetRepoPath}
                    config={workspace.acpConfig}
                    agent={code}
                    busy={agentBusy}
                  />
                )}
                storageKey={`figmify.componentTemplates.${catalogKey}`}
              />
            )}
          </CodeWorkspace>
        </div>
      </main>}

      {workspace && (
        <DesignSystemsDialog
          open={designSystemsOpen}
          profiles={workspace.designSystems}
          activeId={workspace.activeDesignSystemId}
          componentLibraries={workspace.componentCatalog.libraries}
          detectedShadcn={workspace.detectedShadcn}
          onClose={() => setDesignSystemsOpen(false)}
          onSelectActive={handleSelectDesignSystem}
          onCreate={async (input) => {
            profileSwitch.keep();
            const snap = await api.createDesignSystem(input);
            setWorkspace(snap);
            await refreshTokens();
            setDraftCodeConnect(null);
            setSelectedCodeConnectId(null);
            const { warning } = await activated(snap);
            return { id: snap.activeDesignSystemId, warning };
          }}
          onUpdate={async (input) => {
            const snap = await api.updateDesignSystem(input);
            setWorkspace(snap);
            await refreshTokens();
            notify(`Perfil "${input.name}" salvo.`);
          }}
          onDelete={async (id) => {
            profileSwitch.keep();
            const wasActive = workspace.activeDesignSystemId === id;
            const snap = await api.deleteDesignSystem(id);
            setWorkspace(snap);
            await refreshTokens();
            setDraftCodeConnect(null);
            setSelectedCodeConnectId(null);
            notify("Perfil de Design System removido.");
            if (!wasActive) return "";
            const { name, warning } = await activated(snap);
            return warning && `${name} agora é o Design System ativo. ${warning}`;
          }}
          onAddComponent={async (comp) => {
            const snap = await api.addDsComponent(comp);
            setWorkspace(snap);
            notify(`Componente <${comp.name} /> adicionado ao catálogo do DS.`);
          }}
          onImportRegistry={async (source) => {
            const res = await api.importShadcnRegistry(source);
            setWorkspace(res.workspace);
            await refreshTokens();
            notify(`${res.importedCount} componente(s) importado(s) do registry.json.`);
            return res;
          }}
          onManageTokens={async (profileId) => {
            if (!(await handleSelectDesignSystem(profileId)).switched) return false;
            openTokens();
            return true;
          }}
        />
      )}
      {changes.dialog}
      {profileSwitch.dialog}

      {workspace && designStart && !showProjects && designStart.path === projectPath && (
        <DesignStart
          plan={designStart.plan}
          agentName={agentDisplayName(workspace.acpConfig)}
          onSkip={() => setDesignStart(null)}
          onApply={async ({ screens, colors, implement }) => {
            const applied = await api.applyDesignStart(screens, colors ? designStart.mappings : null);
            setWorkspace(applied.workspace);
            setDesignStart(null);
            if (colors) void refreshTokens();
            if (implement) {
              screenQueue.start(applied.screens);
              setCodePage("files");
              setActiveTab("code");
            }
            const pages = applied.screens.length;
            notify(pages === 0 ? "O app agora usa as cores do design."
              : `${pages === 1 ? "1 página criada" : `${pages} páginas criadas`} no app${colors ? ", com as cores do design" : ""}.`);
          }}
        />
      )}

      {workspace && (
        <SettingsDialog
          open={settingsOpen}
          config={workspace.acpConfig}
          session={activeAgent.session}
          detectedAgents={workspace.detectedAgents}
          onInspect={(docId, id) => {
            if (!revealLayer(docId, id)) return notify("A camada não está mais disponível.");
            setSettingsOpen(false);
            openArea("canvas");
          }}
          onClose={() => setSettingsOpen(false)}
          onSave={handleSaveAcpConfig}
        />
      )}

      {playFrom && selectedDoc && (
        <PrototypePlayer doc={selectedDoc} documents={workspace?.documents} startId={playFrom} selectedId={selectedNodeId} onClose={() => setPlayFrom(null)} />
      )}

      <ClipboardDialog
        open={clipboardOpen}
        sourcePath={clipboardSourcePath}
        onSourceChange={setClipboardSourcePath}
        onClose={() => setClipboardOpen(false)}
        onImport={handleImportClipboard}
      />

      {workspace && (
        <ShadcnThemeDialog
          open={themeScope === projectScope}
          repoPath={workspace.targetRepoPath}
          catalog={workspace.componentCatalog.localComponents}
          contextKey={`figmify.previewContext.${catalogKey}`}
          closeState={themeCloseState}
          documents={workspace.documents}
          onClose={() => setThemeScope(undefined)}
          activeDesignSystem={activeDesignSystem}
          docId={selectedDoc?.id}
          frameId={rootFrame?.id}
          notify={notify}
          onApplied={(res) => {
            setWorkspace(res.workspace);
            void refreshTokens();
            if (res.preview.codeReview?.compatible) {
              setTokensPendingCodeSync(false);
            } else {
              const libDoc = res.workspace.documents.find((d) => d.role === "design_system");
              if (libDoc) setLastTokenEditedDocId(libDoc.id);
              setTokensPendingCodeSync(true);
            }
            const synced =
              res.syncedFiles.length > 0
                ? ` · código sincronizado (${res.syncedFiles.join(", ")})`
                : "";
            notify(`Tema shadcn (${res.preview.style}) aplicado${synced}.`);
          }}
        />
      )}
    </div>
  );
}
