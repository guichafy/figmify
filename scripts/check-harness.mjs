#!/usr/bin/env node
// Verifies repository agent harness integrity:
// 1. Relative links, stale paths, and pnpm script refs in AGENTS.md, CLAUDE.md, and .agents/skills/**.
// 2. Every module AGENTS.md is indexed by root AGENTS.md and stays within the context budget.
// 3. Every .agents/skills/<name>/SKILL.md has valid frontmatter, is indexed by root AGENTS.md, and matches .claude/skills.
// 4. Tauri IPC parity between src-tauri/src/lib.rs, src/lib/tauri.ts, and tests/studio/tauri.mjs.
// 5. MCP tool count parity between src-tauri/src/mcp_server/mod.rs and harness/product docs.
// 6. Optional .agents/hooks.json schema and local script path integrity.

import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const MAX_AGENTS_BYTES = 12_000;
const WARN_AGENTS_BYTES = 9_600; // 80% of MAX_AGENTS_BYTES
const IGNORED_DIRS = new Set([
  ".claude",
  ".git",
  ".pnpm-store",
  ".superpowers",
  ".worktrees",
  "dist",
  "node_modules",
  "playwright-report",
  "storybook-static",
  "target",
  "test-results",
]);

const STALE_PATH_PATTERNS = [
  { label: "HANDOFF.md", re: /(?<!archive\/)(?<![a-zA-Z0-9_-])HANDOFF\.md\b/ },
  { label: "src/components/", re: /(?<![/\w-])src\/components\// },
  { label: "src-tauri/src/browser.rs", re: /\bsrc-tauri\/src\/browser\.rs\b/ },
  { label: "src-tauri/src/code_browser.rs", re: /\bsrc-tauri\/src\/code_browser\.rs\b/ },
  { label: "src-tauri/src/visual_review.rs", re: /\bsrc-tauri\/src\/visual_review\.rs\b/ },
  { label: "src-tauri/src/visual_diff.rs", re: /\bsrc-tauri\/src\/visual_diff\.rs\b/ },
  { label: "src-tauri/src/agent_turn.rs", re: /\bsrc-tauri\/src\/agent_turn\.rs\b/ },
  { label: "src-tauri/src/skills.rs", re: /\bsrc-tauri\/src\/skills\.rs\b/ },
  { label: "src-tauri/src/template_studio.rs", re: /\bsrc-tauri\/src\/template_studio\.rs\b/ },
  { label: "src-tauri/src/repository_files.rs", re: /\bsrc-tauri\/src\/repository_files\.rs\b/ },
  { label: "src-tauri/src/design_systems/mui_modes.rs", re: /\bsrc-tauri\/src\/design_systems\/mui_modes\.rs\b/ },
  { label: "templates/web/stacks/mui/", re: /\btemplates\/web\/stacks\/mui\// },
  { label: "templates/web/stacks/cupertino/", re: /\btemplates\/web\/stacks\/cupertino\// },
  { label: "templates/web/profiles/acme-ds/", re: /\btemplates\/web\/profiles\/acme-ds\// },
  { label: "tests/storybook/snapshots/", re: /\btests\/storybook\/snapshots\// },
];

const PNPM_BUILTINS = new Set([
  "add",
  "audit",
  "config",
  "create",
  "dedupe",
  "dlx",
  "env",
  "exec",
  "fetch",
  "help",
  "i",
  "init",
  "install",
  "link",
  "list",
  "ls",
  "outdated",
  "pack",
  "patch",
  "prune",
  "publish",
  "rebuild",
  "remove",
  "rm",
  "run",
  "start",
  "store",
  "test",
  "unlink",
  "up",
  "update",
  "why",
]);

const errors = [];
const warnings = [];

const packageJson = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
const packageScripts = new Set(Object.keys(packageJson.scripts ?? {}));

function rel(filePath) {
  return path.relative(ROOT, filePath).split(path.sep).join("/");
}

function walk(dir, matchFn, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (IGNORED_DIRS.has(entry.name)) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full, matchFn, out);
    } else if (matchFn(entry.name, full)) {
      out.push(full);
    }
  }
  return out;
}

function stripCode(markdown) {
  const withoutFences = markdown.replace(/```[\s\S]*?```/g, "");
  return withoutFences.replace(/`[^`\n]*`/g, "");
}

function extractCodeSegments(markdown) {
  const segments = [];
  for (const m of markdown.matchAll(/```[^\n]*\n([\s\S]*?)```/g)) {
    segments.push(m[1]);
  }
  const withoutFences = markdown.replace(/```[\s\S]*?```/g, "");
  for (const m of withoutFences.matchAll(/`([^`\n]+)`/g)) {
    segments.push(m[1]);
  }
  return segments;
}

function checkPnpmScripts(filePath, content) {
  const fileRel = rel(filePath);
  for (const segment of extractCodeSegments(content)) {
    for (const match of segment.matchAll(/\bpnpm\s+(?:run\s+)?([a-z0-9][a-z0-9:_-]*)/g)) {
      const script = match[1];
      if (PNPM_BUILTINS.has(script) || packageScripts.has(script)) continue;
      errors.push(`${fileRel}: script inexistente em package.json -> pnpm ${script}`);
    }
  }
}

function checkLinksAndStaleRefs(filePath, content) {
  const fileRel = rel(filePath);
  const prose = stripCode(content);

  const linkRe = /(?<!!)\[[^\]]+\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
  for (const match of prose.matchAll(linkRe)) {
    const rawTarget = match[1];
    if (
      rawTarget.startsWith("http://") ||
      rawTarget.startsWith("https://") ||
      rawTarget.startsWith("mailto:") ||
      rawTarget.startsWith("#")
    ) {
      continue;
    }
    if (rawTarget.startsWith("file://")) {
      errors.push(`${fileRel}: link local absoluto proibido em doc versionado: ${rawTarget}`);
      continue;
    }
    const cleanTarget = rawTarget.split("#")[0];
    if (!cleanTarget) continue;
    const resolved = path.resolve(path.dirname(filePath), cleanTarget);
    if (!fs.existsSync(resolved)) {
      errors.push(`${fileRel}: link quebrado -> ${rawTarget}`);
    }
  }

  for (const { label, re } of STALE_PATH_PATTERNS) {
    if (re.test(content)) {
      errors.push(`${fileRel}: referência a caminho movido/arquivado (${label})`);
    }
  }

  checkPnpmScripts(filePath, content);
}

// 1. Check all AGENTS.md files
const agentsFiles = walk(ROOT, (name) => name === "AGENTS.md").sort();
const rootAgentsPath = path.join(ROOT, "AGENTS.md");
if (!fs.existsSync(rootAgentsPath)) {
  errors.push("AGENTS.md ausente na raiz do repositório.");
}
const rootAgentsText = fs.existsSync(rootAgentsPath) ? fs.readFileSync(rootAgentsPath, "utf8") : "";

for (const filePath of agentsFiles) {
  const content = fs.readFileSync(filePath, "utf8");
  const bytes = Buffer.byteLength(content, "utf8");
  const fileRel = rel(filePath);
  if (bytes === 0) {
    errors.push(`${fileRel}: arquivo vazio.`);
  } else if (bytes > MAX_AGENTS_BYTES) {
    errors.push(`${fileRel}: ${bytes} bytes excede o teto de ${MAX_AGENTS_BYTES} bytes.`);
  } else if (bytes > WARN_AGENTS_BYTES) {
    warnings.push(
      `${fileRel}: ${bytes}/${MAX_AGENTS_BYTES} bytes (${Math.round((bytes / MAX_AGENTS_BYTES) * 100)}% do teto). Considere mover detalhes para references/ de uma skill.`
    );
  }
  checkLinksAndStaleRefs(filePath, content);
  if (filePath !== rootAgentsPath && !rootAgentsText.includes(`(${fileRel})`)) {
    errors.push(`AGENTS.md raiz não referencia ${fileRel}.`);
  }

  // Warn about unmentioned source files inside module AGENTS.md
  const isModuleAgents =
    fileRel.startsWith("src/") && fileRel !== "src/AGENTS.md" ||
    fileRel.startsWith("src-tauri/src/");
  if (isModuleAgents) {
    const modDir = path.dirname(filePath);
    const codeFiles = walk(modDir, (name) => {
      if (name === "AGENTS.md" || name === "tests.rs" || name.endsWith("_tests.rs")) return false;
      return /\.(rs|ts|tsx|js|mjs)$/.test(name);
    }).map((f) => path.relative(modDir, f).split(path.sep).join("/"));
    const unmentioned = codeFiles.filter(
      (cf) => !content.includes(cf) && !content.includes(path.basename(cf))
    );
    if (unmentioned.length > 0) {
      warnings.push(`${fileRel}: arquivos sem menção no mapa -> ${unmentioned.join(", ")}`);
    }
  }
}

// 1b. Check CLAUDE.md
const claudePath = path.join(ROOT, "CLAUDE.md");
if (fs.existsSync(claudePath)) {
  checkLinksAndStaleRefs(claudePath, fs.readFileSync(claudePath, "utf8"));
}

// 2. Check all .agents/skills/*/SKILL.md (+ references/*.md) and .claude/skills symlink
const skillsDir = path.join(ROOT, ".agents", "skills");
const skillNames = [];
if (!fs.existsSync(skillsDir)) {
  errors.push("Diretório .agents/skills/ ausente.");
} else {
  for (const entry of fs.readdirSync(skillsDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const skillName = entry.name;
    const skillDir = path.join(skillsDir, skillName);
    const skillFile = path.join(skillDir, "SKILL.md");
    const skillRel = rel(skillFile);
    if (!fs.existsSync(skillFile)) {
      errors.push(`.agents/skills/${skillName}: SKILL.md ausente.`);
      continue;
    }
    const content = fs.readFileSync(skillFile, "utf8");
    const fmMatch = content.match(/^---\r?\n([\s\S]*?)\r?\n---/);
    if (!fmMatch) {
      errors.push(`${skillRel}: frontmatter YAML ausente.`);
    } else {
      const fm = fmMatch[1];
      const nameMatch = fm.match(/^name:\s*([^\r\n]+)$/m);
      const declaredName = nameMatch ? nameMatch[1].trim().replace(/^["']|["']$/g, "") : "";
      if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(declaredName)) {
        errors.push(`${skillRel}: campo 'name' inválido (${declaredName || "vazio"}).`);
      } else if (declaredName !== skillName) {
        errors.push(`${skillRel}: campo 'name' (${declaredName}) difere da pasta (${skillName}).`);
      }
      if (!/^description:\s*\S/m.test(fm)) {
        errors.push(`${skillRel}: campo 'description' ausente ou vazio.`);
      }
    }
    checkLinksAndStaleRefs(skillFile, content);
    if (!rootAgentsText.includes(`(${skillRel})`)) {
      errors.push(`AGENTS.md raiz não referencia a skill ${skillRel}.`);
    }

    const refsDir = path.join(skillDir, "references");
    if (fs.existsSync(refsDir)) {
      for (const refFile of walk(refsDir, (name) => name.endsWith(".md"))) {
        checkLinksAndStaleRefs(refFile, fs.readFileSync(refFile, "utf8"));
      }
    }

    skillNames.push(skillName);
  }
}

const claudeSkillsPath = path.join(ROOT, ".claude", "skills");
if (!fs.existsSync(claudeSkillsPath)) {
  errors.push(".claude/skills ausente (esperado symlink para ../.agents/skills).");
} else if (fs.realpathSync(claudeSkillsPath) !== fs.realpathSync(skillsDir)) {
  errors.push(".claude/skills não aponta para .agents/skills.");
}

// 3. Check Tauri IPC parity: src-tauri/src/lib.rs <-> src/lib/tauri.ts <-> tests/studio/tauri.mjs
const libRsPath = path.join(ROOT, "src-tauri", "src", "lib.rs");
const tauriTsPath = path.join(ROOT, "src", "lib", "tauri.ts");
const studioMockPath = path.join(ROOT, "tests", "studio", "tauri.mjs");

const libRs = fs.readFileSync(libRsPath, "utf8");
const handlerMatch = libRs.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
if (!handlerMatch) {
  errors.push("src-tauri/src/lib.rs: bloco tauri::generate_handler![...] não encontrado.");
}
const rustCommands = new Set();
if (handlerMatch) {
  const cleaned = handlerMatch[1].replace(/\/\/.*$/gm, "");
  for (const raw of cleaned.split(",")) {
    const item = raw.trim();
    if (!item) continue;
    const cmd = item.split("::").pop().trim();
    if (cmd) rustCommands.add(cmd);
  }
}

const tauriTs = fs.readFileSync(tauriTsPath, "utf8");
const frontendCommands = new Set();
const invokeRe = /\binvoke(?:Workspace|WithWorkspace)?(?:<[^()]*?>)?\(\s*["']([a-z0-9_]+)["']/g;
for (const match of tauriTs.matchAll(invokeRe)) {
  frontendCommands.add(match[1]);
}

for (const cmd of frontendCommands) {
  if (!rustCommands.has(cmd)) {
    errors.push(`IPC divergente: '${cmd}' é chamado em src/lib/tauri.ts, mas não está em generate_handler! (src-tauri/src/lib.rs).`);
  }
}
for (const cmd of rustCommands) {
  if (!frontendCommands.has(cmd)) {
    errors.push(`IPC órfão: '${cmd}' está em generate_handler! (src-tauri/src/lib.rs), mas não é chamado em src/lib/tauri.ts.`);
  }
}

const studioMock = fs.readFileSync(studioMockPath, "utf8");
const mockedCommands = new Set();
for (const match of studioMock.matchAll(/case\s+["']([^"']+)["']\s*:/g)) {
  const cmd = match[1];
  if (cmd.startsWith("plugin:")) continue;
  mockedCommands.add(cmd);
  if (!rustCommands.has(cmd)) {
    errors.push(`Mock IPC obsoleto: '${cmd}' em tests/studio/tauri.mjs não existe em generate_handler!.`);
  }
}
const unmocked = [...rustCommands].filter((c) => !mockedCommands.has(c)).sort();
if (unmocked.length > 0) {
  warnings.push(
    `Cobertura de mock em tests/studio/tauri.mjs: ${mockedCommands.size}/${rustCommands.size} comandos simulados (${unmocked.length} sem mock).`
  );
}

// 4. Check MCP tool count parity between src-tauri/src/mcp_server/mod.rs and docs
const mcpModPath = path.join(ROOT, "src-tauri", "src", "mcp_server", "mod.rs");
const mcpMod = fs.readFileSync(mcpModPath, "utf8");
const schemasFnMatch = mcpMod.match(
  /fn schemas_for\([\s\S]*?let mut tools = json!\(\[([\s\S]*?)\]\);\s*if access == Access::ReadOnly[\s\S]*?let mut writes = json!\(\[([\s\S]*?)\]\);/
);
let mcpSummary = "";
if (schemasFnMatch) {
  const countToolsInBlock = (block) => {
    const inlineNames = [...block.matchAll(/"name":\s*"([a-z0-9_]+)"/g)].length;
    const schemaCalls = [...block.matchAll(/\b[a-z_]+::schema\(\)/g)].length;
    return inlineNames + schemaCalls;
  };
  const readCount = countToolsInBlock(schemasFnMatch[1]);
  const writeCount = countToolsInBlock(schemasFnMatch[2]);
  const canvasRemoved = mcpMod.includes('tool["name"] != "save_fig_document"') ? 1 : 0;
  const codeCompare = mcpMod.includes("name\": COMPARE_PREVIEW") ? 1 : 0;
  const canvasCount = readCount + writeCount - canvasRemoved;
  const codeOnly = fs.readFileSync(path.join(path.dirname(mcpModPath), "code_context.rs"), "utf8");
  const codeCount = readCount + codeCompare + countToolsInBlock(codeOnly.split("#[cfg(test)]")[0]);
  mcpSummary = `, ${canvasCount}/${codeCount} ferramentas MCP`;

  const mcpDocs = [
    path.join(ROOT, "src-tauri", "src", "mcp_server", "AGENTS.md"),
    path.join(ROOT, "README.md"),
    path.join(ROOT, "docs", "code-e-agente.md"),
  ];
  for (const docPath of mcpDocs) {
    if (!fs.existsSync(docPath)) continue;
    const text = fs.readFileSync(docPath, "utf8");
    const docRel = rel(docPath);
    const matches = [...text.matchAll(/\b(\d+)\s+ferramentas\b/g)].map((m) => Number(m[1]));
    for (const n of matches) {
      if (n !== canvasCount && n !== codeCount) {
        errors.push(
          `${docRel}: contagem de ferramentas MCP desatualizada (${n} ferramentas; atual: ${canvasCount} em Canvas, ${codeCount} em Code).`
        );
      }
    }
  }
}

// 5. Validate optional .agents/hooks.json
const hooksPath = path.join(ROOT, ".agents", "hooks.json");
if (fs.existsSync(hooksPath)) {
  try {
    const hooksConfig = JSON.parse(fs.readFileSync(hooksPath, "utf8"));
    const hooksDir = path.dirname(hooksPath);
    const checkHookList = (list) => {
      if (!Array.isArray(list)) return;
      for (const item of list) {
        if (Array.isArray(item?.hooks)) {
          checkHookList(item.hooks);
        } else if (typeof item?.command === "string") {
          const localScript = item.command.match(/(?:^|\s)(?:\.\/([^\s"']+))/);
          if (localScript) {
            const scriptPath = path.resolve(hooksDir, localScript[1]);
            if (!fs.existsSync(scriptPath)) {
              errors.push(`.agents/hooks.json: script inexistente -> ./${localScript[1]}`);
            }
          }
        }
      }
    };
    for (const hookGroup of Object.values(hooksConfig)) {
      if (!hookGroup || typeof hookGroup !== "object") continue;
      for (const eventKey of ["SessionStart", "PreToolUse", "PostToolUse", "PreInvocation", "PostInvocation", "Stop"]) {
        checkHookList(hookGroup[eventKey]);
      }
    }
  } catch (err) {
    errors.push(`.agents/hooks.json: JSON inválido (${err.message}).`);
  }
}

// Report
if (errors.length > 0) {
  console.error("Falha na verificação do harness:");
  for (const err of errors) {
    console.error(`  ✗ ${err}`);
  }
  process.exit(1);
}

console.log(
  `✓ Harness íntegro: ${agentsFiles.length} AGENTS.md, ${skillNames.length} skills, ${rustCommands.size} comandos IPC em paridade${mcpSummary}.`
);
for (const warn of warnings) {
  console.log(`  ℹ ${warn}`);
}
