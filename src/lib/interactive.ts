import type { FigNode, ParsedFigDocument, PrototypeLink } from "../types";

/**
 * Component variants swapped while a prototype plays. Everything here returns copies: the document,
 * its history and the `.fig` never change. The layers of a swapped instance get the ID
 * `<instance>/<layer of the variant>`, so the same variant always produces the same IDs.
 */
export type Components = Pick<ParsedFigDocument, "pages" | "internalSets"> & Partial<Pick<ParsedFigDocument, "variables" | "variableCollections">>;
/** Instance ID -> ID of the variant on screen. */
export type Variants = Readonly<Record<string, string>>;

interface Master {
  node: FigNode;
  set: FigNode | null;
}

const cache = new WeakMap<FigNode[], Map<string, Master>>();

function mastersOf(doc: Components): Map<string, Master> {
  const known = cache.get(doc.pages);
  if (known) return known;
  const masters = new Map<string, Master>();
  const visit = (node: FigNode, parent: FigNode | null) => {
    if (node.nodeType === "SYMBOL") masters.set(node.id, { node, set: parent?.isComponentSet ? parent : null });
    node.children.forEach((child) => visit(child, node));
  };
  [...doc.pages, ...(doc.internalSets ?? [])].forEach((root) => visit(root, null));
  cache.set(doc.pages, masters);
  return masters;
}

/** The layers from the root to `id`, or an empty list. */
export function layerTrail(root: FigNode, id: string): FigNode[] {
  if (root.id === id) return [root];
  for (const child of root.children) {
    const trail = layerTrail(child, id);
    if (trail.length) return [root, ...trail];
  }
  return [];
}

const same = (a: unknown, b: unknown) => a === b || JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** Links without the fields that change when a component link is shown in an instance. */
const linkKeys = (links: PrototypeLink[] = []) =>
  links.map((link) => [link.trigger, link.action, link.destinationId, link.transition, link.durationMs, link.easing, link.timeoutMs]);

/** Figma finds the changes of an instance in another variant by the layer names of the component. */
function matching(from: FigNode, index: number, to: FigNode): number {
  const { name } = from.children[index];
  const occurrence = from.children.slice(0, index).filter((child) => child.name === name).length;
  return to.children.findIndex((child, at) =>
    child.name === name && to.children.slice(0, at).filter((other) => other.name === name).length === occurrence);
}

const LOOK = ["visible", "opacity", "rotation", "blendMode", "cornerRadius", "cornerRadii", "fills", "strokes", "strokeWeight", "effects", "clipsContent", "arc", "mirror"] as const;

/** `next` with what `layer` changed in relation to `base`, its layer in the component. */
function withChanges(layer: FigNode, base: FigNode, next: FigNode): FigNode {
  const out: FigNode = { ...next };
  for (const field of LOOK) if (!same(layer[field], base[field])) Object.assign(out, { [field]: layer[field] });
  if (layer.text && base.text && next.text) {
    const text = { ...next.text };
    for (const key of Object.keys(layer.text) as (keyof typeof text)[]) {
      if (!same(layer.text[key], base.text[key])) Object.assign(text, { [key]: layer.text[key] });
    }
    out.text = text;
  }
  // The difference also covers what the layout moved, such as a label centered in a wider button.
  out.width = Math.max(0, next.width + layer.width - base.width);
  out.height = Math.max(0, next.height + layer.height - base.height);
  if (same(base.vectorPaths, next.vectorPaths)) out.vectorPaths = layer.vectorPaths;
  if (!same(linkKeys(layer.interactions), linkKeys(base.interactions))) out.interactions = layer.interactions;
  return out;
}

function carry(layer: FigNode | null, base: FigNode | null, next: FigNode, hostId: string): FigNode {
  const id = `${hostId}/${next.id}`;
  if (!layer || !base || layer.nodeType !== base.nodeType || layer.nodeType !== next.nodeType) {
    return { ...next, id, children: next.children.map((child) => carry(null, null, child, hostId)) };
  }
  const position = { x: next.x + layer.x - base.x, y: next.y + layer.y - base.y };
  // The person chose another component for this inner instance.
  if (layer.instanceRef?.symbolId !== base.instanceRef?.symbolId) return { ...layer, ...position };
  return { ...withChanges(layer, base, next), ...position, id, name: layer.name, children: carryChildren(layer, base, next, hostId) };
}

function carryChildren(layer: FigNode, base: FigNode, next: FigNode, hostId: string): FigNode[] {
  const sources = new Map<number, number>();
  if (layer.children.length === base.children.length) {
    base.children.forEach((_, index) => sources.set(matching(base, index, next), index));
  }
  return next.children.map((child, at) => {
    const index = sources.get(at);
    return index === undefined ? carry(null, null, child, hostId) : carry(layer.children[index], base.children[index], child, hostId);
  });
}

/** Without Auto Layout in the player, the constraint says which side of the instance stays in place. */
const shift = (constraint: string | undefined, growth: number) =>
  constraint === "CENTER" ? -growth / 2 : constraint === "MAX" ? -growth : 0;

function swapped(host: FigNode, variant: FigNode, current: FigNode | null): FigNode {
  const look = current ? withChanges(host, current, variant) : variant;
  return {
    ...look,
    id: host.id, docId: host.docId, name: host.name, nodeType: "INSTANCE", flowStart: host.flowStart,
    x: host.x + shift(host.constraints?.horizontal, look.width - host.width),
    y: host.y + shift(host.constraints?.vertical, look.height - host.height),
    constraints: host.constraints, layoutPositioning: host.layoutPositioning, isMask: host.isMask,
    liveControl: host.liveControl,
    instanceRef: { ...host.instanceRef!, symbolId: variant.id, componentName: variant.name, componentKey: variant.componentKey ?? host.instanceRef!.componentKey },
    children: current ? carryChildren(host, current, variant, host.id) : variant.children.map((child) => carry(null, null, child, host.id)),
  };
}

/** The screen with the variants of each instance. Layers without a swap are the original objects. */
export function materialize(screen: FigNode, doc: Components, variants: Variants): FigNode {
  if (!Object.keys(variants).length) return screen;
  const masters = mastersOf(doc);
  const visit = (node: FigNode): FigNode => {
    const symbolId = node.instanceRef?.symbolId;
    const chosen = symbolId && variants[node.id] !== symbolId ? masters.get(variants[node.id]) : undefined;
    const shown = chosen ? swapped(node, chosen.node, masters.get(symbolId!)?.node ?? null) : node;
    const children = shown.children.map(visit);
    return children.every((child, index) => child === shown.children[index]) ? shown : { ...shown, children };
  };
  return visit(screen);
}

/** The instance a swap changes: the layer itself or the closest one around it that has the variant. */
export function swapHost(screen: FigNode, layerId: string, destinationId: string, doc: Components): string | null {
  const masters = mastersOf(doc);
  const set = masters.get(destinationId)?.set;
  if (!set) return null;
  return layerTrail(screen, layerId).reverse().find((node) => masters.get(node.instanceRef?.symbolId ?? "")?.set?.id === set.id)?.id ?? null;
}

/** The layer of another variant that corresponds to a layer of the instance on screen. */
export function counterpart(screen: FigNode, hostId: string, layerId: string, destinationId: string, doc: Components): FigNode | null {
  return counterpartTrail(screen, hostId, layerId, destinationId, doc).at(-1) ?? null;
}

function counterpartTrail(screen: FigNode, hostId: string, layerId: string, destinationId: string, doc: Components): FigNode[] {
  const masters = mastersOf(doc);
  const trail = layerTrail(screen, layerId);
  const start = trail.findIndex((node) => node.id === hostId);
  let base = masters.get(trail[start]?.instanceRef?.symbolId ?? "")?.node;
  let next = masters.get(destinationId)?.node;
  if (!base || !next) return [];
  const found = [next];
  for (let at = start; at + 1 < trail.length; at++) {
    const index = trail[at].children.indexOf(trail[at + 1]);
    next = base.children[index] && next.children[matching(base, index, next)];
    if (!next) return [];
    base = base.children[index];
    found.push(next);
  }
  return found;
}

/** ID, in the screen after a swap, of the layer that takes the place of `layerId`. */
export function successor(before: FigNode, after: FigNode, hostId: string, layerId: string, destinationId: string, doc: Components): string | null {
  const trail = counterpartTrail(before, hostId, layerId, destinationId, doc);
  let shown = layerTrail(after, hostId).at(-1);
  for (let at = 0; shown && at + 1 < trail.length; at++) shown = shown.children[trail[at].children.indexOf(trail[at + 1])];
  return trail.length ? shown?.id ?? null : null;
}

const center = (trail: FigNode[]) => {
  const last = trail.at(-1)!;
  return {
    x: trail.reduce((sum, node) => sum + node.x, 0) + last.width / 2,
    y: trail.reduce((sum, node) => sum + node.y, 0) + last.height / 2,
  };
};

/** How far a layer of the instance moves when the instance changes to another variant. */
export function displacement(screen: FigNode, hostId: string, layerId: string, destinationId: string, doc: Components): { x: number; y: number } {
  const next = counterpartTrail(screen, hostId, layerId, destinationId, doc);
  const trail = layerTrail(screen, layerId);
  const inside = trail.slice(trail.findIndex((node) => node.id === hostId) + 1);
  if (next.length < 2 || !inside.length) return { x: 0, y: 0 };
  const [from, to] = [center(inside), center(next.slice(1))];
  return { x: to.x - from.x, y: to.y - from.y };
}

/** Variants a layer can swap to, from the closest component to the outermost one. */
export function variantsFor(doc: Components, layerId: string): FigNode[] {
  const masters = mastersOf(doc);
  const trail = [...doc.pages, ...(doc.internalSets ?? [])].reduce<FigNode[]>(
    (found, root) => (found.length ? found : layerTrail(root, layerId)), []);
  const sets = trail.map((node) => masters.get(node.nodeType === "SYMBOL" ? node.id : node.instanceRef?.symbolId ?? "")?.set);
  const unique = [...new Set(sets.filter((set) => !!set))];
  return unique.reverse().flatMap((set) => set.children.filter((child) => child.nodeType === "SYMBOL"));
}
