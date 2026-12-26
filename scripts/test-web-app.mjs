// Installs, builds and opens an app rendered from src-tauri/templates/web.
// The project name is the folder name. The Rust test that runs this script adds src/catalog.check.tsx.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { access, readdir, readFile, realpath } from "node:fs/promises";
import { createServer } from "node:net";
import { basename, join } from "node:path";
import { stripVTControlCharacters } from "node:util";
import { chromium } from "@playwright/test";

assert(process.argv[4], "Uso: node scripts/test-web-app.mjs <pasta do app> <cor da marca> <cor da página>");
const root = await realpath(process.argv[2]);
const brand = process.argv[3];
const background = process.argv[4];
// An app made from the screens of a design opens a list of pages instead of the examples.
const hasPages = await access(join(root, "src/routes.ts")).then(() => true, () => false);
const env = { ...process.env, NO_COLOR: "1" };
delete env.FORCE_COLOR;
delete env.VITE_API_MODE;
const running = new Set();

// Each command gets its own process group, so npm, its shell and Vite end together.
function start(args, extraEnv) {
  const child = spawn("npm", args, { cwd: root, env: { ...env, ...extraEnv }, detached: true });
  child.log = "";
  for (const stream of [child.stdout, child.stderr]) {
    stream.setEncoding("utf8").on("data", (text) => (child.log += text));
  }
  child.closed = once(child, "close");
  running.add(child);
  return child;
}

function signal(child, name) {
  if (!child.pid) return; // npm never started
  try {
    process.kill(-child.pid, name);
  } catch (error) {
    if (error.code !== "ESRCH") throw error;
  }
}

async function stop(child) {
  signal(child, "SIGTERM");
  const force = setTimeout(() => signal(child, "SIGKILL"), 5_000);
  await child.closed.finally(() => clearTimeout(force));
  running.delete(child);
}

async function run(seconds, ...args) {
  const child = start(args);
  const timer = setTimeout(() => signal(child, "SIGKILL"), seconds * 1_000);
  const [code] = await child.closed.finally(() => {
    clearTimeout(timer);
    running.delete(child);
  });
  assert.equal(code, 0, `npm ${args.join(" ")} falhou ou passou de ${seconds} s:\n${child.log}`);
}

async function devUrl(child) {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline && child.exitCode === null) {
    const url = stripVTControlCharacters(child.log).match(/Local:\s+(http:\/\/\S+)/)?.[1];
    if (url) return new URL(url);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  assert.fail(`npm run dev não informou o endereço:\n${child.log}`);
}

// Occupies Vite's default port. When something else already does, that works too. A connection left
// open, such as one that a browser makes ahead of time, would keep this script from ending.
async function occupy(host) {
  const server = createServer((socket) => socket.destroy()).listen(5173, host);
  try {
    await once(server, "listening");
    return server;
  } catch (error) {
    if (!["EADDRINUSE", "EADDRNOTAVAIL"].includes(error.code)) throw error;
  }
}

// npm can omit binaries of other platforms from a lock, which breaks the install there.
function missingOptional({ packages }) {
  const missing = [];
  for (const [path, entry] of Object.entries(packages)) {
    for (const name of Object.keys(entry.optionalDependencies ?? {})) {
      let base = path;
      while (base && !packages[`${base}/node_modules/${name}`]) {
        base = base.slice(0, Math.max(0, base.lastIndexOf("/node_modules/")));
      }
      if (!base && !packages[`node_modules/${name}`]) missing.push(`${path} -> ${name}`);
    }
  }
  return missing;
}

// The same items as in src/mocks/handlers.ts and api/openapi.yaml.
const items = [
  { id: 1, name: "Cadeira Aurora", description: "Madeira clara, com encosto curvo" },
  { id: 2, name: "Mesa Horizonte", description: "Tampo redondo para quatro pessoas" },
  { id: 3, name: "Estante Brisa", description: "Cinco prateleiras de altura regulável" },
];
const missingExample = (path) => `Sem resposta de exemplo para GET ${path}`;

async function openApp(url) {
  const page = await browser.newPage();
  page.errors = [];
  page.apiRequests = [];
  page.on("console", (message) => message.type() === "error" && page.errors.push(message.text()));
  page.on("pageerror", (error) => page.errors.push(String(error)));
  page.on("request", (request) => {
    const { protocol, origin, pathname } = new URL(request.url());
    if (!protocol.startsWith("http")) return;
    if (origin !== url.origin) page.apiRequests.push(origin + pathname);
    else if (/^\/api(\/|$)/.test(pathname)) page.apiRequests.push(pathname);
  });
  return page;
}

function callApi(page) {
  return page.evaluate(async () => {
    const parse = (status, text) => {
      try {
        return { status, body: JSON.parse(text) };
      } catch {
        return { status, body: text };
      }
    };
    const viaFetch = async (url) => {
      try {
        const response = await fetch(url);
        return parse(response.status, await response.text());
      } catch (error) {
        return { failed: String(error) };
      }
    };
    const viaXhr = (url) =>
      new Promise((resolve) => {
        const xhr = new XMLHttpRequest();
        xhr.onloadend = () => resolve(parse(xhr.status, xhr.responseText));
        xhr.open("GET", url);
        xhr.send();
      });
    return {
      example: await viaFetch("/api/exemplo"),
      xhr: await viaXhr("/api/exemplo"),
      missing: await viaFetch("/api/inexistente"),
      external: await viaFetch("https://api.exemplo.invalid/x"),
      vite: await viaFetch("/src/project.ts"),
    };
  });
}

async function checkMocks(page) {
  await page.getByRole("listitem").nth(2).waitFor().catch((error) => {
    throw new Error(`O app não mostrou os itens. Console: ${page.errors.join("\n")}`, { cause: error });
  });
  const shown = await page.getByRole("listitem").allInnerTexts();
  assert.equal(shown.length, items.length);
  for (const [index, { name, description }] of items.entries()) {
    assert(shown[index].includes(name) && shown[index].includes(description), shown[index]);
  }
  assert.deepEqual(page.errors, []);

  const { vite, ...calls } = await callApi(page);
  assert.deepEqual(calls, {
    example: { status: 200, body: items },
    xhr: { status: 200, body: items },
    missing: { status: 501, body: { error: missingExample("/api/inexistente") } },
    external: { status: 501, body: { error: missingExample("/x") } },
  });
  assert.equal(vite.status, 200);
  assert(vite.body.includes("export const project"), vite.body);
  assert.deepEqual(page.errors, [missingExample("/api/inexistente"), missingExample("/x")]);
  assert.deepEqual(page.apiRequests, []);
}

// Without mocks the same calls reach the network, which also proves that checkMocks would see them.
async function checkRealMode(page) {
  const calls = await callApi(page);
  assert.notDeepEqual(calls.example.body, items);
  assert.notDeepEqual(calls.xhr.body, items);
  assert(calls.external.failed);
  for (const request of ["/api/exemplo", "/api/inexistente", "https://api.exemplo.invalid/x"]) {
    assert(page.apiRequests.includes(request), `${request} não foi à rede: ${page.apiRequests}`);
  }

  let answer;
  await page.route("**/api/exemplo", (route) => answer(route));
  const home = async (reply, text) => {
    answer = reply;
    await page.reload();
    await page.getByText(text, { exact: true }).waitFor();
  };
  await home(() => {}, "Carregando…");
  await home((route) => route.fulfill({ json: [] }), "Nenhum item por enquanto.");
  const failed = "Não foi possível carregar os itens.";
  await home((route) => route.fulfill({ status: 500, json: {} }), failed);
  // Static servers answer unknown addresses with the page itself.
  await home((route) => route.fulfill({ contentType: "text/html", body: "<!doctype html>" }), failed);
  await home((route) => route.fulfill({ json: { items } }), failed);
}

// Opens the app with other contents in src/mocks/handlers.ts, without editing the file.
async function openWithHandlers(url, body) {
  const page = await openApp(url);
  await page.route(/\/src\/mocks\/handlers\.ts(\?|$)/, (route) =>
    route.fulfill({ contentType: "text/javascript", body }),
  );
  await page.goto(url.href);
  await page.getByText("Não foi possível carregar os itens.", { exact: true }).waitFor();
  return page;
}

// A mistake in the mocks must not let calls leave the page.
async function checkBrokenMocks(url) {
  const unloaded = await openWithHandlers(url, 'export const routes = []; throw new Error("quebrou");');
  const { example, xhr, external } = await callApi(unloaded);
  const missing = { status: 501, body: { error: missingExample("/api/exemplo") } };
  assert.deepEqual({ example, xhr }, { example: missing, xhr: missing });
  assert.equal(external.status, 501);
  assert(unloaded.errors.some((error) => error.includes("quebrou")), unloaded.errors.join("\n"));
  assert.deepEqual(unloaded.apiRequests, []);
  await unloaded.close();

  const throwing = await openWithHandlers(
    url,
    'export const routes = [{ method: "GET", path: "/api/exemplo", respond() { throw new Error("quebrou"); } }];',
  );
  assert.equal((await callApi(throwing)).example.status, 500);
  const logged = (error) => error.includes("GET /api/exemplo") && error.includes("quebrou");
  assert(throwing.errors.some(logged), throwing.errors.join("\n"));
  assert.deepEqual(throwing.apiRequests, []);
  await throwing.close();
}

// Every text needs the WCAG contrast of 4.5. Disabled controls only have to be readable.
async function checkContrast(page) {
  const weak = await page.evaluate(() => {
    const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    const rgba = (color) => {
      canvas.clearRect(0, 0, 1, 1);
      canvas.fillStyle = color;
      canvas.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = canvas.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255];
    };
    const over = (top, below) => [0, 1, 2].map((i) => top[i] * top[3] + below[i] * (1 - top[3]));
    const luminance = (color) => {
      const [r, g, b] = color
        .map((value) => value / 255)
        .map((value) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const found = [];
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const element = texts.currentNode.parentElement;
      const text = texts.currentNode.data.trim();
      if (!text || !element.checkVisibility({ opacityProperty: true })) continue;
      let background = [255, 255, 255];
      let opacity = 1;
      const parents = [];
      for (let node = element; node; node = node.parentElement) parents.unshift(node);
      for (const node of parents) {
        const style = getComputedStyle(node);
        background = over(rgba(style.backgroundColor), background);
        opacity *= style.opacity;
      }
      const color = rgba(getComputedStyle(element).color);
      color[3] *= opacity;
      const [high, low] = [over(color, background), background].map(luminance).sort((a, b) => b - a);
      const contrast = (high + 0.05) / (low + 0.05);
      const minimum = element.closest(":disabled") ? 2.5 : 4.5;
      if (contrast < minimum) found.push(`${text}: ${contrast.toFixed(2)}`);
    }
    return found;
  });
  assert.deepEqual(weak, [], "Textos com pouco contraste.");
}

// The page of a new app does not follow the system, even after exporting tokens that do.
async function checkBackground(page) {
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    const colors = await page.evaluate((background) => {
      const element = document.body.appendChild(document.createElement("i"));
      element.style.backgroundColor = background;
      const found = [document.body, element].map((node) => getComputedStyle(node).backgroundColor);
      element.remove();
      return found;
    }, background);
    assert.equal(colors[0], colors[1], `O fundo da página mudou com o sistema em ${colorScheme}.`);
    await checkContrast(page);
  }
}

// Exercise composition and portals in both implementations of the same catalog.
async function checkShadcnControls(page) {
  await page.goto(new URL("?controls", page.url()).href);
  const form = page.locator("form");
  for (const role of ["checkbox", "switch"]) {
    const control = form.getByRole(role);
    await control.click();
    assert.equal(await control.getAttribute("aria-checked"), "true");
  }
  await form.getByRole("tab", { name: "Detalhes" }).click();
  await form.getByText("Mais informações").waitFor();
  const select = form.getByRole("combobox");
  await select.click();
  await page.getByRole("option", { name: "Opção B" }).click();
  await page.getByRole("listbox").waitFor({ state: "hidden" });
  await select.click();
  await page.getByRole("option", { name: "Opção B", selected: true }).waitFor();
  await page.keyboard.press("Escape");
  await form.getByRole("button", { name: "Abrir" }).click();
  const dialog = page.getByRole("dialog", { name: "Título" });
  await dialog.waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "hidden" });
  await form.getByRole("button", { name: "Menu" }).click();
  await page.getByRole("menuitem", { name: "Item" }).click();
  await page.getByRole("menu").waitFor({ state: "hidden" });
  const trigger = form.getByRole("button", { name: "Dica" });
  await trigger.hover();
  const tooltip = page.getByRole("tooltip", { name: "Texto" });
  await tooltip.waitFor();
  const id = await tooltip.getAttribute("id");
  assert(id && (await trigger.getAttribute("aria-describedby")) === id);
}

// Rendering finds what the types do not, such as a component that throws or warns in the console.
async function checkCatalog(url) {
  const page = await openApp(url);
  await page.goto(new URL("/catalog.html", url).href);
  await page.locator("#catalog").waitFor({ state: "attached" });
  await page.waitForTimeout(500); // Effects run after the first paint and can also report errors.
  await checkContrast(page);
  const probe = page.locator("#dark-popover");
  if (await probe.count()) {
    // The browser prefers light here, so `dark:` can only come from the class of the page.
    const { background, underline, expected } = await probe.evaluate((element) => {
      const style = getComputedStyle(element);
      return {
        background: style.backgroundColor,
        underline: style.textDecorationLine,
        expected: element.dataset.dark === "true" ? "underline" : "none",
      };
    });
    assert.notEqual(background, "rgba(0, 0, 0, 0)", "bg-popover não gerou estilo.");
    assert.equal(underline, expected, "dark: não segue a página.");
    await checkShadcnControls(page);
  }
  assert.deepEqual(page.errors, []);
  await page.close();
}

// `names` and addresses of the test in web_app/tests.rs that writes the app.
async function checkPages(page, url) {
  const list = page.getByRole("navigation", { name: "Páginas" });
  const links = await list.getByRole("link").evaluateAll((all) =>
    all.map((link) => [link.querySelector("span").textContent, link.getAttribute("href")]),
  );
  assert.deepEqual(links, [
    ["Sign In", "#/sign-in"], ["Configurações {da} <conta>", "#/configuracoes-da-conta"],
    ["Sign In", "#/sign-in-2"], ["Component Type", "#/component-type"],
  ]);
  for (const [name, href] of links) {
    await page.goto(new URL(href, url).href);
    await page.getByRole("heading", { level: 1, name, exact: true }).waitFor();
    await page.getByText("Falta implementar esta tela").waitFor();
    await checkContrast(page);
    // A link to a part of the page is not another page.
    await page.evaluate(() => { window.location.hash = "parte"; });
    await page.getByRole("heading", { level: 1, name, exact: true }).waitFor();
    await page.getByRole("link", { name: "Ver todas as páginas" }).click();
    await list.waitFor();
  }
  await page.goto(new URL("#/nao-existe", url).href);
  await list.waitFor();
  assert.deepEqual(page.errors, []);
}

async function checkBuild() {
  const files = await readdir(join(root, "dist"), { recursive: true, withFileTypes: true });
  const texts = files
    .filter((file) => file.isFile())
    .map((file) => readFile(join(file.parentPath, file.name), "utf8"));
  const dist = (await Promise.all(texts)).join("\n");
  const home = hasPages ? "Falta implementar esta tela" : "/api/exemplo";
  assert(dist.includes(home), "dist/ não contém o código da página inicial.");
  assert(!dist.includes(items[0].name), "dist/ contém as respostas de exemplo.");
  assert(!dist.includes("Sem resposta de exemplo"), "dist/ contém o código que simula a API.");
}

const manifests = () =>
  Promise.all(["package.json", "package-lock.json"].map((file) => readFile(join(root, file), "utf8")));

for (const name of ["SIGINT", "SIGTERM"]) {
  process.once(name, () => {
    for (const child of running) signal(child, "SIGKILL");
    process.exit(1);
  });
}

let browser;
let ports = [];
try {
  const before = await manifests();
  assert.deepEqual(missingOptional(JSON.parse(before[1])), []);
  await run(300, "ci", "--no-workspaces", "--no-audit", "--no-fund", "--ignore-scripts");
  assert.deepEqual(await manifests(), before, "npm ci alterou package.json ou package-lock.json.");
  await run(120, "run", "build");
  await checkBuild();

  ports = await Promise.all(["127.0.0.1", "::1"].map(occupy));
  const mocked = start(["run", "dev"]);
  const url = await devUrl(mocked);
  assert.notEqual(url.port, "5173");

  browser = await chromium.launch();
  const page = await openApp(url);
  await page.goto(url.href);
  const title = page.getByRole("heading", { level: 1, name: basename(root), exact: true });
  await title.waitFor().catch((error) => {
    throw new Error(`O app não mostrou o nome do projeto. Console: ${page.errors.join("\n")}`, { cause: error });
  });
  // Profile tokens must not change what Tailwind's utilities mean.
  if (JSON.parse(before[0]).devDependencies.tailwindcss) {
    const style = (selector, name) =>
      page.locator(selector).evaluate((node, key) => getComputedStyle(node)[key], name);
    assert.deepEqual(
      { "px-6": await style("main.px-6", "paddingLeft"), "font-bold": await style("h1.font-bold", "fontWeight") },
      { "px-6": "24px", "font-bold": "700" },
    );
  }
  const shown = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--brand").trim());
  assert.equal(shown, brand, "Os estilos perderam a cor da marca.");
  if (hasPages) await checkPages(page, url);
  else await checkMocks(page);
  await checkContrast(page);
  await checkBackground(page);
  await page.close();
  await checkCatalog(url);
  if (!hasPages) {
    await checkBrokenMocks(url);
    // The two servers would share Vite's dependency cache.
    await stop(mocked);

    const realUrl = await devUrl(start(["run", "dev"], { VITE_API_MODE: "real" }));
    const realPage = await openApp(realUrl);
    await realPage.goto(realUrl.href);
    await checkRealMode(realPage);
  }
  if (!hasPages && JSON.parse(before[0]).scripts.shadcn) {
    // The CLI has to understand the app's components.json. A dry run writes nothing.
    await run(120, "run", "shadcn", "--", "add", "@shadcn/login-01", "--dry-run", "--yes");
    assert.deepEqual(await manifests(), before, "A simulação do shadcn alterou o projeto.");
  }
  console.log(`App aberto em ${url.href}, ${hasPages ? "com uma página por tela" : "com e sem respostas de exemplo"}`);
} finally {
  await browser?.close();
  await Promise.all([...running].map(stop));
  for (const server of ports) server?.close();
}
