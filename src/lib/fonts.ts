import type { FigNode } from "../types";
import { measureInBrowser, type MeasureText } from "./textLayout.ts";

export interface FontUse {
  family: string;
  /** How many visible texts use it. */
  layers: number;
  /** One of the texts, to show it on the Canvas. */
  layerId: string;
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
      if (use) use.layers++;
      else found.set(family, { family, layers: 1, layerId: node.id });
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
    found.set(use.family, before ? { ...before, layers: before.layers + use.layers } : use);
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

/** Whether the texts of this font show in the one of the system. The answer stays until the app opens again. */
export function isFontMissing(family: string): boolean {
  if (family === "System UI") return false;
  if (!missing.has(family)) missing.set(family, !isFontInstalled(family, measureInBrowser));
  return missing.get(family)!;
}
