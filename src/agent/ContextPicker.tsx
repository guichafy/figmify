import { useCallback, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ChevronDown, ChevronRight, Component, File, Frame, Layers, Search, X } from "lucide-react";
import type { ComponentSetInfo, FigNode, ParsedFigDocument } from "../types";
import { browseContext, contextCatalog, isLibraryIcon, searchContext, type ContextRow } from "./contextCatalog";
import "./contextPicker.css";

const MAX_HEIGHT = 484;

interface Props {
  documents: ParsedFigDocument[];
  sets?: ComponentSetInfo[];
  docId: string | null;
  frame: FigNode | null;
  selection: FigNode | null;
  disabled: boolean;
  onSelect: (docId: string, nodeId: string) => void;
}

function Glyph({ node }: { node: FigNode | null }) {
  if (node && isLibraryIcon(node) && node.vectorPaths?.length) {
    return (
      <svg viewBox={`0 0 ${node.width || 16} ${node.height || 16}`} fill="none" stroke="currentColor"
        strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        {node.vectorPaths.map((path, index) => <path key={index} d={path.data} />)}
      </svg>
    );
  }
  if (node?.isComponentSet || node?.nodeType === "SYMBOL") return <Component className="text-component" />;
  return node && node.nodeType !== "FRAME" ? <Layers /> : <Frame />;
}

export function ContextPicker(props: Props) {
  const { selection, frame, disabled } = props;
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const trigger = useRef<HTMLButtonElement>(null);
  const id = useId();
  const label = selection
    ? (selection.id === frame?.id ? "" : "Camada · ") + selection.name
    : "Escolher seleção";

  useLayoutEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled]);

  return (
    <>
      <button ref={trigger} type="button" className="context-trigger" title={label}
        aria-label={`Seleção enviada ao agente · ${label}`} aria-haspopup="dialog"
        aria-expanded={open} aria-controls={open ? id : undefined}
        disabled={disabled} onClick={() => setOpen(!open)}>
        <Glyph node={selection} />
        <span className="truncate flex-1 text-left">{label}</span>
        <ChevronDown />
      </button>
      {open && !disabled && trigger.current && (
        <ContextPopup {...props} id={id} anchor={trigger.current} close={close} />
      )}
    </>
  );
}

type PopupProps = Props & { id: string; anchor: HTMLButtonElement; close: () => void };

function ContextPopup({ id, anchor, documents, sets, docId, selection, frame, onSelect, close }: PopupProps) {
  const popup = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState(() => new Map<string, string | null>());
  const [activeKey, setActiveKey] = useState<string>();
  const [scrollTop, setScrollTop] = useState(0);
  const browseScroll = useRef(0);
  const catalog = useMemo(() => contextCatalog(documents, sets, docId, frame, selection),
    [documents, sets, docId, frame, selection]);
  const searching = Boolean(query.trim());
  const rows = useMemo(() => searching
    ? searchContext(catalog, query, docId) : browseContext(catalog, expanded),
    [catalog, docId, expanded, query, searching]);
  const active = useMemo(() => activeKey ? rows.findIndex(row => row.key === activeKey) : -1,
    [activeKey, rows]);
  const height = searching ? 52 : 32;

  useLayoutEffect(() => {
    const bar = anchor.parentElement!;
    const panel = popup.current!;
    function position() {
      const rect = bar.getBoundingClientRect();
      const above = rect.top > window.innerHeight - rect.bottom;
      const space = above ? rect.top : window.innerHeight - rect.bottom;
      Object.assign(panel.style, {
        left: rect.left + "px", width: rect.width + "px",
        maxHeight: Math.min(MAX_HEIGHT, space - 16) + "px",
        top: above ? "auto" : rect.bottom + 6 + "px",
        bottom: above ? window.innerHeight - rect.top + 6 + "px" : "auto",
      });
    }
    function outside(event: Event) {
      if (!panel.contains(event.target as Node) && !anchor.contains(event.target as Node)) close();
    }
    position();
    const observer = new ResizeObserver(position);
    observer.observe(bar);
    if (bar.parentElement) observer.observe(bar.parentElement);
    window.addEventListener("resize", position);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", position);
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside);
    };
  }, [anchor, close]);

  function dismiss() {
    close();
    anchor.focus();
  }

  function changeQuery(value: string) {
    if (!searching) browseScroll.current = list.current!.scrollTop;
    // Don't scroll a restored category to the former search result.
    setActiveKey(undefined);
    setQuery(value);
    input.current?.focus();
  }

  useLayoutEffect(() => {
    const element = list.current!;
    // A workspace update must never silently retarget Enter to a different node.
    setActiveKey(searching ? rows[0]?.key : undefined);
    element.scrollTop = searching ? 0 : browseScroll.current;
    setScrollTop(element.scrollTop);
  }, [query, searching]);

  useLayoutEffect(() => {
    if (active < 0) return;
    const element = list.current!;
    const top = active * height;
    const row = rows[active];
    const extra = row.kind === "group" && row.expanded ? Math.min(3, row.items.length) : 0;
    const bottom = top + Math.min((1 + extra) * height, element.clientHeight);
    if (top < element.scrollTop) element.scrollTop = top;
    else if (bottom > element.scrollTop + element.clientHeight) {
      element.scrollTop = bottom - element.clientHeight;
    }
    setScrollTop(element.scrollTop);
  }, [active, height, rows]);

  function choose(index: number) {
    const row = rows[index];
    if (!row || row.kind === "file") return;
    if (row.kind === "group") {
      setActiveKey(row.key);
      setExpanded(new Map(expanded).set(row.docId, row.expanded ? null : row.key));
      return;
    }
    onSelect(row.docId, row.node.id);
    dismiss();
  }

  function move(step: number) {
    let next = active < 0 && step < 0 ? rows.length : active;
    do { next += step; } while (rows[next]?.kind === "file");
    if (rows[next]) setActiveKey(rows[next].key);
  }

  // Keep the active descendant mounted even when the user scrolls away from it.
  const first = Math.max(0, Math.floor(scrollTop / height) - 4);
  const end = Math.min(rows.length, first + Math.ceil(MAX_HEIGHT / height) + 8);
  const indices = [];
  for (let i = first; i < end; i++) indices.push(i);
  if (active >= 0 && !indices.includes(active)) indices.push(active);

  function renderRow(index: number) {
    const row: ContextRow = rows[index];
    const style = { top: index * height, height };
    if (row.kind === "file") {
      return (
        <div key={row.key} className="context-row context-file" style={style} role="presentation">
          <File /><span className="truncate">{row.label}</span>
        </div>
      );
    }
    const group = row.kind === "group";
    const nested = !group && !searching && !row.current && !!row.category;
    const label = group ? row.label : row.node.name;
    const detail = group ? row.items.length : row.current ? "Atual"
      : !searching && row.detail ? row.detail
      : row.variants ? row.variants + (row.variants === 1 ? " variante" : " variantes") : null;
    return (
      <div key={row.key} id={id + "-" + index} role="treeitem" style={style}
        className="context-row" aria-level={nested ? 2 : 1}
        aria-expanded={group ? row.expanded : undefined} aria-selected={group ? undefined : row.current}
        data-active={index === active} title={group ? label : label + " · " + row.path}
        onClick={() => choose(index)}>
        {group ? row.expanded ? <ChevronDown /> : <ChevronRight /> : <Glyph node={row.node} />}
        <span className="min-w-0 flex-1">
          <span className="block truncate">{label}</span>
          {searching && !group && <small className="block truncate">{row.path}</small>}
        </span>
        {detail != null && <small className="max-w-[44%] truncate">{detail}</small>}
      </div>
    );
  }

  return createPortal(
    <div ref={popup} id={id} role="dialog" aria-label="Selecionar contexto" className="context-popup"
      onKeyDown={event => {
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Escape") dismiss();
        else if (event.target !== input.current) return;
        else if (event.key === "ArrowDown") move(1);
        else if (event.key === "ArrowUp") move(-1);
        else if (event.key === "Enter") choose(active);
        else return;
        event.preventDefault();
        event.stopPropagation();
      }}>
      <div className="context-search">
        <Search />
        <input ref={input} autoFocus role="combobox" aria-label="Buscar em todos os arquivos" placeholder="Buscar em todos os arquivos…"
          aria-autocomplete="list" aria-expanded="true" aria-haspopup="tree" aria-controls={id + "-items"}
          aria-activedescendant={active >= 0 ? id + "-" + active : undefined}
          value={query} onChange={event => changeQuery(event.target.value)} />
        {query ? <button type="button" aria-label="Limpar busca" onClick={() => changeQuery("")}><X /></button>
          : <kbd>Esc</kbd>}
      </div>
      <div role="status" className={searching || !rows.length ? "context-status" : "sr-only"}>
        {!catalog.items.length ? "Abra um arquivo .fig ou selecione uma camada no Canvas."
          : !rows.length ? "Nenhum item encontrado"
          : searching ? rows.length + (rows.length === 1 ? " resultado" : " resultados")
          : catalog.items.length + " itens disponíveis"}
      </div>
      <div ref={list} id={id + "-items"} role="tree" aria-label="Itens dos arquivos"
        className="figmify-scroll overflow-y-auto overscroll-contain"
        onMouseDown={event => event.preventDefault()}
        onScroll={event => setScrollTop(event.currentTarget.scrollTop)}>
        <div role="presentation" className="relative" style={{ height: rows.length * height }}>
          {indices.map(renderRow)}
        </div>
      </div>
    </div>, document.body,
  );
}
