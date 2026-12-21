import type { AcpHarnessConfig, AcpSessionInfo, AcpSetting, AcpUiEvent, DevinPermissionMode } from "../types/index.ts";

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
  devtoolsAttached: false,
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

export const permissionModes = {
  manual: {
    label: "Manual",
    description: "Você confirma as gravações de arquivos via ACP e responde aos pedidos de permissão do Devin.",
  },
  edit: {
    label: "Edit",
    description: "O Devin pode editar arquivos do projeto sem perguntar. As demais ações seguem as regras de permissão.",
  },
  smart: {
    label: "Smart",
    description: "O Devin libera edições no projeto e usa um modelo para aprovar outras ações consideradas seguras. Em caso de dúvida, pede confirmação.",
  },
  bypass: {
    label: "Bypass",
    description: "O Devin pode executar comandos, alterar arquivos e usar ferramentas sem pedir confirmação. As restrições da organização continuam valendo.",
  },
} satisfies Record<DevinPermissionMode, { label: string; description: string }>;

// ACP may report "Code" (accept-edits) even when the app separately guards
// file writes in Manual. Never infer the negotiated agent mode from a request.
export function announcedMode(session: AcpSessionInfo) {
  if (!session.connected || session.isMock) return null;
  const option = session.details.options.find((o) => o.id === "mode" || o.category === "mode");
  if (!option) return null;
  const name = choiceName(option);
  return name === option.current ? name : `${name} (${option.current})`;
}

function permissionAlias(value: string | undefined): DevinPermissionMode | undefined {
  switch (value) {
    case "normal": case "manual": return "manual";
    case "accept-edits": case "edit": return "edit";
    case "smart": return "smart";
    case "dangerous": case "bypass": return "bypass";
  }
}

// Migrate the old CLI argument to an ACP request only for local Devin.
// Other agents own their argument syntax. Preserve their argv verbatim.
export function permissionSettings(config: AcpHarnessConfig) {
  const { args } = config;
  const devin = !config.useMockAgent && /(^|[/\\])devin(\.exe)?$/.test(config.binary) && args.includes("acp");
  const cloud = devin && args.some((v) => v === "--cloud" || v.startsWith("--cloud="));
  const sandbox = devin && args.some((v) => v === "--sandbox" || v.startsWith("--sandbox="));
  const context = { devin, cloud, sandbox };
  if (!devin || cloud || sandbox) {
    return { ...context, args, permissionMode: undefined, invalid: false };
  }
  const clean: string[] = [];
  let mode: DevinPermissionMode | undefined;
  const flag = "--permission-mode";
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg !== flag && !arg.startsWith(flag + "=")) {
      clean.push(arg);
      continue;
    }
    const candidate = permissionAlias(arg === flag ? args[++i] : arg.slice(flag.length + 1));
    if (mode || !candidate) return { ...context, args, permissionMode: undefined, invalid: true };
    mode = candidate;
  }
  return { ...context, args: clean, permissionMode: mode ?? config.permissionMode ?? "manual", invalid: false };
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
  const { devin, cloud, sandbox, permissionMode } = permissionSettings(config);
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
    permission: permissionMode ?? null,
    sandbox,
    fallback: devin && !cloud ? flag("--refusal-fallback") : null,
  };
}
