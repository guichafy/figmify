import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  ClipboardCopy,
  Component,
  Eye,
  EyeOff,
  FileCode2,
  Frame,
  Layers,
  Library,
  Lock,
  Trash2,
  Type,
  Unlock,
} from "lucide-react";
import { findCodeConnectEntry, isComponentLike } from "../lib/figmaGeometry";
import { pageClipboardSelection } from "../lib/figmaClipboard";
import {
  activePage,
  branchKeys,
  findLayer,
  layerKey,
  nodeMatchesQuery,
  searchPages,
  type PageRef,
} from "../lib/layerTree";
import type {
  CodeConnectRegistry,
  EditorOp,
  FigNode,
  HistoryStatus,
  ParsedFigDocument,
} from "../types";

/** Expansion overrides, kept outside the panel so they survive switching sidebar tabs. */
export function useLayerExpansion(
  documents: ParsedFigDocument[],
  selectedDocId: string | null,
  selectedNodeId: string | null,
) {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const location = useMemo(
    () => findLayer(documents, selectedDocId, selectedNodeId),
    [documents, selectedDocId, selectedNodeId],
  );
  // Changes with the selection, not with edits to the documents, so a later collapse stays.
  const revealKey = location
    ? [location.docId, location.pageId, ...location.ancestorIds, selectedNodeId].join("/")
    : "";

  useEffect(() => {
    if (!location?.ancestorIds.length) return;
    setExpanded((prev) => ({
      ...prev,
      ...Object.fromEntries(location.ancestorIds.map((id) => [layerKey(location.docId, id), true])),
    }));
  }, [revealKey]);

  return { expanded, setExpanded, revealKey };
}

interface LayersPanelProps {
  visible: boolean;
  /** Lowercase filter text. */
  query: string;
  expansion: ReturnType<typeof useLayerExpansion>;
  documents: ParsedFigDocument[];
  historyByDoc: Record<string, HistoryStatus>;
  codeConnect: CodeConnectRegistry;
  selectedDocId: string | null;
  selectedFrameId: string | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onRemoveDocument: (docId: string) => void;
  onCopyPage: (selection: { docId: string; nodeIds: string[] }) => void;
  onDispatchOps: (label: string, ops: EditorOp[], coalesceKey?: string) => Promise<string | null>;
}

const fileName = (doc: ParsedFigDocument) => doc.filePath?.split(/[/\\]/).pop() || doc.name;

const heading = "min-w-0 flex-1 truncate text-[9px] font-semibold tracking-wider text-muted uppercase";

export function LayersPanel({
  visible,
  query,
  expansion,
  documents,
  historyByDoc,
  codeConnect,
  selectedDocId,
  selectedFrameId,
  selectedNodeId,
  hoveredNodeId,
  onSelectNode,
  onHoverNode,
  onRemoveDocument,
  onCopyPage,
  onDispatchOps,
}: LayersPanelProps) {
  const { expanded, setExpanded, revealKey } = expansion;
  const [draggingNodeId, setDraggingNodeId] = useState<string | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
  // An empty page has nothing to put on the canvas, so it is only listed here.
  const [emptyPage, setEmptyPage] = useState<PageRef | null>(null);
  const [showEmpty, setShowEmpty] = useState<Record<string, boolean>>({});
  const listRef = useRef<HTMLElement>(null);
  const pagesRef = useRef<HTMLElement>(null);
  const scrolledTo = useRef("");

  useEffect(() => setEmptyPage(null), [selectedDocId, selectedFrameId, selectedNodeId]);

  useEffect(() => {
    // Search results and the page tree are different lists, so each has to scroll on its own.
    const target = `${query ? "search" : "tree"}:${revealKey}`;
    if (!visible || scrolledTo.current === target) return;
    // The row only exists after its ancestors were expanded, which may take another render.
    const row = listRef.current?.querySelector('[aria-current="true"]');
    if (!row) return;
    row.scrollIntoView({ block: "nearest" });
    scrolledTo.current = target;
  });

  const findPage = (ref: PageRef | null) => {
    const doc = documents.find((d) => d.id === ref?.docId);
    const page = doc?.pages.find((p) => p.id === ref?.pageId);
    return doc && page ? { doc, page } : null;
  };
  const listedEmpty = findPage(emptyPage);
  const current = listedEmpty && !listedEmpty.page.children.length
    ? listedEmpty
    : findPage(activePage(documents, selectedDocId, selectedFrameId));

  // The page list scrolls by itself and starts over from the top after a search.
  const currentKey = current ? `${current.doc.id}/${current.page.id}` : "";
  useEffect(() => {
    if (!visible || query) return;
    pagesRef.current?.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest" });
  }, [visible, !query, currentKey]);

  // Picking the layer that is already selected changes no state, so reveal it here as well.
  const selectLayer = (docId: string, nodeId: string, rootFrameId?: string) => {
    setEmptyPage(null);
    const found = findLayer(documents, docId, nodeId);
    if (found) {
      setExpanded((prev) => ({
        ...prev,
        ...Object.fromEntries(found.ancestorIds.map((id) => [layerKey(docId, id), true])),
      }));
      scrolledTo.current = "";
    }
    onSelectNode(docId, nodeId, rootFrameId);
  };

  const openPage = (doc: ParsedFigDocument, page: FigNode) => {
    const first = page.children[0];
    if (!first) {
      setEmptyPage({ docId: doc.id, pageId: page.id });
      return;
    }
    setEmptyPage(null);
    const onCanvas = findLayer(documents, selectedDocId, selectedFrameId);
    if (onCanvas?.docId !== doc.id || onCanvas.pageId !== page.id) onSelectNode(doc.id, first.id, first.id);
  };

  const rows = (doc: ParsedFigDocument, frames: FigNode[], openByDefault: boolean) => {
    const tree: Tree = {
      docId: doc.id,
      query,
      selectedDocId,
      selectedNodeId,
      hoveredNodeId,
      codeConnect,
      openByDefault,
      expanded,
      draggingNodeId,
      dropTargetId,
      onDragStartNode: setDraggingNodeId,
      onDragOverTarget: setDropTargetId,
      onDropOnTarget: (targetId) => {
        if (draggingNodeId && draggingNodeId !== targetId && selectedDocId === doc.id) {
          void onDispatchOps("Mover camada na árvore", [
            { op: "reparent_node", nodeId: draggingNodeId, newParentId: targetId },
          ]);
        }
        setDraggingNodeId(null);
        setDropTargetId(null);
      },
      onToggle: (key, open) => setExpanded((prev) => ({ ...prev, [key]: open })),
      onSelectNode: selectLayer,
      onHoverNode,
      onToggleVisible: (nodeId, rootFrameId, next) => {
        if (selectedDocId !== doc.id) onSelectNode(doc.id, nodeId, rootFrameId);
        void onDispatchOps("Alternar visibilidade", [
          { op: "update_node", nodeId, patch: { visible: next } },
        ]);
      },
      onToggleLock: (nodeId, rootFrameId, next) => {
        if (selectedDocId !== doc.id) onSelectNode(doc.id, nodeId, rootFrameId);
        void onDispatchOps("Alternar bloqueio", [
          { op: "update_node", nodeId, patch: { locked: next } },
        ]);
      },
    };
    return (
      <ul className="space-y-0.5">
        {frames.map((frame) => (
          <TreeRow key={frame.id} tree={tree} rootFrameId={frame.id} node={frame} depth={0} />
        ))}
      </ul>
    );
  };

  const results = query ? searchPages(documents, query) : [];
  const branches = current ? branchKeys(current.doc.id, current.page.children) : [];

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {!query && documents.length > 0 && (
        <section
          ref={pagesRef}
          aria-label="Páginas"
          className="figmify-scroll max-h-[40%] shrink-0 space-y-2 overflow-y-auto border-b border-line p-2"
        >
          <h2 className={`${heading} px-1`}>Páginas</h2>
          {documents.map((doc) => {
            const name = fileName(doc);
            const isDs = doc.role === "design_system";
            const isClip = doc.role === "clipboard";
            // Published files use empty pages as separators and titles.
            const emptyCount = doc.pages.filter((page) => !page.children.length).length;
            const collapsible = emptyCount > 0 && emptyCount < doc.pages.length;
            const emptyShown = !collapsible || !!showEmpty[doc.id];
            const isActive = (page: FigNode) => current?.doc.id === doc.id && current.page.id === page.id;
            return (
              <div key={doc.id}>
                <div className="flex items-center gap-1.5 rounded-lg bg-surface px-2.5 py-1.5">
                  {isDs ? (
                    <Library className="h-3.5 w-3.5 shrink-0 text-component" aria-hidden="true" />
                  ) : (
                    <FileCode2 className="h-3.5 w-3.5 shrink-0 text-accent" aria-hidden="true" />
                  )}
                  <span className="truncate text-[11px] font-semibold text-body" title={doc.filePath ?? doc.name}>
                    {name}
                  </span>
                  {historyByDoc[doc.id]?.dirty && (
                    <span title="Modificado" className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-400" />
                  )}
                  <span
                    className={`ml-auto rounded px-1.5 py-0.5 text-[9px] font-semibold uppercase ${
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
                      aria-label={`Remover documento ${name}`}
                      className="rounded p-1 text-muted hover:bg-surface hover:text-danger"
                    >
                      <Trash2 className="h-3 w-3" aria-hidden="true" />
                    </button>
                  )}
                </div>
                <ul className="mt-0.5 space-y-0.5">
                  {doc.pages.filter((page) => emptyShown || page.children.length || isActive(page)).map((page) => {
                    const active = isActive(page);
                    const count = page.children.length;
                    return (
                      <li key={page.id}>
                        <button
                          type="button"
                          onClick={() => openPage(doc, page)}
                          aria-current={active ? "page" : undefined}
                          aria-label={`${page.name} (${count} ${count === 1 ? "item" : "itens"})`}
                          title={page.name}
                          className={`flex min-h-6 w-full scroll-my-2 items-center gap-2 rounded-md py-0.5 pr-2 pl-1 text-left text-[11px] ${
                            active ? "bg-selected font-semibold text-ink" : "text-body hover:bg-surface"
                          }`}
                        >
                          <span className={`h-3.5 w-[3px] shrink-0 rounded-full ${active ? "bg-accent" : ""}`} />
                          <span className="min-w-0 flex-1 truncate">{page.name}</span>
                          <span className="text-[10px] font-normal text-muted">{count}</span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
                {collapsible && (
                  <button
                    type="button"
                    aria-expanded={emptyShown}
                    onClick={() => setShowEmpty((prev) => ({ ...prev, [doc.id]: !emptyShown }))}
                    className="mt-0.5 min-h-6 w-full rounded-md py-0.5 pr-2 pl-[15px] text-left text-[11px] text-muted hover:bg-surface hover:text-body"
                  >
                    {emptyShown ? "Ocultar" : "Mostrar"} {emptyCount === 1 ? "1 página vazia" : `${emptyCount} páginas vazias`}
                  </button>
                )}
              </div>
            );
          })}
        </section>
      )}

      <section ref={listRef} aria-label="Camadas" className="figmify-scroll min-h-0 flex-1 overflow-y-auto p-2">
        {query ? (
          results.length ? (
            results.map(({ docId, pageId, frames }) => {
              const { doc, page } = findPage({ docId, pageId })!;
              return (
                <div key={`${docId}/${pageId}`} className="mb-2">
                  <h3 className={`${heading} px-1 py-1`}>
                    {fileName(doc)} · {page.name}
                  </h3>
                  {rows(doc, frames, false)}
                </div>
              );
            })
          ) : (
            <p className="px-1 py-2 text-[11px] text-muted">Nenhuma camada encontrada.</p>
          )
        ) : current ? (
          <>
            <div className="mb-1 flex items-center gap-1 px-1">
              <h3 className={heading} title={current.page.name}>Camadas de {current.page.name}</h3>
              {branches.length > 0 && (
                <button
                  type="button"
                  aria-label="Recolher todas as camadas"
                  title="Recolher todas as camadas"
                  onClick={() =>
                    setExpanded((prev) => ({ ...prev, ...Object.fromEntries(branches.map((key) => [key, false])) }))
                  }
                  className="inline-flex shrink-0 items-center rounded p-1 text-muted hover:bg-selected hover:text-body"
                >
                  <ChevronsDownUp className="size-3" aria-hidden="true" />
                </button>
              )}
              {current.page.children.length > 1 && (
                <button
                  type="button"
                  className="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium text-accent hover:bg-selected"
                  aria-label={`Copiar página ${current.page.name} de ${fileName(current.doc)} para o Figma`}
                  title="Copiar todos os itens da página para o Figma preservando as posições relativas"
                  onClick={() => {
                    const selection = pageClipboardSelection(current.doc, current.page.id);
                    if (selection) onCopyPage(selection);
                  }}
                >
                  <ClipboardCopy className="size-3" aria-hidden="true" />
                  Copiar {current.page.children.length}
                </button>
              )}
            </div>
            {current.page.children.length ? (
              rows(current.doc, current.page.children, current.page.children.length === 1)
            ) : (
              <p className="px-1 py-2 text-[11px] text-muted">Esta página não tem camadas.</p>
            )}
          </>
        ) : null}
      </section>
    </div>
  );
}

function isMapped(node: FigNode, registry: CodeConnectRegistry): boolean {
  return !!node.instanceRef && !!findCodeConnectEntry(node, registry);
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

/** What every row of one file's tree shares. */
interface Tree {
  docId: string;
  query: string;
  selectedDocId: string | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  codeConnect: CodeConnectRegistry;
  openByDefault: boolean;
  expanded: Record<string, boolean>;
  draggingNodeId: string | null;
  dropTargetId: string | null;
  onDragStartNode: (id: string | null) => void;
  onDragOverTarget: (id: string | null) => void;
  onDropOnTarget: (targetId: string) => void;
  onToggle: (key: string, open: boolean) => void;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onToggleVisible: (nodeId: string, rootFrameId: string, visible: boolean) => void;
  onToggleLock: (nodeId: string, rootFrameId: string, locked: boolean) => void;
}

/** Lock and visibility stay on screen only while they differ from the default. */
const quickAction = (active: boolean) =>
  `rounded p-0.5 text-muted hover:text-body ${
    active ? "opacity-100" : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
  }`;

function TreeRow({
  tree,
  rootFrameId,
  node,
  depth,
}: {
  tree: Tree;
  rootFrameId: string;
  node: FigNode;
  depth: number;
}) {
  const {
    docId,
    query,
    selectedDocId,
    hoveredNodeId,
    draggingNodeId,
    dropTargetId,
  } = tree;
  const key = layerKey(docId, node.id);
  const visibleChildren = node.children.filter((c) => nodeMatchesQuery(c, query));
  const hasChildren = visibleChildren.length > 0;
  const isOpen = !!query || (tree.expanded[key] ?? (depth === 0 && tree.openByDefault));
  const isSelected = selectedDocId === docId && tree.selectedNodeId === node.id;
  const isHovered = selectedDocId === docId && hoveredNodeId === node.id;
  const isDropTarget = dropTargetId === node.id;
  const compLike = isComponentLike(node);
  const canAcceptChild =
    node.nodeType === "FRAME" || node.nodeType === "GROUP" || node.nodeType === "SECTION";

  return (
    <li>
      <div
        draggable={depth > 0 && selectedDocId === docId}
        onDragStart={(e) => {
          e.stopPropagation();
          tree.onDragStartNode(node.id);
        }}
        onDragEnd={() => {
          tree.onDragStartNode(null);
          tree.onDragOverTarget(null);
        }}
        onDragOver={(e) => {
          if (canAcceptChild && draggingNodeId && draggingNodeId !== node.id) {
            e.preventDefault();
            tree.onDragOverTarget(node.id);
          }
        }}
        onDragLeave={() => {
          if (isDropTarget) tree.onDragOverTarget(null);
        }}
        onDrop={(e) => {
          if (canAcceptChild && draggingNodeId && draggingNodeId !== node.id) {
            e.preventDefault();
            e.stopPropagation();
            tree.onDropOnTarget(node.id);
          }
        }}
        onMouseEnter={() => {
          if (selectedDocId === docId) tree.onHoverNode(node.id);
        }}
        onMouseLeave={() => {
          if (hoveredNodeId === node.id) tree.onHoverNode(null);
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
            onClick={() => tree.onToggle(key, !isOpen)}
            aria-label={isOpen ? `Recolher ${node.name}` : `Expandir ${node.name}`}
            aria-expanded={isOpen}
            className="flex h-6 w-4 shrink-0 items-center justify-center rounded text-muted hover:text-body"
          >
            {isOpen ? (
              <ChevronDown className="h-3 w-3" aria-hidden="true" />
            ) : (
              <ChevronRight className="h-3 w-3" aria-hidden="true" />
            )}
          </button>
        ) : (
          <span className="w-4 shrink-0" />
        )}

        <button
          type="button"
          onClick={() => tree.onSelectNode(docId, node.id, rootFrameId)}
          aria-current={isSelected ? "true" : undefined}
          title={node.name}
          className="flex min-h-6 min-w-0 flex-1 items-center gap-1.5 py-0.5 text-left text-[11px]"
        >
          <NodeIcon node={node} />
          <span className="truncate">{node.name}</span>
          {node.nodeType === "INSTANCE" && (
            <span
              className={`ml-auto h-1.5 w-1.5 shrink-0 rounded-full ${
                isMapped(node, tree.codeConnect) ? "bg-emerald-400" : "bg-amber-400"
              }`}
              title={isMapped(node, tree.codeConnect) ? "Mapeado no Code Connect" : "Instância sem Code Connect"}
            />
          )}
        </button>

        <div className="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              tree.onToggleLock(node.id, rootFrameId, !node.locked);
            }}
            aria-label={node.locked ? "Desbloquear camada" : "Bloquear camada"}
            className={quickAction(!!node.locked)}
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
              tree.onToggleVisible(node.id, rootFrameId, !node.visible);
            }}
            aria-label={node.visible ? "Ocultar camada" : "Mostrar camada"}
            className={quickAction(!node.visible)}
          >
            {node.visible ? <Eye className="h-2.5 w-2.5" /> : <EyeOff className="h-2.5 w-2.5" />}
          </button>
        </div>
      </div>

      {hasChildren && isOpen && (
        <ul className="space-y-0.5">
          {visibleChildren.map((child) => (
            <TreeRow key={child.id} tree={tree} rootFrameId={rootFrameId} node={child} depth={depth + 1} />
          ))}
        </ul>
      )}
    </li>
  );
}
