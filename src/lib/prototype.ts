import { applyLocalState, executeActions, hasStateActions, type LocalState } from "./prototypeState.ts";
import { displacement, layerTrail, materialize, successor, swapHost, type Components, type Variants } from "./interactive.ts";
import type { FigNode, ParsedFigDocument, PrototypeLink } from "../types";

type Pages = Pick<ParsedFigDocument, "pages">;

export const NAVIGATE = "NAVIGATE";
export const BACK = "BACK";
export const SWAP = "SWAP_STATE";
/** Triggers that end with the gesture. Figma goes back when the pointer leaves or is released. */
const TEMPORARY = ["ON_HOVER", "ON_PRESS"];
const TRIGGERS = [...TEMPORARY, "ON_CLICK", "MOUSE_ENTER", "MOUSE_LEAVE", "MOUSE_DOWN", "MOUSE_UP", "DRAG", "AFTER_TIMEOUT"];
/** Figma waits 800 ms by default. The minimum keeps variants without a wait from freezing the app. */
export const DEFAULT_WAIT = 800;
const MINIMUM_WAIT = 50;

export function newLink(destinationId: string | null): PrototypeLink {
  return {
    id: "", trigger: "ON_CLICK", action: NAVIGATE, destinationId,
    transition: "INSTANT_TRANSITION", durationMs: 300, easing: "OUT_CUBIC",
  };
}

function framesIn(parent: FigNode): FigNode[] {
  return parent.children.flatMap((node) => {
    if (node.nodeType === "SECTION") return framesIn(node);
    return ["FRAME", "SYMBOL", "INSTANCE"].includes(node.nodeType) ? [node] : [];
  });
}

/** Top-level frames, including the ones organized in sections. Mirrors `prototype::screens`. */
export function screensOf(doc: Pages): FigNode[] {
  return doc.pages.flatMap(framesIn);
}

function contains(node: FigNode, id: string): boolean {
  return node.id === id || node.children.some((child) => contains(child, id));
}

export function screenOf(doc: Pages, nodeId: string): FigNode | null {
  return screensOf(doc).find((screen) => contains(screen, nodeId)) ?? null;
}

/** Figma only connects screens of the same page. */
export function targetsOf(doc: Pages, screenId: string): FigNode[] {
  const page = doc.pages.find((item) => contains(item, screenId));
  return page ? framesIn(page).filter((screen) => screen.id !== screenId) : [];
}

export interface Flow {
  screenId: string;
  name: string;
}

export function flowsOf(doc: Pages): Flow[] {
  return doc.pages.flatMap((page) =>
    framesIn(page)
      .filter((screen) => screen.flowStart)
      .sort((a, b) => {
        const [x, y] = [a.flowStart!.position ?? "", b.flowStart!.position ?? ""];
        return x < y ? -1 : x > y ? 1 : 0;
      })
      .map((screen) => ({ screenId: screen.id, name: screen.flowStart!.name || screen.name }))
  );
}

/** The flow of the selected screen, then the first flow, then the selected screen itself. */
export function startingScreen(doc: Pages, selectedId: string | null): string | null {
  const selected = selectedId ? screenOf(doc, selectedId) : null;
  if (selected?.flowStart) return selected.id;
  return flowsOf(doc)[0]?.screenId ?? selected?.id ?? screensOf(doc)[0]?.id ?? null;
}

/** Links the editor can change and the player can run. The other Figma actions are only preserved. */
export function isEditable(link: PrototypeLink): boolean {
  if (link.action === SWAP) return TRIGGERS.includes(link.trigger);
  return (link.action === NAVIGATE || link.action === BACK) && TRIGGERS.includes(link.trigger) && !TEMPORARY.includes(link.trigger);
}

/** Triggers offered for a link. Figma only starts an interval in a screen or in a variant. */
export function triggersFor(action: string, node: FigNode, isScreen: boolean): string[] {
  return [
    "ON_CLICK", ...(action === SWAP ? TEMPORARY : []), "DRAG",
    ...(isScreen || node.nodeType === "SYMBOL" ? ["AFTER_TIMEOUT"] : []),
  ];
}

export function linkedLayers(node: FigNode): FigNode[] {
  return [...(node.interactions?.length ? [node] : []), ...node.children.flatMap(linkedLayers)];
}

export interface Hotspot {
  label: string;
  link: PrototypeLink;
}

/** A link that can run now, and the instance it changes when it swaps a variant. */
interface Action {
  layerId: string;
  link: PrototypeLink;
  hostId: string | null;
}

function actionsAt(screen: FigNode, node: FigNode, trigger: string, doc: Components): Action[] {
  return (node.interactions ?? []).filter((link) => link.trigger === trigger).flatMap((link): Action[] => {
    const action = { layerId: node.id, link, hostId: null };
    if (link.action === SWAP) {
      const hostId = swapHost(screen, node.id, link.destinationId ?? "", doc);
      return hostId ? [{ ...action, hostId }] : [];
    }
    if (TEMPORARY.includes(trigger)) return [];
    const known = hasStateActions(link) || link.action === BACK || (link.action === NAVIGATE && screensOf(doc).some((item) => item.id === link.destinationId));
    return known ? [action] : [];
  });
}

function visibleLayers(node: FigNode): FigNode[] {
  return node.visible ? [node, ...node.children.flatMap(visibleLayers)] : [];
}

export function hotspotsOf(screen: FigNode, screens: FigNode[], doc: Components = { pages: [{ ...screen, children: screens }] }): Map<string, Hotspot> {
  const spots = new Map<string, Hotspot>();
  for (const node of visibleLayers(screen)) {
    const action = node.interactions?.length && actionsAt(screen, node, "ON_CLICK", doc)[0];
    if (!action) continue;
    const { link } = action;
    const target = hasStateActions(link) ? "Executar ação do protótipo" : link.action === BACK ? "Voltar"
      : link.action === SWAP ? `Trocar para ${nameOf(doc, link.destinationId!)}`
        : `Ir para ${screens.find((item) => item.id === link.destinationId)!.name}`;
    spots.set(node.id, { link, label: `${node.name}. ${target}` });
  }
  return spots;
}

function nameOf(doc: Components, id: string): string {
  const roots = [...doc.pages, ...(doc.internalSets ?? [])];
  return roots.reduce((name, root) => name || (layerTrail(root, id).at(-1)?.name ?? ""), "");
}

/** Whether the player can run any link of the screen. */
export function canPlay(screen: FigNode, doc: Components): boolean {
  return visibleLayers(screen).some((node) =>
    !!node.interactions?.length && TRIGGERS.some((trigger) => actionsAt(screen, node, trigger, doc).length > 0));
}

export interface Motion {
  from: string;
  link: PrototypeLink;
  reverse: boolean;
}

/** A variant shown while the pointer is over a layer or pressing it. */
interface Held {
  layerId: string;
  link: PrototypeLink;
  hostId: string;
  from: string | undefined;
  to: string;
}

/** Playback lives only in memory. Reproducing a prototype never edits the document. */
export interface Playback {
  local?: LocalState;
  current: string;
  history: { screenId: string; link: PrototypeLink }[];
  motion: Motion | null;
  /** Changes on every navigation, even when a screen links to itself. */
  step: number;
  variants: Variants;
  held: Held[];
  /** The variants on screen before the last swap, which fade out over the new ones. */
  fade: { variants: Variants; link: PrototypeLink; hostId: string } | null;
  /** Changes on every swap. */
  swaps: number;
}

export function start(screenId: string): Playback {
  return { current: screenId, history: [], motion: null, step: 0, variants: {}, held: [], fade: null, swaps: 0 };
}

/** Another screen comes in. The variants held by the pointer go back before the screen leaves. */
function leave(state: Playback): Playback {
  const variants = { ...state.variants };
  for (const held of [...state.held].reverse()) if (variants[held.hostId] === held.to) restore(variants, held);
  return { ...state, variants, held: [], fade: null };
}

function restore(variants: Record<string, string>, held: Held) {
  if (held.from === undefined) delete variants[held.hostId];
  else variants[held.hostId] = held.from;
}

export function back(state: Playback): Playback {
  const previous = state.history.at(-1);
  if (!previous) return state;
  return {
    ...leave(state),
    current: previous.screenId,
    history: state.history.slice(0, -1),
    motion: { from: state.current, link: previous.link, reverse: true },
    step: state.step + 1,
  };
}

export function follow(state: Playback, link: PrototypeLink): Playback {
  if (link.action === BACK) return back(state);
  if (!link.destinationId) return state;
  return {
    ...leave(state),
    current: link.destinationId,
    history: [...state.history, { screenId: state.current, link }],
    motion: { from: state.current, link, reverse: false },
    step: state.step + 1,
  };
}

/** The current screen with the variants chosen so far. */
export function shownScreen(doc: Components, state: Playback): FigNode | null {
  const screen = screensOf(doc).find((item) => item.id === state.current);
  return screen ? applyLocalState(materialize(screen, doc, state.variants), doc, state.local) : null;
}

function show(state: Playback, doc: Components, before: FigNode, variants: Record<string, string>, held: Held[], hostId: string, link: PrototypeLink): Playback {
  const after = materialize(screensOf(doc).find((item) => item.id === state.current)!, doc, variants);
  // The layers inside the replaced variant are gone, and with them the variants of its instances.
  const left = new Set(layerIds(after));
  const gone = new Set(layerIds(before).filter((id) => !left.has(id)));
  const variant = layerTrail(after, hostId).at(-1)!.instanceRef!.symbolId!;
  // The swap may replace the very layer under the pointer. The gesture then belongs to the one in its place.
  const inPlace = (item: Held): Held => (gone.has(item.layerId)
    ? { ...item, layerId: successor(before, after, hostId, item.layerId, variant, doc) ?? item.hostId } : item);
  return {
    ...state,
    variants: Object.fromEntries(Object.entries(variants).filter(([id]) => !gone.has(id))),
    held: held.filter((item) => !gone.has(item.hostId)).map(inPlace),
    fade: { variants: state.variants, link, hostId }, swaps: state.swaps + 1,
  };
}

function layerIds(node: FigNode): string[] {
  return [node.id, ...node.children.flatMap(layerIds)];
}

function run(state: Playback, doc: Components, screen: FigNode, { layerId, link, hostId }: Action): Playback {
  if (hasStateActions(link)) {
    const modes = Object.assign({}, ...layerTrail(screen, layerId).map((node) => node.activeModes));
    const result = executeActions(doc, link, state.local, modes);
    if (!result) return state;
    const next = { ...state, local: result.state };
    const nav = result.navigation;
    if (!nav) return next;
    if (nav.action === SWAP) {
      const host = swapHost(screen, layerId, nav.destinationId!, doc);
      return host ? run(next, doc, screen, { layerId, link: nav, hostId: host }) : next;
    }
    if (nav.action === NAVIGATE && !screensOf(doc).some((s) => s.id === nav.destinationId)) return next;
    return follow(next, nav);
  }
  if (!hostId) return follow(state, link);
  const to = link.destinationId!;
  if (layerTrail(screen, hostId).at(-1)!.instanceRef?.symbolId === to) return state;
  const held = TEMPORARY.includes(link.trigger)
    ? [...state.held, { layerId, link, hostId, from: state.variants[hostId], to }] : state.held;
  return show(state, doc, screen, { ...state.variants, [hostId]: to }, held, hostId, link);
}

/** After a swap, the layer that took the place of a replaced one, so that the keyboard focus can follow it. */
export function afterSwap(state: Playback, doc: Components, layerId: string): string | null {
  if (!state.fade) return null;
  const { variants, hostId } = state.fade;
  const before = shownScreen(doc, { ...state, variants });
  const after = shownScreen(doc, state);
  const variant = after && layerTrail(after, hostId).at(-1)?.instanceRef?.symbolId;
  return before && variant ? successor(before, after, hostId, layerId, variant, doc) : null;
}

/** Runs the link of one layer. Hover and intervals do not reach the layers around it. */
export function fireAt(state: Playback, doc: Components, layerId: string, trigger: string): Playback {
  const screen = shownScreen(doc, state);
  const node = screen && layerTrail(screen, layerId).at(-1);
  const action = node && actionsAt(screen, node, trigger, doc)[0];
  return action ? run(state, doc, screen, action) : state;
}

/** Actions of the closest layer to the pointer that has the trigger. `path` goes from the screen to the layer. */
function closest(screen: FigNode, doc: Components, path: string[], trigger: string): Action[] {
  for (const id of [...path].reverse()) {
    const node = layerTrail(screen, id).at(-1);
    const actions = node ? actionsAt(screen, node, trigger, doc) : [];
    if (actions.length) return actions;
  }
  return [];
}

export function fire(state: Playback, doc: Components, path: string[], trigger: string): Playback {
  const screen = shownScreen(doc, state);
  const [action] = screen ? closest(screen, doc, path, trigger) : [];
  return action ? run(state, doc, screen!, action) : state;
}

/**
 * Figma saves no direction in a drag. With more than one destination, the gesture picks the variant
 * where the dragged layer moves the most in its direction.
 */
export function dragFrom(state: Playback, doc: Components, path: string[], gesture: { x: number; y: number }): Playback {
  const screen = shownScreen(doc, state);
  const actions = screen ? closest(screen, doc, path, "DRAG") : [];
  if (!screen || !actions.length) return state;
  const progress = ({ hostId, layerId, link }: Action) => {
    if (!hostId) return 0;
    const move = displacement(screen, hostId, layerId, link.destinationId!, doc);
    return move.x * gesture.x + move.y * gesture.y;
  };
  return run(state, doc, screen, actions.reduce((best, action) => (progress(action) > progress(best) ? action : best)));
}

/** Ends the hover or the press of the layers that are not in `path` anymore. */
export function releaseHeld(state: Playback, doc: Components, trigger: string, path: string[] = []): Playback {
  return state.held.filter((item) => item.link.trigger === trigger && !path.includes(item.layerId)).reduce((current, ended) => {
    const rest = current.held.filter((item) => item !== ended);
    const screen = shownScreen(doc, current);
    if (current.variants[ended.hostId] !== ended.to || !screen) {
      // Another gesture started over this one. It goes back to what was there before both.
      return { ...current, held: rest.map((item) =>
        (item.hostId === ended.hostId && item.from === ended.to ? { ...item, from: ended.from } : item)) };
    }
    const variants = { ...current.variants };
    restore(variants, ended);
    return show(current, doc, screen, variants, rest, ended.hostId, ended.link);
  }, state);
}

export interface Timer {
  /** The same while the variant and the visit to the screen are the same. */
  key: string;
  layerId: string;
  delay: number;
}

export function timersOf(state: Playback, doc: Components): Timer[] {
  const screen = shownScreen(doc, state);
  if (!screen) return [];
  return visibleLayers(screen).flatMap((node) => {
    const [action] = node.interactions?.length ? actionsAt(screen, node, "AFTER_TIMEOUT", doc) : [];
    if (!action) return [];
    const variant = action.hostId && layerTrail(screen, action.hostId).at(-1)!.instanceRef!.symbolId;
    return [{
      key: [state.step, node.id, action.link.id, variant].join("|"), layerId: node.id,
      delay: Math.max(action.link.timeoutMs ?? DEFAULT_WAIT, MINIMUM_WAIT),
    }];
  });
}

const EASINGS: Record<string, string> = {
  LINEAR: "linear",
  IN_CUBIC: "ease-in",
  OUT_CUBIC: "ease-out",
  INOUT_CUBIC: "ease-in-out",
};

export interface TransitionFrames {
  enter: Keyframe[];
  leave: Keyframe[];
  duration: number;
  easing: string;
  /** Going back, the screen that came over the other one has to leave above it. */
  enterOnTop: boolean;
}

export function transitionFrames(link: PrototypeLink, reverse: boolean): TransitionFrames | null {
  if (link.transition === "INSTANT_TRANSITION" || link.durationMs <= 0) return null;
  const base = { duration: link.durationMs, easing: EASINGS[link.easing] ?? "ease-out", enterOnTop: !reverse };
  const [, kind, side] = /^(MOVE|SLIDE|PUSH)_FROM_(LEFT|RIGHT|TOP|BOTTOM)$/.exec(link.transition) ?? [];
  // Transitions of the next phases, such as Smart Animate, still show the change of screen.
  if (!kind) {
    return { ...base, enterOnTop: true, enter: [{ opacity: 0 }, { opacity: 1 }], leave: [{ opacity: 1 }, { opacity: 1 }] };
  }
  const axis = side === "LEFT" || side === "RIGHT" ? "X" : "Y";
  const sign = side === "LEFT" || side === "TOP" ? -1 : 1;
  const at = (percent: number) => ({ transform: percent ? `translate${axis}(${percent}%)` : "none" });
  const over = [at(sign * 100), at(0)];
  const under = [at(0), at(kind === "PUSH" ? sign * -100 : kind === "SLIDE" ? sign * -30 : 0)];
  return reverse
    ? { ...base, enter: under.reverse(), leave: over.reverse() }
    : { ...base, enter: over, leave: under };
}

const SCREEN_GAP = 80;

/** The page or section that holds a screen. */
export function screenParent(doc: Pages, screenId: string): FigNode | null {
  const find = (node: FigNode): FigNode | null =>
    node.children.some((child) => child.id === screenId)
      ? node
      : node.children.reduce<FigNode | null>((hit, child) => hit ?? find(child), null);
  return doc.pages.reduce<FigNode | null>((hit, page) => hit ?? find(page), null);
}

export function nextScreenX(doc: Pages, screenId: string): number {
  const siblings = screenParent(doc, screenId)?.children ?? [];
  return Math.max(...siblings.map((item) => item.x + item.width), 0) + SCREEN_GAP;
}
