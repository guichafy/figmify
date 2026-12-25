import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { missingComponents } from "../lib/projects";
import { api } from "../lib/tauri";
import type { DesignSystemProfile } from "../types";

interface Question {
  text: string;
  answer: (accepted: boolean) => void;
}

const UNVERIFIED = "Não foi possível verificar se os componentes existem neste projeto.";

/**
 * Asks before switching to a Design System whose components the project does not have. Nothing may
 * change before `allow` answers. Only the last profile chosen in the open project can be allowed.
 */
export function useProfileSwitch(projectScope: string) {
  const [question, setQuestion] = useState<Question | null>(null);
  const scope = useRef(projectScope);
  useLayoutEffect(() => { scope.current = projectScope; }, [projectScope]);
  const last = useRef(0);

  // `warning` is what the person has to know when the switch goes on without that check.
  async function allow(profile: DesignSystemProfile): Promise<{ allowed: boolean; warning: string }> {
    const attempt = ++last.current;
    const current = () => attempt === last.current && scope.current === projectScope;
    let missing: string[];
    try {
      missing = await api.unresolvedProfileImports(profile.id);
    } catch {
      return { allowed: current(), warning: UNVERIFIED };
    }
    if (!current() || !missing.length) return { allowed: current(), warning: "" };
    const accepted = await new Promise<boolean>((answer) => {
      setQuestion({ text: `${missingComponents(profile, missing)}, e nada será convertido.`, answer });
    });
    setQuestion(null);
    return { allowed: accepted && current(), warning: "" };
  }

  // The active profile was chosen, again or by creating another one, or a profile was deleted. A
  // switch still being checked is no longer what the person wants.
  const keep = () => { last.current++; };

  // What to say about a profile that is already active, or nothing.
  async function lacks(profile: DesignSystemProfile): Promise<string> {
    try {
      const missing = await api.unresolvedProfileImports(profile.id);
      return missing.length ? `${missingComponents(profile, missing)}.` : "";
    } catch {
      return UNVERIFIED;
    }
  }

  return { allow, keep, lacks, dialog: question && <SwitchDialog {...question} /> };
}

function SwitchDialog({ text, answer }: Question) {
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  useEffect(() => {
    const before = document.activeElement;
    dialog.current?.showModal();
    // Leaving the page while open, the dialog does not return the focus on its own.
    return () => { if (before instanceof HTMLElement) before.focus(); };
  }, []);
  return (
    <dialog
      ref={dialog}
      className="figmify-dialog"
      aria-labelledby={title}
      onCancel={(event) => {
        event.preventDefault();
        answer(false);
      }}
    >
      <div className="space-y-4 p-6 text-[13px] leading-relaxed text-body">
        <h2 id={title} className="text-base font-semibold text-ink">Trocar o Design System?</h2>
        <p className="wrap-anywhere">{text}</p>
      </div>
      <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
        <button type="button" className="rounded-lg px-4 py-2 hover:bg-hover" onClick={() => answer(false)}>Cancelar</button>
        <button type="button" className="rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
          onClick={() => answer(true)}>
          Trocar mesmo assim
        </button>
      </div>
    </dialog>
  );
}
