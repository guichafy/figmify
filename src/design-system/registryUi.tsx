import { useState } from "react";
import { plainError } from "../agent/runProject";
import type { PendingInstall } from "../types";

export const field = "min-w-0 rounded-lg border border-line bg-workspace px-3 py-2 text-xs text-ink";
/** macOS would capitalize or correct names such as `dialog` and `@equipe`. */
export const literal = { autoCapitalize: "none", autoCorrect: "off", spellCheck: false } as const;
export const button = "inline-flex items-center justify-center gap-1.5 rounded-lg border border-line bg-panel px-3 py-2 text-xs font-medium text-body hover:border-accent disabled:opacity-50";
export const primary = "inline-flex items-center justify-center gap-1.5 rounded-lg bg-action px-3 py-2 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50";

/** One command at a time, with its outcome in a message. */
export function useAction() {
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  async function run(action: string, task: () => Promise<string | void>) {
    setPending(action);
    setError("");
    setStatus("");
    try {
      setStatus((await task()) ?? "");
    } catch (err) {
      setError(plainError(err));
    } finally {
      setPending("");
    }
  }
  const message = (error || status) && (
    <p role={error ? "alert" : "status"}
      className={"sticky top-0 z-10 break-words rounded-lg border border-line bg-panel px-3 py-2 " + (error ? "text-danger" : "text-success")}>
      {error || status}
    </p>
  );
  return { pending, run, message };
}

export type Action = ReturnType<typeof useAction>;

export const consent = (install: PendingInstall | null) => install && (
  <p className="text-danger">
    A CLI usa <code>{install.command}</code> neste projeto. A instalação dos pacotes executa código neste computador.
    {" "}Continue se você confia na origem do projeto e dos pacotes.
  </p>
);
