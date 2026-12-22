import assert from "node:assert/strict";
import test from "node:test";
import { afterSwap, back, dragFrom, fire, fireAt, flowsOf, follow, hotspotsOf, newLink, nextScreenX, screenOf, releaseHeld, screensOf, shownScreen, start, startingScreen, targetsOf, timersOf, transitionFrames } from "../src/lib/prototype.ts";

const node = (id, fields = {}) => ({ id, name: id, nodeType: "FRAME", visible: true, x: 0, y: 0, width: 100, height: 200, children: [], ...fields });
const link = (destinationId, fields = {}) => ({ ...newLink(destinationId), id: `link-${destinationId}`, ...fields });
const doc = (...children) => ({ pages: [node("page", { nodeType: "CANVAS", children })] });

test("screens include frames inside sections and leave loose layers out", () => {
  const file = doc(node("a"), node("s", { nodeType: "SECTION", children: [node("b", { children: [node("inner")] })] }), node("t", { nodeType: "TEXT" }));
  assert.deepEqual(screensOf(file).map((s) => s.id), ["a", "b"]);
  assert.equal(screenOf(file, "inner").id, "b");
  assert.equal(screenOf(file, "t"), null);
});

test("a link can only reach the other screens of its page, as in Figma", () => {
  const file = { pages: [
    node("p1", { nodeType: "CANVAS", children: [node("a"), node("b"), node("s", { nodeType: "SECTION", children: [node("c")] })] }),
    node("p2", { nodeType: "CANVAS", children: [node("d")] }),
  ] };
  assert.deepEqual(targetsOf(file, "a").map((s) => s.id), ["b", "c"]);
  assert.deepEqual(targetsOf(file, "c").map((s) => s.id), ["a", "b"]);
  assert.deepEqual(targetsOf(file, "d"), []);
});

test("flows follow the Figma order and playback starts at the flow of the selected screen", () => {
  const file = doc(
    node("a", { flowStart: { name: "Pix", position: "b" } }), node("b"),
    node("c", { flowStart: { name: "Login", position: "a" } }),
  );
  assert.deepEqual(flowsOf(file), [{ screenId: "c", name: "Login" }, { screenId: "a", name: "Pix" }]);
  assert.equal(startingScreen(file, "a"), "a");
  assert.equal(startingScreen(file, "b"), "c");
  assert.equal(startingScreen(doc(node("x"), node("y")), "y"), "y");
  assert.equal(startingScreen(doc(), null), null);
});

test("only playable click links with an existing screen become hotspots", () => {
  const screen = node("a", { children: [
    node("go", { interactions: [link("b")] }),
    node("back", { interactions: [link(null, { action: "BACK" })] }),
    node("gone", { interactions: [link("deleted")] }),
    node("hover", { interactions: [link("b", { trigger: "ON_HOVER" })] }),
    node("overlay", { interactions: [link("b", { action: "OVERLAY" })] }),
    node("hidden", { visible: false, interactions: [link("b")], children: [node("child", { interactions: [link("b")] })] }),
    node("second", { interactions: [link("b", { action: "OVERLAY" }), link("b")] }),
  ] });
  const spots = hotspotsOf(screen, [screen, node("b", { name: "Extrato" })]);
  assert.deepEqual([...spots.keys()], ["go", "back", "second"]);
  assert.equal(spots.get("go").label, "go. Ir para Extrato");
  assert.equal(spots.get("back").label, "back. Voltar");
});

test("walks the six-screen transfer flow and returns with the reversed transition", () => {
  let state = start("login");
  for (const id of ["dashboard", "transferencias", "confirmacao", "concluida", "dashboard", "extrato"]) state = follow(state, link(id));
  assert.equal(state.current, "extrato");
  state = follow(state, link(null, { action: "BACK" }));
  assert.equal(state.current, "dashboard");
  assert.deepEqual([state.motion.from, state.motion.reverse], ["extrato", true]);
  assert.deepEqual(state.history.map((h) => h.screenId), ["login", "dashboard", "transferencias", "confirmacao", "concluida"]);
  // The step changes even when a screen links to itself, so the motion restarts.
  assert.notEqual(follow(state, link("dashboard")).step, state.step);
});

test("going back on the first screen does nothing", () => {
  const state = start("login");
  assert.equal(back(state), state);
});

test("transitions describe both screens, reverse on return and fall back to dissolve", () => {
  const push = transitionFrames(link("b", { transition: "PUSH_FROM_RIGHT", durationMs: 250, easing: "LINEAR" }), false);
  assert.deepEqual(push.enter, [{ transform: "translateX(100%)" }, { transform: "none" }]);
  assert.deepEqual(push.leave, [{ transform: "none" }, { transform: "translateX(-100%)" }]);
  assert.deepEqual([push.duration, push.easing, push.enterOnTop], [250, "linear", true]);
  const returning = transitionFrames(link("b", { transition: "PUSH_FROM_RIGHT" }), true);
  assert.deepEqual(returning.enter, [{ transform: "translateX(-100%)" }, { transform: "none" }]);
  assert.deepEqual(returning.leave, [{ transform: "none" }, { transform: "translateX(100%)" }]);
  const move = transitionFrames(link("b", { transition: "MOVE_FROM_BOTTOM" }), true);
  assert.deepEqual(move.leave, [{ transform: "none" }, { transform: "translateY(100%)" }]);
  assert.equal(move.enterOnTop, false);
  assert.deepEqual(transitionFrames(link("b", { transition: "SMART_ANIMATE" }), false).enter, [{ opacity: 0 }, { opacity: 1 }]);
  assert.equal(transitionFrames(link("b", { transition: "INSTANT_TRANSITION" }), false), null);
  assert.equal(transitionFrames(link("b", { transition: "DISSOLVE", durationMs: 0 }), false), null);
});

test("a new screen is placed after every item of its page", () => {
  const file = doc(node("a", { x: 0, width: 390 }), node("b", { x: 500, width: 390 }));
  assert.equal(nextScreenX(file, "a"), 970);
});

const swap = (trigger, destinationId, fields = {}) => link(destinationId, { trigger, action: "SWAP_STATE", transition: "DISSOLVE", id: `${trigger}-${destinationId}`, ...fields });
const variant = (id, x, interactions, inner = []) => node(id, {
  nodeType: "SYMBOL", interactions, children: [node(`${id}-knob`, { name: "Botão", x, width: 20, height: 20, interactions: inner })],
});
const placed = (id, of) => ({ ...structuredClone(of), id, name: id, nodeType: "INSTANCE", instanceRef: { symbolId: of.id }, children: of.children.map((child) => ({ ...child, id: `${id}-knob` })) });
/** One instance in a screen with a link. `variants` are [id, x of the knob, links, links of the knob]. */
const play = (...variants) => {
  const symbols = variants.map((args) => variant(...args));
  const screen = node("tela", { interactions: [link("b")], children: [placed("i", symbols[0])] });
  const file = doc(screen, node("b"), node("set", { isComponentSet: true, children: symbols }));
  return { file, state: start("tela"), active: (state) => shownScreen(file, state).children[0].instanceRef.symbolId };
};
const PATH = ["tela", "i", "i-knob"];

test("a click swaps the closest variant and a layer without a click lets its parent answer", () => {
  const { file, state, active } = play(["off", 0, [swap("ON_CLICK", "on")], [swap("ON_HOVER", "on")]], ["on", 50, [swap("ON_CLICK", "off")]]);
  const on = fire(state, file, PATH, "ON_CLICK");
  assert.equal(active(on), "on");
  assert.deepEqual([on.current, on.history, on.step], ["tela", [], state.step], "the screen and its history stay");
  assert.equal(active(fire(on, file, ["tela", "i", "i/on-knob"], "ON_CLICK")), "off");
  assert.equal(active(fire(on, file, PATH, "ON_CLICK")), "off", "the pressed layer is gone, its instance is not");
  assert.equal(fire(state, file, ["tela"], "ON_CLICK").current, "b");
  assert.equal(hotspotsOf(shownScreen(file, state), screensOf(file), file).get("i").label, "i. Trocar para on");
});

test("the keyboard focus can follow a layer to the new variant", () => {
  const { file, state } = play(["one", 0, [], [swap("ON_CLICK", "two")]], ["two", 50, [], [swap("ON_CLICK", "one")]]);
  const two = fire(state, file, PATH, "ON_CLICK");
  assert.equal(afterSwap(two, file, "i-knob"), "i/two-knob");
  assert.equal(afterSwap(two, file, "i"), "i");
  assert.equal(afterSwap(two, file, "tela"), null, "it was not replaced");
  assert.equal(afterSwap(fire(two, file, ["tela", "i", "i/two-knob"], "ON_CLICK"), file, "i/two-knob"), "i-knob");
});

test("hover and press go back when they end, unless something else changed the variant", () => {
  const { file, state, active } = play(
    ["off", 0, [swap("ON_HOVER", "over"), swap("ON_PRESS", "down")]],
    ["over", 0, [swap("ON_PRESS", "down"), swap("ON_CLICK", "on")]], ["down", 0, []], ["on", 0, []],
  );
  const over = fireAt(state, file, "i", "ON_HOVER");
  assert.equal(active(over), "over");
  assert.equal(active(releaseHeld(over, file, "ON_HOVER", ["tela", "i"])), "over", "the pointer is still inside");
  assert.equal(active(releaseHeld(over, file, "ON_HOVER", ["tela"])), "off");
  const down = fire(over, file, PATH, "ON_PRESS");
  assert.equal(active(down), "down");
  assert.equal(active(releaseHeld(down, file, "ON_PRESS")), "over");
  const left = releaseHeld(down, file, "ON_HOVER", ["tela"]);
  assert.equal(active(left), "down");
  assert.equal(active(releaseHeld(left, file, "ON_PRESS")), "off", "left while pressed");
  const on = fire(over, file, PATH, "ON_CLICK");
  assert.equal(active(releaseHeld(on, file, "ON_HOVER", ["tela"])), "on");
  assert.equal(active(back(follow(over, link("b")))), "off", "leaving the screen ends the hover");
});

test("a hover or a press on a layer inside the instance also goes back", () => {
  for (const [trigger, begin] of [["ON_HOVER", (s, f) => fireAt(s, f, "i-knob", "ON_HOVER")], ["ON_PRESS", (s, f) => fire(s, f, PATH, "ON_PRESS")]]) {
    const { file, state, active } = play(["off", 0, [], [swap(trigger, "over")]], ["over", 0, []]);
    const over = begin(state, file);
    assert.equal(active(over), "over");
    assert.equal(over.held.length, 1);
    assert.equal(active(releaseHeld(over, file, trigger, ["tela", "i", "i/over-knob"])), "over", "still inside the layer that took its place");
    assert.equal(active(releaseHeld(over, file, trigger, ["tela", "i"])), "off");
    assert.equal(active(back(follow(over, link("b")))), "off");
  }
});

test("entering and leaving with the mouse keep the variant", () => {
  const { file, state, active } = play(["off", 0, [swap("MOUSE_ENTER", "on")]], ["on", 0, [swap("MOUSE_LEAVE", "off")]]);
  const on = fireAt(state, file, "i", "MOUSE_ENTER");
  assert.equal(active(releaseHeld(on, file, "ON_HOVER", ["tela"])), "on");
  assert.equal(active(fireAt(on, file, "i", "MOUSE_LEAVE")), "off");
});

test("a drag picks the variant where the dragged layer moves in the direction of the gesture", () => {
  const { file, state, active } = play(["mid", 50, [], [swap("DRAG", "left"), swap("DRAG", "right")]], ["left", 0, []], ["right", 100, []]);
  assert.equal(active(dragFrom(state, file, PATH, { x: 10, y: 1 })), "right");
  assert.equal(active(dragFrom(state, file, PATH, { x: -10, y: 1 })), "left");
  assert.equal(dragFrom(state, file, ["tela"], { x: 10, y: 0 }), state);
});

test("each interval belongs to a variant and to a visit to the screen", () => {
  const { file, state } = play(["one", 0, [swap("AFTER_TIMEOUT", "two", { timeoutMs: 4000 })]], ["two", 0, [swap("AFTER_TIMEOUT", "one", { timeoutMs: 0 })]]);
  const [first] = timersOf(state, file);
  assert.equal(first.delay, 4000);
  const next = fireAt(state, file, first.layerId, "AFTER_TIMEOUT");
  const [second] = timersOf(next, file);
  assert.ok(second.delay > 0, "two variants without a wait must not freeze the app");
  const third = timersOf(fireAt(next, file, second.layerId, "AFTER_TIMEOUT"), file);
  assert.equal(third.length, 1);
  assert.notEqual(first.key, second.key);
  assert.notEqual(timersOf(back(follow(state, link("b"))), file)[0].key, first.key);
  assert.deepEqual(timersOf(follow(state, link("b")), file), []);
});

test("variants stay when the person returns to a screen, and starting again resets them", () => {
  const { file, state, active } = play(["off", 0, [swap("ON_CLICK", "on")]], ["on", 0, []]);
  const on = fire(state, file, PATH, "ON_CLICK");
  assert.equal(active(back(follow(on, link("b")))), "on");
  assert.equal(active(start("tela")), "off");
});
