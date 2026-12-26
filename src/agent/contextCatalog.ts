import { CATEGORY_ORDER, categoryForSet } from "../lib/shadcnAssets.ts";
import type { ComponentSetInfo, FigNode, ParsedFigDocument } from "../types/index.ts";

export interface ContextItem {
  kind: "item";
  key: string;
  docId: string;
  node: FigNode;
  path: string;
  name: string;
  origin: string;
  current: boolean;
  category?: string;
  variants?: number;
  detail?: string;
}

interface Group {
  kind: "group";
  category: string;
  key: string;
  docId: string;
  label: string;
  items: ContextItem[];
}

interface FileSection {
  key: string;
  label: string;
  current?: ContextItem;
  groups: Group[];
  initialGroup?: string;
  others: ContextItem[];
}

export type ContextRow = ContextItem | (Group & { expanded: boolean }) | { kind: "file"; key: string; label: string };

const categories = [...CATEGORY_ORDER, { id: "icons", label: "Ícones" }];
const identity = (doc: string, node: string) => JSON.stringify([doc, node]);

export function isLibraryIcon(node: FigNode) {
  return node.nodeType === "SYMBOL" && node.componentKey?.startsWith("shadcn:icon/");
}

function normalize(value: string) {
  return value.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "")
    .replace(/[\s/_-]+/g, " ").trim();
}

export function contextCatalog(
  documents: ParsedFigDocument[],
  sets: ComponentSetInfo[] | undefined,
  docId: string | null,
  frame: FigNode | null,
  selection: FigNode | null,
) {
  const counts = new Map(sets?.map(set => [identity(set.docId, set.setId), set.variants.length]));
  const files: FileSection[] = [];
  const items: ContextItem[] = [];
  const ordered = [...documents].sort((a, b) => Number(b.id === docId) - Number(a.id === docId));
  for (const doc of ordered) {
    const file: FileSection = { key: doc.id, label: doc.name, groups: [], others: [] };
    const buckets = new Map<string, ContextItem[]>();
    for (const page of doc.pages) {
      const names = new Map<string, ContextItem[]>();
      function add(node: FigNode, nested = false) {
        const key = identity(doc.id, node.id);
        const variants = counts.get(key) ?? (node.isComponentSet
          ? node.children.filter(child => child.nodeType === "SYMBOL").length : undefined);
        const category = doc.role !== "design_system" || nested ? undefined
          : isLibraryIcon(node) ? "icons"
          : variants !== undefined ? categoryForSet(node.name) : undefined;
        const path = doc.name + " › " + page.name;
        const item: ContextItem = {
          kind: "item", key, docId: doc.id, node, path, category, variants,
          current: doc.id === docId && node.id === selection?.id,
          name: normalize(node.name),
          origin: normalize(path + " " + (categories.find(c => c.id === category)?.label ?? "")),
          detail: nested ? "Camada" : category ? undefined : page.name,
        };
        items.push(item);
        const sameName = names.get(item.name) ?? [];
        sameName.push(item);
        names.set(item.name, sameName);
        if (item.current) file.current = item;
        else if (category) {
          const bucket = buckets.get(category) ?? [];
          bucket.push(item);
          buckets.set(category, bucket);
        } else file.others.push(item);
      }
      for (const node of page.children) {
        add(node);
        // Only the current inner layer is eligible alongside page roots.
        if (doc.id === docId && node.id === frame?.id && selection && selection.id !== node.id) {
          add(selection, true);
        }
      }
      for (const matches of names.values()) {
        if (matches.length < 2) continue;
        const positions = matches.map(({ node }) => Math.round(node.x) + ", " + Math.round(node.y));
        const overlap = new Set(positions).size !== matches.length;
        matches.forEach((item, i) => {
          item.detail = positions[i] + (overlap ? " · " + item.node.id : "");
          item.path += " · " + item.detail;
        });
      }
    }
    for (const { id, label } of categories) {
      const group = buckets.get(id);
      if (group) file.groups.push({
        kind: "group", key: "group:" + identity(doc.id, id), category: id, docId: doc.id, label, items: group,
      });
    }
    file.initialGroup = file.groups.find(g => g.category === file.current?.category)?.key
      ?? file.groups.find(g => g.category !== "icons")?.key;
    if (file.current || file.groups.length || file.others.length) files.push(file);
  }
  return { files, items };
}

type Catalog = ReturnType<typeof contextCatalog>;

export function browseContext({ files }: Catalog, expanded: Map<string, string | null>): ContextRow[] {
  const rows: ContextRow[] = [];
  for (const file of files) {
    rows.push({ kind: "file", key: "file:" + file.key, label: file.label });
    if (file.current) rows.push(file.current);
    const open = expanded.has(file.key) ? expanded.get(file.key) : file.initialGroup;
    for (const group of file.groups) {
      rows.push({ ...group, expanded: group.key === open });
      if (group.key === open) rows.push(...group.items);
    }
    rows.push(...file.others);
  }
  return rows;
}

export function searchContext({ items }: Catalog, query: string, docId: string | null) {
  const q = normalize(query);
  if (!q) return [];
  const terms = q.split(" ");
  const matches = [];
  for (const item of items) {
    const { name, origin } = item;
    const rank = name === q ? 0 : name.startsWith(q) ? 1
      : terms.every(term => name.includes(term)) ? 2
      : terms.every(term => name.includes(term) || origin.includes(term)) ? 3 : -1;
    if (rank >= 0) matches.push({ item, rank });
  }
  return matches.sort((a, b) => a.rank - b.rank
    || Number(b.item.docId === docId) - Number(a.item.docId === docId)
    || Number(a.item.category === "icons") - Number(b.item.category === "icons"))
    .map(match => match.item);
}
