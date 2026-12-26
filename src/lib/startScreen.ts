import type { FigNode, ParsedFigDocument } from "../types";

type StartDocument = Pick<ParsedFigDocument, "id" | "filePath" | "role" | "pages">;

export interface ScreenSelection {
  docId: string | null;
  frameId: string | null;
  nodeId: string | null;
}

/** What published files put around the screens: artwork, credits and instructions. */
const notScreens = /^\W*(cover|capa|thumbnail|thumb|miniatura|license|licen[çc]a|readme|leia-me|intro|introdu[çc][ãa]o|changelog|credits|cr[ée]ditos)(?![\p{L}\p{N}])/iu;

function isScreenSized({ width, height }: FigNode): boolean {
  if (width >= 320 && width <= 480) return height >= 560;
  if (width >= 600 && width < 1024) return height >= 600;
  return width >= 1024 && width <= 1920 && height >= 600;
}

const hasComponents = (node: FigNode): boolean =>
  node.visible && (node.nodeType === "INSTANCE" || node.children.some(hasComponents));

/** The frame a person most likely wants to see first: a real screen instead of the cover of the file. */
export function startFrame(doc: Pick<StartDocument, "pages">): FigNode | null {
  const all = doc.pages.flatMap((page) => page.children);
  const frames = doc.pages
    .filter((page) => !notScreens.test(page.name))
    .flatMap((page) => page.children)
    .filter((frame) => frame.visible && !notScreens.test(frame.name));
  const screens = frames.filter((frame) => frame.nodeType === "FRAME" && isScreenSized(frame));
  return screens.find(hasComponents) ?? screens[0] ?? frames[0] ?? all[0] ?? null;
}

/** `last` is what `lastScreen` returned for this project. */
export function pickInitialSelection(docs: readonly StartDocument[], last: LastScreen | null = null): ScreenSelection {
  const seen = last && docs.find((doc) => doc.filePath === last.file);
  if (seen && seen.pages.some((page) => page.children.some((frame) => frame.id === last.frameId))) {
    return { docId: seen.id, frameId: last.frameId, nodeId: last.frameId };
  }
  // Prefer a Screen document over a DesignSystem document on initial open
  const withContent = docs.filter((doc) => doc.pages.some((page) => page.children.length > 0));
  const doc = withContent.find((item) => item.role === "screen") ?? withContent[0];
  if (!doc) return { docId: docs[0]?.id ?? null, frameId: null, nodeId: null };
  const frameId = startFrame(doc)?.id ?? null;
  return { docId: doc.id, frameId, nodeId: frameId };
}

export interface LastScreen {
  project: string;
  file: string;
  frameId: string;
}

const lastScreensKey = "figmify.last-screens";

function lastScreens(): LastScreen[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(lastScreensKey) ?? "[]");
    return Array.isArray(saved)
      ? saved.filter((item) => [item?.project, item?.file, item?.frameId].every((value) => typeof value === "string"))
      : [];
  } catch {
    return [];
  }
}

export const lastScreen = (project: string | null): LastScreen | null =>
  lastScreens().find((item) => item.project === project) ?? null;

export function rememberScreen(screen: LastScreen) {
  try {
    const others = lastScreens().filter((item) => item.project !== screen.project);
    localStorage.setItem(lastScreensKey, JSON.stringify([screen, ...others].slice(0, 50)));
  } catch {
    // The project opens on its first screen the next time.
  }
}
