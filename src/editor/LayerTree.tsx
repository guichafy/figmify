import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ChevronDown,
  Component,
  FilePlus2,
  GripVertical,
  Library,
  Locate,
  MessageSquare,
  Plus,
  Search,
  Sparkles,
} from "lucide-react";
import { groupLibraryComponentSets, hasLibraryDocument, type LibraryAssetItem } from "../lib/shadcnAssets";
import { findLayer } from "../lib/layerTree";
import { LayersPanel, useLayerExpansion } from "./LayersPanel";
import { SidebarDivider } from "./SidebarDivider";
import type {
  CodeConnectRegistry,
  ComponentSetInfo,
  DesignSystemProfile,
  EditorOp,
  HistoryStatus,
  ParsedFigDocument,
  ComponentCatalog,
} from "../types";

const named = (item: LibraryAssetItem) => item.origin ? `${item.setName} (${item.origin})` : item.setName;

export type CanvasSidebarTab = "chat" | "layers" | "assets";

interface LayerTreeProps {
  visible?: boolean;
  tab: CanvasSidebarTab;
  onTabChange: (tab: CanvasSidebarTab) => void;
  needsPermission?: boolean;
  /** Tokens shows the Canvas chat alone, without the tabs for layers and assets. */
  chatOnly?: boolean;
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

export function LayerTree({
  visible = true,
  tab: selectedTab,
  onTabChange: setSidebarTab,
  needsPermission = false,
  chatOnly = false,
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
  const sidebarTab = chatOnly ? "chat" : selectedTab;
  const [viewport, setViewport] = useState(window.innerWidth);
  const [preferredChatWidth, setPreferredChatWidth] = useState<number>();
  const [newMenuOpen, setNewMenuOpen] = useState(false);
  const [preferredPanelWidth, setPreferredPanelWidth] = useState<number>();
  const [filterText, setFilterText] = useState("");
  const query = filterText.trim().toLowerCase();
  const expansion = useLayerExpansion(documents, selectedDocId, selectedNodeId);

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
  const panelMin = 240;
  const panelMax = Math.max(panelMin, Math.min(480, viewport - 700));
  const panelWidth = Math.max(panelMin, Math.min(preferredPanelWidth ?? 280, panelMax));
  const sidebarWidth = isChatTab ? chatWidth : panelWidth;

  // Counting the uses goes through every layer.
  const listedSets = sidebarTab === "assets" ? componentSets : null;
  const libraryGroups = useMemo(
    () => listedSets ? groupLibraryComponentSets(listedSets, query, documents) : [],
    [listedSets, query, documents],
  );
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
      <div className={chatOnly ? "hidden" : "flex h-11 shrink-0 items-center justify-between gap-1 border-b border-line px-2"}>
        <div role="tablist" aria-label="Painel esquerdo" className="flex items-center gap-0.5">
          <button
            type="button"
            role="tab"
            aria-selected={isChatTab}
            onClick={() => setSidebarTab("chat")}
            className={`flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium whitespace-nowrap transition-colors ${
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
            Layers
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
              className="flex items-center gap-0.5 rounded-md border border-line bg-workspace px-1.5 py-1 text-body hover:border-accent/60 hover:text-ink"
            >
              <FilePlus2 className="h-3 w-3 text-accent" aria-hidden="true" />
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
                            {item.origin && (
                              <div className="truncate text-[10px] text-body" title={item.origin}>{item.origin}</div>
                            )}
                            <div className="truncate font-mono text-[9px] text-muted">
                              {item.variantCount}{" "}
                              {item.variantCount === 1 ? "variante" : "variantes"}
                              {item.uses > 0 && ` · ${item.uses.toLocaleString("pt-BR")} ${item.uses === 1 ? "uso" : "usos"}`}
                            </div>
                          </div>
                        </div>
                        {item.onPage && (
                          <button
                            type="button"
                            onClick={() => {
                              const found = findLayer(documents, item.docId, item.setId);
                              if (found) onSelectNode(item.docId, item.setId, found.ancestorIds[0] ?? item.setId);
                            }}
                            aria-label={`Mostrar ${named(item)} no Canvas`}
                            title="Mostrar o componente no Canvas"
                            className="ml-auto flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted hover:bg-hover hover:text-ink"
                          >
                            <Locate className="h-3.5 w-3.5" aria-hidden="true" />
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() =>
                            onInstantiateComponent?.(item.docId, item.defaultSymbolId)
                          }
                          disabled={!selectedFrameId || !onInstantiateComponent}
                          aria-label={`Inserir ${named(item)}`}
                          title={`Instanciar ${named(item)} no frame atual`}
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
        <LayersPanel
          visible={visible}
          query={query}
          expansion={expansion}
          documents={documents}
          historyByDoc={historyByDoc}
          codeConnect={codeConnect}
          selectedDocId={selectedDocId}
          selectedFrameId={selectedFrameId}
          selectedNodeId={selectedNodeId}
          hoveredNodeId={hoveredNodeId}
          onSelectNode={onSelectNode}
          onHoverNode={onHoverNode}
          onRemoveDocument={onRemoveDocument}
          onCopyPage={onCopyPage}
          onDispatchOps={onDispatchOps}
        />
      )}
        </>
      )}

      {/* Persistent Canvas Agent Chat (kept after Layers/Assets so hidden select options never precede visible rows) */}
      <div className={isChatTab ? "flex min-h-0 flex-1" : "hidden"}>{chat}</div>

      {isChatTab
        ? chatMax > chatMin && (
            <SidebarDivider
              label="Largura do chat do Canvas"
              min={chatMin}
              max={chatMax}
              value={chatWidth}
              onChange={setPreferredChatWidth}
            />
          )
        : panelMax > panelMin && (
            <SidebarDivider
              label="Largura da sidebar do Canvas"
              min={panelMin}
              max={panelMax}
              value={panelWidth}
              onChange={setPreferredPanelWidth}
            />
          )}
    </aside>
  );
}
