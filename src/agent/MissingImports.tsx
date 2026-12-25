import { useEffect, useState } from "react";
import { api } from "../lib/tauri";
import type { DesignSystemProfile } from "../types";
import { visibleCommand } from "./runProject";

interface Props {
  profile: DesignSystemProfile;
  // Changes when the files of the project may have changed.
  revision: string;
}

/** What the active Design System uses and the project does not have. The app fails at that import. */
export function MissingImports({ profile, revision }: Props) {
  const [found, setFound] = useState<{ profile: DesignSystemProfile; imports: string[] } | null>(null);
  useEffect(() => {
    let cancelled = false;
    // An aid to read the output: without an answer there is nothing to add to it.
    api.unresolvedProfileImports(profile.id).catch(() => []).then((imports) => {
      if (!cancelled) setFound({ profile, imports });
    });
    return () => { cancelled = true; };
  }, [profile, revision]);

  if (found?.profile !== profile || !found.imports.length) return null;
  return (
    <div className="figmify-scroll max-h-20 shrink-0 overflow-y-auto border-b border-line px-3 py-2">
      <p className="wrap-anywhere text-warning">Importações de {profile.name} que não existem neste projeto</p>
      <ul className="mt-1 flex flex-wrap gap-x-4 font-mono text-[11px] text-body">
        {found.imports.map((path) => <li key={path} className="wrap-anywhere">{visibleCommand(path)}</li>)}
      </ul>
    </div>
  );
}
