import type {
  ComponentSetInfo,
  FigNode,
  ParsedFigDocument,
  VariableCollection,
  VectorPathData,
} from "../types/index.ts";

export interface LibraryAssetItem {
  setId: string;
  setName: string;
  docId: string;
  defaultSymbolId: string;
  componentKey: string | null;
  variantCount: number;
  properties: Record<string, string[]>;
  /** What tells it apart from other sets of the same name. */
  origin: string | null;
  /** Whether it can be shown on the canvas. */
  onPage: boolean;
  /** Instances on the pages of the open files. */
  uses: number;
}

export interface AssetGroup {
  id: string;
  label: string;
  items: LibraryAssetItem[];
}

export interface SwappableSymbolOption {
  id: string;
  docId: string;
  name: string;
  value: string;
  componentKey: string | null;
  width: number;
  height: number;
  vectorPaths: VectorPathData[];
}

export const CATEGORY_ORDER = [
  { id: "actions", label: "Ações" },
  { id: "forms", label: "Formulários" },
  { id: "structure", label: "Estrutura" },
  { id: "feedback", label: "Feedback" },
  { id: "other", label: "Outros" },
] as const;

const ACTIONS_SET = new Set([
  "button",
  "badge",
  "avatar",
  "dropdownmenu",
  "dropdown",
  "toggle",
  "togglegroup",
  "menubar",
  "command",
]);

const FORMS_SET = new Set([
  "input",
  "textarea",
  "label",
  "checkbox",
  "switch",
  "select",
  "slider",
  "radiogroup",
  "radio",
  "form",
  "combobox",
  "inputotp",
  "calendar",
]);

const STRUCTURE_SET = new Set([
  "card",
  "tabs",
  "separator",
  "sidebar",
  "sidebarnavitem",
  "table",
  "accordion",
  "sheet",
  "drawer",
  "breadcrumb",
  "navigationmenu",
  "pagination",
  "scrollarea",
  "collapsible",
  "resizable",
]);

const FEEDBACK_SET = new Set([
  "alert",
  "alertdialog",
  "progress",
  "dialog",
  "tooltip",
  "skeleton",
  "toast",
  "sonner",
  "popover",
  "hovercard",
]);

function normalizeKey(name: string): string {
  const leaf = name.split("/").pop() ?? name;
  return leaf.toLowerCase().replace(/[^a-z0-9]/g, "");
}

export function categoryForSet(setName: string): (typeof CATEGORY_ORDER)[number]["id"] {
  const norm = normalizeKey(setName);
  if (ACTIONS_SET.has(norm)) return "actions";
  if (FORMS_SET.has(norm)) return "forms";
  if (STRUCTURE_SET.has(norm)) return "structure";
  if (FEEDBACK_SET.has(norm)) return "feedback";
  return "other";
}

/** How many instances on the pages use each component set, by `${docId}/${setId}`. */
export function countSetUses(sets: readonly ComponentSetInfo[], documents: readonly ParsedFigDocument[]): Map<string, number> {
  const setOf = new Map<string, string>();
  for (const set of sets) {
    for (const variant of set.variants) setOf.set(`${set.docId}/${variant.symbolId}`, `${set.docId}/${set.setId}`);
  }
  const uses = new Map<string, number>();
  const visit = (node: FigNode, docId: string) => {
    // The instances inside a component are parts of the library, not of a screen.
    if (node.nodeType === "SYMBOL" || node.isComponentSet) return;
    const ref = node.nodeType === "INSTANCE" ? node.instanceRef : null;
    const key = ref?.symbolId ? setOf.get(`${ref.sourceDocId ?? docId}/${ref.symbolId}`) : undefined;
    if (key) uses.set(key, (uses.get(key) ?? 0) + 1);
    node.children.forEach((child) => visit(child, docId));
  };
  for (const doc of documents) doc.pages.forEach((page) => visit(page, doc.id));
  return uses;
}

function groupBy<T>(items: readonly T[], keyOf: (item: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const key = keyOf(item);
    const group = groups.get(key);
    if (group) group.push(item);
    else groups.set(key, [item]);
  }
  return groups;
}

/** Where each set of a repeated name comes from. Sets with a name of their own are not in the result. */
function originsOfRepeated(sets: readonly ComponentSetInfo[], documents: readonly ParsedFigDocument[]): Map<ComponentSetInfo, string> {
  const byName = groupBy(sets, (set) => set.setName.trim().toLowerCase());
  const origins = new Map<ComponentSetInfo, string>();
  for (const same of byName.values()) {
    if (same.length < 2) continue;
    const severalFiles = new Set(same.map((set) => set.docId)).size > 1;
    const place = (set: ComponentSetInfo) => {
      const page = set.page?.trim() || "Biblioteca do arquivo";
      const file = severalFiles && documents.find((doc) => doc.id === set.docId)?.name;
      return file ? `${file} · ${page}` : page;
    };
    for (const [origin, there] of groupBy(same, place)) {
      there.forEach((set, at) => origins.set(set, there.length > 1 ? `${origin} · ${at + 1} de ${there.length}` : origin));
    }
  }
  return origins;
}

export function groupLibraryComponentSets(
  sets: ComponentSetInfo[],
  query: string,
  documents: ParsedFigDocument[] = [],
): AssetGroup[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const uses = countSetUses(sets, documents);
  const origins = originsOfRepeated(sets, documents);
  const buckets = new Map<string, LibraryAssetItem[]>();
  for (const cat of CATEGORY_ORDER) {
    buckets.set(cat.id, []);
  }

  for (const set of sets) {
    const text = `${set.setName} ${set.page ?? ""} ${origins.get(set) ?? ""}`.toLowerCase();
    const matchesQuery = words.every((word) => text.includes(word)) ||
      set.variants.some((v) => words.every((word) => v.componentKey?.toLowerCase().includes(word)));
    if (!matchesQuery) continue;

    const firstVariant = set.variants[0];
    const item: LibraryAssetItem = {
      setId: set.setId,
      setName: set.setName,
      docId: set.docId,
      defaultSymbolId: firstVariant?.symbolId ?? set.setId,
      componentKey: firstVariant?.componentKey ?? null,
      variantCount: Math.max(set.variants.length, 1),
      properties: set.properties ?? {},
      origin: origins.get(set) ?? null,
      onPage: set.page !== undefined,
      uses: uses.get(`${set.docId}/${set.setId}`) ?? 0,
    };
    const catId = categoryForSet(set.setName);
    buckets.get(catId)?.push(item);
  }

  return CATEGORY_ORDER.map((cat) => ({
    id: cat.id,
    label: cat.label,
    // Equal counts keep the order of the file.
    items: (buckets.get(cat.id) ?? []).sort((a, b) => b.uses - a.uses),
  })).filter((g) => g.items.length > 0);
}

function gatherVectorPaths(node: FigNode): VectorPathData[] {
  if (node.vectorPaths && node.vectorPaths.length > 0) {
    return node.vectorPaths;
  }
  const collected: VectorPathData[] = [];
  for (const child of node.children ?? []) {
    collected.push(...gatherVectorPaths(child));
  }
  return collected;
}

export function collectSwappableIcons(
  documents: ParsedFigDocument[],
  preferredKeys?: string[],
  /** Components of the hidden libraries, which the project does not carry. */
  library: FigNode[] = []
): SwappableSymbolOption[] {
  const all: SwappableSymbolOption[] = [];
  const seen = new Set<string>();
  const preferredSet =
    preferredKeys && preferredKeys.length > 0 ? new Set(preferredKeys) : null;

  const visit = (node: FigNode, docId: string) => {
    if (node.nodeType === "SYMBOL") {
      const value = node.componentKey ?? node.id;
      const vectorPaths = gatherVectorPaths(node);
      const isIcon =
        Boolean(node.componentKey?.startsWith("shadcn:icon/")) ||
        vectorPaths.length > 0 ||
        Boolean(preferredSet?.has(value) || preferredSet?.has(node.id));
      if (isIcon && !seen.has(value)) {
        seen.add(value);
        all.push({
          id: node.id,
          docId,
          name: node.name,
          value,
          componentKey: node.componentKey,
          width: node.width || 16,
          height: node.height || 16,
          vectorPaths,
        });
      }
      return;
    }
    for (const child of node.children ?? []) {
      visit(child, docId);
    }
  };

  // First, because the project may know only the name of the same component.
  for (const symbol of library) visit(symbol, symbol.docId);
  for (const doc of documents) {
    for (const page of doc.pages ?? []) {
      visit(page, doc.id);
    }
    for (const set of doc.internalSets ?? []) {
      visit(set, doc.id);
    }
  }

  if (preferredSet) {
    const filtered = all.filter(
      (opt) =>
        preferredSet.has(opt.value) ||
        (opt.componentKey != null && preferredSet.has(opt.componentKey)) ||
        preferredSet.has(opt.id)
    );
    if (filtered.length > 0) {
      const order = new Map(preferredKeys!.map((k, idx) => [k, idx]));
      return filtered.sort(
        (a, b) =>
          (order.get(a.value) ?? order.get(a.id) ?? 9999) -
          (order.get(b.value) ?? order.get(b.id) ?? 9999)
      );
    }
  }

  return all.sort((a, b) => a.name.localeCompare(b.name));
}

export function hasLibraryDocument(documents: ParsedFigDocument[]): boolean {
  return documents.some((doc) => doc.role === "design_system");
}

export function resolveActiveCollectionModeId(
  node: FigNode | null,
  collection: VariableCollection
): string {
  const fromMap = node?.activeModes?.[collection.id];
  if (fromMap && collection.modes.some((m) => m.modeId === fromMap)) {
    return fromMap;
  }
  if (
    node?.activeModeId &&
    collection.modes.some((m) => m.modeId === node.activeModeId)
  ) {
    return node.activeModeId;
  }
  return collection.defaultModeId || collection.modes[0]?.modeId || "";
}
