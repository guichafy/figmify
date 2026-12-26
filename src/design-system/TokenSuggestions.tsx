import { useState } from "react";
import { Check, ChevronDown, Link2 } from "lucide-react";
import type { DesignToken, TokenMappingEntry } from "../types";

interface TokenSuggestionsProps {
  suggestions: TokenMappingEntry[];
  tokens: DesignToken[];
  saving: boolean;
  onAccept: (accepted: TokenMappingEntry[]) => void;
  onDismiss: () => void;
}

/** Reviews in one step the links that the names of the design already suggest. */
export function TokenSuggestions({ suggestions, tokens, saving, onAccept, onDismiss }: TokenSuggestionsProps) {
  const [open, setOpen] = useState(false);
  const [refused, setRefused] = useState<ReadonlySet<string>>(new Set());
  const accepted = suggestions.filter((entry) => !refused.has(entry.id));
  const count = `${suggestions.length} vínculo${suggestions.length === 1 ? "" : "s"}`;

  const toggle = (id: string) => setRefused((current) => {
    const next = new Set(current);
    if (!next.delete(id)) next.add(id);
    return next;
  });

  return (
    <section aria-label="Vínculos sugeridos" className="rounded-xl border border-accent/35 bg-selected/50 px-4 py-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h2 className="flex items-center gap-1.5 font-semibold text-ink">
            <Link2 className="size-3.5 text-accent" aria-hidden="true" />
            {count} com o shadcn/ui a partir dos nomes do design
          </h2>
          <p className="mt-0.5 text-[11px] leading-relaxed text-muted">
            Com o vínculo, os componentes do app usam as cores do seu arquivo.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="flex min-h-7 items-center gap-1 rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] font-medium text-body hover:border-edge hover:text-ink"
          >
            Revisar
            <ChevronDown className={`size-3 ${open ? "rotate-180" : ""}`} aria-hidden="true" />
          </button>
          <button
            type="button"
            disabled={saving || accepted.length === 0}
            onClick={() => onAccept(accepted)}
            className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-50"
          >
            <Check className="size-3.5" aria-hidden="true" />
            {saving ? "Salvando…" : `Aceitar ${accepted.length}`}
          </button>
          <button
            type="button"
            onClick={onDismiss}
            className="min-h-7 rounded-lg px-2 py-1 text-[11px] text-muted hover:text-ink"
          >
            Agora não
          </button>
        </div>
      </div>
      {open && (
        <ul className="mt-3 grid gap-1.5 sm:grid-cols-2">
          {suggestions.map((entry) => {
            const token = tokens.find((item) => item.name === entry.figmaTokenName);
            return (
              <li key={entry.id}>
                <label className="flex min-h-9 cursor-pointer items-center gap-2 rounded-lg border border-line bg-panel px-2.5 py-1.5 hover:border-edge">
                  <input
                    type="checkbox"
                    checked={!refused.has(entry.id)}
                    onChange={() => toggle(entry.id)}
                    className="size-3.5 shrink-0"
                  />
                  <span className="size-4 shrink-0 rounded border border-edge" style={{ backgroundColor: token?.value }} aria-hidden="true" />
                  <span className="min-w-0 truncate text-ink" title={entry.figmaTokenName}>{entry.figmaTokenName}</span>
                  <span className="text-muted" aria-hidden="true">→</span>
                  <span className="shrink-0 font-mono text-[11px] text-accent">{entry.codeToken}</span>
                </label>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
