// Pure states and texts of "Rodar projeto".
// Tested directly with `node --experimental-strip-types` (no JSX, no enum).

import type {
  DevServerPlan, DevServerState, DevServerTarget, EnvironmentReport, InstallPlan, ToolStatus,
} from "./devServer";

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
  return !target.trusted || (willInstall(target, forceInstall) && !target.install.trusted);
}

export function willInstall({ install }: DevServerTarget, forceInstall: boolean): boolean {
  return forceInstall || install.state === "missing" || install.state === "outdated";
}

// Line breaks, and everything else that draws nothing, moves the text around it or looks like a
// common space. A command from the repository could use them to look like other commands.
const LINE_BREAK = /\r\n|[\n\v\f\r\u0085\u2028\u2029]/g;
const INVISIBLE = /(?! )[\p{C}\p{Z}\p{Default_Ignorable_Code_Point}\u2800]/gu;

export function visibleCommand(command: string): string {
  return command
    .replace(LINE_BREAK, "⏎")
    .replace(INVISIBLE, (found) => `\\u{${found.codePointAt(0)!.toString(16).toUpperCase()}}`);
}

// What a person approves, in the order it runs. Shown as plain text.
export function runCommands(target: DevServerTarget, forceInstall: boolean): string[] {
  const install = willInstall(target, forceInstall) ? [visibleCommand(target.install.displayCommand)] : [];
  return [...install, ...scriptCommands(target)];
}

export function scriptCommands(target: DevServerTarget): string[] {
  const hooks = target.lifecycleCommands;
  const before = (command: string) => command.startsWith(`pre${target.scriptName}:`);
  return [
    ...hooks.filter(before),
    `${target.scriptName}: ${target.scriptCommand}`,
    ...hooks.filter((command) => !before(command)),
  ].map(visibleCommand);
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

// The kinds of `AppError` in src-tauri/src/error.rs that commands about the project answer with.
export function plainError(error: unknown): string {
  return String(error).replace(/^(Error: )?((Invalid input|I\/O error|Not found):\s*)?/, "");
}

export function phaseLabel(phase: RunPhase, installs = false): string {
  switch (phase) {
    case "hidden":
    case "ready":
    case "choose": return "Rodar projeto";
    case "update": return "Atualizar e rodar";
    case "waiting-agent": return "Aguardando o agente…";
    case "installing": return "Instalando dependências…";
    case "starting": return "Iniciando o app…";
    case "running": return "Ver app";
    case "failed": return installs ? "Instalar e tentar novamente" : "Tentar novamente";
  }
}

// Read by screen readers. Phases that wait for the person say nothing: the button has the focus.
export function phaseAnnouncement(phase: RunPhase, error: string): string {
  switch (phase) {
    case "waiting-agent": return "Aguardando o agente terminar para instalar as dependências.";
    case "installing":
    case "starting": return phaseLabel(phase);
    case "running": return "O app está rodando.";
    case "failed": return `Não foi possível rodar o projeto. ${error}`;
    default: return "";
  }
}

// Programs without which nothing runs. Chrome only shows the app, so it is not one of them.
export function missingTools({ node, manager }: EnvironmentReport): (ToolStatus & { message: string })[] {
  const missing = [];
  if (!node.ok) {
    const inUse = node.version ? ` Versão em uso: ${node.version}.` : "";
    missing.push({ ...node, message: `Para rodar projetos, instale o Node.js 22.12 ou mais recente.${inUse}` });
  }
  // npm comes with Node.js.
  if (!manager.ok && (node.ok || manager.name !== "npm")) {
    missing.push({ ...manager, message: `Para rodar este projeto, instale o ${manager.name}.` });
  }
  return missing;
}

// Apps created by Figmify only run with a version that works, so there it explains nothing.
export function nodeNote(target: DevServerTarget | null, environment: EnvironmentReport | null): string {
  const node = environment?.node;
  if (!node?.required || !target || target.install.created) return "";
  return `O projeto pede Node.js ${node.required}. Versão em uso: ${node.version ?? "desconhecida"}.`;
}
