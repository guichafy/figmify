import { test, expect } from "@playwright/test";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { installTauri } from "./tauri.mjs";

const origin = "http://localhost:1420";
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const button = (container, name) => container.getByRole("button", { name, exact: true });
const player = (page) => page.getByRole("dialog", { name: "Reprodução do protótipo" });
async function review(page, view) {
  const dir = process.env.VIBE_WEB_STUDIO_SCREENSHOTS;
  if (dir) await page.screenshot({ path: join(dir, `interactive-${page.viewportSize().width}-${view}.png`), animations: "disabled" });
}

/** Layers being played, without the ones fading out. */
const played = (page, id) => player(page).locator(`[data-playing] [data-fig-layer="${id}"]`);

// Runs in the page. A carousel with three variants, a switch with hover and press, and a second screen.
function installComponents() {
  const solid = (r, g, b) => [{ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity: 1, visible: true }];
  const base = {
    docId: "app", nodeType: "FRAME", x: 0, y: 0, width: 100, height: 100, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    fills: [], strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null, instanceRef: null, isComponentSet: false, interactions: [],
  };
  const swap = (trigger, destinationId, fields) => ({
    id: `${trigger}-${destinationId}`, trigger, action: "SWAP_STATE", destinationId, transition: "DISSOLVE", durationMs: 120, easing: "OUT_CUBIC", ...fields,
  });
  const instance = (id, name, of, fields) => {
    const rename = (child) => ({ ...child, id: `${id}-${child.id}`, children: child.children.map(rename) });
    return { ...structuredClone(of), id, name, nodeType: "INSTANCE", x: 0, y: 0, children: structuredClone(of.children).map(rename),
      instanceRef: { symbolId: of.id, componentName: of.name, overrides: {}, resolution: "local", componentKey: null, sourceDocId: "app" }, ...fields };
  };
  const set = (id, name, y, children) => ({ ...base, id, name, y, width: 1200, height: 300, isComponentSet: true, children });
  const slide = (n, slot) => ({ ...base, id: `v${slot.of}-s${n}`, name: `Slide ${n}`, x: slot.x, width: 100, height: 100, fills: solid(n === 1 ? 1 : 0, n === 2 ? 1 : 0, n === 3 ? 1 : 0),
    interactions: slot.x === 100 ? [swap("DRAG", `v${(slot.of % 3) + 1}`), swap("DRAG", `v${((slot.of + 1) % 3) + 1}`)] : [] });
  // Variant N shows slide N in the middle, the previous on the left and the next on the right.
  const variants = [1, 2, 3].map((n) => ({
    ...base, id: `v${n}`, name: `Slide=${n}`, nodeType: "SYMBOL", x: n * 320, width: 300, height: 140,
    interactions: window.interval ? [swap("AFTER_TIMEOUT", `v${(n % 3) + 1}`, { timeoutMs: window.interval })] : [],
    children: [
      slide(((n + 1) % 3) + 1, { of: n, x: 0 }), slide(n, { of: n, x: 100 }), slide((n % 3) + 1, { of: n, x: 200 }),
      { ...base, id: `v${n}-next`, name: "Avançar", x: 120, y: 110, width: 60, height: 24, fills: solid(0, 0, 0), interactions: [swap("ON_CLICK", `v${(n % 3) + 1}`)] },
    ],
  }));
  const state = (id, name, interactions) => ({ ...base, id, name, nodeType: "SYMBOL", width: 80, height: 40, fills: solid(0.5, 0.5, 0.5), interactions });
  const states = [
    state("off", "Estado=Normal", [swap("ON_HOVER", "over"), swap("ON_PRESS", "down")]),
    state("over", "Estado=Mouse", [swap("ON_PRESS", "down"), swap("ON_CLICK", "on")]),
    state("down", "Estado=Pressionado", []), state("on", "Estado=Ligado", [swap("ON_CLICK", "off")]),
  ];
  // Here the layer that reacts is inside the variant, so the swap replaces the very layer being pressed.
  const inner = (id, name, interactions) => ({ ...state(id, name, []), children: [{ ...base, id: `${id}-knob`, name: "Botão", width: 40, height: 40, fills: solid(0, 0, 0), interactions }] });
  const inners = [
    inner("idle", "Botão=Normal", [swap("ON_PRESS", "pressed"), swap("ON_CLICK", "done")]),
    inner("pressed", "Botão=Pressionado", []), inner("done", "Botão=Feito", []),
  ];
  const carousel = instance("carousel", "Carrossel", variants[0], { x: 50, y: 20 });
  carousel.children[1].fills = solid(1, 1, 0); // the person changed the color of slide 1 in this instance
  const screen = { ...base, id: "home", name: "Início", width: 400, height: 300, fills: solid(1, 1, 1), clipsContent: true, children: [
    carousel, instance("toggle", "Chave", states[0], { x: 50, y: 200 }), instance("inner", "Interno", inners[0], { x: 180, y: 200 }),
    { ...base, id: "exit", name: "Sair", x: 300, y: 200, width: 60, height: 40, fills: solid(0, 0, 0),
      interactions: [{ ...swap("ON_CLICK", "end"), action: "NAVIGATE", transition: "INSTANT_TRANSITION" }] },
  ] };
  window.prototypeDocument = {
    id: "app", name: "App.fig", role: "screen", filePath: null, images: {}, components: [], variables: [], variableCollections: [], nodeCount: 40,
    pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", width: 0, height: 0, children: [
      screen, { ...base, id: "end", name: "Fim", x: 500, width: 400, height: 300, fills: solid(1, 1, 1) },
      set("slides", "Carrossel", 400, variants), set("states", "Chave", 800, states), set("inners", "Interno", 1200, inners),
    ] }],
  };
}

async function open(page, interval) {
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort();
    return route.fulfill({ path: join(dist, url.pathname === "/" ? "index.html" : url.pathname) });
  });
  await page.addInitScript((value) => { window.interval = value; }, interval);
  await page.addInitScript(installTauri);
  await page.addInitScript(installComponents);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  await page.getByRole("tab", { name: "Protótipo" }).click();
}

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

/** Name and color of the slide in the middle. */
const middle = (page) => played(page, "carousel").evaluate((host) => {
  const center = host.getBoundingClientRect().x + host.getBoundingClientRect().width / 2;
  const slide = [...host.querySelectorAll(":scope > [data-fig-layer]")].find((el) => {
    const box = el.getBoundingClientRect();
    return box.height > 60 && box.x < center && box.right > center;
  });
  return getComputedStyle(slide).backgroundColor;
});
const YELLOW = "rgb(255, 255, 0)", GREEN = "rgb(0, 255, 0)", BLUE = "rgb(0, 0, 255)";

test("a carousel advances by click and keyboard, keeps the changes of the instance and never edits the document", async ({ page }) => {
  await open(page);
  await button(page, "Reproduzir").click();
  await expect.poll(() => middle(page)).toBe(YELLOW);
  await button(played(page, "carousel"), "Avançar. Trocar para Slide=2").click();
  await expect.poll(() => middle(page)).toBe(GREEN);
  const next = button(played(page, "carousel"), "Avançar. Trocar para Slide=3");
  await next.focus();
  await page.keyboard.press("Enter");
  await expect.poll(() => middle(page)).toBe(BLUE);
  await expect(button(played(page, "carousel"), "Avançar. Trocar para Slide=1")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => middle(page)).toBe(YELLOW);
  await expect(button(player(page), "Voltar")).toBeDisabled();
  expect(await page.evaluate(() => window.editorRequests)).toEqual([]);
});

test("dragging the slide goes in the direction of the gesture and is not a click", async ({ page }) => {
  await open(page);
  await button(page, "Reproduzir").click();
  await expect.poll(() => middle(page)).toBe(YELLOW);
  const drag = async (distance) => {
    const box = await played(page, "carousel").boundingBox();
    const [x, y] = [box.x + box.width / 2, box.y + box.height * 0.3];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + distance, y + 2, { steps: 5 });
    await page.mouse.up();
  };
  await drag(-40);
  await expect.poll(() => middle(page)).toBe(GREEN);
  await drag(40);
  await expect.poll(() => middle(page)).toBe(YELLOW);
  await drag(5);
  await expect.poll(() => middle(page)).toBe(YELLOW);
});

test("hover and press last as long as the gesture and do not flicker under a still pointer", async ({ page }) => {
  await open(page);
  await button(page, "Reproduzir").click();
  const toggle = played(page, "toggle");
  await expect(toggle).toBeVisible();
  await page.evaluate(() => {
    window.changes = 0;
    new MutationObserver(() => { window.changes += 1; }).observe(document.querySelector("dialog[open]"), { subtree: true, childList: true });
  });
  // The variant is only visible in the label of its click, so the accessible name tells which one is on.
  await toggle.hover();
  await expect(button(player(page), "Chave. Trocar para Estado=Ligado")).toHaveCount(1);
  await expect(player(page).locator("[data-fig-layer='toggle']")).toHaveCount(1); // the fade has ended
  const settled = await page.evaluate(() => window.changes);
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => window.changes)).toBe(settled);
  await page.mouse.down();
  await expect(button(player(page), "Chave. Trocar para Estado=Ligado")).toHaveCount(0);
  await page.mouse.move(5, 300);
  await page.mouse.up();
  await expect(button(player(page), /^Chave/)).toHaveCount(0);
  await toggle.click();
  await expect(button(player(page), "Chave. Trocar para Estado=Normal")).toHaveCount(1);
  await page.mouse.move(5, 300);
  await page.waitForTimeout(200);
  await expect(button(player(page), "Chave. Trocar para Estado=Normal")).toHaveCount(1);
});

test("a press on a layer inside the instance goes back on release and still counts as a click", async ({ page }) => {
  await open(page);
  await button(page, "Reproduzir").click();
  const box = await played(page, "inner").boundingBox();
  const knob = (variant) => played(page, "inner").locator(`[data-fig-layer="inner/${variant}-knob"]`);
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await expect(knob("pressed")).toHaveCount(1);
  await page.mouse.up();
  await expect(knob("done")).toHaveCount(1);
  await button(page, "Reiniciar").click();
  await page.mouse.move(box.x + 11, box.y + 10);
  await page.mouse.down();
  await expect(knob("pressed")).toHaveCount(1);
  // Released outside: the press ends without a click.
  await page.mouse.move(box.x + 11, box.y - 60);
  await page.mouse.up();
  await expect(played(page, "inner").locator('[data-fig-layer="inner-idle-knob"]')).toHaveCount(1);
});

test("the carousel advances by itself, and leaving, restarting or closing stops the old interval", async ({ page }) => {
  await open(page, 700);
  await button(page, "Reproduzir").click();
  await expect.poll(() => middle(page)).toBe(YELLOW);
  for (const color of [GREEN, BLUE, YELLOW]) await expect.poll(() => middle(page), { intervals: [50] }).toBe(color);
  await button(player(page), "Reiniciar").click();
  await page.waitForTimeout(400);
  await button(player(page), "Reiniciar").click();
  await page.waitForTimeout(400); // the first interval would have ended by now
  expect(await middle(page)).toBe(YELLOW);
  await button(player(page), "Sair. Ir para Fim").click();
  await page.waitForTimeout(900);
  await button(player(page), "Voltar").click();
  await expect(played(page, "carousel")).toBeVisible();
  await button(player(page), "Fechar").click();
  await page.waitForTimeout(900);
  expect(await page.evaluate(() => window.editorRequests)).toEqual([]);
});

test("the panel creates a swap, offers only variants of the component and the triggers it accepts", async ({ page }) => {
  await open(page);
  const layers = page.getByRole("complementary").first();
  const patch = () => page.evaluate(() => window.editorRequests.at(-1).ops[0]);
  await layers.getByText("Avançar", { exact: true }).first().click();
  const item = page.getByRole("group", { name: "Ligação 1" });
  const variant = item.getByRole("combobox", { name: "Variante", exact: true });
  await expect(variant.getByRole("option")).toHaveText(["Slide=2", "Slide=3"]);
  await variant.selectOption({ label: "Slide=3" });
  expect((await patch()).patch.interactions[0]).toMatchObject({ action: "SWAP_STATE", destinationId: "v3" });
  await item.getByLabel("Gatilho").selectOption({ label: "Ao passar o mouse" });
  expect((await patch()).patch.interactions[0]).toMatchObject({ trigger: "ON_HOVER", destinationId: "v3" });
  // Figma only changes the screen with triggers that do not go back by themselves.
  await item.getByRole("combobox", { name: "Ação", exact: true }).selectOption({ label: "Voltar" });
  expect((await patch()).patch.interactions[0]).toMatchObject({ trigger: "ON_CLICK", action: "BACK", destinationId: null });
  await expect(item.getByLabel("Gatilho").getByRole("option", { name: "Ao passar o mouse" })).toHaveCount(0);
  await expect(item.getByLabel("Gatilho").getByRole("option", { name: "Após um intervalo" })).toHaveCount(0);

  await layers.getByText("Início", { exact: true }).first().click();
  await button(page, "Adicionar ligação").click();
  await expect(item.getByRole("combobox", { name: "Ação", exact: true }).getByRole("option", { name: "Trocar variante" })).toHaveCount(0);
  await item.getByLabel("Gatilho").selectOption({ label: "Após um intervalo" });
  expect((await patch()).patch.interactions[0]).toMatchObject({ trigger: "AFTER_TIMEOUT", timeoutMs: 800 });
  await item.getByLabel("Intervalo (ms)").fill("2500");
  await item.getByLabel("Intervalo (ms)").press("Enter");
  await expect(item.getByLabel("Intervalo (ms)")).toHaveValue("2500");
  expect((await patch()).patch.interactions[0]).toMatchObject({ trigger: "AFTER_TIMEOUT", timeoutMs: 2500, destinationId: "end" });
  await review(page, "panel");
});

test("drawing over an instance adds the layer to the screen, not to the instance", async ({ page }) => {
  await open(page);
  await page.getByRole("complementary").first().getByText("Início", { exact: true }).first().click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  await canvas.getByTitle(/Alternar engine|alternar para DOM/).click(); // only this engine has an element per layer
  const slide = canvas.locator('[data-fig-layer="carousel-v1-s1"]').first();
  const box = await slide.boundingBox();
  await page.keyboard.press("r");
  await page.mouse.move(box.x + 4, box.y + 4);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 4, box.y + box.height - 4, { steps: 4 });
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.editorRequests.length)).toBe(1);
  const op = await page.evaluate(() => window.editorRequests[0].ops[0]);
  expect([op.op, op.parentId, op.spec.nodeType]).toEqual(["create_node", "home", "RECTANGLE"]);
  // Slide 1 is 100 to the right of the carousel, which is at 50, 20.
  expect(Math.abs(op.spec.x - 154)).toBeLessThan(5);
  expect(Math.abs(op.spec.y - 24)).toBeLessThan(5);
});
