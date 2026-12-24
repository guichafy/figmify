// Pure types and helpers for the local dev-server manager in Code.
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

export type DevServerStatus = "stopped" | "available" | "starting" | "running" | "stopping" | "error";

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

export interface DevServerTarget {
  id: string;
  name: string;
  framework: DevServerFramework;
  frameworkLabel: string;
  packageManager: DevServerPackageManager;
  scriptName: string;
  scriptCommand: string;
  displayCommand: string;
  cwdRelative: string;
  defaultPort: number | null;
  revision: string;
  trusted: boolean;
  dependenciesInstalled: boolean;
  portBlocked: boolean;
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
  conflict: { id: string; port: number; pid: number; url: string | null } | null;
  plan: DevServerPlan | null;
  logs: DevServerLogLine[];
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
