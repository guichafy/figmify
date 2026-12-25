// Pure types and helpers for the local dev-server manager in Code.
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

export type DevServerStatus =
  | "stopped"
  | "available"
  | "installing"
  | "starting"
  | "running"
  | "stopping"
  | "error";

export type DevServerPackageManager = "pnpm" | "npm" | "yarn" | "bun";

export type DevServerFramework =
  | "vite"
  | "next"
  | "astro"
  | "react-router"
  | "remix"
  | "nuxt"
  | "svelte-kit"
  | "angular"
  | "create-react-app"
  | "rsbuild"
  | "parcel"
  | "webpack"
  | "node-script";

export interface InstallPlan {
  state: "ready" | "missing" | "outdated" | "unknown";
  // Absent or out-of-range packages, only filled for "outdated".
  packages: string[];
  displayCommand: string;
  // Whether installing this exact revision is approved.
  trusted: boolean;
  // Figmify created the project in this folder, on this computer.
  created: boolean;
  revision: string;
}

export interface DevServerTarget {
  id: string;
  name: string;
  framework: DevServerFramework;
  frameworkLabel: string;
  packageManager: DevServerPackageManager;
  scriptName: string;
  scriptCommand: string;
  // `pre` and `post` scripts that also run, as "name: command".
  lifecycleCommands: string[];
  displayCommand: string;
  cwdRelative: string;
  defaultPort: number | null;
  revision: string;
  trusted: boolean;
  dependenciesInstalled: boolean;
  portBlocked: boolean;
  install: InstallPlan;
}

export interface DevServerPlan {
  repoPath: string;
  targets: DevServerTarget[];
  recommendedId: string | null;
  warnings: string[];
}

export interface DevServerLogLine {
  id: number;
  stream: "stdout" | "stderr" | "system";
  text: string;
}

export type ConflictAction = "connect" | "restart";

export interface DevServerSnapshot {
  repoPath: string | null;
  status: DevServerStatus;
  external: boolean;
  activeTargetId: string | null;
  url: string | null;
  port: number | null;
  error: string | null;
  // The start failed and installing the dependencies may solve it.
  suggestInstall: boolean;
  // In "stopped": an install that nothing followed ended well. False when someone stopped it.
  installFinished: boolean;
  candidates: { id: string; port: number; pid: number; url: string | null }[];
  plan: DevServerPlan | null;
  logs: DevServerLogLine[];
}

// What the whole screen follows. The output changes much more often and is kept apart.
export type DevServerState = Omit<DevServerSnapshot, "logs">;

// Every update brings new objects. Keeping the known ones avoids rendering the Canvas again.
export function keepUnchanged(known: DevServerState, next: DevServerState): DevServerState {
  const kept = { ...next };
  let changed = false;
  const keep = <K extends keyof DevServerState>(key: K) => {
    if (JSON.stringify(known[key]) === JSON.stringify(next[key])) kept[key] = known[key];
    else changed = true;
  };
  (Object.keys(next) as (keyof DevServerState)[]).forEach(keep);
  return changed ? kept : known;
}

export interface ServerLogs {
  read: () => DevServerLogLine[];
  write: (lines: DevServerLogLine[]) => void;
  subscribe: (listener: () => void) => () => void;
}

export function createServerLogs(): ServerLogs {
  let lines: DevServerLogLine[] = [];
  const listeners = new Set<() => void>();
  return {
    read: () => lines,
    write: (next) => {
      if (!lines.length && !next.length) return;
      lines = next;
      listeners.forEach((listener) => listener());
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
  };
}

export interface ToolStatus {
  name: string;
  ok: boolean;
  version: string | null;
  required: string | null;
  helpUrl: string;
}

export interface EnvironmentReport {
  node: ToolStatus;
  manager: ToolStatus;
  chrome: ToolStatus;
}

export interface VitePreference {
  targetId: string;
  host: "127.0.0.1" | "[::1]";
  port: number;
  enabled: boolean;
}

// FNV-1a keeps paths out of storage keys and works in WebViews without
// SubtleCrypto. The backend independently verifies trust and process identity.
export function vitePreferenceKey(project: string, repo: string): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(JSON.stringify([project, repo]))) {
    hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
  }
  return "figmify.vite.v1." + hash.toString(16).padStart(16, "0");
}

export function parseVitePreference(raw: string | null): VitePreference | null {
  if (!raw) return null;
  try {
    const { targetId, host, port, enabled } = JSON.parse(raw);
    if (typeof targetId !== "string" || !targetId || typeof enabled !== "boolean"
      || (host !== "127.0.0.1" && host !== "[::1]")
      || !Number.isInteger(port) || port < 1024 || port > 65535 || port === 1420 || port === 9222) return null;
    return { targetId, host, port, enabled };
  } catch {
    return null;
  }
}

export function connectedVite(snapshot: DevServerState): VitePreference | null {
  const { activeTargetId, port, url } = snapshot;
  if (!snapshot.external || snapshot.status !== "running" || !activeTargetId || !port) return null;
  for (const host of ["127.0.0.1", "[::1]"] as const) {
    if (url === `http://${host}:${port}/`) return { targetId: activeTargetId, host, port, enabled: true };
  }
  return null;
}

// A saved endpoint can only select a fresh ticket issued by the backend.
export function rememberedViteId(snapshot: DevServerState, saved: VitePreference): string | null {
  if (snapshot.status !== "available" || snapshot.activeTargetId !== saved.targetId
    || !snapshot.plan?.targets.some((t) => t.id === saved.targetId && t.framework === "vite" && t.trusted)) return null;
  return snapshot.candidates.find((item) =>
    item.port === saved.port && item.url === `http://${saved.host}:${saved.port}/`
  )?.id ?? null;
}

export function resolveSelectedTarget(
  plan: DevServerPlan | null,
  preferredId: string | null,
  activeTargetId: string | null,
): DevServerTarget | null {
  if (!plan || plan.targets.length === 0) return null;
  if (activeTargetId) {
    const active = plan.targets.find((target) => target.id === activeTargetId);
    if (active) return active;
  }
  if (preferredId) {
    const preferred = plan.targets.find((target) => target.id === preferredId);
    if (preferred) return preferred;
  }
  if (plan.recommendedId) {
    const recommended = plan.targets.find((target) => target.id === plan.recommendedId);
    if (recommended) return recommended;
  }
  return plan.targets[0] ?? null;
}

export function formatServerActionLabel(target: DevServerTarget): string {
  if (target.framework === "node-script") {
    return target.cwdRelative ? `Iniciar ${target.name}` : `Iniciar ${target.scriptName}`;
  }
  return `Iniciar ${target.frameworkLabel}`;
}

// Both can be stopped, and starting again would interrupt them.
export function isPreparing(status: DevServerStatus): boolean {
  return status === "installing" || status === "starting";
}

export function formatPreparingLabel(status: DevServerStatus, target: DevServerTarget | null): string {
  if (status === "installing") return "Instalando dependências…";
  return `Iniciando ${target?.frameworkLabel ?? "servidor"}…`;
}

export function formatRunningLabel(
  snapshot: Pick<DevServerSnapshot, "port" | "url">,
  target: DevServerTarget | null,
): string {
  const base = target?.frameworkLabel ?? "Servidor";
  if (snapshot.port) return `${base} · :${snapshot.port}`;
  return base;
}

export function shouldAutoFillAddress(
  currentAddress: string,
  browserOpen: boolean,
  previousAutoUrl: string | null,
): boolean {
  if (browserOpen) return false;
  const trimmed = currentAddress.trim();
  return trimmed === "" || (previousAutoUrl !== null && trimmed === previousAutoUrl);
}
