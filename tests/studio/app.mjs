// Serves the built app the way the desktop shell does: with the content security policy from
// tauri.conf.json, so that anything the policy would block fails here first.
import { test as base, expect } from "@playwright/test";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

export const origin = "http://localhost:1420";
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));

function policy() {
  const config = new URL("../../src-tauri/tauri.conf.json", import.meta.url);
  const { csp } = JSON.parse(readFileSync(config, "utf8")).app.security;
  if (!csp) return null;
  // Tauri allows the inline scripts of index.html by their hash when it embeds the page.
  const inline = readFileSync(join(dist, "index.html"), "utf8").matchAll(/<script>([\s\S]*?)<\/script>/g);
  const hashes = [...inline].map(([, code]) => `'sha256-${createHash("sha256").update(code).digest("base64")}'`);
  return csp.replace("script-src", `script-src ${hashes.join(" ")}`);
}

export function serveApp(page) {
  const csp = policy();
  return page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort();
    return route.fulfill({
      path: join(dist, url.pathname === "/" ? "index.html" : url.pathname),
      headers: csp ? { "Content-Security-Policy": csp } : {},
    });
  });
}

export const test = base.extend({
  violations: [async ({ page }, use) => {
    const violations = [];
    page.on("console", (message) => {
      if (message.text().includes("Content Security Policy")) violations.push(message.text());
    });
    await use(violations);
    expect(violations).toEqual([]);
  }, { auto: true }],
});

export { expect };

// Computes the next answer of `command` right away, but only delivers it when the returned
// `release` is called. `held` waits until the interface has asked for it.
export async function holdAnswer(page, command) {
  const gate = await page.evaluateHandle((held) => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    const gate = { asked: false };
    const released = new Promise((resolve) => { gate.release = resolve; });
    tauri.invoke = async (name, ...args) => {
      const answer = invoke(name, ...args);
      if (name !== held || gate.asked) return answer;
      gate.asked = true;
      await answer.catch(() => {});
      await released;
      return answer;
    };
    return gate;
  }, command);
  return {
    held: () => expect.poll(() => gate.evaluate(({ asked }) => asked)).toBe(true),
    // Two frames let every follow-up of the answer reach the screen.
    release: async () => {
      await gate.evaluate(({ release }) => release());
      await twoFrames(page);
    },
  };
}
export const twoFrames = (page) => page.evaluate(async () => {
  for (let i = 0; i < 2; i++) await new Promise((resolve) => requestAnimationFrame(resolve));
});

/** Colors of a picture in base64 at `points`, given as fractions of its size. */
export const readPixels = (page, base64, points, type = "image/png") => page.evaluate(async ({ base64, points, type }) => {
  const image = new Image();
  image.src = `data:${type};base64,${base64}`;
  await image.decode();
  const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
  const ctx = canvas.getContext("2d");
  ctx.drawImage(image, 0, 0);
  return points.map(([x, y]) => [...ctx.getImageData(Math.round(x * image.width), Math.round(y * image.height), 1, 1).data].slice(0, 3)
    .map((value) => (Math.abs(value - 128) <= 2 ? 128 : value)).join(","));
}, { base64, points, type });
