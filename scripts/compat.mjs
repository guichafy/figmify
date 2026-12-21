import { spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";

export function compatibilityInputs(env) {
  const figma = join(homedir(), "VibeWeb-Compat-Figma");
  const original = env.VIBE_WEB_FIG ?? join(figma, "Travel Website Landing Page (Community).fig");
  return {
    VIBE_WEB_FIG: original,
    VIBE_WEB_SOURCE_FIG: env.VIBE_WEB_SOURCE_FIG ?? original,
    VIBE_WEB_SELECTION_FIG: env.VIBE_WEB_SELECTION_FIG ?? join(figma, "selecao.fig"),
    VIBE_WEB_CLIPBOARD: env.VIBE_WEB_CLIPBOARD ?? join(figma, "selecao.clipboard.html"),
    VIBE_WEB_REPO: env.VIBE_WEB_REPO ?? join(homedir(), "VibeWeb-Compat-Storybook", "primer-react", "packages", "react"),
    VIBE_WEB_STORYBOOK: env.VIBE_WEB_STORYBOOK ?? "https://primer.github.io/react/storybook",
  };
}

if (import.meta.filename === process.argv[1]) {
  const [suite, ...filters] = process.argv.slice(2);
  const targets = {
    all: ["figma_compat", "storybook"],
    figma: ["figma_compat"],
    storybook: ["storybook"],
  };
  const result = spawnSync("cargo", [
    "test", "--manifest-path", "src-tauri/Cargo.toml", "--locked",
    "--features", "integration-inputs", "--no-fail-fast",
    ...targets[suite].flatMap(target => ["--test", target]),
    // The local Storybook fixture requires its own Playwright server.
    "--", "--ignored", "--skip", "fixture_storybook", ...filters,
  ], {
    stdio: "inherit",
    env: { ...process.env, ...compatibilityInputs(process.env) },
  });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}
