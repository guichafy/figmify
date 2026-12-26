import type { ParsedFigDocument } from "../types";

/** Send siblings together so Figma keeps their offsets when positioning the paste. */
export function pageClipboardSelection(doc: Pick<ParsedFigDocument, "id" | "pages">, pageId: string) {
  const page = doc.pages.find(p => p.id === pageId);
  if (!page?.children.length) return null;
  return { docId: doc.id, nodeIds: page.children.map(frame => frame.id) };
}

export function clipboardError(error: unknown) {
  return String(error).replace(/^Invalid input: /, "");
}

/** Display hint only. Both applications use the same Figma scene format. */
export function clipboardSource(payload: string): "Figmify" | "Figma" | null {
  // Escape '<' so static analyzers do not parse '<!--' as an Annex B JS comment.
  const meta = /\x3c!--\(figmeta\)([A-Za-z0-9+/=]{1,8192})\(\/figmeta\)-->/.exec(payload);
  if (!meta) return null;
  try {
    const { fileKey, dataType } = JSON.parse(atob(meta[1]));
    if (dataType !== "scene" || typeof fileKey !== "string") return null;
    if (/^figmify-/.test(fileKey)) return "Figmify";
    return /^[a-zA-Z0-9]{22}$/.test(fileKey) ? "Figma" : null;
  } catch {
    return null;
  }
}

/** Some clipboard bridges only preserve the plain-text copy of the Figma payload. */
export function figmaSelection(data: Pick<DataTransfer, "getData"> | null): string | null {
  if (!data) return null;
  for (const type of ["text/html", "text/plain"]) {
    const value = data.getData(type);
    if (value.includes("<!--(figma)") && value.includes("(/figma)-->")) return value;
  }
  return null;
}

type ImageSource = Pick<ParsedFigDocument, "pages" | "internalSets" | "images">;

/** Paints of the pages and of the components they use, including the hidden ones that a paste may bring. */
function* paintsOf(doc: ImageSource) {
  const nodes = [...doc.pages, ...(doc.internalSets ?? [])];
  while (nodes.length) {
    const node = nodes.pop()!;
    nodes.push(...node.children);
    yield* node.fills;
    yield* node.strokes;
  }
}

/** The same count as `missing` in `image_recovery.rs`: each image that another file can still supply. */
export function missingImageCount(doc: ImageSource): number {
  const hashes = new Set<string>();
  for (const { imageHash } of paintsOf(doc)) if (imageHash && !doc.images[imageHash]) hashes.add(imageHash);
  return hashes.size;
}

/** Images that came without an ID, so no file can be matched to them. */
export function unlinkedImageCount(doc: ImageSource): number {
  let count = 0;
  for (const paint of paintsOf(doc)) if (paint.paintType === "IMAGE" && !paint.imageHash) count++;
  return count;
}

export const hasMissingImages = (doc: ImageSource) => missingImageCount(doc) + unlinkedImageCount(doc) > 0;
