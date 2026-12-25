import { TOKEN_PROPOSAL_FENCE } from "./tokenConfig.ts";

interface OpenFence {
  marker: "`" | "~";
  length: number;
  language: string;
  lines: string[];
}

/**
 * Prepares streamed or completed ACP agent markdown for visual rendering:
 * - Removes closed and unclosed internal `figmify-token-proposal` fences.
 * - Omits trailing unclosed fenced blocks while the agent is still streaming
 *   so partial code or internal JSON payloads do not flash mid-turn.
 */
export function prepareMarkdownForRender(text: string): string {
  if (!text) return "";
  const normalized = text.replace(/\r\n?/g, "\n");
  const lines = normalized.split("\n");
  const out: string[] = [];
  let open: OpenFence | null = null;

  for (const line of lines) {
    if (!open) {
      const opener = /^[ \t]*(`{3,}|~{3,})([^\n]*)$/.exec(line);
      if (opener) {
        const marker = opener[1][0] as "`" | "~";
        const info = opener[2].trim();
        // Backtick info strings cannot contain backticks in CommonMark (otherwise it's inline code).
        if (marker === "`" && info.includes("`")) {
          out.push(line);
          continue;
        }
        const language = (info.split(/\s+/)[0] ?? "").toLowerCase();
        open = {
          marker,
          length: opener[1].length,
          language,
          lines: [line],
        };
        continue;
      }
      out.push(line);
      continue;
    }

    open.lines.push(line);
    const closer = /^[ \t]*(`{3,}|~{3,})[ \t]*$/.exec(line);
    if (closer && closer[1][0] === open.marker && closer[1].length >= open.length) {
      if (open.language !== TOKEN_PROPOSAL_FENCE) {
        out.push(...open.lines);
      }
      open = null;
    }
  }

  // Unclosed trailing fence (streaming in progress) is omitted until closed.
  return out.join("\n").replace(/\n{3,}/g, "\n\n").trim();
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
