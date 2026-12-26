import { api } from "../lib/tauri";
import { GroundingReport } from "./GroundingReport";
import type { DesignGrounding } from "../types";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeftRight,
  Bot,
  Check,
  CheckCircle2,
  Code2,
  Columns2,
  Component,
  Copy,
  Layers,
  Link2,
  Link2Off,
  Plus,
  Save,
  Search,
  Sparkles,
  Trash2,
} from "lucide-react";
import { componentJsx, mappedProps, withImport } from "../lib/componentSnippet";
import { componentDefaults, figmaVariants, unmappedVariantValues } from "../lib/codeConnectVariants";
import { readContext, resolveContext } from "../lib/previewContext";
import { findCodeConnectEntry, findFigmaNodeForPreview } from "../lib/figmaGeometry";
import { useConnectColor, type ColorActions } from "./ConnectColor";
import { LinkedStylesReport } from "./LinkedStylesReport";
import { isolatedProps, isRepoScannedComponent, unwrittenDefaults, type IsolatedExample } from "../lib/componentWorkbench";
import { StyleChangeStatus } from "./ComponentStyleFix";
import { useConnectPreview } from "./useConnectPreview";
import { ComponentExplorer } from "./ComponentExplorer";
import type { Part } from "./ComponentTemplates";
import { FigmaMiniPreview } from "../editor/FigmaMiniPreview";
import type {
  CodeConnectEntry,
  CodeConnectRegistry,
  DesignIRDocument,
  DesignSystemProfile,
  FigNode,
  ParsedFigDocument,
  PropMapping,
  ScannedComponent,
  ComponentCatalog,
} from "../types";

interface CodeConnectViewProps extends ColorActions {
  contextKey: string;
  onOpenComponentCode: (component: ScannedComponent) => void;
  activeDesignSystem: DesignSystemProfile | null;
  documents: ParsedFigDocument[];
  registry: CodeConnectRegistry;
  componentCatalog: ComponentCatalog;
  frameIr: DesignIRDocument | null;
  selection?: FigNode | null;
  draftEntry: CodeConnectEntry | null;
  selectedEntryId?: string | null;
  onClearDraft: () => void;
  onUpsert: (entry: CodeConnectEntry) => Promise<CodeConnectEntry>;
  onDelete: (id: string) => Promise<void>;
  onSaveToRepo: () => Promise<void>;
  onAutoDiscover: () => Promise<CodeConnectEntry[]>;
  onAskDevinToCreateComponent: (
    figmaName: string,
    componentKey: string | null
  ) => void;
  notify: (message: string) => void;
  onOpenLibrary: () => void;
  onSelectRepo: () => void;
  onCodeChanged: () => void;
  view: CodeConnectViewMode;
  onView: (view: CodeConnectViewMode) => void;
  exploredId: string | null;
  onExplore: (componentId: string) => void;
  onAddToTemplate: (part: Part) => void;
  onUseInAgent: (text: string) => void;
  /** The link being edited, kept by the parent while this view is closed. */
  unsavedEntry: CodeConnectEntry | null;
  onUnsavedEntry: (entry: CodeConnectEntry | null) => void;
}

/** Links follow the Figma layers; the explorer follows the React components. */
export type CodeConnectViewMode = "figma" | "react";

const EMPTY_ENTRY: CodeConnectEntry = {
  id: "",
  figmaComponentKey: "",
  figmaNamePattern: "",
  componentName: "",
  importPath: "",
  exportType: "named",
  storybookId: "",
  propMappings: [],
  slots: [],
  notes: "",
  source: "manual",
};

interface CatalogRowItem {
  key: string;
  kind: "mapped" | "unmapped" | "suggestion";
  figmaName: string;
  componentKey: string | null;
  entry?: CodeConnectEntry;
  suggestedKind?: string | null;
  suggestedItem?: string | null;
}

type BindingHealth =
  | "verified"
  | "mapped_missing_in_repo"
  | "draft_ready"
  | "draft_missing_in_repo"
  | "unmapped";

export function CodeConnectView({
  contextKey,
  onOpenComponentCode,
  activeDesignSystem,
  documents,
  registry,
  componentCatalog,
  frameIr,
  selection = null,
  draftEntry,
  selectedEntryId,
  onClearDraft,
  onUpsert,
  onDelete,
  onSaveToRepo,
  onAutoDiscover,
  onAskDevinToCreateComponent,
  notify,
  onOpenLibrary,
  onSelectRepo,
  onCodeChanged,
  view,
  onView,
  exploredId,
  onExplore,
  onAddToTemplate,
  onUseInAgent,
  unsavedEntry,
  onUnsavedEntry,
  ...colorActions
}: CodeConnectViewProps) {
  const comparing = colorActions.active && view === "figma";
  const [filterMode, setFilterMode] = useState<"all" | "mapped" | "unmapped">("all");
  const [searchText, setSearchText] = useState("");
  const [compareMode, setCompareMode] = useState<"split" | "overlay">("split");
  const [overlayOpacity, setOverlayOpacity] = useState(60);
  const [grounding, setGrounding] = useState<DesignGrounding | null>(null);
  const [suggestions, setSuggestions] = useState<CodeConnectEntry[]>([]);
  const [pending, setPending] = useState(false);
  const [copiedJsx, setCopiedJsx] = useState(false);
  const selectedMapping = useMemo(() => findCodeConnectEntry(selection, registry), [selection, registry]);

  // Opening from the inspector selects a draft or a saved entry. Workspace
  // refreshes must not overwrite in-progress edits. The parent keys by repo and DS.
  const [editing, setEditing] = useState<CodeConnectEntry>(() =>
    unsavedEntry ?? draftEntry ?? registry.entries.find((entry) => entry.id === selectedEntryId)
      ?? selectedMapping ?? registry.entries[0] ?? EMPTY_ENTRY
  );
  const [activeCatalogKey, setActiveCatalogKey] = useState(() =>
    editing.id ? `mapped:${editing.id}` : `unmapped:${editing.figmaNamePattern}`
  );

  const catalogItems = useMemo<CatalogRowItem[]>(() => {
    const items: CatalogRowItem[] = [];
    const seenNames = new Set<string>();

    for (const s of suggestions) {
      items.push({
        key: `suggestion:${s.id}`,
        kind: "suggestion",
        figmaName: s.figmaNamePattern,
        componentKey: s.figmaComponentKey,
        entry: s,
      });
      seenNames.add(s.figmaNamePattern.toLowerCase());
    }

    for (const entry of registry.entries) {
      items.push({
        key: `mapped:${entry.id}`,
        kind: "mapped",
        figmaName: entry.figmaNamePattern,
        componentKey: entry.figmaComponentKey,
        entry,
      });
      seenNames.add(entry.figmaNamePattern.toLowerCase());
    }

    for (const u of frameIr?.audit.unmappedComponents ?? []) {
      const lower = u.figmaName.toLowerCase();
      if (seenNames.has(lower)) continue;
      seenNames.add(lower);
      items.push({
        key: `unmapped:${u.figmaName}`,
        kind: "unmapped",
        figmaName: u.figmaName,
        componentKey: u.componentKey,
        suggestedKind: u.suggestedKind ?? null,
        suggestedItem: u.suggestedItem ?? null,
      });
    }

    for (const doc of documents) {
      for (const c of doc.components) {
        const lower = c.name.toLowerCase();
        if (seenNames.has(lower)) continue;
        const alreadyMapped = registry.entries.some((e) => {
          if (c.componentKey && e.figmaComponentKey === c.componentKey) return true;
          const pat = e.figmaNamePattern.trim().toLowerCase();
          if (pat === lower) return true;
          if (pat.endsWith("*") && lower.startsWith(pat.slice(0, -1))) return true;
          return false;
        });
        if (alreadyMapped) continue;
        seenNames.add(lower);
        items.push({
          key: `unmapped:${c.name}`,
          kind: "unmapped",
          figmaName: c.name,
          componentKey: c.componentKey,
        });
      }
    }

    return items;
  }, [documents, frameIr, registry.entries, suggestions]);

  const filteredCatalog = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    return catalogItems.filter((item) => {
      if (filterMode === "mapped" && item.kind !== "mapped") return false;
      if (filterMode === "unmapped" && item.kind === "mapped") return false;
      if (!q) return true;
      return (
        item.figmaName.toLowerCase().includes(q) ||
        (item.entry?.componentName.toLowerCase().includes(q) ?? false) ||
        (item.componentKey?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [catalogItems, filterMode, searchText]);

  // Show the selected instance and its overrides when editing that binding.
  // Other bindings still use a representative definition from the library.
  const matchesSelection = selection && (!editing.id || editing.id === selectedMapping?.id) &&
    !!findCodeConnectEntry(selection, { ...registry, entries: [editing] });
  const resolvedFigma = useMemo(() => {
    if (matchesSelection && selection) {
      const doc = documents.find((d) => d.id === selection.docId);
      if (doc) return { node: selection, docName: doc.name, docRole: doc.role };
    }
    return findFigmaNodeForPreview(documents, editing.figmaComponentKey, editing.figmaNamePattern);
  }, [documents, editing.figmaComponentKey, editing.figmaNamePattern, selection, matchesSelection]);

  // A component set stands for all of its variants. One of them at a time is compared with React.
  const variants = useMemo(() => figmaVariants(resolvedFigma?.node), [resolvedFigma]);
  const [variantId, setVariantId] = useState("");
  const variant = variants.find((item) => item.id === variantId) ?? variants[0];
  const figmaNode = variant?.node ?? resolvedFigma?.node;

  const matchedScannedComp: ScannedComponent | null = useMemo(
    () =>
      componentCatalog.localComponents.find(
        (c) =>
          c.name === editing.componentName.trim() && c.importPath === editing.importPath.trim() &&
          c.exportType === editing.exportType
      ) ?? null,
    [componentCatalog.localComponents, editing.componentName, editing.importPath, editing.exportType]
  );

  const isCurrentlyMapped = Boolean(
    editing.id && registry.entries.some((e) => e.id === editing.id)
  );
  const existsInCatalog = Boolean(matchedScannedComp);

  const bindingHealth: BindingHealth = useMemo(() => {
    if (isCurrentlyMapped) {
      return existsInCatalog ? "verified" : "mapped_missing_in_repo";
    }
    if (!editing.componentName.trim()) {
      return "unmapped";
    }
    return existsInCatalog ? "draft_ready" : "draft_missing_in_repo";
  }, [isCurrentlyMapped, existsInCatalog, editing.componentName]);

  // The texts and switches that the layer draws with: an instance's own values, or the set's defaults.
  const setDefaults = useMemo(
    () => figmaNode?.instanceRef?.componentPropValues ? {} : componentDefaults(resolvedFigma?.node),
    [figmaNode, resolvedFigma]
  );
  const previewProps = useMemo(
    () => mappedProps(
      editing.propMappings,
      figmaNode?.instanceRef?.overrides,
      figmaNode?.variantProperties,
      figmaNode?.instanceRef?.componentPropValues,
      setDefaults
    ),
    [editing.propMappings, figmaNode, setDefaults]
  );
  const unmapped = useMemo(
    () => unmappedVariantValues(editing.propMappings, matchedScannedComp?.props ?? [], variant?.node.variantProperties),
    [editing.propMappings, matchedScannedComp, variant]
  );

  const liveJsxSnippet = useMemo(() => {
    const name = editing.componentName.trim();
    if (!name || !existsInCatalog) return "";
    return componentJsx(name, previewProps, editing.propMappings);
  }, [editing.componentName, editing.propMappings, existsInCatalog, previewProps]);

  const selectCatalogItem = (item: CatalogRowItem) => {
    onClearDraft();
    setActiveCatalogKey(item.key);
    if (item.entry) {
      setEditing({
        ...item.entry,
        propMappings: item.entry.propMappings.map((p) => ({ ...p })),
      });
    } else {
      // Honest empty DS binding: do NOT fabricate a non-existent React component!
      setEditing({
        ...EMPTY_ENTRY,
        figmaNamePattern: item.figmaName,
        figmaComponentKey: item.componentKey ?? "",
        componentName: "",
        importPath: "",
      });
    }
  };

  const bindComponent = (entry: CodeConnectEntry, comp: ScannedComponent): CodeConnectEntry => {
    const figmaVariantHint = entry.figmaNamePattern
      .split("/")[1]
      ?.trim()
      .toLowerCase();

    const nextMappings: PropMapping[] = comp.props.slice(0, 5).map((p) => {
      const matchedOpt =
        figmaVariantHint &&
        p.options.find((o) => o.toLowerCase() === figmaVariantHint);
      return {
        figmaProp: p.name,
        codeProp: p.name,
        propType: p.options.length > 0 ? "enum" : p.propType,
        fixedValue: matchedOpt ?? null,
        defaultValue: p.defaultValue ?? p.options[0] ?? null,
      };
    });

    return {
      ...entry,
      componentName: comp.name,
      importPath: comp.importPath,
      exportType: comp.exportType,
      storybookId: null,
      propMappings: nextMappings,
    };
  };

  const applyScannedComponent = (compId: string) => {
    const comp = componentCatalog.localComponents.find((c) => c.id === compId);
    if (comp) setEditing((prev) => bindComponent(prev, comp));
  };

  const savedEntry = registry.entries.find((entry) => entry.id === editing.id);
  const hasUnsavedEdits = savedEntry
    ? JSON.stringify(savedEntry) !== JSON.stringify(editing)
    : !!(editing.componentName.trim() || editing.notes?.trim() || editing.propMappings.length || editing.slots.length);
  const discardEdits = () => !hasUnsavedEdits ||
    window.confirm(`Descartar as alterações não salvas de “${editing.figmaNamePattern || "novo vínculo"}”?`);
  // A layer picked in the list that still has no component.
  const linkTarget = !savedEntry && !editing.componentName.trim() && editing.figmaNamePattern.trim() || null;

  // Leaving the page closes this view: an edit, or a layer waiting for its component, comes back.
  useEffect(() => {
    const keep = hasUnsavedEdits || !savedEntry && editing.figmaNamePattern.trim() ? editing : null;
    if (JSON.stringify(keep) !== JSON.stringify(unsavedEntry)) onUnsavedEntry(keep);
  });

  const linkComponent = (component: ScannedComponent) => {
    if (!linkTarget) {
      if (!discardEdits()) return;
      onClearDraft();
      setActiveCatalogKey("new");
    }
    setEditing((prev) => bindComponent(linkTarget ? prev : EMPTY_ENTRY, component));
    onView("figma");
  };

  const openLink = (entryId: string) => {
    if (entryId !== editing.id) {
      const item = catalogItems.find((item) => item.kind === "mapped" && item.entry?.id === entryId);
      if (!item || !discardEdits()) return;
      selectCatalogItem(item);
    }
    onView("figma");
  };

  // Choosing a layer elsewhere, as in the chat's context picker, opens its link. An edit in
  // progress stays on screen.
  const followed = useRef(selection ? `${selection.docId}/${selection.id}` : "");
  useEffect(() => {
    const id = selection ? `${selection.docId}/${selection.id}` : "";
    if (id === followed.current) return;
    followed.current = id;
    if (!selectedMapping || selectedMapping.id === editing.id) return;
    if (hasUnsavedEdits) return;
    const item = catalogItems.find((item) => item.kind === "mapped" && item.entry?.id === selectedMapping.id);
    if (item) selectCatalogItem(item);
  }, [selection]);

  const addPropRow = () => {
    setEditing((prev) => ({
      ...prev,
      propMappings: [
        ...prev.propMappings,
        {
          figmaProp: "",
          codeProp: "",
          propType: "string",
          fixedValue: null,
          defaultValue: null,
        },
      ],
    }));
  };

  const updatePropRow = (index: number, patch: Partial<PropMapping>) => {
    setEditing((prev) => {
      const next = [...prev.propMappings];
      next[index] = { ...next[index], ...patch };
      return { ...prev, propMappings: next };
    });
  };

  const removePropRow = (index: number) => {
    setEditing((prev) => ({
      ...prev,
      propMappings: prev.propMappings.filter((_, i) => i !== index),
    }));
  };

  const runAction = async (action: () => Promise<void>) => {
    if (pending) return;
    setPending(true);
    try {
      await action();
    } catch (err) {
      notify(`Code Connect · ${String(err)}`);
    } finally {
      setPending(false);
    }
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing.figmaNamePattern.trim() || !editing.componentName.trim() || !editing.importPath.trim()) return;
    void runAction(async () => {
      const saved = await onUpsert({
        ...editing,
        id: isCurrentlyMapped ? editing.id : "",
        figmaNamePattern: editing.figmaNamePattern.trim(),
        componentName: editing.componentName.trim(),
        importPath: editing.importPath.trim(),
        figmaComponentKey: editing.figmaComponentKey?.trim() || null,
        storybookId: editing.storybookId?.trim() || null,
        slots: [...new Set(editing.slots.map((slot) => slot.trim()).filter(Boolean))],
        notes: editing.notes?.trim() || null,
      });
      setSuggestions((prev) => prev.filter((item) => item.id !== editing.id));
      setEditing(saved);
      setActiveCatalogKey(`mapped:${saved.id}`);
      if (filterMode === "unmapped") setFilterMode("all");
      notify(`Vínculo de “${saved.figmaNamePattern}” salvo no Code Connect.`);
    });
  };

  const handleDeleteCurrent = async () => {
    if (!isCurrentlyMapped) return;
    await onDelete(editing.id);
    onClearDraft();
    notify(`Vínculo de “${editing.figmaNamePattern}” removido.`);
    setEditing({
      ...EMPTY_ENTRY,
      figmaNamePattern: editing.figmaNamePattern,
      figmaComponentKey: editing.figmaComponentKey,
    });
    setActiveCatalogKey(`unmapped:${editing.figmaNamePattern}`);
  };

  const handleAutoDiscover = async () => {
    const found = await onAutoDiscover();
    setGrounding(null);
    setSuggestions(found);
    if (found.length) {
      setFilterMode("unmapped");
      setSearchText("");
    }
    setGrounding(await api.designGrounding());
    notify(found.length ? `Sugestões encontradas · ${found.length}` : "Nenhum novo vínculo sugerido.");
  };

  const copyJsx = async () => {
    if (!liveJsxSnippet) return;
    const component = { ...editing, name: editing.componentName.trim() };
    await navigator.clipboard.writeText(withImport(component, liveJsxSnippet));
    setCopiedJsx(true);
    setTimeout(() => setCopiedJsx(false), 1400);
  };

  const unmappedCount = catalogItems.filter((i) => i.kind !== "mapped").length;

  const canCompare = Boolean(resolvedFigma && existsInCatalog);
  // Read on each render: the report's dialog writes the providers to storage.
  let context: IsolatedExample["context"] = null;
  try { context = resolveContext(readContext(contextKey), componentCatalog.localComponents, true); } catch { /* No providers. */ }
  const example = matchedScannedComp && figmaNode
    ? isolatedProps(previewProps, editing.propMappings, matchedScannedComp.props) : null;
  const exampleKey = example && JSON.stringify({ props: example, context, width: Math.round(figmaNode!.width),
    height: Math.round(figmaNode!.height),
    content: { ...setDefaults, ...figmaNode!.instanceRef?.componentPropValues, ...figmaNode!.instanceRef?.overrides, ...figmaNode!.variantProperties } });
  const isolate = useMemo<IsolatedExample | null>(() => exampleKey ? JSON.parse(exampleKey) : null, [exampleKey]);
  const unwritten = useMemo(() => unwrittenDefaults(editing.propMappings), [editing.propMappings]);
  const live = useConnectPreview(comparing, matchedScannedComp, previewProps, compareMode === "overlay", onCodeChanged,
    registry.entries.length ? componentCatalog.localComponents.find(isRepoScannedComponent) : undefined, isolate, unwritten);
  const panel = useConnectColor({
    measured: live.colors, metrics: live.metrics, changes: live.changes, evidence: live.evidence,
    ...colorActions, node: figmaNode, profile: activeDesignSystem,
    component: editing.componentName, importPath: editing.importPath, notify,
  });
  const showOverlay = canCompare && live.canMeasure && compareMode === "overlay";
  useEffect(() => {
    if (!canCompare || !live.canMeasure) setCompareMode("split");
  }, [canCompare, live.canMeasure]);

  const viewSwitch = (
    <div role="group" aria-label="Visão do Code Connect" className="mt-2.5 flex rounded-lg bg-workspace p-1 text-[11px]">
      {([["figma", "Vínculos Figma"], ["react", "Componentes React"]] as const).map(([id, label]) => (
        <button key={id} type="button" aria-pressed={view === id} onClick={() => onView(id)}
          className="flex-1 rounded-md py-1 text-center font-medium text-muted aria-pressed:bg-selected aria-pressed:text-accent">
          {label}
        </button>
      ))}
    </div>
  );

  return (
    <div className="flex min-h-0 min-w-0 flex-1">
    {/* The comparison stays mounted so that the app keeps its route and theme. */}
    <section
      aria-label="Estúdio visual de Code Connect — Figma vs Design System"
      className={view === "figma" ? "flex min-w-0 flex-1 overflow-hidden" : "hidden"}
      aria-busy={pending}
      inert={pending}
    >
      {/* Left Sidebar: Visual Catalog of Mapped & Unmapped Figma Components */}
      <aside className="flex w-76 shrink-0 flex-col border-r border-line bg-panel">
        <div className="border-b border-line p-3">
          <div className="flex items-center justify-between">
            <h1 className="text-xs font-semibold text-body">
              Code Connect
            </h1>
            <button
              type="button"
              onClick={() => {
                onClearDraft();
                setEditing({ ...EMPTY_ENTRY });
                setActiveCatalogKey("new");
              }}
              className="flex items-center gap-1 rounded-md bg-selected px-2 py-1 text-[11px] font-medium text-accent hover:bg-accent/15"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              <span>Novo</span>
            </button>
          </div>

          {viewSwitch}

          {colorActions.active && registry.entries.length > 0 && (
            <LinkedStylesReport entries={registry.entries} documents={documents} catalog={componentCatalog.localComponents}
              storageKey={contextKey} onOpenComponentCode={onOpenComponentCode}
              onInspect={(id) => {
                if (id === editing.id) return;
                const item = catalogItems.find((item) => item.kind === "mapped" && item.entry?.id === id);
                if (item) selectCatalogItem(item);
              }}
              hasDraft={JSON.stringify(editing) !== JSON.stringify(savedEntry)}
              selection={selection} selectionId={selectedMapping?.id} tokens={colorActions.tokens} profile={activeDesignSystem}
              live={live} />
          )}

          <div className="relative mt-2.5">
            <Search
              className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-muted"
              aria-hidden="true"
            />
            <label htmlFor="cc-search" className="visually-hidden">
              Buscar componentes no Code Connect
            </label>
            <input
              id="cc-search"
              type="search"
              value={searchText}
              onChange={(e) => setSearchText(e.target.value)}
              placeholder="Buscar Figma ou React..."
              className="w-full rounded-lg border border-line bg-workspace py-1.5 pr-2.5 pl-8 text-xs text-body placeholder:text-muted"
            />
          </div>

          <div className="mt-2 flex gap-1 text-[11px]">
            {(
              [
                ["all", `Todos (${catalogItems.length})`],
                ["mapped", `Conectados (${registry.entries.length})`],
                ["unmapped", `Pendentes (${unmappedCount})`],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => setFilterMode(id)}
                className={`flex-1 rounded-md py-1 text-center font-medium transition-colors ${
                  filterMode === id
                    ? "bg-selected text-accent"
                    : "text-muted hover:text-body"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <ul className="figmify-scroll flex flex-1 flex-col gap-1 overflow-y-auto p-2">
          {filteredCatalog.length === 0 && (
            <li className="p-4 text-center text-xs text-muted">Nenhum componente encontrado.</li>
          )}
          {filteredCatalog.map((item) => {
            const active = activeCatalogKey === item.key;
            return (
              <li key={item.key}>
                <button
                  type="button"
                  aria-pressed={active}
                  onClick={() => selectCatalogItem(item)}
                  className={`flex w-full flex-col gap-1 rounded-lg border p-2.5 text-left transition-colors ${
                    active
                      ? "border-accent/70 bg-selected"
                      : "border-transparent hover:bg-surface"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex min-w-0 items-center gap-1.5 text-xs font-semibold text-ink">
                      <Component
                        className={`h-3.5 w-3.5 shrink-0 ${
                          item.kind === "mapped"
                            ? "text-component"
                            : item.kind === "suggestion"
                              ? "text-accent"
                              : "text-warning"
                        }`}
                        aria-hidden="true"
                      />
                      <span className="truncate">{item.figmaName}</span>
                    </span>
                    {item.kind === "mapped" ? (
                      <CheckCircle2
                        className="h-3.5 w-3.5 shrink-0 text-success"
                        aria-hidden="true"
                      />
                    ) : item.kind === "suggestion" ? (
                      <Sparkles
                        className="h-3.5 w-3.5 shrink-0 text-accent"
                        aria-hidden="true"
                      />
                    ) : (
                      <AlertTriangle
                        className="h-3.5 w-3.5 shrink-0 text-warning"
                        aria-hidden="true"
                      />
                    )}
                  </div>

                  <div className="flex items-center justify-between font-mono text-[10px]">
                    {item.entry ? (
                      <span className="truncate text-muted">
                        &lt;{item.entry.componentName} /&gt;
                      </span>
                    ) : item.suggestedKind === "obra_custom" ? (
                      <span className="truncate rounded bg-surface px-1.5 py-0.5 text-muted">
                        Obra Custom (local)
                      </span>
                    ) : item.suggestedKind === "shadcn_registry_item" && item.suggestedItem ? (
                      <span className="truncate rounded bg-accent/10 px-1.5 py-0.5 text-accent">
                        Disponível em {item.suggestedItem}
                      </span>
                    ) : (
                      <span className="text-warning">
                        Sem vínculo
                      </span>
                    )}
                    {item.entry && (
                      <span className="text-muted">
                        {item.entry.propMappings.length} props
                      </span>
                    )}
                  </div>
                </button>
              </li>
            );
          })}
        </ul>
      </aside>

      {/* Main Comparison Studio & Quick Mapping Editor */}
      <div className="figmify-scroll flex flex-1 flex-col overflow-y-auto bg-workspace">
        {/* Top Action Toolbar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-panel px-5 py-2.5">
          <div className="flex items-center gap-2.5">
            <span className="max-w-44 truncate text-xs font-semibold text-ink" title={editing.figmaNamePattern}>
              {editing.figmaNamePattern || "Novo mapeamento"}
            </span>
            <span
              className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                bindingHealth === "verified"
                  ? "bg-success/8 text-success"
                  : bindingHealth === "draft_ready"
                    ? "bg-accent/8 text-accent"
                    : bindingHealth === "unmapped" ? "bg-surface text-muted" : "bg-warning/8 text-warning"
              }`}
            >
              {bindingHealth === "verified"
                ? "Vinculado"
                : bindingHealth === "draft_ready"
                  ? "Rascunho"
                  : bindingHealth === "mapped_missing_in_repo"
                    ? "Revisar vínculo"
                    : bindingHealth === "draft_missing_in_repo"
                      ? "Fora do catálogo"
                      : "Sem vínculo"}
            </span>
            {matchedScannedComp && (
              <button type="button"
                onClick={() => { onExplore(matchedScannedComp.id); onView("react"); }}
                className="shrink-0 rounded-md border border-line bg-panel px-2 py-1 text-[11px] font-medium text-accent hover:border-accent">
                Ver componente
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="flex rounded-lg bg-surface p-1 text-[11px]">
              <button
                type="button"
                aria-pressed={!showOverlay}
                onClick={() => setCompareMode("split")}
                className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                  !showOverlay
                    ? "bg-panel text-ink shadow-control"
                    : "text-muted hover:text-body"
                }`}
              >
                <Columns2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Lado a Lado</span>
              </button>
              <button
                type="button"
                aria-pressed={showOverlay}
                disabled={!canCompare || !live.canMeasure}
                title={canCompare && live.canMeasure ? "Sobrepor as prévias" : "Aguarde uma instância visível correspondente ao vínculo"}
                onClick={() => setCompareMode("overlay")}
                className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                  showOverlay
                    ? "bg-panel text-ink shadow-control"
                    : "text-muted hover:text-body"
                }`}
              >
                <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Sobreposição</span>
              </button>
            </div>

            <button
              type="button"
              onClick={() => void runAction(handleAutoDiscover)}
              className="flex min-h-8 items-center gap-1.5 rounded-lg border border-accent/40 bg-selected px-3 py-1 text-xs font-medium text-accent hover:bg-accent/15"
            >
              <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Sugerir vínculos</span>
            </button>

            <button
              type="button"
              title="Salvar vínculos já registrados em figmify.connect.json"
              onClick={() => void runAction(onSaveToRepo)}
              className="flex min-h-8 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-xs font-semibold text-white hover:bg-action-hover"
            >
              <Save className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Exportar JSON</span>
            </button>
          </div>
        </div>

        {grounding && <GroundingReport report={grounding} />}
        {(bindingHealth === "mapped_missing_in_repo" || bindingHealth === "draft_missing_in_repo") && (
          <div role="status" className="flex items-center gap-2 border-b border-warning/35 bg-warning/8 px-5 py-2 text-xs text-warning">
            <AlertTriangle className="size-4 shrink-0" aria-hidden="true" />
            <span className="break-all">O catálogo atual não contém <code>&lt;{editing.componentName} /&gt;</code>. Confira o componente ou o repositório selecionado.</span>
          </div>
        )}

        <div className="flex flex-1 flex-col gap-5 p-5">
          {/* HERO VISUAL COMPARISON STAGE: Figma (.fig) vs Design System Component */}
          {live.trustDialog}
          <div className={showOverlay ? "grid" : "grid grid-cols-1 items-stretch gap-3 lg:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]"}>
            {/* LEFT: Figma Component Preview */}
            <div className={showOverlay ? "hidden" : "flex flex-col overflow-hidden rounded-xl border border-line bg-panel"}>
              <div className="flex items-center justify-between gap-2 border-b border-line bg-panel px-4 py-2.5">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded bg-component/8 text-component">
                    <Component className="h-3.5 w-3.5" aria-hidden="true" />
                  </span>
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold text-ink">
                      {editing.figmaNamePattern || "Camada do Figma"}
                    </div>
                    <div className="truncate font-mono text-[10px] text-muted">
                      {resolvedFigma && figmaNode
                        ? `${resolvedFigma.docName} · ${figmaNode.nodeType} · ${Math.round(figmaNode.width)}×${Math.round(figmaNode.height)}`
                        : editing.figmaComponentKey || "Arquivo .fig"}
                    </div>
                  </div>
                </div>
                <span className="shrink-0 rounded bg-component/8 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-component">
                  .fig
                </span>
              </div>

              {variants.length > 0 && (
                <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-1.5 text-[11px] text-body">
                  <label className="flex min-w-0 items-center gap-2 font-medium">
                    Variante
                    <select aria-label="Variante do Figma" value={variant.id} onChange={(e) => setVariantId(e.target.value)}
                      className="min-w-0 rounded-md border border-line bg-workspace px-2 py-1 font-mono text-[11px] text-body">
                      {variants.map((item) => <option key={item.id} value={item.id}>{item.label}</option>)}
                    </select>
                  </label>
                  {unmapped.length > 0 && (
                    <span role="status" className="text-warning">Sem equivalente no React: {unmapped.join(", ")}.</span>
                  )}
                </div>
              )}

              <div className="figmify-canvas-grid flex min-h-56 flex-1 flex-col items-center justify-center gap-3 p-6">
                <FigmaMiniPreview
                  node={figmaNode ?? null}
                  maxWidth={360}
                  maxHeight={170}
                  fallbackLabel={editing.figmaNamePattern}
                />
                {!resolvedFigma && (
                  <button type="button" onClick={onOpenLibrary}
                    className="rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-medium text-accent hover:border-accent">
                    Abrir biblioteca .fig
                  </button>
                )}
              </div>
            </div>

            <div className={showOverlay ? "hidden" : "flex flex-col items-center justify-center gap-1 text-muted"} aria-hidden="true">
              {existsInCatalog ? (
                <>
                  <ArrowLeftRight className="size-4" />
                  <span className="text-[10px]">{editing.propMappings.length} {editing.propMappings.length === 1 ? "prop" : "props"}</span>
                </>
              ) : <Link2Off className="size-4" />}
            </div>

            <div
              className="flex flex-col overflow-hidden rounded-xl border border-line bg-panel"
            >
              <div className="flex items-center justify-between gap-2 border-b border-line bg-panel px-3 py-2.5">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="flex size-5 shrink-0 items-center justify-center rounded bg-selected text-accent">
                    <Code2 className="size-3.5" aria-hidden="true" />
                  </span>
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold text-ink">
                      {editing.componentName ? `<${editing.componentName} />` : "Componente React"}
                    </div>
                    <div title={matchedScannedComp?.filePath || editing.importPath} className="truncate font-mono text-[10px] text-muted">
                      {matchedScannedComp?.filePath || editing.importPath || activeDesignSystem?.name}
                    </div>
                  </div>
                </div>

                {/* Quick DS Component Picker directly inside Preview Header */}
                <div className="flex items-center gap-1.5">
                  {componentCatalog.localComponents.length > 0 && (
                    <>
                      <label htmlFor="quick-ds-picker" className="visually-hidden">
                        Selecionar componente do Design System
                      </label>
                      <select
                        id="quick-ds-picker"
                        value={matchedScannedComp?.id ?? ""}
                        onChange={(e) => applyScannedComponent(e.target.value)}
                        className="w-32 truncate rounded-md border border-line bg-workspace px-2 py-1 font-mono text-[11px] text-body xl:w-44"
                      >
                        <option value="">Escolher do DS...</option>
                        {componentCatalog.localComponents.map((c) => (
                          <option key={c.id} value={c.id}>
                            {c.name} · {c.importPath} ({c.exportType})
                          </option>
                        ))}
                      </select>
                    </>
                  )}
                </div>
              </div>

              {live.controls}
              {live.notice && <p role="status" className="px-3 py-2 text-xs text-warning">{live.notice}</p>}
              {showOverlay && (
                <label className="flex items-center gap-3 border-b border-line px-4 py-2 text-xs text-body">
                  Opacidade React · {overlayOpacity}%
                  <input type="range" min={0} max={100} value={overlayOpacity}
                    onChange={(e) => setOverlayOpacity(Number(e.target.value))} />
                </label>
              )}
              <div className="figmify-canvas-grid relative flex min-h-56 flex-1 flex-col items-center justify-center gap-3">
                {showOverlay && (
                  <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                    <FigmaMiniPreview node={figmaNode ?? null} maxWidth={360} maxHeight={170} />
                  </div>
                )}
                <div key="react" className="relative flex w-full flex-1 justify-center"
                  style={{ opacity: showOverlay ? overlayOpacity / 100 : 1, pointerEvents: showOverlay ? "none" : undefined }}>
                  {live.stage}
                </div>

                {!existsInCatalog && (
                  <div className="flex flex-col items-center gap-2.5">
                    {!componentCatalog.localComponents.length && (
                      <button type="button" onClick={onSelectRepo}
                        className="rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-medium text-accent hover:border-accent">
                        Selecionar repositório
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() =>
                        onAskDevinToCreateComponent(
                          editing.figmaNamePattern || "NovoComponente",
                          editing.figmaComponentKey || null
                        )
                      }
                      className="flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium text-accent hover:bg-selected"
                    >
                      <Bot className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>
                        Criar em Code
                      </span>
                    </button>
                  </div>
                )}
              </div>

              {liveJsxSnippet && (
                <div className="flex items-center justify-between gap-2 border-t border-line bg-panel px-3.5 py-2">
                  <code className="truncate font-mono text-[11px] text-success">
                    {liveJsxSnippet}
                  </code>
                  <button
                    type="button"
                    onClick={() => void runAction(copyJsx)}
                    className="flex shrink-0 items-center gap-1 rounded bg-surface px-2 py-0.5 text-[10px] text-body hover:bg-hover"
                  >
                    {copiedJsx ? (
                      <Check className="h-3 w-3 text-success" aria-hidden="true" />
                    ) : (
                      <Copy className="h-3 w-3" aria-hidden="true" />
                    )}
                    <span>{copiedJsx ? "Copiado" : "JSX"}</span>
                  </button>
                </div>
              )}
            </div>
          </div>

          <StyleChangeStatus changes={live.changes} measured={{ ...live.colors, ...live.metrics }} />
          {canCompare && panel}

          {/* STREAMLINED CODE CONNECT BINDING & PROP MAPPING EDITOR */}
          <form
            onSubmit={handleSubmit}
            className="flex flex-col gap-4 rounded-2xl border border-line bg-panel p-4"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Link2 className="h-4 w-4 text-accent" aria-hidden="true" />
                <h2 className="text-xs font-semibold text-body">
                  Configurar vínculo
                </h2>
              </div>

              {isCurrentlyMapped && (
                <button
                  type="button"
                  onClick={() => void runAction(handleDeleteCurrent)}
                  className="flex items-center gap-1 rounded-lg border border-danger/35 bg-danger/8 px-2.5 py-1 text-[11px] font-medium text-danger hover:bg-danger/15"
                >
                  <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Desvincular</span>
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
              <div>
                <label
                  htmlFor="cc-figma-name"
                  className="block text-[11px] font-medium text-body"
                >
                  Nome ou padrão no Figma
                </label>
                <input
                  id="cc-figma-name"
                  required
                  placeholder="ex: Button/Primary"
                  value={editing.figmaNamePattern}
                  onChange={(e) =>
                    setEditing({ ...editing, figmaNamePattern: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-figma-key"
                  className="block text-[11px] font-medium text-body"
                >
                  Figma Component Key
                </label>
                <input
                  id="cc-figma-key"
                  placeholder="ex: shadcn-ui:button-primary"
                  value={editing.figmaComponentKey ?? ""}
                  onChange={(e) =>
                    setEditing({ ...editing, figmaComponentKey: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-ink"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-comp-name"
                  className="block text-[11px] font-medium text-body"
                >
                  Componente React
                </label>
                <input
                  id="cc-comp-name"
                  required
                  placeholder="Selecione acima ou digite (ex: AlertBanner)"
                  value={editing.componentName}
                  onChange={(e) =>
                    setEditing({ ...editing, componentName: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-success"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-import-path"
                  className="block text-[11px] font-medium text-body"
                >
                  Import Path
                </label>
                <input
                  id="cc-import-path"
                  required
                  placeholder="ex: @/components/ui/AlertBanner"
                  value={editing.importPath}
                  onChange={(e) =>
                    setEditing({ ...editing, importPath: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-ink"
                />
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <div>
                <label
                  htmlFor="cc-export-type"
                  className="block text-[11px] font-medium text-body"
                >
                  Tipo de exportação
                </label>
                <select
                  id="cc-export-type"
                  value={editing.exportType}
                  onChange={(e) =>
                    setEditing({ ...editing, exportType: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                >
                  <option value="named">Named export ({"{ Component }"})</option>
                  <option value="default">Default export</option>
                </select>
              </div>

            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <label className="text-[11px] font-medium text-body">
                Slots separados por vírgula
                <input
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs font-normal text-ink"
                  placeholder="leftIcon, rightIcon"
                  value={editing.slots.join(",")}
                  onChange={(e) => setEditing({ ...editing, slots: e.target.value.split(",") })}
                />
              </label>
              <label className="text-[11px] font-medium text-body md:col-span-2">
                Notas de uso para o agente
                <textarea
                  className="mt-1 block w-full resize-y rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs font-normal text-ink"
                  rows={1}
                  placeholder="Descreva quando usar o componente e como combinar os slots."
                  value={editing.notes ?? ""}
                  onChange={(e) => setEditing({ ...editing, notes: e.target.value })}
                />
              </label>
            </div>

            {/* Interactive Prop Mapping Rows */}
            <div className="rounded-xl border border-line bg-workspace p-3">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold text-body">
                  Mapeamento de Props ({editing.propMappings.length})
                </span>
                <button
                  type="button"
                  onClick={addPropRow}
                  className="flex items-center gap-1 rounded-md bg-surface px-2 py-1 text-[11px] text-accent hover:bg-hover"
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  <span>Adicionar Prop</span>
                </button>
              </div>

              {editing.propMappings.length > 0 && (
                <div className="mt-2.5 space-y-2">
                  {editing.propMappings.map((pm, idx) => {
                    const propSpec = matchedScannedComp?.props.find(
                      (p) => p.name === pm.codeProp
                    );
                    return (
                      <div
                        key={idx}
                        className="grid grid-cols-12 items-center gap-2"
                      >
                        <input
                          aria-label="Prop no Figma"
                          placeholder="Figma prop (ex: label)"
                          value={pm.figmaProp}
                          onChange={(e) =>
                            updatePropRow(idx, { figmaProp: e.target.value })
                          }
                          className="col-span-3 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px] text-ink"
                        />
                        <span className="col-span-1 text-center text-xs text-muted">
                          →
                        </span>
                        <input
                          aria-label="Prop no React"
                          placeholder="React prop (ex: children)"
                          value={pm.codeProp}
                          onChange={(e) =>
                            updatePropRow(idx, { codeProp: e.target.value })
                          }
                          className="col-span-3 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px] text-success"
                        />

                        {propSpec && propSpec.options.length > 0 ? (
                          <select
                            aria-label="Valor fixo ou variante"
                            value={pm.fixedValue ?? ""}
                            onChange={(e) =>
                              updatePropRow(idx, {
                                fixedValue: e.target.value || null,
                              })
                            }
                            className="col-span-4 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px] text-accent"
                          >
                            <option value="">Dinâmico (override)</option>
                            {propSpec.options.map((opt) => (
                              <option key={opt} value={opt}>
                                Fixo: &quot;{opt}&quot;
                              </option>
                            ))}
                          </select>
                        ) : (
                          <input
                            aria-label="Valor fixo para a prévia"
                            placeholder={pm.defaultValue ? `Padrão · ${pm.defaultValue}` : "Valor fixo (opcional)"}
                            value={pm.fixedValue ?? ""}
                            onChange={(e) =>
                              updatePropRow(idx, {
                                fixedValue: e.target.value || null,
                              })
                            }
                            className="col-span-4 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px] text-accent"
                          />
                        )}

                        <button
                          type="button"
                          aria-label="Remover prop"
                          onClick={() => removePropRow(idx)}
                          className="col-span-1 flex h-7 items-center justify-center rounded text-muted hover:bg-danger/8 hover:text-danger"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            <div className="flex items-center justify-end gap-2">
              <button
                type="submit"
                disabled={!editing.figmaNamePattern.trim() || !editing.componentName.trim() || !editing.importPath.trim()}
                className="flex min-h-9 items-center gap-1.5 rounded-xl bg-action px-5 py-2 text-xs font-semibold text-white shadow hover:bg-action-hover disabled:opacity-40"
              >
                <Check className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {isCurrentlyMapped
                    ? "Atualizar vínculo"
                    : "Salvar vínculo"}
                </span>
              </button>
            </div>
          </form>
        </div>
      </div>
    </section>
    {colorActions.active && view === "react" && (
      <ComponentExplorer
        catalog={componentCatalog}
        activeDesignSystem={activeDesignSystem}
        links={registry.entries}
        linkTarget={linkTarget}
        selectedId={exploredId}
        onSelect={onExplore}
        onLink={linkComponent}
        onOpenLink={openLink}
        onAddToTemplate={onAddToTemplate}
        onUseInAgent={onUseInAgent}
        onOpenComponentCode={onOpenComponentCode}
        onSelectRepo={onSelectRepo}
        sidebarHeader={<>
          <h1 className="text-xs font-semibold text-body">Code Connect</h1>
          {viewSwitch}
        </>}
      />
    )}
    </div>
  );
}
