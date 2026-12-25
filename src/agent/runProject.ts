// Pure states and texts of "Rodar projeto".
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

import type { DevServerPlan, DevServerState, DevServerTarget, InstallPlan } from "./devServer";

// `MAX_LISTED_PACKAGES` in src-tauri/src/dev_server/dependencies.rs cuts the list here.
const BACKEND_LIMIT = 20;
const LISTED_PACKAGES = 5;
const PACKAGE_NAME_LENGTH = 40;

export type RunPhase =
  | "hidden"
  | "ready"
  | "update"
  | "waiting-agent"
  | "installing"
  | "starting"
  | "running"
  | "choose"
  | "failed";

// `queued` is a request held until the Code agent finishes.
export function runPhase(
  snapshot: DevServerState,
  target: DevServerTarget | null,
  queued: boolean,
): RunPhase {
  // No default, so the compiler asks for a phase when the backend gains a status.
  switch (snapshot.status) {
    // A live process can still be seen and stopped if its script is gone.
    case "installing":
    case "starting":
    case "running":
      return snapshot.status;
    case "available":
      return idlePhase(target, queued, "choose");
    case "error":
      return idlePhase(target, queued, "failed");
    // Stopping always ends in "stopped", and the backend holds a new run until then.
    case "stopping":
    case "stopped":
      return idlePhase(target, queued, target?.install.state === "outdated" ? "update" : "ready");
  }
}

function idlePhase(target: DevServerTarget | null, queued: boolean, phase: RunPhase): RunPhase {
  if (!target) return "hidden";
  return queued ? "waiting-agent" : phase;
}

// Mirrors `needs_approval` in src-tauri/src/dev_server/install.rs, only to decide
// whether to ask. The backend is what authorizes.
export function needsApproval(target: DevServerTarget, forceInstall: boolean): boolean {
  const { state, trusted } = target.install;
  const willInstall = forceInstall || state === "missing" || state === "outdated";
  return !target.trusted || (willInstall && !trusted);
}

// The names come from the repository: show the result as plain text.
export function installSummary(install: InstallPlan): string {
  const total = install.packages.length;
  if (!total) return "A configuração do projeto mudou.";
  const names = install.packages.slice(0, LISTED_PACKAGES).map(shorten);
  const atLimit = total >= BACKEND_LIMIT;
  const last = atLimit ? "outras" : total > names.length ? `mais ${total - names.length}` : names.pop();
  const list = names.length ? `${names.join(", ")} e ${last}` : last;
  return `O projeto passou a usar ${total}${atLimit ? " ou mais" : ""} ${total === 1 ? "biblioteca" : "bibliotecas"}: ${list}.`;
}

function shorten(name: string): string {
  const letters = [...name];
  return letters.length > PACKAGE_NAME_LENGTH
    ? `${letters.slice(0, PACKAGE_NAME_LENGTH - 1).join("")}…`
    : name;
}

export function landsInCode(documents: number, plan: DevServerPlan | null): boolean {
  return documents === 0 && !!plan?.targets.length;
}
