import assert from "node:assert/strict";
import test from "node:test";
import { canPlay, fireAt, hotspotsOf, newLink, shownScreen, start } from "../src/lib/prototype.ts";
import { executeActions } from "../src/lib/prototypeState.ts";

const guid = (localID) => ({ sessionID: 1, localID });
const alias = (id) => ({ value: { alias: { guid: guid(id) } } });
const number = (floatValue) => ({ value: { floatValue } });
const expr = (expressionFunction, ...expressionArguments) => ({
  value: { expressionValue: { expressionFunction, expressionArguments } },
});
const set = (id, value) => ({ connectionType: "SET_VARIABLE", targetVariable: { id: { guid: guid(id) } }, targetVariableData: value });
const increment = set(10, expr("ADDITION", alias(10), number(1)));
const mode = { connectionType: "SET_VARIABLE_MODE", targetVariableSetID: { guid: guid(20) }, targetVariableModeID: guid(22) };
const navigate = (id) => ({ connectionType: "INTERNAL_NODE", transitionNodeID: guid(id), navigationType: "NAVIGATE" });
const conditional = (...conditionalActions) => ({ connectionType: "CONDITIONAL", conditionalActions });
const link = (...actions) => ({
  ...newLink(null), action: actions.length === 1 ? actions[0].connectionType : "MULTIPLE",
  source: { event: { interactionType: "ON_CLICK" }, actions },
});
const node = (id, extra) => ({ id: "1:" + id, name: "N" + id, nodeType: "FRAME", visible: true, children: [], fills: [], strokes: [], ...extra });
const variable = (id, name, valueType, value, modeValues = {}) => ({ id: "1:" + id, name, valueType, value, modeValues, collectionId: "1:20" });
const doc = {
  pages: [node(1, { children: [
    node(2, { children: [
      node(3, { interactions: [link(increment, mode)] }),
      node(4, { nodeType: "TEXT", boundVariables: { TEXT_DATA: "count" }, text: { characters: "0" }, fills: [{ boundVariable: "accent" }] }),
      node(5, { interactions: [link(conditional(
        { condition: expr("LESS_THAN", alias(10), number(1)), actions: [navigate(6)] },
        { condition: expr("EQUALS", alias(10), number(1)), actions: [navigate(7)] },
        { actions: [navigate(8)] },
      ))] }),
    ] }),
    node(6), node(7), node(8),
  ] })],
  variables: [
    variable(10, "count", "FLOAT", 0),
    variable(11, "color", "COLOR", "#000000", { "1:21": "#000000", "1:22": "#00FF00" }),
    variable(12, "accent", "COLOR", { alias: { guid: guid(11) } }),
    variable(13, "enabled", "BOOLEAN", false),
  ],
  variableCollections: [{ id: "1:20", defaultModeId: "1:21", modes: [{ modeId: "1:21" }, { modeId: "1:22" }] }],
};

test("prototype variables, alias bindings and if / else if / else only affect the current playback", () => {
  const before = structuredClone(doc);
  const state = start("1:2");
  const screen = shownScreen(doc, state);
  assert.equal(canPlay(screen, doc), true);
  assert.equal(hotspotsOf(screen, [screen], doc).size, 2);
  const click = (old, id) => fireAt(old, doc, "1:" + id, "ON_CLICK");
  assert.equal(click(state, 5).current, "1:6");
  const once = click(state, 3);
  const counter = shownScreen(doc, once).children[1];
  assert.equal(counter.text.characters, "1");
  assert.deepEqual(counter.fills[0].color, { r: 0, g: 1, b: 0, a: 1 });
  assert.equal(click(once, 5).current, "1:7");
  assert.equal(click(click(once, 3), 5).current, "1:8");
  assert.equal(shownScreen(doc, start("1:2")).children[1].text.characters, "0");
  assert.deepEqual(doc, before);
});

test("legacy Kiwi variable fields, nested expressions and sequential assignments", () => {
  const change = { connectionType: "SET_VARIABLE", targetVariableID: guid(13), targetVariableValue: { boolValue: true } };
  const result = executeActions(doc, link(change, increment, set(10, expr("TERNARY", alias(13),
    expr("MULTIPLY", alias(10), number(5)), number(0)))));
  assert.deepEqual(result.state.values, { "1:10": 5, "1:13": true });
});

test("multiple actions and nested conditions swap a complete variant from the internal library", () => {
  const swap = { ...navigate(32), navigationType: "SWAP_STATE" };
  const variant = (id, child) => node(id, { nodeType: "SYMBOL", children: [node(child)] });
  const variants = node(30, { isComponentSet: true, children: [variant(31, 41), variant(32, 42)] });
  for (const interaction of [
    link(increment, swap),
    link(conditional(
      { condition: alias(13), actions: [navigate(6)] },
      { actions: [increment, conditional({ condition: expr("EQUALS", alias(10), number(1)), actions: [swap] })] },
    )),
  ]) {
    const host = node(33, {
      nodeType: "INSTANCE", instanceRef: { symbolId: "1:31" }, interactions: [interaction], children: [node(41)],
    });
    const project = { ...doc, internalSets: [variants], pages: [node(1, { children: [node(2, { children: [host] })] })] };
    const played = fireAt(start("1:2"), project, host.id, "ON_CLICK");
    const after = shownScreen(project, played).children[0];
    assert.equal(played.local.values["1:10"], 1);
    assert.equal(after.instanceRef.symbolId, "1:32");
    assert.deepEqual(after.children.map((child) => child.name), ["N42"]);
    assert.equal(host.children[0].name, "N41");
  }
});

test("unknown expressions, cycles, invalid targets and over-budget actions fail atomically", () => {
  const cycle = structuredClone(doc);
  cycle.variables[0].value = alias(10).value;
  assert.equal(executeActions(cycle, link(increment)), undefined);
  let deep = number(1);
  for (let i = 0; i < 64; i++) deep = expr("NEGATE", deep);
  for (const bad of [set(10, deep), set(10, expr("DIVIDE", number(1), number(0))),
    set(10, { value: { textValue: "wrong type" } }), set(99, number(1)),
    { ...mode, targetVariableModeID: guid(999) }, { connectionType: "URL" },
    conditional({ condition: expr("UNKNOWN", number(1)), actions: [navigate(6)] }, { actions: [navigate(7)] }),
  ]) assert.equal(executeActions(doc, link(increment, bad)), undefined);
  assert.equal(executeActions(doc, link(...Array(129).fill(increment))), undefined);
});
