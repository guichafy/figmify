import { run } from "@tauri-apps/cli";
import { copyFile, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";

const source = "src/assets/vibe-web.svg";
const { bundle } = JSON.parse(await readFile("src-tauri/tauri.conf.json", "utf8"));
const temp = await mkdtemp(join(tmpdir(), "vibe-web-icons-"));

try {
  await run(["icon", source, "--output", temp]);

  // Leave a 10% margin on each side of the tile in the macOS Dock.
  const svg = await readFile(source, "utf8");
  const dock = join(temp, "dock.svg");
  await writeFile(dock, svg.replace('viewBox="0 0 100 100"', 'viewBox="-12.5 -12.5 125 125"'));
  await run(["icon", dock, "--output", join(temp, "macos")]);

  for (const path of bundle.icon) {
    const dir = path.endsWith(".icns") ? join(temp, "macos") : temp;
    await copyFile(join(dir, basename(path)), join("src-tauri", path));
  }
} finally {
  await rm(temp, { recursive: true, force: true });
}
