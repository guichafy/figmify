import type { AcpUiEvent, AgentResult, AgentMode } from "../types/index.ts";
import { TOKEN_PROPOSAL_FENCE } from "../lib/tokenConfig.ts";

export interface Target {
  docId: string;
  nodeId: string;
  name: string;
}

export interface Turn {
  id: string;
  mode: AgentMode;
  request: string;
  target: Target | null;
  mock: boolean;
  response: string;
  tools: { id: string; title: string; status: string }[];
  files: string[];
  plan: { content: string; status: string }[];
  result?: AgentResult;
  error?: string;
}

export type MessagePart =
  | { kind: "text"; text: string }
  | { kind: "code"; language: string; code: string };

export function applyUpdate(turn: Turn, event: AcpUiEvent): Turn {
  if (event.eventType === "file_written") {
    return { ...turn, files: [...new Set([...turn.files, event.path])] };
  }
  if (event.eventType !== "session_update") return turn;
  switch (event.update_type) {
    case "agent_message_chunk":
      return { ...turn, response: turn.response + (event.text ?? "") };
    case "plan": {
      const entries = event.raw?.entries;
      if (!Array.isArray(entries)) return turn;
      return {
        ...turn,
        plan: entries
          .filter((e) => typeof e?.content === "string")
          .map((e) => ({ content: e.content, status: String(e.status ?? "pending") })),
      };
    }
    case "tool_call":
    case "tool_call_update": {
      const tools = [...turn.tools];
      const id = event.tool_call_id ?? String(tools.length);
      const i = tools.findIndex((t) => t.id === id);
      tools[i < 0 ? tools.length : i] = {
        id,
        title: event.tool_title || tools[i]?.title || id,
        status: event.tool_status || tools[i]?.status || "pending",
      };
      return { ...turn, tools };
    }
    default:
      return turn;
  }
}

// Only closed fences can become preview documents. Never execute returned TSX.
export function artifacts(text: string) {
  const blocks = [...text.matchAll(/^`{3}([\w+-]*)[^\n]*\n([\s\S]*?)^`{3}[ \t]*\r?$/gm)].map((m) => ({
    language: m[1].toLowerCase(),
    code: m[2].trim(),
  }));
  return {
    html: blocks.filter((b) => b.language === "html").at(-1)?.code,
    code: blocks.filter((b) =>
      /^(tsx|jsx|typescript|ts|css|scss|js|javascript|html|json)$/.test(b.language),
    ),
  };
}

export function responseText(text: string) {
  return text
    .replace(/^`{3}[^\n]*\n[\s\S]*?(?:^`{3}[ \t]*\r?$|(?![\s\S]))/gm, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/**
 * Split an agent response into visible prose and closed code blocks for inline chat rendering.
 * Internal structured proposal fences (`figmify-token-proposal`) and unclosed streaming fences
 * are omitted from inline display.
 */
export function messageParts(text: string): MessagePart[] {
  const parts: MessagePart[] = [];
  const fence = /^`{3}([\w+-]*)[^\n]*\n([\s\S]*?)(?:^`{3}[ \t]*\r?$|(?![\s\S]))/gm;
  let cursor = 0;

  for (const match of text.matchAll(fence)) {
    const start = match.index ?? 0;
    const before = text.slice(cursor, start).replace(/\n{3,}/g, "\n\n").trim();
    if (before) parts.push({ kind: "text", text: before });

    const full = match[0];
    const closed = /^`{3}[ \t]*\r?$/m.test(full.slice(full.indexOf("\n") + 1));
    const language = (match[1] || "").toLowerCase();
    const code = match[2].trim();
    if (closed && code && language !== TOKEN_PROPOSAL_FENCE) {
      parts.push({ kind: "code", language: language || "text", code });
    }
    cursor = start + full.length;
  }

  const tail = text.slice(cursor).replace(/\n{3,}/g, "\n\n").trim();
  if (tail) parts.push({ kind: "text", text: tail });
  return parts;
}

export function outputsFor(turns: Turn[], target: Target | null) {
  return turns.flatMap((turn) => {
    if (
      turn.mode === "design" ||
      turn.target?.docId !== target?.docId ||
      turn.target?.nodeId !== target?.nodeId ||
      turn.error ||
      (turn.result && turn.result.stopReason !== "end_turn")
    )
      return [];
    const { html, code } = artifacts(turn.response);
    const png = turn.result?.screenshot;
    return html || png || code.length ? [{ turn, html, png, code }] : [];
  });
}

// Live mode is opt-in, scoped to a project and never inferred from model output.
export function localPreviewUrl(input: string, appOrigin: string): string | null {
  try {
    const url = new URL(input.trim());
    if (
      !["http:", "https:"].includes(url.protocol) ||
      !["localhost", "127.0.0.1", "[::1]"].includes(url.hostname) ||
      !url.port || url.port === "0" || url.port === "1420" ||
      url.username ||
      url.password ||
      url.origin === appOrigin
    )
      return null;
    return url.href;
  } catch {
    return null;
  }
}

export function deriveChatTitle(request: string, maxChars = 72): string {
  const collapsed = request.replace(/\s+/g, " ").trim();
  if (!collapsed) return "Nova conversa";
  const chars = Array.from(collapsed);
  if (chars.length <= maxChars) return collapsed;
  return chars.slice(0, maxChars).join("") + "…";
}

function clampText(text: string, maxChars: number): string {
  const collapsed = text.replace(/\s+/g, " ").trim();
  const chars = Array.from(collapsed);
  if (chars.length <= maxChars) return collapsed;
  return chars.slice(0, maxChars).join("") + "…";
}

/**
 * Builds a concise, bounded textual recap of previous turns when continuing a
 * historical chat in a fresh ACP session. Prioritizes the most recent turns.
 */
export function buildHistoryContext(turns: Turn[], maxChars = 6000): string {
  if (!turns.length) return "";
  const selected: string[] = [];
  let total = 0;
  let omitted = false;

  for (let i = turns.length - 1; i >= 0; i--) {
    const turn = turns[i];
    const header = turn.target
      ? `[Turno ${i + 1} · Alvo: ${clampText(turn.target.name, 80)}]`
      : `[Turno ${i + 1}]`;
    const lines = [header, `Usuário: ${clampText(turn.request, 600)}`];
    const prose = responseText(turn.response);
    if (prose) {
      lines.push(`Assistente: ${clampText(prose, 800)}`);
    } else if (turn.error) {
      lines.push(`Erro anterior: ${clampText(turn.error, 300)}`);
    }
    if (turn.files.length) {
      lines.push(`Arquivos: ${turn.files.slice(0, 12).join(", ")}`);
    }
    const block = lines.join("\n");
    const separator = selected.length ? 2 : 0;
    if (total + separator + block.length > maxChars) {
      if (!selected.length) {
        selected.push(clampText(block, maxChars));
        omitted = i > 0;
      } else {
        omitted = true;
      }
      break;
    }
    selected.push(block);
    total += separator + block.length;
  }

  selected.reverse();
  if (omitted) {
    selected.unshift("[Turnos anteriores omitidos por limite de tamanho.]");
  }
  return selected.join("\n\n");
}
