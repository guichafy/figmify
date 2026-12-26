import { test, expect, origin, readPixels, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });

// Runs in the page. Each cell of 100x100 has one case that the engines must draw alike.
function installCases() {
  const solid = (r, g, b, opacity = 1) => ({ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity, visible: true });
  const gradient = (r, g, b, opacity) => ({ paintType: "GRADIENT_LINEAR", opacity, visible: true, gradientTransform: [1, 0, 0, 0, 1, 0],
    gradientStops: [0, 1].map((position) => ({ position, color: { r, g, b, a: 1 } })) });
  const photo = { paintType: "IMAGE", imageHash: "green", imageScaleMode: "FILL", opacity: 1, visible: true };
  const base = {
    docId: "cases", nodeType: "RECTANGLE", x: 0, y: 0, width: 100, height: 100, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null, fills: [],
  };
  const layer = (id, x, y, fields) => ({ ...base, id, name: id, x, y, ...fields });
  const canvas = Object.assign(document.createElement("canvas"), { width: 8, height: 8 });
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#0f0";
  ctx.fillRect(0, 0, 8, 8);
  const text = { characters: "\u2588\u2588\u2588\u2588", fontFamily: "Inter", fontWeight: 400, fontSize: 60, lineHeight: 60, letterSpacing: 0, textAlign: "LEFT", styledSegments: [] };
  const screen = layer("screen", 0, 0, { nodeType: "FRAME", width: 400, height: 300, fills: [solid(1, 1, 1)], clipsContent: true, children: [
    layer("two colors", 0, 0, { fills: [solid(1, 0, 0), solid(0, 0, 1, 0.5)] }),
    layer("color and gradient", 100, 0, { fills: [solid(0, 0, 1), gradient(0, 1, 0, 0.5)] }),
    layer("photo and color", 200, 0, { fills: [photo, solid(1, 0, 0, 0.5)] }),
    layer("faded group", 300, 0, { nodeType: "FRAME", opacity: 0.5, children: [layer("inside", 0, 0, { fills: [solid(1, 0, 0)] })] }),
    layer("photo below", 0, 100, { fills: [photo] }),
    layer("card above", 0, 100, { width: 50, fills: [solid(1, 0, 0)] }),
    layer("text below", 100, 100, { nodeType: "TEXT", fills: [solid(0, 0, 0)], text }),
    layer("shape above", 100, 100, { fills: [solid(1, 1, 0)] }),
    layer("flipped", 200, 100, { nodeType: "FRAME", mirror: "HORIZONTAL", fills: [solid(0, 0, 1)], children: [
      layer("start", 0, 0, { width: 50, fills: [solid(1, 0, 0)] }),
    ] }),
    layer("ring", 300, 100, { nodeType: "ELLIPSE", fills: [solid(0, 0, 1)], arc: { start: 0, end: Math.PI, innerRadius: 0.5 } }),
    layer("two colors in a text", 0, 200, { nodeType: "TEXT", fills: [solid(1, 0, 0), solid(0, 0, 1, 0.5)], text }),
    layer("gradient in a text", 200, 200, { nodeType: "TEXT", fills: [solid(0, 0, 1), gradient(0, 1, 0, 0.5)], text }),
  ] });
  window.prototypeDocument = {
    id: "cases", name: "Casos.fig", role: "screen", filePath: null, images: { green: canvas.toDataURL() }, components: [], variables: [], variableCollections: [],
    nodeCount: 15, pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", width: 0, height: 0, children: [screen] }],
  };
}

const EXPECTED = {
  "two colors": [50, 50, "128,0,128"],
  "color and gradient": [150, 50, "0,128,128"],
  "photo and color": [250, 50, "128,128,0"],
  "a group with opacity": [350, 50, "255,128,128"],
  "a card above a photo": [25, 150, "255,0,0"],
  "the photo beside the card": [75, 150, "0,255,0"],
  "a shape above a text": [130, 130, "255,255,0"],
  "the end of a mirrored frame": [275, 150, "255,0,0"],
  "the start of a mirrored frame": [225, 150, "0,0,255"],
  "the band of a half ring": [350, 187, "0,0,255"],
  "the hole of a half ring": [350, 160, "255,255,255"],
  "the open side of a half ring": [350, 112, "255,255,255"],
  "two colors in a text": [30, 230, "128,0,128"],
  "a gradient in a text": [230, 230, "0,128,128"],
};
const names = Object.keys(EXPECTED);
const points = names.map((name) => [EXPECTED[name][0] / 400, EXPECTED[name][1] / 300]);
const colors = Object.fromEntries(names.map((name) => [name, EXPECTED[name][2]]));
const read = async (page, base64, type) => {
  const found = await readPixels(page, base64, points, type);
  return Object.fromEntries(names.map((name, i) => [name, found[i]]));
};

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installCases);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
});

test("the Canvas engines and the exports draw paints, arcs and flips alike", async ({ page }) => {
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const clip = await canvas.locator('[data-fig-layer="screen"]').boundingBox();
  const shown = async () => read(page, (await page.screenshot({ clip })).toString("base64"));
  await expect.poll(shown, { message: "DOM" }).toEqual(colors);
  await engine.click();
  await expect(canvas.locator('[data-fig-layer="screen"]')).toHaveCount(0);
  await expect.poll(shown, { message: "Skia" }).toEqual(colors);
  // Without Skia, the second canvas would draw the shapes too.
  const shapesInTextLayer = await canvas.locator("canvas").nth(1).evaluate((element, box) => {
    const area = element.getBoundingClientRect(), scale = element.width / area.width;
    const at = (value, start) => Math.round((value - start) * scale);
    return element.getContext("2d").getImageData(at(box.x + box.width * 0.125, area.x), at(box.y + box.height / 6, area.y), 1, 1).data[3];
  }, clip);
  expect(shapesInTextLayer).toBe(0);

  await button(page, "PNG @2x").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(1);
  expect(await read(page, await page.evaluate(() => window.exportedAssets[0].payload))).toEqual(colors);
  await button(page, "SVG").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(2);
  const svg = await page.evaluate(() => window.exportedAssets[1].payload);
  expect(await read(page, svg.startsWith("<") ? Buffer.from(svg).toString("base64") : svg, "image/svg+xml")).toEqual(colors);
});

const TEXTS = {
  "a paragraph": "Os projetos mais recentes aparecem aqui, com o prazo e as pessoas de cada um.",
  "a hyphen, a slash and a date": "O guarda-chuva bem-vindo custa e/ou 2024-12-26 por entrada-saída",
  "a long word": "Veja anticonstitucionalissimamente e siga",
  "typed breaks and spaces": "Primeira linha\nSegunda   linha com   espaços\n\nQuarta",
  "ideographs": "設計システムの部品を画面に置く、そして見る。",
  "letter spacing": "Letras afastadas ocupam mais espaço na linha",
  "several styles": "Um trecho em negrito no meio da frase comprida",
  "centered": "Texto centralizado em mais de uma linha",
};

function installTexts(texts) {
  const document = window.prototypeDocument;
  const [screen] = document.pages[0].children;
  const [sample] = screen.children.filter((layer) => layer.nodeType === "TEXT");
  screen.children = Object.entries(texts).map(([name, characters], i) => ({
    ...sample, id: name, name, x: (i % 2) * 200 + 10, y: Math.floor(i / 2) * 75, width: 150, height: 75,
    fills: [{ paintType: "SOLID", color: { r: 0, g: 0, b: 0, a: 1 }, opacity: 1, visible: true }],
    text: { ...sample.text, characters, fontSize: 12, lineHeight: 15,
      letterSpacing: name === "letter spacing" ? 1.5 : null, textAlign: name === "centered" ? "CENTER" : "LEFT",
      styledSegments: name === "several styles" ? [{ start: 3, end: 21, fontWeight: 700, fontSize: 14, fontFamily: null, color: null }] : [] },
  }));
}

test("both Canvas engines break the lines of a text at the same points", async ({ page }) => {
  await page.addInitScript(installTexts, TEXTS);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const clip = await canvas.locator('[data-fig-layer="screen"]').boundingBox();
  // First and last inked column of each line, in the pixels of the design.
  const lines = async () => page.evaluate(async ({ base64, names }) => {
    const image = new Image();
    image.src = `data:image/png;base64,${base64}`;
    await image.decode();
    const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
    const ctx = canvas.getContext("2d");
    ctx.drawImage(image, 0, 0);
    const scale = image.width / 400;
    return Object.fromEntries(names.map((name, i) => [name, Array.from({ length: 5 }, (_, row) => {
      const [left, top] = [(i % 2) * 200, Math.floor(i / 2) * 75 + row * 15];
      const area = ctx.getImageData((left + 5) * scale, (top + 1) * scale, 190 * scale, 13 * scale);
      // The edges of the cell belong to the frame of the selection.
      const inked = [];
      for (let at = 0; at < area.data.length; at += 4) if (area.data[at] < 215) inked.push((at / 4) % area.width);
      return inked.length ? [Math.round(Math.min(...inked) / scale), Math.round(Math.max(...inked) / scale)] : null;
    })]));
  }, { base64: (await page.screenshot({ clip })).toString("base64"), names: Object.keys(TEXTS) });
  const dom = await lines();
  await engine.click();
  await expect(canvas.locator('[data-fig-layer="screen"]')).toHaveCount(0);
  await page.waitForTimeout(300);
  const skia = await lines();
  for (const name of Object.keys(TEXTS)) {
    expect(dom[name].filter(Boolean).length, name).toBeGreaterThan(1);
    dom[name].forEach((line, row) => {
      const where = `${name}, line ${row + 1}: DOM ${JSON.stringify(dom[name])} Skia ${JSON.stringify(skia[name])}`;
      expect(!!skia[name][row], where).toBe(!!line);
      if (line) for (const side of [0, 1]) expect(Math.abs(line[side] - skia[name][row][side]), where).toBeLessThanOrEqual(3);
    });
  }
});

test("native lines and substitutions reach both Canvas engines and SVG without remote fonts", async ({ page }) => {
  const external = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.protocol.startsWith("http") && url.origin !== origin) external.push(url.origin);
  });
  await page.addInitScript(installTexts, { native: "Alpha Beta" });
  await page.addInitScript(() => {
    const draw = CanvasRenderingContext2D.prototype.fillText;
    window.nativePaint = [];
    CanvasRenderingContext2D.prototype.fillText = function (text, x, y, ...rest) {
      if (text === "Alpha " || text === "Beta") window.nativePaint.push([text, y, this.font]);
      return draw.call(this, text, x, y, ...rest);
    };
    window.mockTextLayout = (boxes) => ({
      families: boxes.map(({ text }) => ({ family: text.fontFamily, missing: true, resolved: "Inter", bundled: true })),
      layouts: boxes.map(() => [
        { width: 34, runs: [{ start: 0, end: 6, width: 37, rtl: false, style: null }] },
        { width: 28, runs: [{ start: 6, end: 10, width: 28, rtl: false, style: null }] },
      ]),
    });
  });
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  await expect.poll(() => page.evaluate(() => window.nativePaint.length)).toBeGreaterThanOrEqual(2);
  const [first, second] = await page.evaluate(() => window.nativePaint.slice(-2));
  expect(second[1] - first[1]).toBeCloseTo(15);
  expect(first[2]).toContain("Figmify Inter");
  await canvas.getByTitle(/Alternar engine|alternar para DOM/).click();
  const runs = canvas.locator('[data-fig-layer="native"] [data-text-line]');
  await expect(runs).toHaveText(["Alpha", "Beta"]);
  await expect(runs.last()).toHaveCSS("top", "15px");
  await expect(runs.first()).toHaveCSS("width", "37px");
  await button(page, "SVG").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(1);
  const svg = await page.evaluate(() => window.exportedAssets[0].payload);
  const xml = svg.startsWith("<") ? svg : Buffer.from(svg, "base64").toString("utf8");
  expect(xml).toContain("Figmify Inter");
  expect(xml).toMatch(/>Alpha <\/tspan>.*>Beta<\/tspan>/);
  expect(external).toEqual([]);
});
