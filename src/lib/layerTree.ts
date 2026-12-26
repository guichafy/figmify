import type { FigNode, ParsedFigDocument } from "../types";

type Documents = readonly Pick<ParsedFigDocument, "id" | "pages">[];

export interface PageRef {
  docId: string;
  pageId: string;
}

/** Layer ids are only unique inside one .fig file. */
export function layerKey(docId: string, nodeId: string): string {
  return `${docId}/${nodeId}`;
}

/** `query` must already be lowercase. */
export function nodeMatchesQuery(node: FigNode, query: string): boolean {
  if (!query) return true;
  if (node.name.toLowerCase().includes(query)) return true;
  if (node.text?.characters.toLowerCase().includes(query)) return true;
  return node.children.some((child) => nodeMatchesQuery(child, query));
}

function pathTo(nodes: readonly FigNode[], nodeId: string): string[] | null {
  for (const node of nodes) {
    if (node.id === nodeId) return [];
    const rest = pathTo(node.children, nodeId);
    if (rest) return [node.id, ...rest];
  }
  return null;
}

export function findLayer(
  documents: Documents,
  docId: string | null,
  nodeId: string | null,
): (PageRef & { ancestorIds: string[] }) | null {
  const doc = documents.find((d) => d.id === docId);
  if (!doc || !nodeId) return null;
  for (const page of doc.pages) {
    const ancestorIds = pathTo(page.children, nodeId);
    if (ancestorIds) return { docId: doc.id, pageId: page.id, ancestorIds };
  }
  return null;
}

/** The page of the item on the canvas, or the closest page that has something to show. */
export function activePage(
  documents: Documents,
  docId: string | null,
  frameId: string | null,
): PageRef | null {
  const found = findLayer(documents, docId, frameId);
  if (found) return { docId: found.docId, pageId: found.pageId };
  const doc = documents.find((d) => d.id === docId) ?? documents[0];
  const page = doc?.pages.find((p) => p.children.length > 0) ?? doc?.pages[0];
  return doc && page ? { docId: doc.id, pageId: page.id } : null;
}

export function searchPages(documents: Documents, query: string): (PageRef & { frames: FigNode[] })[] {
  return documents.flatMap((doc) =>
    doc.pages.flatMap((page) => {
      const frames = page.children.filter((frame) => nodeMatchesQuery(frame, query));
      return frames.length ? [{ docId: doc.id, pageId: page.id, frames }] : [];
    }),
  );
}

export function branchKeys(docId: string, nodes: readonly FigNode[]): string[] {
  return nodes.flatMap((node) =>
    node.children.length ? [layerKey(docId, node.id), ...branchKeys(docId, node.children)] : [],
  );
}
