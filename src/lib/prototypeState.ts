import type { FigNode, Paint, PrototypeLink, RawFigmaVariable, RgbaColor } from "../types";
import type { Components } from "./interactive.ts";

type Scalar = string | number | boolean;
type Kiwi = Record<string, unknown>;
export interface LocalState {
  values: Record<string, Scalar>;
  modes: Record<string, string>;
}

const object = (value: unknown): Kiwi => value && typeof value === "object" && !Array.isArray(value) ? value as Kiwi : {};
const list = (value: unknown): unknown[] => Array.isArray(value) ? value : [];
const finite = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const scalar = (v: unknown): v is Scalar => finite(v) || typeof v === "boolean" || typeof v === "string" && v.length <= 16384;

function id(value: unknown): string | undefined {
  const { sessionID, localID } = object(object(value).guid ?? value);
  if (finite(sessionID) && finite(localID)) return `${sessionID}:${localID}`;
}

export function hasStateActions(link: PrototypeLink): boolean {
  if (!["SET_VARIABLE", "SET_VARIABLE_MODE", "CONDITIONAL", "MULTIPLE"].includes(link.action)) return false;
  const actions = list(object(link.source).actions);
  return actions.length <= 128 && actions.some((action) =>
    ["SET_VARIABLE", "SET_VARIABLE_MODE", "CONDITIONAL"].includes(String(object(action).connectionType)));
}

function colorOf(value: unknown): RgbaColor | undefined {
  if (typeof value !== "string" || !/^#[\da-f]{6}([\da-f]{2})?$/i.test(value)) return;
  const [r, g, b, a = 1] = value.slice(1).match(/../g)!.map((pair) => parseInt(pair, 16) / 255);
  return { r, g, b, a };
}

function matches(variable: RawFigmaVariable, value: Scalar) {
  switch (variable.valueType) {
    case "FLOAT": return finite(value);
    case "STRING": return typeof value === "string";
    case "BOOLEAN": return typeof value === "boolean";
    case "COLOR": return !!colorOf(value);
    default: return false;
  }
}

/** Evaluate Kiwi data only. No code, paths, property access or URL actions from the file. */
function environment(doc: Components, state: LocalState) {
  const variables = new Map<string, RawFigmaVariable>();
  const collections = new Map((doc.variableCollections ?? []).map((c) => [c.id, c]));
  for (const variable of doc.variables ?? []) {
    variables.set(variable.id, variable);
    variables.set(variable.name, variable);
  }

  function read(ref: string | undefined, modes: Record<string, string>, depth = 0): Scalar | undefined {
    if (!ref || depth > 24) return;
    const variable = variables.get(ref);
    if (!variable) return;
    if (Object.hasOwn(state.values, variable.id)) return state.values[variable.id];
    const group = variable.collectionId ?? "";
    const collection = collections.get(group);
    const mode = state.modes[group] ?? modes[group] ?? modes[variable.collectionName] ?? collection?.defaultModeId;
    const name = collection?.modes.find((m) => m.modeId === mode)?.name;
    const raw = (mode && variable.modeValues?.[mode]) ?? (name && variable.modeValues?.[name])
      ?? variable.value;
    const alias = id(object(raw).alias) ?? variable.aliasTarget;
    if (alias) return read(alias, modes, depth + 1);
    return scalar(raw) ? raw : undefined;
  }
  return { variables, collections, read };
}

function calculate(op: unknown, a: Scalar, b?: Scalar): Scalar | undefined {
  if (op === "IS_TRUTHY") return !!a;
  if (op === "NOT" && typeof a === "boolean") return !a;
  if (op === "NEGATE" && finite(a)) return -a;
  if (op === "STRINGIFY") return String(a);
  if (b === undefined) return;
  if (op === "EQUALS") return a === b;
  if (op === "NOT_EQUAL") return a !== b;
  if (op === "AND" && typeof a === "boolean" && typeof b === "boolean") return a && b;
  if (op === "OR" && typeof a === "boolean" && typeof b === "boolean") return a || b;
  if (op === "ADDITION" && typeof a === "string" && typeof b === "string") return a + b;
  if (!finite(a) || !finite(b)) return;
  switch (op) {
    case "ADDITION": return a + b;
    case "SUBTRACTION": return a - b;
    case "MULTIPLY": return a * b;
    case "DIVIDE": return b === 0 ? undefined : a / b;
    case "LESS_THAN": return a < b;
    case "LESS_THAN_OR_EQUAL": return a <= b;
    case "GREATER_THAN": return a > b;
    case "GREATER_THAN_OR_EQUAL": return a >= b;
  }
}

/** One interaction is atomic. An invalid test must never accidentally select Else. */
export function executeActions(doc: Components, link: PrototypeLink, previous?: LocalState, inherited: Record<string, string> = {}) {
  const state = { values: { ...previous?.values }, modes: { ...previous?.modes } };
  const { variables, collections, read } = environment(doc, state);
  let budget = 512;
  let navigation: PrototypeLink | undefined;
  function evaluate(raw: unknown, depth: number): Scalar | undefined {
    if (--budget < 0 || depth > 24) return;
    const data = object(object(raw).value ?? raw);
    if (data.alias) return read(id(data.alias), inherited);
    if (data.colorValue) {
      const { r, g, b, a = 1 } = object(data.colorValue);
      const rgba = [r, g, b, a];
      if (rgba.every(finite) && rgba.every((n) => n >= 0 && n <= 1))
        return "#" + rgba.map((n) => Math.round(n * 255).toString(16).padStart(2, "0")).join("");
      return;
    }
    for (const key of ["boolValue", "floatValue", "textValue"]) if (scalar(data[key])) return data[key];
    const { expressionFunction: op, expressionArguments } = object(data.expressionValue);
    const args = list(expressionArguments);
    if (args.length < 1 || args.length > 3) return;
    const a = evaluate(args[0], depth + 1);
    if (a === undefined) return;
    if (op === "TERNARY") return typeof a === "boolean" ? evaluate(args[a ? 1 : 2], depth + 1) : undefined;
    if (op === "AND" && a === false || op === "OR" && a === true) return a;
    const result = calculate(op, a, args.length === 2 ? evaluate(args[1], depth + 1) : undefined);
    return scalar(result) ? result : undefined;
  }
  function run(items: unknown[], depth: number): boolean {
    if (depth > 16 || items.length > 128) return false;
    for (const raw of items) {
      if (--budget < 0) return false;
      const action = object(raw);
      switch (action.connectionType) {
        case "SET_VARIABLE": {
          const target = id(object(action.targetVariable).id) ?? id(action.targetVariableID);
          const variable = target && variables.get(target);
          const value = evaluate(action.targetVariableData ?? action.targetVariableValue, 0);
          if (!variable || value === undefined || !matches(variable, value)) return false;
          state.values[variable.id] = value;
          break;
        }
        case "SET_VARIABLE_MODE": {
          const group = id(action.targetVariableSetID);
          const mode = id(action.targetVariableModeID);
          if (!group || !mode || !collections.get(group)?.modes.some((item) => item.modeId === mode)) return false;
          state.modes[group] = mode;
          break;
        }
        case "CONDITIONAL": {
          const branches = list(action.conditionalActions);
          if (!branches.length || branches.length > 128) return false;
          for (const [i, rawBranch] of branches.entries()) {
            const branch = object(rawBranch);
            const condition = branch.condition ?? list(action.conditions)[i];
            const test = condition == null && i === branches.length - 1 ? true : evaluate(condition, 0);
            if (typeof test !== "boolean") return false;
            if (!test) continue;
            if (!run(list(branch.actions), depth + 1)) return false;
            break;
          }
          break;
        }
        case "BACK":
          navigation = { ...link, action: "BACK", destinationId: null };
          break;
        case "INTERNAL_NODE": {
          const destinationId = id(action.transitionNodeID);
          const kind = action.navigationType ?? "NAVIGATE";
          if (!destinationId || (kind !== "NAVIGATE" && kind !== "SWAP_STATE")) return false;
          navigation = { ...link, action: kind, destinationId,
            transition: typeof action.transitionType === "string" ? action.transitionType : link.transition,
            durationMs: finite(action.transitionDuration) ? action.transitionDuration * 1000 : link.durationMs };
          break;
        }
        default: return false;
      }
    }
    return true;
  }
  if (!run(list(object(link.source).actions), 0)) return;
  return { state, navigation };
}

export function applyLocalState(root: FigNode, doc: Components, state?: LocalState): FigNode {
  if (!state) return root;
  const { read } = environment(doc, state);
  function visit(node: FigNode, inherited: Record<string, string>): FigNode {
    const modes = { ...inherited, ...node.activeModes };
    const bindings = node.boundVariables ?? {};
    const paint = (field: string) => (p: Paint) => {
      const color = colorOf(read(p.boundVariable ?? bindings[field], modes));
      return color ? { ...p, color } : p;
    };
    const next = { ...node, fills: (node.fills ?? []).map(paint("fill")), strokes: (node.strokes ?? []).map(paint("stroke")),
      children: node.children.map((child) => visit(child, modes)) };
    for (const [field, ref] of Object.entries(bindings)) {
      const value = read(ref, modes);
      if (value === undefined) continue;
      switch (field.toLowerCase()) {
        case "visible": if (typeof value === "boolean") next.visible = value; break;
        case "opacity": if (finite(value)) next.opacity = Math.max(0, Math.min(1, value)); break;
        case "width": if (finite(value)) next.width = Math.max(1, value); break;
        case "height": if (finite(value)) next.height = Math.max(1, value); break;
        case "cornerradius": if (finite(value)) { next.cornerRadii = null; next.cornerRadius = Math.max(0, value); } break;
        case "text_data": case "characters": case "text":
          if (next.text) next.text = { ...next.text, characters: String(value), styledSegments: [] };
          break;
      }
    }
    return next;
  }
  return visit(root, {});
}
