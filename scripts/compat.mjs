import { spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";

export function compatibilityInputs(env) {
  const figma = join(homedir(), "Figmify-Compat-Figma");
  const original = env.FIGMIFY_FIG ?? join(figma, "Travel Website Landing Page (Community).fig");
  return {
    FIGMIFY_FIG: original,
    FIGMIFY_SOURCE_FIG: env.FIGMIFY_SOURCE_FIG ?? original,
    FIGMIFY_SELECTION_FIG: env.FIGMIFY_SELECTION_FIG ?? join(figma, "selecao.fig"),
    FIGMIFY_CLIPBOARD: env.FIGMIFY_CLIPBOARD ?? join(figma, "selecao.clipboard.html"),
    FIGMIFY_REPO: env.FIGMIFY_REPO ?? join(homedir(), "Figmify-Compat-Storybook", "primer-react", "packages", "react"),
    FIGMIFY_STORYBOOK: env.FIGMIFY_STORYBOOK ?? "https://primer.github.io/react/storybook",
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
