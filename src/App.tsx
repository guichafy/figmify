import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AgentPanel,
  type AgentTimelineItem,
  type PendingPermission,
  type WireLogEntry,
} from "./components/AgentPanel";
import { CanvasViewport } from "./components/CanvasViewport";
import { ClipboardDialog } from "./components/ClipboardDialog";
import { CodeConnectView } from "./components/CodeConnectView";
import { DesignSystemsDialog } from "./components/DesignSystemsDialog";
import { InspectorPanel } from "./components/InspectorPanel";
import { LayerTree } from "./components/LayerTree";
import { SettingsDialog } from "./components/SettingsDialog";
import { StorybookView } from "./components/StorybookView";
import { TokensView } from "./components/TokensView";
import { TopBar } from "./components/TopBar";
import { exportNodeToSvg, renderNodeToDataUrl } from "./canvas/exporter";
import {
  api,
  isTauriRuntime,
  pickDirectoryDialog,
  pickExportAssetDialog,
  pickFigFileDialog,
  pickSaveFigDialog,
} from "./lib/tauri";
import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  AcpUiEvent,
  CodeConnectEntry,
  DesignIRDocument,
  EditorOp,
  FigNode,
  ParsedFigDocument,
  StudioTab,
  TokenExportBundle,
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

function pickInitialSelection(docs: ParsedFigDocument[]): {
  docId: string | null;
  frameId: string | null;
  nodeId: string | null;
} {
  // Prefer a Screen document over a DesignSystem document on initial open
  const screenDoc =
    docs.find((d) => d.role === "screen" && d.pages.some((p) => p.children.length > 0)) ??
    docs.find((d) => d.pages.some((p) => p.children.length > 0));
  if (!screenDoc) return { docId: null, frameId: null, nodeId: null };
  const firstFrame = screenDoc.pages.flatMap((p) => p.children)[0];
  return {
    docId: screenDoc.id,
    frameId: firstFrame?.id ?? null,
    nodeId: firstFrame?.id ?? null,
  };
}

function timeNow(): string {
  return new Date().toLocaleTimeString("pt-BR", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

const DEFAULT_ACP_SESSION: AcpSessionInfo = {
  connected: false,
  sessionId: null,
  agentName: null,
  agentVersion: null,
  protocolVersion: null,
  cwd: "",
  isMock: false,
  mcpAttached: false,
};

export default function App() {
  const [activeTab, setActiveTab] = useState<StudioTab>("canvas");
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);
  const [selectedDocId, setSelectedDocId] = useState<string | null>(null);
  const [selectedFrameId, setSelectedFrameId] = useState<string | null>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [hoveredNodeId, setHoveredNodeId] = useState<string | null>(null);
  const [frameIr, setFrameIr] = useState<DesignIRDocument | null>(null);
  const [tokensBundle, setTokensBundle] = useState<TokenExportBundle | null>(null);
  const [draftCodeConnect, setDraftCodeConnect] = useState<CodeConnectEntry | null>(null);
  const [selectedCodeConnectId, setSelectedCodeConnectId] = useState<string | null>(null);
  const [agentPrefillPrompt, setAgentPrefillPrompt] = useState<string | null>(null);
  const [designSystemsOpen, setDesignSystemsOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [clipboardOpen, setClipboardOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  // ACP Harness State
  const [acpSession, setAcpSession] = useState<AcpSessionInfo>(DEFAULT_ACP_SESSION);
  const [timeline, setTimeline] = useState<AgentTimelineItem[]>([]);
  const [pendingPermissions, setPendingPermissions] = useState<PendingPermission[]>([]);
  const [wireLogs, setWireLogs] = useState<WireLogEntry[]>([]);
  const [agentBusy, setAgentBusy] = useState(false);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((curr) => (curr === msg ? null : curr));
    }, 3500);
  }, []);

  const refreshTokens = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const bundle = await api.getDesignTokens();
      setTokensBundle(bundle);
    } catch {
      // ignore if empty
    }
  }, []);

  // Initial Bootstrap
  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    (async () => {
      try {
        const snap = await api.getWorkspaceState();
        setWorkspace(snap);
        const init = pickInitialSelection(snap.documents);
        setSelectedDocId(init.docId);
        setSelectedFrameId(init.frameId);
        setSelectedNodeId(init.nodeId);
        const status = await api.acpStatus();
        setAcpSession(status);
        await refreshTokens();
      } catch (err) {
        notify(`Erro ao inicializar workspace: ${String(err)}`);
      }
    })();
  }, [notify, refreshTokens]);

  // Subscribe to real-time workspace updates pushed by Rust (e.g., Devin live MCP canvas writes!)
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    api
      .listenWorkspaceUpdates((snap) => {
        setWorkspace(snap);
        void refreshTokens();
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [refreshTokens]);

  // Refresh Semantic Design IR whenever selected frame or Code Connect registry changes
  useEffect(() => {
    if (!isTauriRuntime() || !selectedDocId || !selectedFrameId) {
      setFrameIr(null);
      return;
    }
    let cancelled = false;
    api
      .getFrameIr(selectedDocId, selectedFrameId)
      .then((ir) => {
        if (!cancelled) setFrameIr(ir);
      })
      .catch(() => {
        if (!cancelled) setFrameIr(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedDocId, selectedFrameId, workspace?.codeConnect, workspace?.documents]);

  // Subscribe to ACP streaming events from Rust backend
  useEffect(() => {
    let unlisten: (() => void) | undefined;

    const handleAcpEvent = (evt: AcpUiEvent) => {
      switch (evt.eventType) {
        case "connected":
          setAcpSession(evt.info);
          setTimeline((prev) => [
            ...prev,
            {
              id: `sys-${Date.now()}`,
              kind: "system",
              title: "ACP Conectado",
              text: `Sessão ${evt.info.sessionId} iniciada em ${evt.info.agentName} (cwd: ${evt.info.cwd})`,
              timestamp: timeNow(),
            },
          ]);
          break;
        case "session_update": {
          const t = evt.update_type;
          if (t === "agent_message_chunk" && evt.text) {
            setTimeline((prev) => {
              const last = prev[prev.length - 1];
              if (last && last.kind === "assistant") {
                return [
                  ...prev.slice(0, -1),
                  { ...last, text: last.text + evt.text },
                ];
              }
              return [
                ...prev,
                {
                  id: `msg-${Date.now()}-${Math.random()}`,
                  kind: "assistant",
                  title: "Devin (ACP)",
                  text: evt.text ?? "",
                  timestamp: timeNow(),
                },
              ];
            });
          } else if (t === "agent_thought_chunk" && evt.text) {
            setTimeline((prev) => {
              const last = prev[prev.length - 1];
              if (last && last.kind === "thought") {
                return [
                  ...prev.slice(0, -1),
                  { ...last, text: last.text + evt.text },
                ];
              }
              return [
                ...prev,
                {
                  id: `thought-${Date.now()}-${Math.random()}`,
                  kind: "thought",
                  title: "Raciocínio do Agente",
                  text: evt.text ?? "",
                  timestamp: timeNow(),
                },
              ];
            });
          } else if (t === "plan") {
            const entries = Array.isArray(evt.raw?.entries)
              ? (evt.raw.entries as { content?: string; status?: string }[])
                  .map((e) => `• [${e.status ?? "pending"}] ${e.content ?? ""}`)
                  .join("\n")
              : evt.text ?? "";
            setTimeline((prev) => [
              ...prev,
              {
                id: `plan-${Date.now()}-${Math.random()}`,
                kind: "plan",
                title: "Plano de Execução",
                text: entries,
                timestamp: timeNow(),
              },
            ]);
          } else if (t === "tool_call" || t === "tool_call_update") {
            setTimeline((prev) => [
              ...prev,
              {
                id: `tool-${Date.now()}-${Math.random()}`,
                kind: "tool",
                title: `Tool Call (${evt.tool_status ?? "running"})`,
                text: evt.tool_title ?? evt.tool_call_id ?? "Tool execution",
                timestamp: timeNow(),
              },
            ]);
          }
          break;
        }
        case "permission_request":
          setPendingPermissions((prev) => [
            ...prev,
            {
              requestId: evt.request_id,
              sessionId: evt.session_id,
              toolCallId: evt.tool_call_id,
              title: evt.title,
              description: evt.description,
              options: evt.options,
            },
          ]);
          break;
        case "file_written":
          setTimeline((prev) => [
            ...prev,
            {
              id: `file-${Date.now()}`,
              kind: "file",
              title: "Arquivo gravado via ACP fs/write_text_file",
              text: `${evt.path} (${evt.bytes} bytes)`,
              timestamp: timeNow(),
            },
          ]);
          break;
        case "turn_completed":
          setAgentBusy(false);
          break;
        case "raw_wire_log":
          setWireLogs((prev) => [
            ...prev.slice(-120),
            {
              id: `w-${Date.now()}-${Math.random()}`,
              direction: evt.direction,
              payload: evt.payload,
            },
          ]);
          break;
        case "disconnected":
          setAcpSession(DEFAULT_ACP_SESSION);
          setAgentBusy(false);
          break;
        case "error":
          setAgentBusy(false);
          notify(`Erro ACP: ${evt.message}`);
          break;
      }
    };

    api.listenAcpEvents(handleAcpEvent).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, [notify]);

  // Global Figma Clipboard Paste listener (Cmd+V anywhere when not focused on an input)
  useEffect(() => {
    const onPaste = async (e: ClipboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable)
      ) {
        return;
      }
      const html = e.clipboardData?.getData("text/html") ?? "";
      if (html.includes("<!--(figma)") && isTauriRuntime()) {
        e.preventDefault();
        try {
          const snap = await api.importFigmaClipboard(html);
          setWorkspace(snap);
          const latest = snap.documents[snap.documents.length - 1];
          const firstFrame = latest?.pages.flatMap((p) => p.children)[0];
          if (latest && firstFrame) {
            setSelectedDocId(latest.id);
            setSelectedFrameId(firstFrame.id);
            setSelectedNodeId(firstFrame.id);
          }
          await refreshTokens();
          notify(`Frame colado do Figma (${latest?.name}) decodificado via Kiwi!`);
        } catch (err) {
          notify(`Erro ao importar clipboard Figma: ${String(err)}`);
        }
      }
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [notify, refreshTokens]);

  const selectedDoc = useMemo(
    () => workspace?.documents.find((d) => d.id === selectedDocId) ?? null,
    [workspace, selectedDocId]
  );

  const rootFrame = useMemo(() => {
    if (!selectedDoc || !selectedFrameId) return null;
    return findRootFrameForNode(selectedDoc, selectedFrameId);
  }, [selectedDoc, selectedFrameId]);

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

  const handleSelectDesignSystem = async (profileId: string) => {
    try {
      const snap = await api.setActiveDesignSystem(profileId);
      setWorkspace(snap);
      setDraftCodeConnect(null);
      setSelectedCodeConnectId(null);
      await refreshTokens();
      const chosen = snap.designSystems.find((d) => d.id === profileId);
      notify(`Design System ativo: ${chosen?.name ?? profileId}`);
    } catch (err) {
      notify(`Erro ao trocar Design System: ${String(err)}`);
    }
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
      const snap = await api.openFigFile(path, role);
      setWorkspace(snap);
      const added = snap.documents.find((d) => d.filePath === path);
      const firstFrame = added?.pages.flatMap((p) => p.children)[0];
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

  const handleImportClipboard = async (payload: string, name?: string) => {
    const snap = await api.importFigmaClipboard(payload, name);
    setWorkspace(snap);
    const added = snap.documents[snap.documents.length - 1];
    const firstFrame = added?.pages.flatMap((p) => p.children)[0];
    if (added && firstFrame) {
      setSelectedDocId(added.id);
      setSelectedFrameId(firstFrame.id);
      setSelectedNodeId(firstFrame.id);
    }
    await refreshTokens();
    notify(`Clipboard Figma importado: ${added?.name}`);
  };

  const handleRemoveDoc = async (docId: string) => {
    const snap = await api.removeFigDocument(docId);
    setWorkspace(snap);
    if (selectedDocId === docId) {
      const next = pickInitialSelection(snap.documents);
      setSelectedDocId(next.docId);
      setSelectedFrameId(next.frameId);
      setSelectedNodeId(next.nodeId);
    }
    await refreshTokens();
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

  const handleLoadShowcase = async (preset: "laranjapay" | "acme") => {
    try {
      const snap = await api.loadSampleWorkspace(preset);
      setWorkspace(snap);
      const init = pickInitialSelection(snap.documents);
      setSelectedDocId(init.docId);
      setSelectedFrameId(init.frameId);
      setSelectedNodeId(init.nodeId);
      setDraftCodeConnect(null);
      setSelectedCodeConnectId(null);
      await refreshTokens();
      notify(
        preset === "laranjapay"
          ? "Showcase LaranjaPay carregado (LaranjaPayDS.fig + LaranjaPayApp.fig · 4 telas)."
          : "Demo Acme carregado (AcmeDesignSystem.fig + CheckoutDashboard.fig)."
      );
    } catch (err) {
      notify(`Erro ao carregar showcase: ${String(err)}`);
    }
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

  const handleUndo = useCallback(async () => {
    if (!selectedDocId) return;
    try {
      const snap = await api.undoDocumentEdit(selectedDocId);
      setWorkspace(snap);
    } catch {
      // nothing to undo
    }
  }, [selectedDocId]);

  const handleRedo = useCallback(async () => {
    if (!selectedDocId) return;
    try {
      const snap = await api.redoDocumentEdit(selectedDocId);
      setWorkspace(snap);
    } catch {
      // nothing to redo
    }
  }, [selectedDocId]);

  const handleSaveFig = useCallback(async () => {
    if (!selectedDocId) return;
    const currDoc = workspace?.documents.find((d) => d.id === selectedDocId);
    if (!currDoc) return;
    try {
      let targetPath = currDoc.filePath;
      if (!targetPath) {
        targetPath = await pickSaveFigDialog(currDoc.name);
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
        })`
      );
    } catch (err) {
      notify(`Erro ao salvar .fig: ${String(err)}`);
    }
  }, [selectedDocId, workspace?.documents, notify]);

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
          payload = exportNodeToSvg(node, currDoc?.images);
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

  const handleInstantiateComponent = useCallback(
    async (symbolDocId: string, symbolNodeId: string) => {
      if (!selectedDocId || !selectedFrameId) return;
      try {
        const snap = await api.instantiateComponent(
          selectedDocId,
          selectedFrameId,
          symbolDocId,
          symbolNodeId,
          48,
          48
        );
        setWorkspace(snap);
        notify("Instância do componente criada no Canvas!");
      } catch (err) {
        notify(`Erro ao instanciar componente: ${String(err)}`);
      }
    },
    [selectedDocId, selectedFrameId, notify]
  );

  const handleCopyAsFigma = useCallback(
    async (nodeId: string) => {
      if (!selectedDocId) return;
      try {
        const exp = await api.exportFigmaClipboard(selectedDocId, [nodeId]);
        if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
          const item = new ClipboardItem({
            "text/html": new Blob([exp.html], { type: "text/html" }),
            "text/plain": new Blob([exp.html], { type: "text/plain" }),
          });
          await navigator.clipboard.write([item]);
        } else {
          await navigator.clipboard.writeText(exp.html);
        }
        notify(
          `Copiado no formato Figma (${exp.nodeCount} nó${exp.nodeCount > 1 ? "s" : ""}) — cole com Cmd+V no Figma ou FigForge!`
        );
      } catch (err) {
        notify(`Erro ao copiar como Figma: ${String(err)}`);
      }
    },
    [selectedDocId, notify]
  );

  const handleSelectRepo = async () => {
    const dir = await pickDirectoryDialog("Selecionar repositório React / Design System");
    if (!dir) return;
    try {
      const snap = await api.setTargetRepository(dir);
      setWorkspace(snap);
      notify(
        `Repositório carregado (${snap.storybook.localComponents.length} componentes React escaneados).`
      );
    } catch (err) {
      notify(`Erro ao escanear repositório: ${String(err)}`);
    }
  };

  const handleAcpConnect = async () => {
    try {
      const info = await api.acpConnect();
      setAcpSession(info);
    } catch (err) {
      notify(`Erro ao conectar ACP: ${String(err)}`);
    }
  };

  const handleAcpSend = async (prompt: string, attachIr: boolean) => {
    if (!acpSession.connected) {
      await handleAcpConnect();
    }
    setTimeline((prev) => [
      ...prev,
      {
        id: `user-${Date.now()}`,
        kind: "user",
        title: "Você",
        text: prompt,
        timestamp: timeNow(),
      },
    ]);
    setAgentBusy(true);
    try {
      await api.acpSendPrompt(
        prompt,
        attachIr ? selectedDocId : null,
        attachIr ? selectedFrameId : null
      );
    } catch (err) {
      setAgentBusy(false);
      notify(`Falha ao enviar prompt ACP: ${String(err)}`);
    }
  };

  const handleRespondPermission = async (
    requestId: string,
    optionId: string | null
  ) => {
    setPendingPermissions((prev) =>
      prev.filter((p) => p.requestId !== requestId)
    );
    try {
      await api.acpRespondPermission(requestId, optionId);
    } catch (err) {
      notify(`Erro ao responder permissão ACP: ${String(err)}`);
    }
  };

  const handleSaveAcpConfig = async (cfg: AcpHarnessConfig) => {
    const updated = await api.updateAcpConfig(cfg);
    setWorkspace((prev) => (prev ? { ...prev, acpConfig: updated } : prev));
    notify("Configuração do Harness ACP atualizada.");
  };

  const handleCreateMappingForNode = (node: FigNode) => {
    const name = node.instanceRef?.componentName ?? node.name;
    setDraftCodeConnect({
      id: "",
      figmaComponentKey: node.componentKey ?? node.instanceRef?.componentKey ?? "",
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
    setActiveTab("code-connect");
  };

  const handleAskDevinToCreateComponent = (
    figmaName: string,
    componentKey: string | null
  ) => {
    const suggestedComp =
      figmaName.split("/")[0].replace(/[^A-Za-z0-9]/g, "") || "NewComponent";
    const ds = activeDesignSystem;
    const stackDesc =
      ds?.styling === "tokens_css"
        ? `React + TypeScript seguindo a stack proprietária de ${ds.name} (${ds.packageScope} + CSS Tokens, SEM Tailwind/shadcn/Radix)`
        : ds?.styling === "mui_sx"
          ? `React + TypeScript usando ${ds.name} (${ds.packageScope} + sx prop, SEM Tailwind/shadcn)`
          : `React + TypeScript + Tailwind CSS v4 seguindo ${ds?.name ?? "o Design System ativo"} (${ds?.primitives ?? "radix-ui"})`;
    setAgentPrefillPrompt(
      `O componente do Figma "${figmaName}"${componentKey ? ` (key: ${componentKey})` : ""} ainda não existe no Design System "${ds?.name ?? "ativo"}". Crie o componente <${suggestedComp} /> em ${stackDesc} seguindo os Design Tokens extraídos (sem cores hardcoded), adicione uma story de exemplo e sugira a entrada correspondente em figforge.connect.json.`
    );
    setActiveTab("agent");
  };

  const handleGenerateFromInspector = () => {
    setActiveTab("agent");
  };

  if (!isTauriRuntime()) {
    return (
      <main className="flex h-full flex-col items-center justify-center bg-[#0b0d14] p-8 text-center text-slate-200">
        <h1 className="text-xl font-bold">FigForge Studio (Desktop Tauri App)</h1>
        <p className="mt-2 max-w-md text-xs text-slate-400">
          Execute com <code>pnpm tauri:dev</code> para iniciar o backend nativo em Rust (parser binário <code>.fig</code> Kiwi, cliente ACP para <code>devin acp</code> e servidor MCP embutido).
        </p>
      </main>
    );
  }

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-[var(--ff-bg)] text-[var(--ff-text)]">
      <TopBar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        designSystems={workspace?.designSystems ?? []}
        activeDesignSystem={activeDesignSystem}
        onSelectDesignSystem={handleSelectDesignSystem}
        onOpenDesignSystemsManager={() => setDesignSystemsOpen(true)}
        targetRepoPath={workspace?.targetRepoPath ?? null}
        acpSession={acpSession}
        onOpenScreenFig={() => handleOpenFig("screen")}
        onOpenDsFig={() => handleOpenFig("design_system")}
        onOpenClipboardModal={() => setClipboardOpen(true)}
        onSelectRepo={handleSelectRepo}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      {/* Centralized Polite Live Region for notifications */}
      <div aria-live="polite" className="pointer-events-none fixed right-4 bottom-4 z-50">
        {toast && (
          <div className="rounded-xl border border-indigo-500/50 bg-[#151929] px-4 py-2.5 text-xs font-medium text-slate-100 shadow-2xl">
            {toast}
          </div>
        )}
      </div>

      <main className="flex flex-1 overflow-hidden">
        {activeTab === "canvas" && workspace && (
          <>
            <LayerTree
              documents={workspace.documents}
              historyByDoc={workspace.history ?? {}}
              codeConnect={workspace.codeConnect}
              activeDesignSystem={activeDesignSystem}
              storybook={workspace.storybook}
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
              onCreateNewDocument={(preset) => void handleCreateNewDocument(preset)}
              onLoadShowcase={(preset) => void handleLoadShowcase(preset)}
              onDispatchOps={handleDispatchOps}
            />
            <CanvasViewport
              docId={selectedDocId}
              docName={selectedDoc?.name ?? null}
              docImages={selectedDoc?.images}
              rootFrame={rootFrame}
              selectedNodeId={selectedNodeId}
              hoveredNodeId={hoveredNodeId}
              codeConnect={workspace.codeConnect}
              activeDesignSystem={activeDesignSystem}
              availableModes={workspace.availableModes ?? []}
              frameIr={frameIr}
              historyStatus={selectedDocId ? workspace.history?.[selectedDocId] ?? null : null}
              onSelectNode={(nid) => setSelectedNodeId(nid)}
              onHoverNode={setHoveredNodeId}
              onDispatchOps={handleDispatchOps}
              onUndo={() => void handleUndo()}
              onRedo={() => void handleRedo()}
              onSaveFig={() => void handleSaveFig()}
              onCopyAsFigma={(nid) => void handleCopyAsFigma(nid)}
              onCreateNewDocument={() => void handleCreateNewDocument("desktop")}
              onApplyVariableMode={(nid, mid) => void handleApplyVariableMode(nid, mid)}
              onExportAsset={(node, fmt, scale) => void handleExportAsset(node, fmt, scale)}
            />
            <InspectorPanel
              activeDesignSystem={activeDesignSystem}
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
              frameIr={frameIr}
              codeConnect={workspace.codeConnect}
              onSelectNode={(nid) => setSelectedNodeId(nid)}
              onCreateMappingForNode={handleCreateMappingForNode}
              onGenerateWithDevin={handleGenerateFromInspector}
              onJumpToCodeConnect={(entryId) => {
                setDraftCodeConnect(null);
                setSelectedCodeConnectId(entryId ?? null);
                setActiveTab("code-connect");
              }}
              onDispatchOps={handleDispatchOps}
              onSwitchVariant={(nid, props) => void handleSwitchVariant(nid, props)}
              onApplyVariableMode={(nid, mid) => void handleApplyVariableMode(nid, mid)}
              onInstantiateComponent={(sdoc, snode) =>
                void handleInstantiateComponent(sdoc, snode)
              }
              onExportAsset={(node, fmt, scale) => void handleExportAsset(node, fmt, scale)}
            />
          </>
        )}

        {activeTab === "code-connect" && workspace && (
          <CodeConnectView
            activeDesignSystem={activeDesignSystem}
            documents={workspace.documents}
            registry={workspace.codeConnect}
            storybook={workspace.storybook}
            frameIr={frameIr}
            draftEntry={draftCodeConnect}
            selectedEntryId={selectedCodeConnectId}
            onClearDraft={() => {
              setDraftCodeConnect(null);
              setSelectedCodeConnectId(null);
            }}
            onUpsert={async (entry) => {
              const snap = await api.upsertCodeConnect(entry);
              setWorkspace(snap);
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
            onOpenDesignSystemsManager={() => setDesignSystemsOpen(true)}
          />
        )}

        {activeTab === "storybook" && workspace && (
          <StorybookView
            activeDesignSystem={activeDesignSystem}
            catalog={workspace.storybook}
            onConnectStorybook={async (url) => {
              const cat = await api.connectStorybook(url);
              setWorkspace((prev) => (prev ? { ...prev, storybook: cat } : prev));
              notify(`Storybook conectado (${cat.externalStories.length} stories).`);
            }}
            onDisconnectStorybook={async () => {
              const cat = await api.disconnectStorybook();
              setWorkspace((prev) => (prev ? { ...prev, storybook: cat } : prev));
            }}
          />
        )}

        {activeTab === "tokens" && (
          <TokensView
            activeDesignSystem={activeDesignSystem}
            bundle={tokensBundle}
            frameIr={frameIr}
            onExportTokensFile={async (rel, content) => {
              const written = await api.writeGeneratedFile(rel, content);
              notify(`Tokens salvos em ${written}`);
            }}
          />
        )}

        {activeTab === "agent" && workspace && (
          <AgentPanel
            activeDesignSystem={activeDesignSystem}
            session={acpSession}
            config={workspace.acpConfig}
            devinDetected={workspace.devinDetected}
            frameIr={frameIr}
            timeline={timeline}
            pendingPermissions={pendingPermissions}
            wireLogs={wireLogs}
            busy={agentBusy}
            prefillPrompt={agentPrefillPrompt}
            onClearPrefill={() => setAgentPrefillPrompt(null)}
            onConnect={handleAcpConnect}
            onDisconnect={async () => {
              await api.acpDisconnect();
              setAcpSession(DEFAULT_ACP_SESSION);
            }}
            onSendPrompt={handleAcpSend}
            onCancelTurn={async () => {
              await api.acpCancelTurn();
              setAgentBusy(false);
            }}
            onRespondPermission={handleRespondPermission}
            onSaveExtractedCode={async (rel, code) => {
              const path = await api.writeGeneratedFile(rel, code);
              notify(`Componente salvo em ${path}`);
            }}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        )}
      </main>

      {workspace && (
        <DesignSystemsDialog
          open={designSystemsOpen}
          profiles={workspace.designSystems}
          activeId={workspace.activeDesignSystemId}
          detectedShadcn={workspace.detectedShadcn}
          onClose={() => setDesignSystemsOpen(false)}
          onSelectActive={handleSelectDesignSystem}
          onCreate={async (input) => {
            const snap = await api.createDesignSystem(input);
            setWorkspace(snap);
            await refreshTokens();
            notify(`Design System "${input.name}" criado e ativado!`);
          }}
          onUpdate={async (input) => {
            const snap = await api.updateDesignSystem(input);
            setWorkspace(snap);
            await refreshTokens();
            notify(`Perfil "${input.name}" salvo.`);
          }}
          onDelete={async (id) => {
            const snap = await api.deleteDesignSystem(id);
            setWorkspace(snap);
            await refreshTokens();
            notify("Perfil de Design System removido.");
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
        />
      )}

      {workspace && (
        <SettingsDialog
          open={settingsOpen}
          config={workspace.acpConfig}
          devinDetected={workspace.devinDetected}
          devinPath={workspace.devinPath}
          onClose={() => setSettingsOpen(false)}
          onSave={handleSaveAcpConfig}
        />
      )}

      <ClipboardDialog
        open={clipboardOpen}
        onClose={() => setClipboardOpen(false)}
        onImport={handleImportClipboard}
      />
    </div>
  );
}
