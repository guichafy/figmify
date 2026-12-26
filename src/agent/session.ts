import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  AcpSetting,
  AcpUiEvent,
  AgentPermissionMode,
  AgentProvider,
} from "../types/index.ts";
import { isDevinCloud, isDevinSandbox, resolveProvider } from "./providers.ts";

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
  designMcps: [],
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

/**
 * The model with the reasoning level in use. Devin offers one entry per family, named after one of
 * its levels ("SWE-2.1 Medium"), and keeps the real level in another option.
 */
export function modelWithLevel(session: AcpSessionInfo) {
  const name = modelName(session);
  const level = session.details.options.find((o) => o.category === "thought_level" || o.id === "thought_level");
  if (!name || !level) return name;
  const named = level.choices.find((choice) => name.toLowerCase().endsWith(` ${choice.name.toLowerCase()}`));
  return `${named ? name.slice(0, -named.name.length - 1) : name} · ${choiceName(level)}`;
}

export function isSkillCommand(cmd: { name: string; category: string | null }): boolean {
  return cmd.category?.toLowerCase() === "skills" || cmd.name.startsWith("$");
}

type PermissionModeMeta = { label: string; description: string };

const PERMISSION_MODES: Record<AgentProvider, Record<AgentPermissionMode, PermissionModeMeta>> = {
  devin: {
    manual: {
      label: "Manual",
      description: "Você confirma as gravações de arquivos via ACP e responde aos pedidos de permissão do Devin CLI.",
    },
    edit: {
      label: "Edit",
      description: "O Devin CLI pode editar arquivos do projeto sem perguntar. As demais ações seguem as regras de permissão.",
    },
    smart: {
      label: "Smart",
      description: "O Devin CLI libera edições no projeto e usa um modelo para aprovar outras ações consideradas seguras. Em caso de dúvida, pede confirmação.",
    },
    bypass: {
      label: "Bypass",
      description: "O Devin CLI pode executar comandos, alterar arquivos e usar ferramentas sem pedir confirmação. As restrições da organização continuam valendo.",
    },
  },
  claude_code: {
    manual: {
      label: "Manual",
      description: "Você confirma as gravações de arquivos via ACP e responde aos pedidos de permissão do Claude Code. Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    edit: {
      label: "Edit",
      description: "O Claude Code pode editar arquivos do projeto sem perguntar (acceptEdits). Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    smart: {
      label: "Smart",
      description: "O Claude Code usa aprovação automática (auto, se disponível na sessão). Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    bypass: {
      label: "Bypass",
      description: "O Claude Code pode executar comandos, alterar arquivos e usar ferramentas sem pedir confirmação em Code (bypassPermissions). Em Canvas & IR, a edição no repositório continua bloqueada.",
    },
  },
  codex: {
    manual: {
      label: "Manual",
      description: "O Codex usa workspace-write com confirmação extra do Figmify para gravações via ACP. Em Canvas & IR, opera em read-only sem escrever no repositório.",
    },
    edit: {
      label: "Edit",
      description: "O Codex edita arquivos do projeto em workspace-write sem interceptação extra via ACP. Em Canvas & IR, opera em read-only sem escrever no repositório.",
    },
    smart: {
      label: "Smart",
      description: "O Codex usa revisão automática (agent). Em Canvas & IR, opera em read-only sem escrever no repositório.",
    },
    bypass: {
      label: "Bypass",
      description: "O Codex opera com acesso total em Code (agent-full-access) sem pedir confirmação. Em Canvas & IR, opera em read-only sem escrever no repositório.",
    },
  },
  custom: {
    manual: {
      label: "Manual",
      description: "Você confirma as gravações de arquivos via ACP e responde aos pedidos de permissão do agente. Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    edit: {
      label: "Edit",
      description: "O agente pode editar arquivos do projeto sem perguntar. Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    smart: {
      label: "Smart",
      description: "O agente libera edições no projeto e pede confirmação para ações fora do escopo seguro. Em Canvas & IR, a edição no repositório fica bloqueada.",
    },
    bypass: {
      label: "Bypass",
      description: "O agente pode executar comandos, alterar arquivos e usar ferramentas sem pedir confirmação em Code. Em Canvas & IR, a edição no repositório continua bloqueada.",
    },
  },
};

export function permissionModesFor(provider: AgentProvider): Record<AgentPermissionMode, PermissionModeMeta> {
  return PERMISSION_MODES[provider];
}

// ACP may report a broader mode (such as accept-edits or workspace-write) even when
// the app separately guards file writes in Manual. Never infer it from a request.
export function announcedMode(session: AcpSessionInfo) {
  if (!session.connected || session.isMock) return null;
  const option = session.details.options.find((o) => o.id === "mode" || o.category === "mode");
  if (!option) return null;
  const name = choiceName(option);
  return name === option.current ? name : `${name} (${option.current})`;
}

function permissionAlias(value: string | undefined): AgentPermissionMode | undefined {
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
  const provider = resolveProvider(config);
  const devin = !config.useMockAgent && provider === "devin";
  const cloud = isDevinCloud(config);
  const sandbox = isDevinSandbox(config);
  const context = { provider, devin, cloud, sandbox };
  if (config.useMockAgent || provider === "custom" || cloud || sandbox) {
    return { ...context, args, permissionMode: undefined, invalid: false };
  }
  if (provider !== "devin") {
    return { ...context, args, permissionMode: config.permissionMode ?? "manual", invalid: false };
  }
  const clean: string[] = [];
  let mode: AgentPermissionMode | undefined;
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

export function hasModelArg(config: AcpHarnessConfig): boolean {
  return (
    resolveProvider(config) === "devin" &&
    config.args.some((arg) => arg === "--model" || arg.startsWith("--model="))
  );
}

// The launch request is distinct from the configuration confirmed by the agent.
export function launchOptions(config: AcpHarnessConfig) {
  const args = config.useMockAgent ? [] : config.args;
  const { provider, devin, cloud, sandbox, permissionMode } = permissionSettings(config);
  function flag(name: string) {
    const index = args.findIndex((arg) => arg === name || arg.startsWith(name + "="));
    if (index < 0) return null;
    const value = args[index] === name ? args[index + 1] : args[index].slice(name.length + 1);
    return value && !value.startsWith("-") ? value : null;
  }
  return {
    provider,
    devin,
    cloud,
    model: config.useMockAgent || cloud ? null : config.model?.trim() || (devin ? flag("--model") : null),
    agentType: devin && !cloud ? config.agentType?.trim() || flag("--agent-type") : null,
    process: devin && !cloud ? flag("--process-model") : null,
    permission: permissionMode ?? null,
    sandbox,
    fallback: devin && !cloud ? flag("--refusal-fallback") : null,
  };
}
