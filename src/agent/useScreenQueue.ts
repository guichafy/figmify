import { useEffect, useRef, useState } from "react";
import { afterTurn, resumeQueue, screenRequest, startQueue, stopQueue, type ScreenQueue } from "../lib/designStart";
import type { DesignScreen } from "../types";
import type { AgentController } from "./useAgent";

const TRY_AGAIN = 3_000;

/**
 * Asks the agent of Code for one screen at a time. `wait` names what the agent cannot run along
 * with, such as an install, and is empty otherwise. Leaving the project forgets the queue.
 */
export function useScreenQueue(agent: AgentController, project: string, wait: string, mock: boolean) {
  const [held, setHeld] = useState<{ project: string; queue: ScreenQueue } | null>(null);
  const [attempt, setAttempt] = useState(0);
  const sending = useRef(false);
  const queue = held?.project === project ? held.queue : null;
  const change = (next: (queue: ScreenQueue) => ScreenQueue) =>
    setHeld((current) => (current?.project === project ? { ...current, queue: next(current.queue) } : current));

  useEffect(() => {
    if (queue?.status !== "running" || wait || agent.busy || sending.current) return;
    const screen = queue.screens[queue.done];
    sending.current = true;
    void agent.send(screenRequest(screen), { docId: screen.docId, nodeId: screen.nodeId, name: screen.name }, mock)
      .then((outcome) => {
        sending.current = false;
        change((current) => afterTurn(current, outcome));
        if (outcome.kind === "waiting") setTimeout(() => setAttempt((count) => count + 1), TRY_AGAIN);
      });
  }, [queue, wait, agent.busy, attempt]);

  return {
    queue,
    wait: agent.busy ? "" : wait,
    start: (screens: DesignScreen[]) => setHeld({ project, queue: startQueue(screens) }),
    stop: () => {
      change(stopQueue);
      if (sending.current) void agent.cancel();
    },
    resume: () => change(resumeQueue),
    close: () => setHeld(null),
  };
}

export type ScreenQueueController = ReturnType<typeof useScreenQueue>;
