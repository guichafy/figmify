// Installs, builds and opens an app rendered from src-tauri/templates/web.
// The project name is the folder name.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFile, realpath } from "node:fs/promises";
import { createServer } from "node:net";
import { basename, join } from "node:path";
import { stripVTControlCharacters } from "node:util";
import { chromium } from "@playwright/test";

assert(process.argv[2], "Uso: node scripts/test-web-app.mjs <pasta do app>");
const root = await realpath(process.argv[2]);
const env = { ...process.env, NO_COLOR: "1" };
delete env.FORCE_COLOR;
const running = new Set();

// Each command gets its own process group, so npm, its shell and Vite end together.
function start(...args) {
  const child = spawn("npm", args, { cwd: root, env, detached: true });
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
  const child = start(...args);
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

  ports = await Promise.all(["127.0.0.1", "::1"].map(occupy));
  const url = await devUrl(start("run", "dev"));
  assert.notEqual(url.port, "5173");

  browser = await chromium.launch();
  const page = await browser.newPage();
  const errors = [];
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  page.on("pageerror", (error) => errors.push(String(error)));
  await page.goto(url.href);
  const title = page.getByRole("heading", { level: 1, name: basename(root), exact: true });
  await title.waitFor().catch((error) => {
    throw new Error(`O app não mostrou o nome do projeto. Console: ${errors.join("\n")}`, { cause: error });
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
  assert.deepEqual(errors, []);
  console.log(`App aberto em ${url.href}`);
} finally {
  await browser?.close();
  await Promise.all([...running].map(stop));
  for (const server of ports) server?.close();
}
