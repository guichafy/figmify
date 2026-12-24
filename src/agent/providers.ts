import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  AgentPermissionMode,
  AgentProvider,
  DetectedAgent,
} from "../types/index.ts";

export interface ProviderMeta {
  id: AgentProvider;
  label: string;
  description: string;
  apiKeyEnv: string | null;
  loginHint: string;
  inventoryLabel: string | null;
}

export const PROVIDERS = {
  devin: {
    id: "devin",
    label: "Devin CLI",
    description: "Executa o Devin via ACP local ou --cloud.",
    apiKeyEnv: "WINDSURF_API_KEY",
    loginHint: "devin auth login",
    inventoryLabel: "Devin CLI local",
  },
  claude_code: {
    id: "claude_code",
    label: "Claude Code",
    description: "Usa claude-agent-acp ou fallback npx confirmado.",
    apiKeyEnv: "ANTHROPIC_API_KEY",
    loginHint: "claude login",
    inventoryLabel: "Claude Code local",
  },
  codex: {
    id: "codex",
    label: "Codex",
    description: "Usa codex-acp ou fallback npx confirmado.",
    apiKeyEnv: "CODEX_API_KEY",
    loginHint: "codex login",
    inventoryLabel: "Codex local",
  },
  custom: {
    id: "custom",
    label: "Personalizado",
    description: "Executa qualquer binário compatível com ACP v1.",
    apiKeyEnv: null,
    loginHint: "Verifique a CLI configurada",
    inventoryLabel: null,
  },
} satisfies Record<AgentProvider, ProviderMeta>;

function binaryStemLower(binary: string): string | null {
  const trimmed = binary.trim();
  if (!trimmed) return null;
  // Split on both separators so Windows-style paths classify identically on every OS.
  const fileName = trimmed.split(/[/\\]/).at(-1);
  if (!fileName) return null;
  return fileName.toLowerCase().replace(/\.(exe|cmd|bat)$/, "");
}

export function resolveProvider(
  config: Pick<AcpHarnessConfig, "provider" | "binary" | "args">,
): AgentProvider {
  if (config.provider != null) return config.provider;
  const stem = binaryStemLower(config.binary);
  if (!stem) return "custom";
  if (stem === "devin" && config.args.includes("acp")) return "devin";
  if (stem === "claude-agent-acp" || stem === "claude-code-acp") return "claude_code";
  if (stem === "codex-acp") return "codex";
  return "custom";
}

export function binaryMatchesProvider(binary: string, provider: AgentProvider): boolean {
  if (provider === "custom") return true;
  const stem = binaryStemLower(binary);
  if (!stem) return false;
  if (provider === "devin") return stem === "devin";
  if (provider === "claude_code") return stem === "claude-agent-acp" || stem === "claude-code-acp";
  return stem === "codex-acp";
}

export function isDevinCloud(
  config: Pick<AcpHarnessConfig, "provider" | "binary" | "args" | "useMockAgent">,
): boolean {
  return (
    !config.useMockAgent &&
    resolveProvider(config) === "devin" &&
    config.args.some((arg) => arg === "--cloud" || arg.startsWith("--cloud="))
  );
}

export function isDevinSandbox(
  config: Pick<AcpHarnessConfig, "provider" | "binary" | "args" | "useMockAgent">,
): boolean {
  return (
    !config.useMockAgent &&
    resolveProvider(config) === "devin" &&
    config.args.some((arg) => arg === "--sandbox" || arg.startsWith("--sandbox="))
  );
}

export function presetConfig(
  provider: AgentProvider,
  previous: AcpHarnessConfig,
  detected?: DetectedAgent,
): AcpHarnessConfig {
  const previousProvider = resolveProvider(previous);
  const nextPermission: AgentPermissionMode =
    previousProvider !== "custom" && previous.permissionMode && previous.permissionMode !== "bypass"
      ? previous.permissionMode
      : "manual";
  const base = {
    provider,
    model: previousProvider === provider ? previous.model : null,
    agentType: null as string | null,
    useMockAgent: previous.useMockAgent,
    attachMcpServer: previous.attachMcpServer,
    env: previousProvider === provider ? { ...previous.env } : {},
    approveNpxFallback: false,
  };

  if (provider === "devin") {
    const devinBinary =
      detected && detected.provider === "devin" ? detected.adapterPath ?? "devin" : "devin";
    return {
      ...base,
      binary: devinBinary,
      args: ["acp"],
      permissionMode: nextPermission,
      agentType: previousProvider === "devin" ? previous.agentType : null,
    };
  }

  if (provider === "claude_code" || provider === "codex") {
    return {
      ...base,
      binary: "",
      args: [],
      permissionMode: nextPermission,
    };
  }

  return {
    ...base,
    binary: previousProvider === "custom" ? previous.binary : "",
    args: previousProvider === "custom" ? [...previous.args] : [],
  };
}

export function agentDisplayName(
  config: AcpHarnessConfig,
  session?: Pick<AcpSessionInfo, "connected" | "isMock" | "agentName">,
): string {
  if (session?.connected) {
    if (session.isMock) return "Simulador local";
    const name = session.agentName?.trim();
    if (name) return name;
    return PROVIDERS[resolveProvider(config)].label;
  }
  if (config.useMockAgent) return "Simulador local";
  return PROVIDERS[resolveProvider(config)].label;
}

export function canShareCodeBrowser(config: AcpHarnessConfig): boolean {
  return !config.useMockAgent && !isDevinCloud(config);
}

export function supportsLocalInventory(config: AcpHarnessConfig): boolean {
  if (config.useMockAgent) return false;
  const provider = resolveProvider(config);
  if (provider === "devin") return !isDevinCloud(config);
  return provider === "claude_code" || provider === "codex";
}
