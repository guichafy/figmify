import { common, createLowlight } from "lowlight";

export const MAX_HIGHLIGHT_BYTES = 180_000;
export const MAX_HIGHLIGHT_LINES = 4_000;

export type HighlightNode =
  | { type: "text"; value: string }
  | { type: "element"; className: string; children: HighlightNode[] };

export interface HighlightResult {
  language: string | null;
  nodes: HighlightNode[];
  skippedReason?: "too-large" | "unsupported";
}

const lowlight = createLowlight(common);
const REGISTERED = new Set(lowlight.listLanguages());

const LANGUAGE_ALIASES: Record<string, string> = {
  ts: "typescript",
  tsx: "typescript",
  mts: "typescript",
  cts: "typescript",
  typescript: "typescript",
  js: "javascript",
  jsx: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  javascript: "javascript",
  html: "xml",
  htm: "xml",
  xml: "xml",
  svg: "xml",
  vue: "xml",
  svelte: "xml",
  astro: "xml",
  css: "css",
  scss: "scss",
  sass: "scss",
  less: "less",
  json: "json",
  jsonc: "json",
  json5: "json",
  rs: "rust",
  rust: "rust",
  py: "python",
  python: "python",
  sh: "bash",
  bash: "bash",
  zsh: "bash",
  shell: "shell",
  console: "shell",
  yml: "yaml",
  yaml: "yaml",
  toml: "ini",
  ini: "ini",
  env: "ini",
  cfg: "ini",
  conf: "ini",
  md: "markdown",
  mdx: "markdown",
  markdown: "markdown",
  sql: "sql",
  gql: "graphql",
  graphql: "graphql",
  diff: "diff",
  patch: "diff",
  go: "go",
  golang: "go",
  java: "java",
  kt: "kotlin",
  kts: "kotlin",
  kotlin: "kotlin",
  swift: "swift",
  c: "c",
  h: "c",
  cpp: "cpp",
  cc: "cpp",
  cxx: "cpp",
  hpp: "cpp",
  cs: "csharp",
  csharp: "csharp",
  rb: "ruby",
  ruby: "ruby",
  php: "php",
  lua: "lua",
  r: "r",
  pl: "perl",
  perl: "perl",
  wasm: "wasm",
  wat: "wasm",
  makefile: "makefile",
  mk: "makefile",
  text: "plaintext",
  txt: "plaintext",
  plain: "plaintext",
  plaintext: "plaintext",
};

const EXACT_FILENAMES: Record<string, string> = {
  makefile: "makefile",
  gnumakefile: "makefile",
  "cargo.lock": "ini",
  ".gitignore": "ini",
  ".gitattributes": "ini",
  ".npmrc": "ini",
  ".editorconfig": "ini",
  ".env": "ini",
  ".bashrc": "bash",
  ".zshrc": "bash",
  ".profile": "bash",
};

export function normalizeLanguage(raw?: string | null): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().toLowerCase().replace(/^language-/, "");
  if (!cleaned) return null;
  const mapped = LANGUAGE_ALIASES[cleaned] ?? cleaned;
  return REGISTERED.has(mapped) ? mapped : null;
}

export function detectLanguageFromPath(filePath: string): string | null {
  const base = filePath.split(/[\\/]/).pop()?.toLowerCase() ?? "";
  if (!base) return null;
  if (EXACT_FILENAMES[base]) return EXACT_FILENAMES[base];
  if (base.startsWith(".env.")) return "ini";
  const dot = base.lastIndexOf(".");
  if (dot <= 0 || dot === base.length - 1) return null;
  const ext = base.slice(dot + 1);
  if (ext === "txt") return null;
  return normalizeLanguage(ext);
}

interface HastLikeNode {
  type?: string;
  value?: string;
  properties?: { className?: string[] | string };
  children?: HastLikeNode[];
}

function sanitizeHljsClassName(raw: string[] | string | undefined): string {
  const tokens = Array.isArray(raw) ? raw : typeof raw === "string" ? raw.split(/\s+/) : [];
  return tokens.filter((token) => /^hljs(?:-[a-z0-9_-]+)?$/i.test(token)).join(" ");
}

function convertHastNodes(children: HastLikeNode[] | undefined): HighlightNode[] {
  if (!children?.length) return [];
  const out: HighlightNode[] = [];
  for (const child of children) {
    if (child.type === "text" && typeof child.value === "string") {
      out.push({ type: "text", value: child.value });
    } else if (child.type === "element") {
      const converted = convertHastNodes(child.children);
      const className = sanitizeHljsClassName(child.properties?.className);
      if (className) {
        out.push({ type: "element", className, children: converted });
      } else {
        out.push(...converted);
      }
    }
  }
  return out;
}

function exceedsLineLimit(code: string, limit: number): boolean {
  let lines = 1;
  for (let i = 0; i < code.length; i++) {
    if (code.charCodeAt(i) === 10) {
      lines++;
      if (lines > limit) return true;
    }
  }
  return false;
}

export function highlightCode(code: string, languageHint?: string | null): HighlightResult {
  const language = normalizeLanguage(languageHint);
  if (!language || language === "plaintext") {
    return {
      language,
      nodes: [{ type: "text", value: code }],
      skippedReason: "unsupported",
    };
  }
  if (code.length > MAX_HIGHLIGHT_BYTES || exceedsLineLimit(code, MAX_HIGHLIGHT_LINES)) {
    return {
      language,
      nodes: [{ type: "text", value: code }],
      skippedReason: "too-large",
    };
  }
  try {
    const tree = lowlight.highlight(language, code) as unknown as HastLikeNode;
    return {
      language,
      nodes: convertHastNodes(tree.children),
    };
  } catch {
    return {
      language,
      nodes: [{ type: "text", value: code }],
      skippedReason: "unsupported",
    };
  }
}
