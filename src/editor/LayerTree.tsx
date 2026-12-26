import { useEffect, useState, type ReactNode } from "react";
import {
  ChevronDown,
  ChevronRight,
  ClipboardCopy,
  Component,
  Eye,
  EyeOff,
  FileCode2,
  FilePlus2,
  Frame,
  GripVertical,
  Layers,
  Library,
  Lock,
  MessageSquare,
  Plus,
  Search,
  Sparkles,
  Trash2,
  Type,
  Unlock,
} from "lucide-react";
import { isComponentLike } from "../lib/figmaGeometry";
import { pageClipboardSelection } from "../lib/figmaClipboard";
import { groupLibraryComponentSets, hasLibraryDocument } from "../lib/shadcnAssets";
import type {
  CodeConnectRegistry,
  ComponentSetInfo,
  DesignSystemProfile,
  EditorOp,
  FigNode,
  HistoryStatus,
  ParsedFigDocument,
  ComponentCatalog,
} from "../types";

export type CanvasSidebarTab = "chat" | "layers" | "assets";

interface LayerTreeProps {
  visible?: boolean;
  tab: CanvasSidebarTab;
  onTabChange: (tab: CanvasSidebarTab) => void;
  needsPermission?: boolean;
  chat: ReactNode;
  documents: ParsedFigDocument[];
  historyByDoc: Record<string, HistoryStatus>;
  codeConnect: CodeConnectRegistry;
  activeDesignSystem: DesignSystemProfile | null;
  componentCatalog: ComponentCatalog;
  componentSets?: ComponentSetInfo[];
  selectedDocId: string | null;
  selectedFrameId: string | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onRemoveDocument: (docId: string) => void;
  onCopyPage: (selection: { docId: string; nodeIds: string[] }) => void;
  onCreateNewDocument: (preset: "desktop" | "mobile") => void;
  onInstantiateComponent?: (symbolDocId: string, symbolNodeId: string) => void;
  onAttachShadcnLibrary?: () => void;
  onDispatchOps: (
    label: string,
    ops: EditorOp[],
    coalesceKey?: string
  ) => Promise<string | null>;
}

function isMapped(node: FigNode, registry: CodeConnectRegistry): boolean {
  if (!node.instanceRef) return false;
  const key = node.componentKey ?? node.instanceRef.componentKey;
  const name = (node.instanceRef.componentName ?? node.name).toLowerCase();
  return registry.entries.some((e) => {
    if (key && e.figmaComponentKey === key) return true;
    const pat = e.figmaNamePattern.toLowerCase();
    if (pat === name) return true;
    if (pat.endsWith("*") && name.startsWith(pat.slice(0, -1))) return true;
    return false;
  });
}

function nodeMatchesQuery(node: FigNode, query: string): boolean {
  if (!query) return true;
  if (node.name.toLowerCase().includes(query)) return true;
  if (node.text?.characters.toLowerCase().includes(query)) return true;
  return node.children.some((c) => nodeMatchesQuery(c, query));
}

function NodeIcon({ node }: { node: FigNode }) {
  if (isComponentLike(node)) {
    return <Component className="h-3.5 w-3.5 shrink-0 text-component" aria-hidden="true" />;
  }
  switch (node.nodeType) {
    case "TEXT":
      return <Type className="h-3.5 w-3.5 shrink-0 text-muted" aria-hidden="true" />;
    case "CANVAS":
      return <Layers className="h-3.5 w-3.5 shrink-0 text-muted" aria-hidden="true" />;
    default:
      return <Frame className="h-3.5 w-3.5 shrink-0 text-muted" aria-hidden="true" />;
  }
}

export function LayerTree({
  visible = true,
  tab: sidebarTab,
  onTabChange: setSidebarTab,
  needsPermission = false,
  chat,
  documents,
  historyByDoc,
  codeConnect,
  activeDesignSystem,
  componentCatalog,
  componentSets = [],
  selectedDocId,
  selectedFrameId,
  selectedNodeId,
  hoveredNodeId,
  onSelectNode,
  onHoverNode,
  onRemoveDocument,
  onCopyPage,
  onCreateNewDocument,
  onInstantiateComponent,
  onAttachShadcnLibrary,
  onDispatchOps,
}: LayerTreeProps) {
  const [viewport, setViewport] = useState(window.innerWidth);
  const [preferredChatWidth, setPreferredChatWidth] = useState<number>();
  const [newMenuOpen, setNewMenuOpen] = useState(false);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [filterText, setFilterText] = useState("");
  const [draggingNodeId, setDraggingNodeId] = useState<string | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
  const query = filterText.trim().toLowerCase();

  useEffect(() => {
    const onResize = () => setViewport(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const chatMin = 350;
  const chatMax = Math.max(chatMin, Math.min(560, viewport - 700));
  const clampChatWidth = (value: number) => Math.max(chatMin, Math.min(value, chatMax));
  const chatWidth = clampChatWidth(preferredChatWidth ?? Math.round(viewport * 0.28));
  const isChatTab = sidebarTab === "chat";
  const sidebarWidth = isChatTab ? chatWidth : 280;

  const toggle = (id: string) =>
    setCollapsed((prev) => ({ ...prev, [id]: !prev[id] }));

  const libraryGroups = groupLibraryComponentSets(componentSets, query);
  const libraryNames = new Set(componentSets.map((cs) => cs.setName.toLowerCase()));
  const showAttachShadcnCard =
    (activeDesignSystem?.id === "shadcn-ui" || activeDesignSystem?.id === "shadcn-base-ui") &&
    !hasLibraryDocument(documents) &&
    Boolean(onAttachShadcnLibrary);

  // Build fallback draggable DS Assets suggestions for components not already in the open .ds.fig library
  const dsAssets = (() => {
    const items: {
      id: string;
      componentName: string;
      figmaName: string;
      importPath: string;
      componentKey: string | null;
      connected: boolean;
    }[] = [];
    const seen = new Set<string>(libraryNames);

    for (const entry of codeConnect.entries) {
      if (seen.has(entry.componentName.toLowerCase())) continue;
      seen.add(entry.componentName.toLowerCase());
      items.push({
        id: `cc-${entry.id}`,
        componentName: entry.componentName,
        figmaName: entry.figmaNamePattern.replace(/\*$/, ""),
        importPath: entry.importPath,
        componentKey: entry.figmaComponentKey,
        connected: true,
      });
    }
    for (const comp of componentCatalog.localComponents) {
      if (!seen.has(comp.name.toLowerCase())) {
        seen.add(comp.name.toLowerCase());
        items.push({
          id: `cat-${comp.id}`,
          componentName: comp.name,
          figmaName: comp.name,
          importPath: comp.importPath,
          componentKey: null,
          connected: false,
        });
      }
    }
    if (!query) return items;
    return items.filter(
      (i) =>
        i.componentName.toLowerCase().includes(query) ||
        i.figmaName.toLowerCase().includes(query)
    );
  })();

  const handleQuickInsertAsset = (asset: (typeof dsAssets)[number]) => {
    const targetParent = selectedFrameId ?? selectedNodeId;
    if (!targetParent) return;
    const primaryToken = activeDesignSystem?.referenceTokens.find((t) =>
      t.tokenType === "color"
    );
    void onDispatchOps(`Inserir <${asset.componentName} />`, [
      {
        op: "insert_ds_component",
        parentId: targetParent,
        componentName: asset.componentName,
        figmaName: asset.figmaName,
        componentKey: asset.componentKey,
        x: 40,
        y: 40,
        primaryHex: activeDesignSystem?.brandColor ?? "#6366F1",
        tokenName: primaryToken?.name ?? null,
      },
    ]);
  };

  return (
    <aside
      aria-label="Arquivos Figma, camadas, Assets e Chat do Canvas"
      className={
        visible
          ? "relative flex shrink-0 flex-col border-r border-line bg-panel"
          : "hidden"
      }
      style={{ width: sidebarWidth }}
    >
      {/* Top Unified Chat / Layers / Assets Switcher */}
      <div className="flex h-11 shrink-0 items-center justify-between gap-1 border-b border-line px-2">
        <div role="tablist" aria-label="Painel esquerdo" className="flex items-center gap-0.5">
          <button
            type="button"
            role="tab"
            aria-selected={isChatTab}
            onClick={() => setSidebarTab("chat")}
            className={`flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors ${
              isChatTab
                ? "bg-selected text-accent"
                : "text-muted hover:text-body"
            }`}
          >
            <MessageSquare className="h-3 w-3" aria-hidden="true" />
            <span>Chat</span>
            {needsPermission && (
              <span className="size-1.5 rounded-full bg-warning" aria-label="Permissão pendente" />
            )}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarTab === "layers"}
            onClick={() => setSidebarTab("layers")}
            className={`rounded-md px-2 py-1 text-[11px] font-medium transition-colors ${
              sidebarTab === "layers"
                ? "bg-selected text-accent"
                : "text-muted hover:text-body"
            }`}
          >
            Layers ({documents.length})
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarTab === "assets"}
            onClick={() => setSidebarTab("assets")}
            className={`flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors ${
              sidebarTab === "assets"
                ? "bg-selected text-accent"
                : "text-muted hover:text-body"
            }`}
          >
            <Sparkles className="h-3 w-3 text-accent" aria-hidden="true" />
            <span>Assets</span>
          </button>
        </div>

        {!isChatTab && (
          <div className="relative shrink-0">
            <button
              type="button"
              onClick={() => setNewMenuOpen((o) => !o)}
              title="Adicionar arquivo .fig ao projeto"
              aria-label="Novo arquivo .fig"
              aria-expanded={newMenuOpen}
              className="flex items-center gap-1 rounded-md border border-line bg-workspace px-1.5 py-0.5 text-[10px] font-medium text-body hover:border-accent/60 hover:text-ink"
            >
              <FilePlus2 className="h-3 w-3 text-accent" aria-hidden="true" />
              <span>Novo</span>
              <ChevronDown className="h-2.5 w-2.5 text-muted" aria-hidden="true" />
            </button>

            {newMenuOpen && (
              <>
                <div
                  className="fixed inset-0 z-30"
                  onClick={() => setNewMenuOpen(false)}
                />
                <div className="absolute top-full right-0 z-40 mt-1.5 w-56 rounded-xl border border-line bg-panel p-1.5 shadow-popover">
                  <div className="px-2 py-1 text-[9px] font-semibold tracking-wider text-muted uppercase">
                    Criar .fig em branco
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      setNewMenuOpen(false);
                      onCreateNewDocument("desktop");
                    }}
                    className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-[11px] text-body hover:bg-hover"
                  >
                    <span>Tela Desktop</span>
                    <span className="font-mono text-[9px] text-muted">1440×900</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setNewMenuOpen(false);
                      onCreateNewDocument("mobile");
                    }}
                    className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-[11px] text-body hover:bg-hover"
                  >
                    <span>Tela Mobile</span>
                    <span className="font-mono text-[9px] text-muted">390×844</span>
                  </button>
                </div>
              </>
            )}
          </div>
        )}
      </div>

      {!isChatTab && (
        <>
          {/* Filter Input */}
          <div className="border-b border-line px-2.5 py-2">
            <div className="relative">
              <Search
                className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 text-muted"
                aria-hidden="true"
              />
              <label htmlFor="layer-filter-input" className="visually-hidden">
                {sidebarTab === "layers" ? "Filtrar camadas" : "Filtrar componentes do DS"}
              </label>
              <input
                id="layer-filter-input"
                type="search"
                value={filterText}
                onChange={(e) => setFilterText(e.target.value)}
                placeholder={
                  sidebarTab === "layers"
                    ? "Filtrar camadas..."
                    : `Buscar em ${activeDesignSystem?.name ?? "DS"}...`
                }
                className="w-full rounded-md border border-line bg-workspace py-1 pr-2 pl-7 text-[11px] text-body placeholder:text-muted"
              />
            </div>
          </div>

          {sidebarTab === "assets" ? (
        <div className="figmify-scroll flex flex-1 flex-col gap-2.5 overflow-y-auto p-2.5">
          <div className="flex items-center justify-between rounded-lg border border-line bg-workspace px-2.5 py-2">
            <div className="flex min-w-0 items-center gap-2">
              <span
                className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-edge"
                style={{ backgroundColor: activeDesignSystem?.brandColor ?? "#6366F1" }}
              />
              <div className="min-w-0">
                <div className="truncate text-[11px] font-semibold text-ink">
                  {activeDesignSystem?.name ?? "Design System"}
                </div>
                <div className="truncate font-mono text-[9px] text-muted">
                  Arraste para o Canvas ou clique em +
                </div>
              </div>
            </div>
          </div>

          {showAttachShadcnCard && (
            <div className="space-y-1.5 rounded-lg border border-accent/40 bg-selected p-2.5">
              <div className="text-[11px] font-semibold text-ink">
                Biblioteca shadcn/ui offline
              </div>
              <p className="text-[10px] leading-relaxed text-muted">
                Anexe 20 componentes com variantes, 32 ícones Lucide e coleções Theme/Style nativas.
              </p>
              <button
                type="button"
                onClick={onAttachShadcnLibrary}
                className="flex w-full items-center justify-center gap-1.5 rounded-md bg-action px-2.5 py-1.5 text-[10px] font-semibold text-white hover:bg-action-hover"
              >
                <Library className="h-3 w-3" aria-hidden="true" />
                Adicionar biblioteca shadcn/ui
              </button>
            </div>
          )}

          {libraryGroups.length > 0 && (
            <div className="space-y-2.5">
              <div className="px-1 text-[9px] font-semibold tracking-wider text-muted uppercase">
                Biblioteca do Projeto (.ds.fig)
              </div>
              {libraryGroups.map((group) => (
                <div key={group.id} className="space-y-1">
                  <div className="flex items-center justify-between px-1 text-[10px] font-semibold text-body">
                    <span>{group.label}</span>
                    <span className="font-mono text-[9px] text-muted">
                      {group.items.length}
                    </span>
                  </div>
                  <div className="space-y-1">
                    {group.items.map((item) => (
                      <div
                        key={item.setId}
                        draggable
                        onDragStart={(e) => {
                          e.dataTransfer.setData(
                            "application/x-figmify-library-symbol",
                            JSON.stringify({
                              symbolDocId: item.docId,
                              symbolNodeId: item.defaultSymbolId,
                              setName: item.setName,
                            })
                          );
                          e.dataTransfer.effectAllowed = "copy";
                        }}
                        className="group flex cursor-grab items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-2 py-1.5 transition-colors hover:border-component/60 active:cursor-grabbing"
                      >
                        <div className="flex min-w-0 items-center gap-1.5">
                          <GripVertical className="h-3.5 w-3.5 shrink-0 text-muted group-hover:text-ink" />
                          <Component className="h-3.5 w-3.5 shrink-0 text-component" />
                          <div className="min-w-0">
                            <div className="truncate text-[11px] font-semibold text-ink">
                              {item.setName}
                            </div>
                            <div className="truncate font-mono text-[9px] text-muted">
                              {item.variantCount}{" "}
                              {item.variantCount === 1 ? "variante" : "variantes"}
                            </div>
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            onInstantiateComponent?.(item.docId, item.defaultSymbolId)
                          }
                          disabled={!selectedFrameId || !onInstantiateComponent}
                          aria-label={`Inserir ${item.setName}`}
                          title={`Instanciar ${item.setName} no frame atual`}
                          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md border border-component/40 bg-component/10 text-component hover:bg-component/20 disabled:opacity-40"
                        >
                          <Plus className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          )}

          {dsAssets.length > 0 && (
            <div className="space-y-1.5">
              {libraryGroups.length > 0 && (
                <div className="px-1 pt-1 text-[9px] font-semibold tracking-wider text-muted uppercase">
                  Sugestões do Perfil
                </div>
              )}
              {dsAssets.map((asset) => {
                const primaryToken = activeDesignSystem?.referenceTokens.find(
                  (t) => t.tokenType === "color"
                );
                return (
                  <div
                    key={asset.id}
                    draggable
                    onDragStart={(e) => {
                      e.dataTransfer.setData(
                        "application/x-figmify-ds-component",
                        JSON.stringify({
                          componentName: asset.componentName,
                          figmaName: asset.figmaName,
                          componentKey: asset.componentKey,
                          primaryHex: activeDesignSystem?.brandColor ?? "#6366F1",
                          tokenName: primaryToken?.name ?? null,
                        })
                      );
                      e.dataTransfer.effectAllowed = "copy";
                    }}
                    className="group flex cursor-grab items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-2 py-2 transition-colors hover:border-accent/60 active:cursor-grabbing"
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <GripVertical className="h-3.5 w-3.5 shrink-0 text-muted group-hover:text-ink" />
                      <Component className="h-3.5 w-3.5 shrink-0 text-component" />
                      <div className="min-w-0">
                        <div className="truncate text-[11px] font-semibold text-ink">
                          &lt;{asset.componentName} /&gt;
                        </div>
                        <div className="truncate font-mono text-[9px] text-muted">
                          {asset.figmaName}
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => handleQuickInsertAsset(asset)}
                      disabled={!selectedFrameId}
                      title={`Inserir ${asset.componentName} no frame atual`}
                      className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md border border-accent/40 bg-selected text-accent hover:bg-accent/15 disabled:opacity-40"
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : (
        <div className="figmify-scroll flex flex-1 flex-col gap-2.5 overflow-y-auto p-2">
          {documents.map((doc) => {
            const fileName = doc.filePath?.split(/[/\\]/).pop() || doc.name;
            const isDs = doc.role === "design_system";
            const isClip = doc.role === "clipboard";
            const isDirty = !!historyByDoc[doc.id]?.dirty;
            return (
              <div
                key={doc.id}
                className="border-b border-line pb-2 last:border-0"
              >
                <div className="flex items-center justify-between gap-2 rounded-lg bg-surface px-2.5 py-1.5">
                  <div className="flex min-w-0 items-center gap-1.5">
                    {isDs ? (
                      <Library className="h-3.5 w-3.5 shrink-0 text-component" aria-hidden="true" />
                    ) : (
                      <FileCode2 className="h-3.5 w-3.5 shrink-0 text-accent" aria-hidden="true" />
                    )}
                    <span className="truncate text-[11px] font-semibold text-body" title={doc.filePath ?? doc.name}>
                      {fileName}
                    </span>
                    {isDirty && (
                      <span
                        title="Modificado"
                        className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-400"
                      />
                    )}
                  </div>
                  <div className="flex items-center gap-1">
                    <span
                      className={`rounded px-1.5 py-0.5 text-[9px] font-semibold uppercase ${
                        isDs
                          ? "bg-component/8 text-component"
                          : isClip
                            ? "bg-success/8 text-success"
                            : "bg-selected text-accent"
                      }`}
                    >
                      {isDs ? "DS" : isClip ? "Clip" : "Tela"}
                    </span>
                    {documents.length > 1 && (
                      <button
                        type="button"
                        onClick={() => onRemoveDocument(doc.id)}
                        aria-label={`Remover documento ${fileName}`}
                        className="rounded p-1 text-muted hover:bg-surface hover:text-danger"
                      >
                        <Trash2 className="h-3 w-3" aria-hidden="true" />
                      </button>
                    )}
                  </div>
                </div>

                <div className="p-1">
                  {doc.pages.map((page) => (
                    <div key={page.id} className="mb-1">
                      <div className="flex items-center justify-between gap-2 px-2 py-2 text-[11px] font-semibold text-muted">
                        <span className="min-w-0 truncate" title={page.name}>{page.name}</span>
                        {page.children.length > 1 && !query && (
                          <button type="button"
                            className="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 font-medium text-accent hover:bg-selected"
                            aria-label={`Copiar página ${page.name} de ${fileName} para o Figma`}
                            title="Copiar todos os itens da página para o Figma preservando as posições relativas"
                            onClick={() => {
                              const selection = pageClipboardSelection(doc, page.id);
                              if (selection) onCopyPage(selection);
                            }}
                          >
                            <ClipboardCopy className="size-3" aria-hidden="true" />
                            Copiar {page.children.length}
                          </button>
                        )}
                      </div>
                      <ul className="space-y-0.5">
                        {page.children
                          .filter((frame) => nodeMatchesQuery(frame, query))
                          .map((frame) => (
                            <TreeRow
                              key={frame.id}
                              docId={doc.id}
                              rootFrameId={frame.id}
                              node={frame}
                              depth={0}
                              query={query}
                              selectedDocId={selectedDocId}
                              selectedNodeId={selectedNodeId}
                              hoveredNodeId={hoveredNodeId}
                              codeConnect={codeConnect}
                              collapsed={collapsed}
                              draggingNodeId={draggingNodeId}
                              dropTargetId={dropTargetId}
                              onDragStartNode={setDraggingNodeId}
                              onDragOverTarget={setDropTargetId}
                              onDropOnTarget={(targetId) => {
                                if (
                                  draggingNodeId &&
                                  draggingNodeId !== targetId &&
                                  selectedDocId === doc.id
                                ) {
                                  void onDispatchOps("Mover camada na árvore", [
                                    {
                                      op: "reparent_node",
                                      nodeId: draggingNodeId,
                                      newParentId: targetId,
                                    },
                                  ]);
                                }
                                setDraggingNodeId(null);
                                setDropTargetId(null);
                              }}
                              onToggle={toggle}
                              onSelectNode={onSelectNode}
                              onHoverNode={onHoverNode}
                              onToggleVisible={(nid, visible) => {
                                if (selectedDocId !== doc.id) onSelectNode(doc.id, nid, frame.id);
                                void onDispatchOps("Alternar visibilidade", [
                                  { op: "update_node", nodeId: nid, patch: { visible } },
                                ]);
                              }}
                              onToggleLock={(nid, locked) => {
                                if (selectedDocId !== doc.id) onSelectNode(doc.id, nid, frame.id);
                                void onDispatchOps("Alternar bloqueio", [
                                  { op: "update_node", nodeId: nid, patch: { locked } },
                                ]);
                              }}
                            />
                          ))}
                      </ul>
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      )}
        </>
      )}

      {/* Persistent Canvas Agent Chat (kept after Layers/Assets so hidden select options never precede visible rows) */}
      <div className={isChatTab ? "flex min-h-0 flex-1" : "hidden"}>{chat}</div>

      {isChatTab && chatMax > chatMin && (
        <div
          className="agent-divider"
          role="separator"
          aria-label="Largura do chat do Canvas"
          aria-orientation="vertical"
          aria-valuemin={chatMin}
          aria-valuemax={chatMax}
          aria-valuenow={chatWidth}
          title="Arraste para redimensionar ou clique duas vezes para restaurar"
          tabIndex={0}
          onDoubleClick={() => setPreferredChatWidth(undefined)}
          onPointerDown={(event) => {
            if (event.button === 0) event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={(event) => {
            if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
            const left = event.currentTarget.parentElement!.getBoundingClientRect().left;
            setPreferredChatWidth(clampChatWidth(event.clientX - left));
          }}
          onKeyDown={(event) => {
            switch (event.key) {
              case "ArrowLeft":
                setPreferredChatWidth(clampChatWidth(chatWidth - 16));
                break;
              case "ArrowRight":
                setPreferredChatWidth(clampChatWidth(chatWidth + 16));
                break;
              case "Home":
                setPreferredChatWidth(chatMin);
                break;
              case "End":
                setPreferredChatWidth(chatMax);
                break;
              case "Enter":
                setPreferredChatWidth(undefined);
                break;
              default:
                return;
            }
            event.preventDefault();
          }}
        />
      )}
    </aside>
  );
}

interface TreeRowProps {
  docId: string;
  rootFrameId: string;
  node: FigNode;
  depth: number;
  query: string;
  selectedDocId: string | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  codeConnect: CodeConnectRegistry;
  collapsed: Record<string, boolean>;
  draggingNodeId: string | null;
  dropTargetId: string | null;
  onDragStartNode: (id: string | null) => void;
  onDragOverTarget: (id: string | null) => void;
  onDropOnTarget: (targetId: string) => void;
  onToggle: (id: string) => void;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onToggleVisible: (nodeId: string, visible: boolean) => void;
  onToggleLock: (nodeId: string, locked: boolean) => void;
}

function TreeRow({
  docId,
  rootFrameId,
  node,
  depth,
  query,
  selectedDocId,
  selectedNodeId,
  hoveredNodeId,
  codeConnect,
  collapsed,
  draggingNodeId,
  dropTargetId,
  onDragStartNode,
  onDragOverTarget,
  onDropOnTarget,
  onToggle,
  onSelectNode,
  onHoverNode,
  onToggleVisible,
  onToggleLock,
}: TreeRowProps) {
  const visibleChildren = node.children.filter((c) => nodeMatchesQuery(c, query));
  const hasChildren = visibleChildren.length > 0;
  const isCollapsed = !query && !!collapsed[node.id];
  const isSelected = selectedDocId === docId && selectedNodeId === node.id;
  const isHovered = selectedDocId === docId && hoveredNodeId === node.id;
  const isDropTarget = dropTargetId === node.id;
  const compLike = isComponentLike(node);
  const mapped = isMapped(node, codeConnect);
  const canAcceptChild =
    node.nodeType === "FRAME" || node.nodeType === "GROUP" || node.nodeType === "SECTION";

  return (
    <li>
      <div
        draggable={depth > 0 && selectedDocId === docId}
        onDragStart={(e) => {
          e.stopPropagation();
          onDragStartNode(node.id);
        }}
        onDragEnd={() => {
          onDragStartNode(null);
          onDragOverTarget(null);
        }}
        onDragOver={(e) => {
          if (canAcceptChild && draggingNodeId && draggingNodeId !== node.id) {
            e.preventDefault();
            onDragOverTarget(node.id);
          }
        }}
        onDragLeave={() => {
          if (dropTargetId === node.id) onDragOverTarget(null);
        }}
        onDrop={(e) => {
          if (canAcceptChild && draggingNodeId && draggingNodeId !== node.id) {
            e.preventDefault();
            e.stopPropagation();
            onDropOnTarget(node.id);
          }
        }}
        onMouseEnter={() => {
          if (selectedDocId === docId) onHoverNode(node.id);
        }}
        onMouseLeave={() => {
          if (hoveredNodeId === node.id) onHoverNode(null);
        }}
        className={`group flex items-center gap-0.5 rounded-md pr-1 transition-colors ${
          !node.visible ? "opacity-45" : ""
        } ${
          isDropTarget
            ? "bg-selected ring-1 ring-accent"
            : isSelected
              ? compLike
                ? "bg-component/15 text-component ring-1 ring-component/30"
                : "bg-selected text-accent ring-1 ring-accent/40"
              : isHovered
                ? "bg-selected text-ink"
                : "text-body hover:bg-surface"
        }`}
        style={{ paddingLeft: `${depth * 11 + 4}px` }}
      >
        {hasChildren ? (
          <button
            type="button"
            onClick={() => onToggle(node.id)}
            aria-label={isCollapsed ? `Expandir ${node.name}` : `Recolher ${node.name}`}
            className="flex h-6 w-4 shrink-0 items-center justify-center rounded text-muted hover:text-body"
          >
            {isCollapsed ? (
              <ChevronRight className="h-3 w-3" aria-hidden="true" />
            ) : (
              <ChevronDown className="h-3 w-3" aria-hidden="true" />
            )}
          </button>
        ) : (
          <span className="w-4 shrink-0" />
        )}

        <button
          type="button"
          onClick={() => onSelectNode(docId, node.id, rootFrameId)}
          className="flex min-h-6 min-w-0 flex-1 items-center gap-1.5 py-0.5 text-left text-[11px]"
        >
          <NodeIcon node={node} />
          <span className="truncate">{node.name}</span>
          {node.nodeType === "INSTANCE" && (
            <span
              className={`ml-auto h-1.5 w-1.5 shrink-0 rounded-full ${
                mapped ? "bg-emerald-400" : "bg-amber-400"
              }`}
              title={mapped ? "Mapeado no Code Connect" : "Instância sem Code Connect"}
            />
          )}
        </button>

        {/* Quick Visibility & Lock toggles on hover or when active */}
        <div
          className={`flex shrink-0 items-center gap-0.5 ${
            !node.visible || node.locked ? "opacity-100" : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
          }`}
        >
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleLock(node.id, !node.locked);
            }}
            aria-label={node.locked ? "Desbloquear camada" : "Bloquear camada"}
            className="rounded p-0.5 text-muted hover:text-body"
          >
            {node.locked ? (
              <Lock className="h-2.5 w-2.5 text-warning" />
            ) : (
              <Unlock className="h-2.5 w-2.5" />
            )}
          </button>
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleVisible(node.id, !node.visible);
            }}
            aria-label={node.visible ? "Ocultar camada" : "Mostrar camada"}
            className="rounded p-0.5 text-muted hover:text-body"
          >
            {node.visible ? (
              <Eye className="h-2.5 w-2.5" />
            ) : (
              <EyeOff className="h-2.5 w-2.5 text-muted" />
            )}
          </button>
        </div>
      </div>

      {hasChildren && !isCollapsed && (
        <ul className="space-y-0.5">
          {visibleChildren.map((child) => (
            <TreeRow
              key={child.id}
              docId={docId}
              rootFrameId={rootFrameId}
              node={child}
              depth={depth + 1}
              query={query}
              selectedDocId={selectedDocId}
              selectedNodeId={selectedNodeId}
              hoveredNodeId={hoveredNodeId}
              codeConnect={codeConnect}
              collapsed={collapsed}
              draggingNodeId={draggingNodeId}
              dropTargetId={dropTargetId}
              onDragStartNode={onDragStartNode}
              onDragOverTarget={onDragOverTarget}
              onDropOnTarget={onDropOnTarget}
              onToggle={onToggle}
              onSelectNode={onSelectNode}
              onHoverNode={onHoverNode}
              onToggleVisible={onToggleVisible}
              onToggleLock={onToggleLock}
            />
          ))}
        </ul>
      )}
    </li>
  );
}
