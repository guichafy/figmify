// Installs, builds and opens an app rendered from src-tauri/templates/web.
// The project name is the folder name.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { readdir, readFile, realpath } from "node:fs/promises";
import { createServer } from "node:net";
import { basename, join } from "node:path";
import { stripVTControlCharacters } from "node:util";
import { chromium } from "@playwright/test";

assert(process.argv[2], "Uso: node scripts/test-web-app.mjs <pasta do app>");
const root = await realpath(process.argv[2]);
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

// Occupies Vite's default port. When something else already does, that works too.
async function occupy(host) {
  const server = createServer().listen(5173, host);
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
}

async function checkBuild() {
  const files = await readdir(join(root, "dist"), { recursive: true, withFileTypes: true });
  const texts = files
    .filter((file) => file.isFile())
    .map((file) => readFile(join(file.parentPath, file.name), "utf8"));
  const dist = (await Promise.all(texts)).join("\n");
  assert(dist.includes("/api/exemplo"), "dist/ não contém o código da página inicial.");
  assert(!dist.includes(items[0].name), "dist/ contém as respostas de exemplo.");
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
  await run(300, "ci", "--no-audit", "--no-fund", "--ignore-scripts");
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
  await checkMocks(page);
  await page.close();
  // The two servers would share Vite's dependency cache.
  await stop(mocked);

  const realUrl = await devUrl(start(["run", "dev"], { VITE_API_MODE: "real" }));
  const realPage = await openApp(realUrl);
  await realPage.goto(realUrl.href);
  await checkRealMode(realPage);
  console.log(`App aberto em ${url.href}, com e sem respostas de exemplo`);
} finally {
  await browser?.close();
  await Promise.all([...running].map(stop));
  for (const server of ports) server?.close();
}
