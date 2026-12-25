import { useEffect, useRef } from "react";
import { landsInCode } from "../agent/runProject";
import type { DevServerController } from "../agent/useDevServer";

// One object for each time that a project is entered.
export interface ProjectEntry {
  path: string;
  created: boolean;
}

// Someone writing or answering something on Canvas is not taken away from it.
const occupied = () => !!document.querySelector("dialog[open]")
  || !!document.activeElement?.closest("input, textarea, select, [contenteditable]");

/**
 * Takes a web repository without a design to its app, once for each opening. The project is only
 * known a moment after it opens: `moved` says that the person already chose where to be.
 */
export function useLanding(
  entry: ProjectEntry | null,
  devServer: DevServerController,
  documents: number,
  moved: boolean,
  land: () => void,
) {
  const { discovered, snapshot } = devServer;
  const decided = useRef<ProjectEntry | null>(null);
  useEffect(() => {
    if (!entry || decided.current === entry) return;
    // Another folder was chosen before this one was read.
    const stays = moved || entry.created || (snapshot.repoPath !== null && snapshot.repoPath !== entry.path);
    if (!stays && !discovered) return;
    decided.current = entry;
    if (!stays && !occupied() && landsInCode(documents, snapshot.plan)) land();
  }, [entry, discovered, snapshot, documents, moved]);
}
