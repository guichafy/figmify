import { useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Component,
  FileCode2,
  Frame,
  Layers,
  Library,
  Search,
  Trash2,
  Type,
} from "lucide-react";
import { isComponentLike } from "../lib/figmaGeometry";
import type {
  CodeConnectRegistry,
  FigNode,
  ParsedFigDocument,
} from "../types";

interface LayerTreeProps {
  documents: ParsedFigDocument[];
  codeConnect: CodeConnectRegistry;
  selectedDocId: string | null;
  selectedNodeId: string | null;
  hoveredNodeId: string | null;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
  onRemoveDocument: (docId: string) => void;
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
    return (
      <Component
        className="h-3.5 w-3.5 shrink-0 text-[#c084fc]"
        aria-hidden="true"
      />
    );
  }
  switch (node.nodeType) {
    case "TEXT":
      return <Type className="h-3.5 w-3.5 shrink-0 text-sky-400" aria-hidden="true" />;
    case "CANVAS":
      return <Layers className="h-3.5 w-3.5 shrink-0 text-slate-400" aria-hidden="true" />;
    default:
      return <Frame className="h-3.5 w-3.5 shrink-0 text-slate-400" aria-hidden="true" />;
  }
}

export function LayerTree({
  documents,
  codeConnect,
  selectedDocId,
  selectedNodeId,
  hoveredNodeId,
  onSelectNode,
  onHoverNode,
  onRemoveDocument,
}: LayerTreeProps) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [filterText, setFilterText] = useState("");
  const query = filterText.trim().toLowerCase();

  const toggle = (id: string) =>
    setCollapsed((prev) => ({ ...prev, [id]: !prev[id] }));

  return (
    <aside
      aria-label="Arquivos Figma e árvore de camadas"
      className="flex w-68 shrink-0 flex-col border-r border-[var(--ff-border)] bg-[#161925]"
    >
      <div className="flex h-9 shrink-0 items-center justify-between border-b border-[var(--ff-border)] px-3">
        <h2 className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
          Layers · .fig ({documents.length})
        </h2>
        <span className="font-mono text-[10px] text-slate-500">Kiwi</span>
      </div>

      {/* Compact Figma-style Layer Filter */}
      <div className="border-b border-[var(--ff-border)] px-2.5 py-2">
        <div className="relative">
          <Search
            className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500"
            aria-hidden="true"
          />
          <label htmlFor="layer-filter-input" className="visually-hidden">
            Filtrar camadas
          </label>
          <input
            id="layer-filter-input"
            type="search"
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
            placeholder="Filtrar camadas..."
            className="w-full rounded-md border border-[var(--ff-border)] bg-[#0f121b] py-1 pr-2 pl-7 text-[11px] text-slate-200 placeholder:text-slate-500"
          />
        </div>
      </div>

      <div className="ff-scroll flex flex-1 flex-col gap-2.5 overflow-y-auto p-2">
        {documents.map((doc) => {
          const isDs = doc.role === "design_system";
          const isClip = doc.role === "clipboard";
          return (
            <div
              key={doc.id}
              className="rounded-xl border border-[var(--ff-border)] bg-[#10131e]"
            >
              <div className="flex items-center justify-between gap-2 border-b border-[var(--ff-border)]/70 px-2.5 py-1.5">
                <div className="flex min-w-0 items-center gap-1.5">
                  {isDs ? (
                    <Library
                      className="h-3.5 w-3.5 shrink-0 text-[#c084fc]"
                      aria-hidden="true"
                    />
                  ) : (
                    <FileCode2
                      className="h-3.5 w-3.5 shrink-0 text-[#38bdf8]"
                      aria-hidden="true"
                    />
                  )}
                  <span className="truncate text-[11px] font-semibold text-slate-200">
                    {doc.name}
                  </span>
                </div>
                <div className="flex items-center gap-1">
                  <span
                    className={`rounded px-1.5 py-0.5 text-[9px] font-semibold uppercase ${
                      isDs
                        ? "bg-[#9747FF]/20 text-[#d8b4fe]"
                        : isClip
                          ? "bg-emerald-500/15 text-emerald-300"
                          : "bg-[#0D99FF]/15 text-[#7dd3fc]"
                    }`}
                  >
                    {isDs ? "DS" : isClip ? "Clip" : "Tela"}
                  </span>
                  {documents.length > 1 && (
                    <button
                      type="button"
                      onClick={() => onRemoveDocument(doc.id)}
                      aria-label={`Remover documento ${doc.name}`}
                      className="rounded p-1 text-slate-500 hover:bg-slate-800 hover:text-rose-400"
                    >
                      <Trash2 className="h-3 w-3" aria-hidden="true" />
                    </button>
                  )}
                </div>
              </div>

              <div className="p-1">
                {doc.pages.map((page) => (
                  <div key={page.id} className="mb-1">
                    <div className="px-2 py-1 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
                      {page.name}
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
                            onToggle={toggle}
                            onSelectNode={onSelectNode}
                            onHoverNode={onHoverNode}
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
  onToggle: (id: string) => void;
  onSelectNode: (docId: string, nodeId: string, rootFrameId?: string) => void;
  onHoverNode: (nodeId: string | null) => void;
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
  onToggle,
  onSelectNode,
  onHoverNode,
}: TreeRowProps) {
  const visibleChildren = node.children.filter((c) => nodeMatchesQuery(c, query));
  const hasChildren = visibleChildren.length > 0;
  const isCollapsed = !query && !!collapsed[node.id];
  const isSelected = selectedDocId === docId && selectedNodeId === node.id;
  const isHovered = selectedDocId === docId && hoveredNodeId === node.id;
  const compLike = isComponentLike(node);
  const mapped = isMapped(node, codeConnect);

  return (
    <li>
      <div
        onMouseEnter={() => {
          if (selectedDocId === docId) onHoverNode(node.id);
        }}
        onMouseLeave={() => {
          if (hoveredNodeId === node.id) onHoverNode(null);
        }}
        className={`group flex items-center gap-0.5 rounded-md pr-1.5 transition-colors ${
          isSelected
            ? compLike
              ? "bg-[#9747FF]/25 text-[#f3e8ff] ring-1 ring-[#9747FF]/60"
              : "bg-[#0D99FF]/25 text-white ring-1 ring-[#0D99FF]/60"
            : isHovered
              ? "bg-[#0D99FF]/12 text-slate-100"
              : compLike
                ? "text-[#d8b4fe]/90 hover:bg-slate-800/60"
                : "text-slate-300 hover:bg-slate-800/60"
        }`}
        style={{ paddingLeft: `${depth * 11 + 4}px` }}
      >
        {hasChildren ? (
          <button
            type="button"
            onClick={() => onToggle(node.id)}
            aria-label={isCollapsed ? `Expandir ${node.name}` : `Recolher ${node.name}`}
            className="flex h-6 w-4 shrink-0 items-center justify-center rounded text-slate-500 hover:text-slate-200"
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
              title={
                mapped
                  ? "Mapeado no Code Connect"
                  : "Instância sem Code Connect"
              }
            />
          )}
        </button>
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
              onToggle={onToggle}
              onSelectNode={onSelectNode}
              onHoverNode={onHoverNode}
            />
          ))}
        </ul>
      )}
    </li>
  );
}
