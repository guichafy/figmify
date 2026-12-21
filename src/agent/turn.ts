import type { AcpUiEvent, AgentResult, AgentMode } from "../types/index.ts";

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
