import type { DesignLook, DesignScreen } from "../types/index.ts";

/** Many frames are rarely all pages of one app, so a person chooses the others. */
export const CHOSEN_AT_FIRST = 12;

/** How a request to the agent ended. `waiting` did not start and can be sent again later. */
export type TurnOutcome =
  | { kind: "done" | "cancelled" | "waiting" }
  | { kind: "failed"; message: string };

/** The screens that the agent writes one after the other. */
export interface ScreenQueue {
  screens: DesignScreen[];
  /** How many are ready. The next one is the current. */
  done: number;
  status: "running" | "stopped" | "finished";
  /** Why it stopped, when it was not the person. */
  problem: string;
}

export const startQueue = (screens: DesignScreen[]): ScreenQueue =>
  ({ screens, done: 0, status: screens.length ? "running" : "finished", problem: "" });

export const stopQueue = (queue: ScreenQueue): ScreenQueue =>
  queue.status === "running" ? { ...queue, status: "stopped", problem: "" } : queue;

/** Starts again at the screen that did not end. */
export const resumeQueue = (queue: ScreenQueue): ScreenQueue =>
  queue.status === "stopped" ? { ...queue, status: "running", problem: "" } : queue;

/** Only a request that ended well leads to the next one. */
export function afterTurn(queue: ScreenQueue, outcome: TurnOutcome): ScreenQueue {
  switch (outcome.kind) {
    case "waiting":
      return queue;
    case "done": {
      const done = queue.done + 1;
      // A person who stopped the queue while this one was ending still finds it stopped.
      return { ...queue, done, status: done === queue.screens.length ? "finished" : queue.status };
    }
    case "cancelled":
      return stopQueue(queue);
    case "failed":
      return { ...queue, status: "stopped", problem: outcome.message };
  }
}

/** `wait` says what the next screen waits for, such as an install. */
export function queueLabel(queue: ScreenQueue, wait: string): string {
  const { screens, done, status } = queue;
  const total = screens.length;
  if (status === "finished") return total === 1 ? "1 tela enviada ao agente" : `${total} telas enviadas ao agente`;
  const place = `${done + 1} de ${total} · ${screens[done].name}`;
  if (status === "stopped") return `Parou em ${place}`;
  return wait ? `${wait} · ${place}` : `Implementando ${place}`;
}

/** The design of the screen goes along with this text. */
export function screenRequest({ name, path, file }: DesignScreen): string {
  return `Implemente a tela "${name}" em \`${file}\`, a página que o app abre em \`#${path}\`. ` +
    "Substitua o aviso de tela pendente, mantenha o `export default` e não mude as outras páginas. " +
    "Reaproveite os componentes que já existem em `src/components/` e leve para lá o que se repete entre as telas, como menu e cabeçalho. " +
    "Ligue os menus às páginas de `src/routes.ts`. Ao terminar, rode `npm run build`.";
}

/** The colors that say the most about a theme, in the order of the preview. */
const SHOWN = [
  ["--background", "Fundo"], ["--foreground", "Texto"], ["--primary", "Principal"], ["--secondary", "Secundária"],
  ["--muted", "Suave"], ["--border", "Borda"],
] as const;

export const shownColors = (look: DesignLook) =>
  SHOWN.map(([name, label]) => ({ name, label, value: look.colors[name] })).filter(({ value }) => value);
