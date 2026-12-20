import type { AcpHarnessConfig, AcpSessionInfo, AcpSetting, AcpUiEvent } from "../types/index.ts";

export const offline: AcpSessionInfo = {
  connected: false,
  sessionId: null,
  agentName: null,
  agentVersion: null,
  protocolVersion: null,
  cwd: "",
  isMock: false,
  mcpAttached: false,
  mcpLive: false,
  details: { options: [], commands: null, plugins: null, usage: null, capabilities: [], mcpTools: [] },
};

export function sessionEvent(current: AcpSessionInfo, event: AcpUiEvent) {
  if (event.eventType === "disconnected") return offline;
  if (event.eventType === "connected") return event.info;
  if (event.eventType === "session_changed" && current.connected && event.info.sessionId === current.sessionId)
    return event.info;
  return current;
}

export function choiceName(option: AcpSetting) {
  return option.choices.find((choice) => choice.value === option.current)?.name ?? option.current;
}

export function modelOption(session: AcpSessionInfo) {
  return session.details.options.find((o) => o.category === "model" || o.id === "model");
}

export function modelName(session: AcpSessionInfo) {
  const option = modelOption(session);
  return option ? choiceName(option) : null;
}

export function contextWindow({ details }: AcpSessionInfo) {
  const usage = details.usage;
  if (usage && usage.size > 0) {
    return {
      label: [usage.used, usage.size].map((v) => v.toLocaleString("pt-BR")).join(" / ") + " tokens",
      percent: Math.min(100, Math.round((usage.used / usage.size) * 100)),
    };
  }
  const window = details.options.find((o) =>
    ["context_size", "context_window", "contextWindow", "contextWindowSize"].some(
      (key) => o.id === key || o.category === key,
    ),
  );
  return window ? { label: choiceName(window), percent: null } : null;
}

// The launch request is distinct from the configuration confirmed by the agent.
export function launchOptions(config: AcpHarnessConfig) {
  const args = config.useMockAgent ? [] : config.args;
  const devin = /(^|[/\\])devin(\.exe)?$/.test(config.binary) && args.includes("acp");
  const cloud = devin && args.includes("--cloud");
  function flag(name: string) {
    const index = args.findIndex((arg) => arg === name || arg.startsWith(name + "="));
    if (index < 0) return null;
    const value = args[index] === name ? args[index + 1] : args[index].slice(name.length + 1);
    return value && !value.startsWith("-") ? value : null;
  }
  return {
    devin,
    cloud,
    model: config.useMockAgent || cloud ? null : config.model || flag("--model"),
    agentType: config.useMockAgent || cloud ? null : config.agentType || flag("--agent-type"),
    process: devin && !cloud ? flag("--process-model") : null,
    permission: devin ? flag("--permission-mode") : null,
    sandbox: devin && args.includes("--sandbox"),
    fallback: devin && !cloud ? flag("--refusal-fallback") : null,
  };
}
