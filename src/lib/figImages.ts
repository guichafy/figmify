import type { FigNode } from "../types";

export type FigImages = Record<string, string>;

/** Hashes of the images that a layer and what is inside it draw. */
export function imagesOf(root: FigNode, found = new Set<string>()): Set<string> {
  if (!root.visible) return found;
  for (const paint of [...root.fills, ...root.strokes]) if (paint.visible && paint.imageHash) found.add(paint.imageHash);
  root.children.forEach((child) => imagesOf(child, found));
  return found;
}

const isEmbedded = (url: string) => url.startsWith("data:");

async function embed(url: string): Promise<string> {
  if (isEmbedded(url)) return url;
  const response = await fetch(url);
  if (!response.ok) throw new Error("A imagem não está mais no arquivo aberto.");
  const blob = await response.blob();
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/** The images of `root` with their bytes, for a picture that leaves the window or that is used as a mask. */
export async function embedImages(root: FigNode, images: FigImages = {}): Promise<FigImages> {
  const entries = await Promise.all([...imagesOf(root)].filter((hash) => images[hash]).map(async (hash) =>
    [hash, await embed(images[hash]).catch(() => "")] as const));
  return Object.fromEntries(entries.filter(([, url]) => url));
}

/** The images that already have their bytes, or `null` when some still need `embedImages`. */
export function embeddedImages(root: FigNode, images: FigImages = {}): FigImages | null {
  const used = [...imagesOf(root)].filter((hash) => images[hash]);
  return used.every((hash) => isEmbedded(images[hash])) ? Object.fromEntries(used.map((hash) => [hash, images[hash]])) : null;
}

export interface ImageLayer {
  hash: string;
  id: string;
  name: string;
}

/** Visible layers of a page that use an image which the file does not have. */
export function layersWithoutImage(root: FigNode, images: FigImages, found: ImageLayer[] = []): ImageLayer[] {
  if (!root.visible) return found;
  for (const paint of [...root.fills, ...root.strokes]) {
    if (paint.visible && paint.imageHash && !images[paint.imageHash]) found.push({ hash: paint.imageHash, id: root.id, name: root.name });
  }
  root.children.forEach((child) => layersWithoutImage(child, images, found));
  return found;
}
