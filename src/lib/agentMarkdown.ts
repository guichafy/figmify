import { TOKEN_PROPOSAL_FENCE } from "./tokenConfig.ts";

interface MarkdownNode {
  type: string;
  lang?: string | null;
  position?: { start: { offset?: number }; end: { offset?: number } };
  children?: MarkdownNode[];
}

/**
 * Remark plugin that hides what an ACP answer should not show:
 * - The internal `figmify-token-proposal` blocks, even when the agent did not close them.
 * - While the answer is still arriving, a last block that was not closed yet, so that partial code
 *   does not flash. A finished answer shows it: hiding it would lose what the agent wrote.
 *
 * It reads the parsed tree because fences also open in list items and quotes, which a line-by-line
 * reading gets wrong.
 */
export function agentFences({ streaming = false }: { streaming?: boolean } = {}) {
  return (tree: MarkdownNode, file: { value: unknown }) => {
    const source = String(file.value);
    const hidden = (node: MarkdownNode) => {
      if (node.type !== "code") return false;
      const language = (node.lang ?? "").toLowerCase();
      if (language === TOKEN_PROPOSAL_FENCE) return true;
      const end = node.position?.end.offset ?? source.length;
      if (source.slice(end).trim() || !isUnclosedFence(source.slice(node.position?.start.offset ?? 0, end))) {
        return false;
      }
      // The answer can end in the middle of the name of the internal block.
      return streaming || (language.startsWith("figmify-") && TOKEN_PROPOSAL_FENCE.startsWith(language));
    };
    const prune = (node: MarkdownNode) => {
      if (!node.children) return;
      node.children = node.children.filter((child) => !hidden(child));
      node.children.forEach(prune);
    };
    prune(tree);
  };
}

function isUnclosedFence(block: string): boolean {
  const lines = block.split(/\r\n?|\n/);
  const open = /^\s*(`{3,}|~{3,})/.exec(lines[0])?.[1];
  // Indented code has no fence to close.
  if (!open) return false;
  // The closing line keeps the marks of the quotes that contain the block.
  const close = lines.length > 1 && /^[\s>]*(`{3,}|~{3,})\s*$/.exec(lines[lines.length - 1])?.[1];
  return !close || close[0] !== open[0] || close.length < open.length;
}

/**
 * Only allow external web or mailto links from untrusted agent output.
 * Blocks `javascript:`, `data:`, `file:`, and in-app relative navigation.
 */
export function safeMarkdownHref(href?: string): string | null {
  if (!href) return null;
  const trimmed = href.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol === "http:" || parsed.protocol === "https:" || parsed.protocol === "mailto:") {
      return trimmed;
    }
    return null;
  } catch {
    return null;
  }
}
