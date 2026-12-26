import type { FigNode, TextStyle } from "../types";
import { alternateFonts, measureInBrowser, nativeLayout, resolvedFont, type MeasureText, type TextBox } from "./textLayout.ts";

export interface FontUse {
  family: string;
  /** How many visible texts use it. */
  layers: number;
  /** One of the texts, to show it on the Canvas. */
  layerId: string;
  /** Used only to name any per-script fallbacks once native measurements arrive. */
  sources: TextStyle[];
}

const counted = new WeakMap<FigNode, FontUse[]>();

/** Fonts of the visible texts of a page, the most used first. */
export function fontsOf(page: FigNode): FontUse[] {
  const before = counted.get(page);
  if (before) return before;
  const found = new Map<string, FontUse>();
  const pending = [page];
  while (pending.length) {
    const node = pending.pop()!;
    if (!node.visible) continue;
    pending.push(...node.children);
    if (!node.text) continue;
    const families = [node.text.fontFamily, ...(node.text.styledSegments ?? []).map((part) => part.fontFamily)];
    for (const family of new Set(families)) {
      if (!family) continue;
      const use = found.get(family);
      if (use) {
        use.layers++;
        use.sources.push(node.text);
      } else found.set(family, { family, layers: 1, layerId: node.id, sources: [node.text] });
    }
  }
  const fonts = [...found.values()].sort((a, b) => b.layers - a.layers || a.family.localeCompare(b.family));
  counted.set(page, fonts);
  return fonts;
}

/** Fonts of several pages together. */
export function fontsOfPages(pages: FigNode[]): FontUse[] {
  const found = new Map<string, FontUse>();
  for (const use of pages.flatMap(fontsOf)) {
    const before = found.get(use.family);
    if (!before) found.set(use.family, { ...use, sources: [...use.sources] });
    else {
      before.layers += use.layers;
      for (const source of use.sources) before.sources.push(source);
    }
  }
  return [...found.values()].sort((a, b) => b.layers - a.layers || a.family.localeCompare(b.family));
}

const SAMPLE = "mmmmmmmmmmlliWQ@ção 0123";

/**
 * A font that the browser does not find gives way to the next one of the list, so the sample has the width
 * of the generic font. Two of them, because the font may be as wide as one.
 */
export function isFontInstalled(family: string, measure: MeasureText): boolean {
  const name = `"${family.replace(/["\\]/g, "")}"`;
  return ["monospace", "serif"].some((generic) => measure(SAMPLE, `72px ${name}, ${generic}`) !== measure(SAMPLE, `72px ${generic}`));
}

const missing = new Map<string, boolean>();

/** The native answer supersedes browser probing once the requested family is resolved. */
export function isFontMissing(family: string): boolean {
  const local = resolvedFont(family);
  if (local) return local.missing;
  if (family === "System UI") return false;
  if (!missing.has(family)) missing.set(family, !isFontInstalled(family, measureInBrowser));
  return missing.get(family)!;
}

export function replacementOf(family: string, sources: TextStyle[] = []): string {
  const names = new Set([resolvedFont(family)?.resolved ?? "a fonte do sistema"]);
  for (const text of sources) {
    for (const alternate of alternateFonts(text, family) ?? []) names.add(alternate);
  }
  return [...names].join(" · ");
}

/** Keep the IPC bounded even for a screen with thousands of text layers. */
export function* textBatches(pages: FigNode[]): Generator<TextBox[]> {
  const pending = [...pages].reverse();
  const encoder = new TextEncoder();
  let boxes: TextBox[] = [];
  let bytes = 0;
  while (pending.length) {
    const node = pending.pop()!;
    if (!node.visible) continue;
    for (let i = node.children.length - 1; i >= 0; i--) pending.push(node.children[i]);
    const text = node.text;
    const width = Math.max(2, node.width);
    if (!text || nativeLayout(text, width)) continue;
    const size = encoder.encode(text.characters).length;
    if (size > 1024 * 1024) continue;
    if (boxes.length === 128 || bytes + size > 1024 * 1024) {
      yield boxes;
      boxes = [];
      bytes = 0;
    }
    boxes.push({ text, width });
    bytes += size;
  }
  if (boxes.length) yield boxes;
}
