import type { FigNode, ParsedFigDocument, WorkspaceSnapshot } from "../types";

/** Answers of the backend carry only what changed. `src-tauri/src/workspace/sync.rs` writes them. */
export interface LayersUpdate {
  /** Position of each layer in the previous list, when the list itself changed. */
  from?: (number | null)[];
  changed: [number, { added: FigNode } | { changed: { own?: Omit<FigNode, "children">; children?: LayersUpdate } }][];
}

export interface DocumentUpdate {
  id: string;
  fields: Partial<ParsedFigDocument>;
  imageHashes?: string[];
  pages?: LayersUpdate;
  internalSets?: LayersUpdate;
}

export interface WorkspaceUpdate {
  revision: number;
  /** The revision this update applies to. Without one, it carries the whole project. */
  base: number | null;
  documents: DocumentUpdate[];
  sections: Partial<WorkspaceSnapshot>;
}

export interface Received {
  revision: number;
  workspace: WorkspaceSnapshot;
}

function applyLayers(old: FigNode[], update: LayersUpdate | undefined): FigNode[] {
  if (!update) return old;
  // Layers that did not change stay the same objects, so the interface does not draw them again.
  const next = update.from ? update.from.map((at) => (at === null ? null : old[at])) : [...old];
  for (const [at, change] of update.changed) {
    if ("added" in change) {
      next[at] = change.added;
      continue;
    }
    const before = next[at]!;
    const { own, children } = change.changed;
    next[at] = { ...(own ?? before), children: applyLayers(before.children, children) } as FigNode;
  }
  return next as FigNode[];
}

/** The project after an update, or `null` when an earlier answer was lost. */
export function applyUpdate(
  current: Received | null,
  update: WorkspaceUpdate,
  imageUrl: (docId: string, hash: string) => string,
): Received | null {
  // The answers of two commands can arrive in another order. The project already has this one.
  if (current && update.revision <= current.revision) return current;
  if (update.base !== null && update.base !== current?.revision) return null;
  const previous = update.base === null ? null : current!.workspace;
  const known = new Map(previous?.documents.map((doc) => [doc.id, doc]));
  const documents = update.documents.map(({ id, fields, imageHashes, pages, internalSets }) => {
    const doc = known.get(id);
    if (doc && !Object.keys(fields).length && !imageHashes && !pages && !internalSets) return doc;
    return {
      ...doc, ...fields, id,
      pages: applyLayers(doc?.pages ?? [], pages),
      internalSets: applyLayers(doc?.internalSets ?? [], internalSets),
      images: imageHashes ? Object.fromEntries(imageHashes.map((hash) => [hash, imageUrl(id, hash)])) : doc?.images ?? {},
    } as ParsedFigDocument;
  });
  return { revision: update.revision, workspace: { ...previous, ...update.sections, documents } as WorkspaceSnapshot };
}
