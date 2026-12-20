import { useEffect, useMemo, useState } from "react";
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
import { DesignSystemPreview } from "./DesignSystemPreview";
import {
  FigmaMiniPreview,
  findFigmaNodeForPreview,
} from "./FigmaMiniPreview";
import type {
  CodeConnectEntry,
  CodeConnectRegistry,
  DesignIRDocument,
  DesignSystemProfile,
  ParsedFigDocument,
  PropMapping,
  ScannedComponent,
  StorybookCatalog,
} from "../types";

interface CodeConnectViewProps {
  activeDesignSystem: DesignSystemProfile | null;
  documents: ParsedFigDocument[];
  registry: CodeConnectRegistry;
  storybook: StorybookCatalog;
  frameIr: DesignIRDocument | null;
  draftEntry: CodeConnectEntry | null;
  selectedEntryId?: string | null;
  onClearDraft: () => void;
  onUpsert: (entry: CodeConnectEntry) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
  onSaveToRepo: () => Promise<void>;
  onAutoDiscover: () => Promise<CodeConnectEntry[]>;
  onAskDevinToCreateComponent: (
    figmaName: string,
    componentKey: string | null
  ) => void;
  onOpenDesignSystemsManager: () => void;
}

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
}

type BindingHealth =
  | "verified"
  | "mapped_missing_in_repo"
  | "draft_ready"
  | "draft_missing_in_repo"
  | "unmapped";

export function CodeConnectView({
  activeDesignSystem,
  documents,
  registry,
  storybook,
  frameIr,
  draftEntry,
  selectedEntryId,
  onClearDraft,
  onUpsert,
  onDelete,
  onSaveToRepo,
  onAutoDiscover,
  onAskDevinToCreateComponent,
  onOpenDesignSystemsManager,
}: CodeConnectViewProps) {
  const [filterMode, setFilterMode] = useState<"all" | "mapped" | "unmapped">("all");
  const [searchText, setSearchText] = useState("");
  const [compareMode, setCompareMode] = useState<"split" | "overlay">("split");
  const [overlayOpacity, setOverlayOpacity] = useState(60);
  const [preferStorybook, setPreferStorybook] = useState(true);
  const [suggestions, setSuggestions] = useState<CodeConnectEntry[]>([]);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [copiedJsx, setCopiedJsx] = useState(false);

  const [editing, setEditing] = useState<CodeConnectEntry>(
    draftEntry ?? registry.entries[0] ?? EMPTY_ENTRY
  );
  const [activeCatalogKey, setActiveCatalogKey] = useState<string>(
    draftEntry
      ? `unmapped:${draftEntry.figmaNamePattern}`
      : registry.entries[0]
        ? `mapped:${registry.entries[0].id}`
        : ""
  );

  // Reset selection cleanly when switching Design System profiles
  useEffect(() => {
    if (draftEntry || selectedEntryId) return;
    const first = registry.entries[0];
    if (first) {
      setEditing({
        ...first,
        propMappings: first.propMappings.map((p) => ({ ...p })),
      });
      setActiveCatalogKey(`mapped:${first.id}`);
    } else {
      setEditing({ ...EMPTY_ENTRY });
      setActiveCatalogKey("");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeDesignSystem?.id]);

  // Sync incoming draft or pre-selected entry from InspectorPanel
  useEffect(() => {
    if (draftEntry) {
      setEditing({
        ...draftEntry,
        propMappings: draftEntry.propMappings.map((p) => ({ ...p })),
      });
      setActiveCatalogKey(`unmapped:${draftEntry.figmaNamePattern}`);
    } else if (selectedEntryId) {
      const found = registry.entries.find((e) => e.id === selectedEntryId);
      if (found) {
        setEditing({
          ...found,
          propMappings: found.propMappings.map((p) => ({ ...p })),
        });
        setActiveCatalogKey(`mapped:${found.id}`);
      }
    }
  }, [draftEntry, selectedEntryId, registry.entries]);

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

  const resolvedFigma = useMemo(
    () =>
      findFigmaNodeForPreview(
        documents,
        editing.figmaComponentKey,
        editing.figmaNamePattern
      ),
    [documents, editing.figmaComponentKey, editing.figmaNamePattern]
  );

  const matchedScannedComp: ScannedComponent | null = useMemo(
    () =>
      storybook.localComponents.find(
        (c) =>
          c.name.toLowerCase() === editing.componentName.trim().toLowerCase()
      ) ?? null,
    [storybook.localComponents, editing.componentName]
  );

  const matchedStory = useMemo(() => {
    if (storybook.externalStories.length === 0) return null;
    if (editing.storybookId) {
      const exact = storybook.externalStories.find(
        (s) => s.id === editing.storybookId
      );
      if (exact) return exact;
    }
    const lowerComp = editing.componentName.trim().toLowerCase();
    if (!lowerComp) return null;
    return (
      storybook.externalStories.find(
        (s) =>
          s.title.toLowerCase().includes(lowerComp) ||
          s.id.toLowerCase().includes(lowerComp)
      ) ?? null
    );
  }, [storybook.externalStories, editing.storybookId, editing.componentName]);

  const isCurrentlyMapped = Boolean(
    editing.id && registry.entries.some((e) => e.id === editing.id)
  );
  const existsInCatalog = Boolean(matchedScannedComp || matchedStory);

  // Explicit, truthful 5-state diagnostic for the user!
  const bindingHealth: BindingHealth = useMemo(() => {
    if (isCurrentlyMapped) {
      return existsInCatalog ? "verified" : "mapped_missing_in_repo";
    }
    if (!editing.componentName.trim()) {
      return "unmapped";
    }
    return existsInCatalog ? "draft_ready" : "draft_missing_in_repo";
  }, [isCurrentlyMapped, existsInCatalog, editing.componentName]);

  const previewProps = useMemo(() => {
    const out: Record<string, string> = {};
    for (const p of matchedScannedComp?.props ?? []) {
      if (p.defaultValue) out[p.name] = p.defaultValue;
    }
    const overrides = resolvedFigma?.node.instanceRef?.overrides ?? {};
    for (const [k, v] of Object.entries(overrides)) {
      if (typeof v === "string") out[k] = v;
    }
    for (const pm of editing.propMappings) {
      if (!pm.codeProp.trim()) continue;
      if (pm.fixedValue !== null && pm.fixedValue !== "") {
        out[pm.codeProp] = pm.fixedValue;
      } else if (typeof overrides[pm.figmaProp] === "string") {
        out[pm.codeProp] = overrides[pm.figmaProp] as string;
      } else if (pm.defaultValue) {
        out[pm.codeProp] = pm.defaultValue;
      }
    }
    return out;
  }, [editing.propMappings, matchedScannedComp, resolvedFigma]);

  const liveJsxSnippet = useMemo(() => {
    const comp = editing.componentName.trim();
    if (!comp || !existsInCatalog) return "";
    const attrs = Object.entries(previewProps)
      .filter(([k, v]) => k !== "children" && k !== "label" && v !== "")
      .map(([k, v]) => (v === "true" ? k : `${k}="${v}"`))
      .join(" ");
    const children = previewProps.children ?? previewProps.label;
    if (children) {
      return attrs
        ? `<${comp} ${attrs}>${children}</${comp}>`
        : `<${comp}>${children}</${comp}>`;
    }
    return attrs ? `<${comp} ${attrs} />` : `<${comp} />`;
  }, [editing.componentName, existsInCatalog, previewProps]);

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

  const applyScannedComponent = (compId: string) => {
    const comp = storybook.localComponents.find((c) => c.id === compId);
    if (!comp) return;
    const figmaVariantHint = editing.figmaNamePattern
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

    setEditing((prev) => ({
      ...prev,
      componentName: comp.name,
      importPath: comp.importPath,
      exportType: comp.exportType,
      storybookId: comp.storybookId ?? prev.storybookId,
      propMappings: nextMappings,
    }));
  };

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

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing.figmaNamePattern.trim() || !editing.componentName.trim()) return;
    const isSuggestion = editing.id.startsWith("cc-auto-");
    await onUpsert({
      ...editing,
      id: isSuggestion ? "" : editing.id,
      figmaComponentKey: editing.figmaComponentKey?.trim() || null,
      storybookId: editing.storybookId?.trim() || null,
      notes: editing.notes?.trim() || null,
    });
    if (isSuggestion) {
      setSuggestions((prev) => prev.filter((s) => s.id !== editing.id));
    }
    setStatusMsg(
      `Vínculo "${editing.figmaNamePattern} ⇄ <${editing.componentName} />" salvo no registro Code Connect.`
    );
  };

  const handleDeleteCurrent = async () => {
    if (!editing.id) return;
    await onDelete(editing.id);
    setStatusMsg(`Mapeamento "${editing.figmaNamePattern}" removido.`);
    setEditing({
      ...EMPTY_ENTRY,
      figmaNamePattern: editing.figmaNamePattern,
      figmaComponentKey: editing.figmaComponentKey,
    });
    setActiveCatalogKey(`unmapped:${editing.figmaNamePattern}`);
  };

  const handleAutoDiscover = async () => {
    const found = await onAutoDiscover();
    setSuggestions(found);
    setStatusMsg(
      found.length > 0
        ? `${found.length} sugestão(ões) encontrada(s) comparando o .fig com o repositório.`
        : "Todos os componentes existentes no repositório já estão mapeados."
    );
  };

  const handleSaveFile = async () => {
    await onSaveToRepo();
    setStatusMsg("figforge.connect.json salvo no repositório alvo.");
  };

  const copyJsx = async () => {
    if (!liveJsxSnippet) return;
    const imp =
      editing.exportType === "default"
        ? `import ${editing.componentName} from '${editing.importPath}';`
        : `import { ${editing.componentName} } from '${editing.importPath}';`;
    await navigator.clipboard.writeText(`${imp}\n\n${liveJsxSnippet}`);
    setCopiedJsx(true);
    setTimeout(() => setCopiedJsx(false), 1400);
  };

  const unmappedCount = catalogItems.filter((i) => i.kind !== "mapped").length;

  const rightCardBorder =
    bindingHealth === "verified"
      ? "border-emerald-500/40"
      : bindingHealth === "draft_ready"
        ? "border-sky-500/50 border-dashed"
        : "border-amber-500/50 border-dashed";

  return (
    <section
      aria-label="Estúdio visual de Code Connect — Figma vs Design System"
      className="flex flex-1 overflow-hidden"
    >
      {/* Left Sidebar: Visual Catalog of Mapped & Unmapped Figma Components */}
      <aside className="flex w-76 shrink-0 flex-col border-r border-[var(--ff-border)] bg-[#161925]">
        <div className="border-b border-[var(--ff-border)] p-3">
          {activeDesignSystem && (
            <button
              type="button"
              onClick={onOpenDesignSystemsManager}
              className="mb-2.5 flex w-full items-center justify-between gap-2 rounded-lg border border-[var(--ff-border)] bg-[#0f121b] px-2.5 py-1.5 text-left text-[11px] hover:border-indigo-500/60"
            >
              <span className="flex min-w-0 items-center gap-2 font-semibold text-slate-100">
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-white/25"
                  style={{ backgroundColor: activeDesignSystem.brandColor }}
                />
                <span className="truncate">{activeDesignSystem.name}</span>
              </span>
              <span className="shrink-0 font-mono text-[10px] text-indigo-300">
                Trocar / Criar
              </span>
            </button>
          )}
          <div className="flex items-center justify-between">
            <h1 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
              Code Connect ({registry.entries.length})
            </h1>
            <button
              type="button"
              onClick={() => {
                onClearDraft();
                setEditing({ ...EMPTY_ENTRY });
                setActiveCatalogKey("new");
              }}
              className="flex items-center gap-1 rounded-md bg-indigo-600/20 px-2 py-1 text-[11px] font-medium text-indigo-300 hover:bg-indigo-600/35"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              <span>Novo</span>
            </button>
          </div>

          <div className="relative mt-2.5">
            <Search
              className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-slate-500"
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
              className="w-full rounded-lg border border-[var(--ff-border)] bg-[#0f121b] py-1.5 pr-2.5 pl-8 text-xs text-slate-200 placeholder:text-slate-500"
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
                    ? "bg-[#242a3d] text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <ul className="ff-scroll flex flex-1 flex-col gap-1 overflow-y-auto p-2">
          {filteredCatalog.map((item) => {
            const active = activeCatalogKey === item.key;
            return (
              <li key={item.key}>
                <button
                  type="button"
                  onClick={() => selectCatalogItem(item)}
                  className={`flex w-full flex-col gap-1 rounded-xl border p-2.5 text-left transition-colors ${
                    active
                      ? "border-[#0D99FF]/70 bg-[#0D99FF]/12"
                      : "border-transparent bg-[#10131e] hover:border-[var(--ff-border)]"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex min-w-0 items-center gap-1.5 text-xs font-semibold text-slate-100">
                      <Component
                        className={`h-3.5 w-3.5 shrink-0 ${
                          item.kind === "mapped"
                            ? "text-[#c084fc]"
                            : item.kind === "suggestion"
                              ? "text-sky-400"
                              : "text-amber-400"
                        }`}
                        aria-hidden="true"
                      />
                      <span className="truncate">{item.figmaName}</span>
                    </span>
                    {item.kind === "mapped" ? (
                      <CheckCircle2
                        className="h-3.5 w-3.5 shrink-0 text-emerald-400"
                        aria-hidden="true"
                      />
                    ) : item.kind === "suggestion" ? (
                      <Sparkles
                        className="h-3.5 w-3.5 shrink-0 text-sky-400"
                        aria-hidden="true"
                      />
                    ) : (
                      <AlertTriangle
                        className="h-3.5 w-3.5 shrink-0 text-amber-400"
                        aria-hidden="true"
                      />
                    )}
                  </div>

                  <div className="flex items-center justify-between font-mono text-[10px]">
                    {item.entry ? (
                      <span className="truncate text-emerald-300">
                        ⇄ &lt;{item.entry.componentName} /&gt;
                      </span>
                    ) : (
                      <span className="text-amber-300/90">
                        Sem componente DS vinculado
                      </span>
                    )}
                    {item.entry && (
                      <span className="text-slate-500">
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
      <div className="ff-scroll flex flex-1 flex-col overflow-y-auto bg-[#0e1018]">
        {/* Top Action Toolbar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--ff-border)] bg-[#161925] px-5 py-2.5">
          <div className="flex items-center gap-2.5">
            <span className="text-xs font-semibold text-slate-100">
              {editing.figmaNamePattern || "Novo mapeamento"}
            </span>
            <span
              className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                bindingHealth === "verified"
                  ? "bg-emerald-500/15 text-emerald-300"
                  : bindingHealth === "draft_ready"
                    ? "bg-sky-500/15 text-sky-300"
                    : "bg-amber-500/15 text-amber-300"
              }`}
            >
              {bindingHealth === "verified"
                ? "✓ Conectado e verificado"
                : bindingHealth === "draft_ready"
                  ? "Rascunho (não salvo)"
                  : bindingHealth === "mapped_missing_in_repo"
                    ? "⚠ Vínculo quebrado (ausente no repo)"
                    : bindingHealth === "draft_missing_in_repo"
                      ? "⚠ Componente não existe no DS"
                      : "Sem vínculo no DS"}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="flex rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-0.5 text-[11px]">
              <button
                type="button"
                onClick={() => setCompareMode("split")}
                className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                  compareMode === "split"
                    ? "bg-[#242a3d] text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                <Columns2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Lado a Lado</span>
              </button>
              <button
                type="button"
                onClick={() => setCompareMode("overlay")}
                className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                  compareMode === "overlay"
                    ? "bg-[#242a3d] text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Sobreposição</span>
              </button>
            </div>

            <button
              type="button"
              onClick={handleAutoDiscover}
              className="flex min-h-8 items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/15 px-3 py-1 text-xs font-medium text-indigo-200 hover:bg-indigo-500/25"
            >
              <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Auto-descobrir</span>
            </button>

            <button
              type="button"
              onClick={handleSaveFile}
              className="flex min-h-8 items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1 text-xs font-semibold text-white hover:bg-emerald-500"
            >
              <Save className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Salvar JSON</span>
            </button>
          </div>
        </div>

        {/* CLEAR, EXPLICIT DIAGNOSTIC BANNER — Explains WHY it's pending/broken or verified */}
        <BindingDiagnosticBanner
          health={bindingHealth}
          figmaName={editing.figmaNamePattern}
          componentName={editing.componentName}
          importPath={editing.importPath}
          filePath={matchedScannedComp?.filePath ?? null}
          onAskDevin={() =>
            onAskDevinToCreateComponent(
              editing.figmaNamePattern || "NovoComponente",
              editing.figmaComponentKey || null
            )
          }
        />

        {statusMsg && (
          <div
            role="status"
            className="border-b border-indigo-500/30 bg-indigo-500/10 px-5 py-2 text-xs text-indigo-200"
          >
            {statusMsg}
          </div>
        )}

        <div className="flex flex-1 flex-col gap-5 p-5">
          {/* HERO VISUAL COMPARISON STAGE: Figma (.fig) vs Design System Component */}
          {compareMode === "split" ? (
            <div className="grid grid-cols-1 items-stretch gap-3 lg:grid-cols-[1fr_auto_1fr]">
              {/* LEFT: Figma Component Preview */}
              <div className="flex flex-col overflow-hidden rounded-2xl border border-[#9747FF]/35 bg-[#131622]">
                <div className="flex items-center justify-between gap-2 border-b border-[var(--ff-border)] bg-[#171b29] px-4 py-2.5">
                  <div className="flex min-w-0 items-center gap-2">
                    <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded bg-[#9747FF]/20 text-[#d8b4fe]">
                      <Component className="h-3.5 w-3.5" aria-hidden="true" />
                    </span>
                    <div className="min-w-0">
                      <div className="truncate text-xs font-semibold text-slate-100">
                        Figma: {editing.figmaNamePattern || "—"}
                      </div>
                      <div className="truncate font-mono text-[10px] text-slate-400">
                        {resolvedFigma
                          ? `${resolvedFigma.docName} · ${resolvedFigma.node.nodeType} · ${Math.round(resolvedFigma.node.width)}×${Math.round(resolvedFigma.node.height)}`
                          : editing.figmaComponentKey || "Sem nó .fig encontrado"}
                      </div>
                    </div>
                  </div>
                  <span className="shrink-0 rounded bg-[#9747FF]/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[#d8b4fe]">
                    .fig
                  </span>
                </div>

                <div className="ff-canvas-grid flex min-h-56 flex-1 items-center justify-center p-6">
                  <FigmaMiniPreview
                    node={resolvedFigma?.node ?? null}
                    maxWidth={360}
                    maxHeight={170}
                    fallbackLabel={editing.figmaNamePattern}
                  />
                </div>
              </div>

              {/* CENTER BRIDGE CONNECTOR */}
              <div className="flex items-center justify-center">
                <div
                  className={`flex flex-col items-center gap-1 rounded-2xl border px-3 py-2.5 text-center ${
                    bindingHealth === "verified"
                      ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                      : bindingHealth === "draft_ready"
                        ? "border-sky-500/40 bg-sky-500/10 text-sky-300"
                        : "border-amber-500/45 bg-amber-500/10 text-amber-300"
                  }`}
                >
                  {bindingHealth === "verified" || bindingHealth === "draft_ready" ? (
                    <ArrowLeftRight className="h-4 w-4" aria-hidden="true" />
                  ) : (
                    <Link2Off className="h-4 w-4" aria-hidden="true" />
                  )}
                  <span className="font-mono text-[10px] font-semibold">
                    {bindingHealth === "verified"
                      ? `${editing.propMappings.length} props`
                      : bindingHealth === "draft_ready"
                        ? "Salvar"
                        : "Sem vínculo"}
                  </span>
                </div>
              </div>

              {/* RIGHT: Live Design System Component Preview (Honest State!) */}
              <div
                className={`flex flex-col overflow-hidden rounded-2xl border bg-[#131622] ${rightCardBorder}`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--ff-border)] bg-[#171b29] px-4 py-2">
                  <div className="flex min-w-0 items-center gap-2">
                    <span
                      className={`flex h-5 w-5 shrink-0 items-center justify-center rounded ${
                        bindingHealth === "verified"
                          ? "bg-emerald-500/20 text-emerald-300"
                          : bindingHealth === "draft_ready"
                            ? "bg-sky-500/20 text-sky-300"
                            : "bg-amber-500/20 text-amber-300"
                      }`}
                    >
                      <Code2 className="h-3.5 w-3.5" aria-hidden="true" />
                    </span>
                    <div className="min-w-0">
                      <div
                        className={`truncate font-mono text-xs font-semibold ${
                          bindingHealth === "verified"
                            ? "text-emerald-300"
                            : bindingHealth === "draft_ready"
                              ? "text-sky-300"
                              : "text-amber-300"
                        }`}
                      >
                        {editing.componentName
                          ? `<${editing.componentName} />`
                          : "Design System: Nenhum vinculado"}
                      </div>
                      <div className="truncate font-mono text-[10px] text-slate-400">
                        {matchedScannedComp
                          ? matchedScannedComp.filePath
                          : editing.importPath || "Selecione um componente real ou crie com o Devin"}
                      </div>
                    </div>
                  </div>

                  {/* Quick DS Component Picker directly inside Preview Header */}
                  <div className="flex items-center gap-1.5">
                    {storybook.localComponents.length > 0 && (
                      <>
                        <label htmlFor="quick-ds-picker" className="visually-hidden">
                          Selecionar componente do Design System
                        </label>
                        <select
                          id="quick-ds-picker"
                          value={matchedScannedComp?.id ?? ""}
                          onChange={(e) => applyScannedComponent(e.target.value)}
                          className="max-w-44 rounded-md border border-[var(--ff-border)] bg-[#0b0d14] px-2 py-1 font-mono text-[11px] text-slate-200"
                        >
                          <option value="">Escolher do DS...</option>
                          {storybook.localComponents.map((c) => (
                            <option key={c.id} value={c.id}>
                              &lt;{c.name} /&gt;
                            </option>
                          ))}
                        </select>
                      </>
                    )}

                    {matchedStory && (
                      <button
                        type="button"
                        onClick={() => setPreferStorybook((v) => !v)}
                        className="rounded-md border border-slate-700 bg-[#0b0d14] px-2 py-1 text-[10px] text-sky-300 hover:border-sky-400"
                      >
                        {preferStorybook ? "Storybook" : "Workbench"}
                      </button>
                    )}
                  </div>
                </div>

                <div className="ff-canvas-grid flex min-h-56 flex-1 flex-col items-center justify-center gap-3 p-6">
                  <DesignSystemPreview
                    componentName={editing.componentName}
                    props={previewProps}
                    profile={activeDesignSystem}
                    storybookStory={matchedStory}
                    preferStorybookIframe={preferStorybook}
                    existsInCatalog={existsInCatalog}
                  />

                  {/* Actionable shortcuts right inside the empty/missing DS card! */}
                  {!existsInCatalog && (
                    <div className="flex flex-col items-center gap-2.5">
                      {storybook.localComponents.length > 0 && (
                        <div className="flex flex-wrap items-center justify-center gap-1.5">
                          <span className="text-[10px] text-slate-500">
                            Vincular a um existente:
                          </span>
                          {storybook.localComponents.slice(0, 5).map((comp) => (
                            <button
                              key={comp.id}
                              type="button"
                              onClick={() => applyScannedComponent(comp.id)}
                              className="rounded-md border border-slate-700 bg-[#161925] px-2 py-1 font-mono text-[10px] text-slate-200 hover:border-sky-400 hover:text-sky-200"
                            >
                              &lt;{comp.name} /&gt;
                            </button>
                          ))}
                        </div>
                      )}

                      <button
                        type="button"
                        onClick={() =>
                          onAskDevinToCreateComponent(
                            editing.figmaNamePattern || "NovoComponente",
                            editing.figmaComponentKey || null
                          )
                        }
                        className="flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-[11px] font-semibold text-white shadow hover:bg-indigo-500"
                      >
                        <Bot className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>
                          Criar componente no DS com Devin (ACP)
                        </span>
                      </button>
                    </div>
                  )}
                </div>

                {liveJsxSnippet && (
                  <div className="flex items-center justify-between gap-2 border-t border-[var(--ff-border)] bg-[#0b0d14] px-3.5 py-2">
                    <code className="truncate font-mono text-[11px] text-emerald-300">
                      {liveJsxSnippet}
                    </code>
                    <button
                      type="button"
                      onClick={copyJsx}
                      className="flex shrink-0 items-center gap-1 rounded bg-slate-800 px-2 py-0.5 text-[10px] text-slate-200 hover:bg-slate-700"
                    >
                      {copiedJsx ? (
                        <Check className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                      ) : (
                        <Copy className="h-3 w-3" aria-hidden="true" />
                      )}
                      <span>{copiedJsx ? "Copiado" : "JSX"}</span>
                    </button>
                  </div>
                )}
              </div>
            </div>
          ) : (
            /* ONION-SKIN OVERLAY COMPARISON MODE */
            <div className="overflow-hidden rounded-2xl border border-indigo-500/40 bg-[#131622]">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--ff-border)] bg-[#171b29] px-4 py-2.5">
                <div className="flex items-center gap-2 text-xs">
                  <span className="font-semibold text-[#d8b4fe]">
                    Figma ({editing.figmaNamePattern || "—"})
                  </span>
                  <span className="text-slate-500">vs</span>
                  <span className="font-mono font-semibold text-emerald-300">
                    {editing.componentName ? `<${editing.componentName} />` : "Sem componente DS"}
                  </span>
                </div>

                <div className="flex items-center gap-3">
                  <label
                    htmlFor="onion-slider"
                    className="font-mono text-[11px] text-slate-300"
                  >
                    Opacidade DS: {overlayOpacity}%
                  </label>
                  <input
                    id="onion-slider"
                    type="range"
                    min={0}
                    max={100}
                    value={overlayOpacity}
                    onChange={(e) => setOverlayOpacity(Number(e.target.value))}
                    className="w-36"
                  />
                  <div className="flex gap-1 text-[10px]">
                    {[
                      [0, "Figma"],
                      [50, "50/50"],
                      [100, "DS"],
                    ].map(([val, lbl]) => (
                      <button
                        key={lbl}
                        type="button"
                        onClick={() => setOverlayOpacity(val as number)}
                        className="rounded bg-slate-800 px-2 py-0.5 text-slate-300 hover:bg-slate-700"
                      >
                        {lbl}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="ff-canvas-grid relative flex min-h-60 items-center justify-center p-8">
                <div className="relative flex items-center justify-center">
                  <FigmaMiniPreview
                    node={resolvedFigma?.node ?? null}
                    maxWidth={420}
                    maxHeight={200}
                    fallbackLabel={editing.figmaNamePattern}
                  />
                  <div
                    style={{ opacity: overlayOpacity / 100 }}
                    className="pointer-events-none absolute inset-0 flex items-center justify-center"
                  >
                    <DesignSystemPreview
                      componentName={editing.componentName}
                      props={previewProps}
                      profile={activeDesignSystem}
                      storybookStory={matchedStory}
                      preferStorybookIframe={false}
                      existsInCatalog={existsInCatalog}
                    />
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* STREAMLINED CODE CONNECT BINDING & PROP MAPPING EDITOR */}
          <form
            onSubmit={handleSubmit}
            className="flex flex-col gap-4 rounded-2xl border border-[var(--ff-border)] bg-[#161925] p-4"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Link2 className="h-4 w-4 text-indigo-400" aria-hidden="true" />
                <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-200">
                  Configuração do Vínculo &amp; Props
                </h2>
              </div>

              {isCurrentlyMapped && (
                <button
                  type="button"
                  onClick={handleDeleteCurrent}
                  className="flex items-center gap-1 rounded-lg border border-rose-500/35 bg-rose-500/10 px-2.5 py-1 text-[11px] font-medium text-rose-300 hover:bg-rose-500/20"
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
                  className="block text-[11px] font-medium text-slate-300"
                >
                  Nome / Padrão no Figma
                </label>
                <input
                  id="cc-figma-name"
                  required
                  placeholder="ex: Button/Primary"
                  value={editing.figmaNamePattern}
                  onChange={(e) =>
                    setEditing({ ...editing, figmaNamePattern: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 text-xs text-slate-100"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-figma-key"
                  className="block text-[11px] font-medium text-slate-300"
                >
                  Figma Component Key
                </label>
                <input
                  id="cc-figma-key"
                  placeholder="ex: acme-ds:button-primary"
                  value={editing.figmaComponentKey ?? ""}
                  onChange={(e) =>
                    setEditing({ ...editing, figmaComponentKey: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-slate-100"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-comp-name"
                  className="block text-[11px] font-medium text-slate-300"
                >
                  Componente React DS
                </label>
                <input
                  id="cc-comp-name"
                  required
                  placeholder="Selecione acima ou digite (ex: AlertBanner)"
                  value={editing.componentName}
                  onChange={(e) =>
                    setEditing({ ...editing, componentName: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-emerald-300"
                />
              </div>

              <div>
                <label
                  htmlFor="cc-import-path"
                  className="block text-[11px] font-medium text-slate-300"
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
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-slate-100"
                />
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <div>
                <label
                  htmlFor="cc-export-type"
                  className="block text-[11px] font-medium text-slate-300"
                >
                  Tipo de Export
                </label>
                <select
                  id="cc-export-type"
                  value={editing.exportType}
                  onChange={(e) =>
                    setEditing({ ...editing, exportType: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 text-xs text-slate-100"
                >
                  <option value="named">Named export ({"{ Component }"})</option>
                  <option value="default">Default export</option>
                </select>
              </div>

              <div className="md:col-span-2">
                <label
                  htmlFor="cc-story-id"
                  className="block text-[11px] font-medium text-slate-300"
                >
                  Storybook Story ID (opcional — ativa iframe real do Storybook no preview)
                </label>
                <input
                  id="cc-story-id"
                  list="cc-storybook-stories"
                  placeholder="ex: components-button--primary"
                  value={editing.storybookId ?? ""}
                  onChange={(e) =>
                    setEditing({ ...editing, storybookId: e.target.value })
                  }
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1.5 font-mono text-xs text-slate-100"
                />
                {storybook.externalStories.length > 0 && (
                  <datalist id="cc-storybook-stories">
                    {storybook.externalStories.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.title} / {s.name}
                      </option>
                    ))}
                  </datalist>
                )}
              </div>
            </div>

            {/* Interactive Prop Mapping Rows */}
            <div className="rounded-xl border border-[var(--ff-border)] bg-[#0f121b] p-3">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold text-slate-300">
                  Mapeamento de Props ({editing.propMappings.length})
                </span>
                <button
                  type="button"
                  onClick={addPropRow}
                  className="flex items-center gap-1 rounded-md bg-slate-800 px-2 py-1 text-[11px] text-indigo-300 hover:bg-slate-700"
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
                          className="col-span-3 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px] text-slate-100"
                        />
                        <span className="col-span-1 text-center text-xs text-slate-500">
                          →
                        </span>
                        <input
                          aria-label="Prop no React"
                          placeholder="React prop (ex: children)"
                          value={pm.codeProp}
                          onChange={(e) =>
                            updatePropRow(idx, { codeProp: e.target.value })
                          }
                          className="col-span-3 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px] text-emerald-300"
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
                            className="col-span-4 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px] text-sky-300"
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
                            aria-label="Valor fixo ou default de preview"
                            placeholder="Valor fixo ou default (opcional)"
                            value={pm.fixedValue ?? pm.defaultValue ?? ""}
                            onChange={(e) =>
                              updatePropRow(idx, {
                                fixedValue: e.target.value || null,
                              })
                            }
                            className="col-span-4 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px] text-sky-300"
                          />
                        )}

                        <button
                          type="button"
                          aria-label="Remover prop"
                          onClick={() => removePropRow(idx)}
                          className="col-span-1 flex h-7 items-center justify-center rounded text-slate-500 hover:bg-rose-500/15 hover:text-rose-400"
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
                disabled={!editing.figmaNamePattern.trim() || !editing.componentName.trim()}
                className="flex min-h-9 items-center gap-1.5 rounded-xl bg-indigo-600 px-5 py-2 text-xs font-semibold text-white shadow hover:bg-indigo-500 disabled:opacity-40"
              >
                <Check className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {isCurrentlyMapped
                    ? "Atualizar Vínculo Code Connect"
                    : "Conectar Componente Figma ⇄ DS"}
                </span>
              </button>
            </div>
          </form>
        </div>
      </div>
    </section>
  );
}

function BindingDiagnosticBanner({
  health,
  figmaName,
  componentName,
  importPath,
  filePath,
  onAskDevin,
}: {
  health: BindingHealth;
  figmaName: string;
  componentName: string;
  importPath: string;
  filePath: string | null;
  onAskDevin: () => void;
}) {
  if (health === "verified") {
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-emerald-500/25 bg-emerald-500/8 px-5 py-2 text-xs text-emerald-200">
        <div className="flex items-center gap-2">
          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
          <span>
            <strong>Vínculo verificado:</strong> <code>{figmaName}</code> mapeado para{" "}
            <code>&lt;{componentName} /&gt;</code>{" "}
            {filePath && <span className="text-emerald-300/75">({filePath})</span>}.
          </span>
        </div>
      </div>
    );
  }

  if (health === "draft_ready") {
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-sky-500/30 bg-sky-500/10 px-5 py-2 text-xs text-sky-200">
        <div className="flex items-center gap-2">
          <Sparkles className="h-4 w-4 shrink-0 text-sky-400" aria-hidden="true" />
          <span>
            <strong>Rascunho pronto:</strong> <code>&lt;{componentName} /&gt;</code> foi encontrado no Design System — clique em{" "}
            <strong>Conectar Componente Figma ⇄ DS</strong> abaixo para salvar este vínculo.
          </span>
        </div>
      </div>
    );
  }

  if (health === "mapped_missing_in_repo" || health === "draft_missing_in_repo") {
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-500/35 bg-amber-500/10 px-5 py-2 text-xs text-amber-100">
        <div className="flex items-center gap-2">
          <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
          <span>
            <strong>Problema encontrado:</strong> o componente{" "}
            <code>&lt;{componentName} /&gt;</code> ({importPath || "sem import"}) não foi encontrado no repositório alvo nem no Storybook conectado.
          </span>
        </div>
        <button
          type="button"
          onClick={onAskDevin}
          className="flex shrink-0 items-center gap-1 rounded-md bg-amber-500/20 px-2.5 py-1 text-[11px] font-semibold text-amber-100 hover:bg-amber-500/30"
        >
          <Bot className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Criar com Devin</span>
        </button>
      </div>
    );
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-500/35 bg-amber-500/10 px-5 py-2 text-xs text-amber-100">
      <div className="flex items-center gap-2">
        <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
        <span>
          <strong>Sem vínculo no Code Connect:</strong> <code>{figmaName || "este componente"}</code> existe no arquivo <code>.fig</code>, mas ainda não está conectado a nenhum componente do seu Design System. Escolha um componente existente à direita ou crie um novo via Devin.
        </span>
      </div>
    </div>
  );
}
