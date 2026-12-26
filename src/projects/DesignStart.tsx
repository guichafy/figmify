import { useEffect, useId, useRef, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { CHOSEN_AT_FIRST, shownColors } from "../lib/designStart";
import type { DesignLook, DesignPlan, DesignScreen } from "../types";

interface Props {
  plan: DesignPlan;
  agentName: string;
  /** Resolves when the files are written. `implement` also asks the agent for the screens. */
  onApply: (choice: { screens: DesignScreen[]; colors: boolean; implement: boolean }) => Promise<void>;
  onSkip: () => void;
}

const option = "flex cursor-pointer items-start gap-2.5";
const box = "mt-0.5 size-4 shrink-0 accent-(--color-action)";

function LookPreview({ look }: { look: DesignLook }) {
  const color = (name: string) => look.colors[name];
  return (
    <div className="mt-3 ml-6.5 space-y-2">
      <div aria-hidden="true" className="flex items-center gap-3 rounded-lg border border-line p-3"
        style={{ backgroundColor: color("--background"), color: color("--foreground") }}>
        <span className="flex-1 rounded-md px-3 py-2 text-xs"
          style={{ backgroundColor: color("--card"), color: color("--card-foreground"), border: `1px solid ${color("--border")}` }}>
          Cartão com texto
        </span>
        <span className="rounded-md px-3 py-2 text-xs font-medium"
          style={{ backgroundColor: color("--primary"), color: color("--primary-foreground") }}>
          Botão
        </span>
      </div>
      <ul aria-label="Cores do design" className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
        {shownColors(look).map(({ name, label, value }) => (
          <li key={name} className="flex items-center gap-1.5" title={name}>
            <span aria-hidden="true" className="size-3 rounded-sm border border-line" style={{ backgroundColor: value }} />
            {label} <code className="font-mono">{value}</code>
          </li>
        ))}
      </ul>
      <p className="text-xs text-muted">
        O app abre no modo {look.light ? "claro" : "escuro"}.
        {look.adjusted > 0 && (look.adjusted === 1
          ? " Uma cor foi ajustada para o texto ficar legível."
          : ` ${look.adjusted} cores foram ajustadas para o texto ficar legível.`)}
      </p>
      <details>
        <summary className="w-fit cursor-pointer rounded text-xs font-medium text-accent hover:underline">Ver src/styles/theme.css</summary>
        <pre tabIndex={0} aria-label="Conteúdo de src/styles/theme.css"
          className="figmify-scroll mt-2 max-h-44 overflow-auto rounded-lg border border-line bg-surface p-3 font-mono text-[11px]">{look.css}</pre>
      </details>
    </div>
  );
}

/** Offered once, after a design is imported. Skipping it leaves the project as it was created. */
export function DesignStart({ plan, agentName, onApply, onSkip }: Props) {
  const { screens, look } = plan;
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(screens.slice(0, CHOSEN_AT_FIRST).map(({ path }) => path)));
  const [colors, setColors] = useState(look !== null);
  const [implement, setImplement] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const picked = screens.filter(({ path }) => chosen.has(path));

  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);

  function toggle(path: string) {
    setChosen((current) => {
      const next = new Set(current);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  }

  async function apply() {
    setBusy(true);
    setError("");
    try {
      await onApply({ screens: picked, colors, implement: implement && picked.length > 0 });
    } catch (err) {
      setError(String(err).replace(/^Invalid input: /, ""));
      setBusy(false);
    }
  }

  return (
    <dialog ref={dialog} className="figmify-dialog" aria-labelledby={title}
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onSkip();
      }}>
      <div className="shrink-0 px-6 pt-6 pb-4">
        <h2 id={title} className="text-base font-semibold text-ink">Começar pelas telas do design</h2>
        <p className="mt-1 text-[13px] leading-relaxed text-body">
          O projeto está pronto. Se quiser, o app já pode abrir com as páginas e as cores do arquivo importado.
        </p>
      </div>
      <div className="figmify-scroll min-h-0 flex-1 overflow-y-auto px-6 pb-5">
      <fieldset disabled={busy} className="min-w-0 space-y-6 text-[13px] text-body">
        {screens.length > 0 && (
          <section aria-labelledby={`${title}-screens`}>
            <div className="flex items-baseline justify-between gap-3">
              <h3 id={`${title}-screens`} className="font-semibold text-ink">Páginas</h3>
              <button type="button" className="rounded text-xs font-medium text-accent hover:underline"
                onClick={() => setChosen(new Set(picked.length === screens.length ? [] : screens.map(({ path }) => path)))}>
                {picked.length === screens.length ? "Desmarcar todas" : "Marcar todas"}
              </button>
            </div>
            <p className="mt-0.5 text-xs text-muted">
              Cada tela ganha um endereço e uma página com o nome dela, ainda por implementar.
              {screens.length > CHOSEN_AT_FIRST && ` O arquivo tem ${screens.length} telas, e as ${CHOSEN_AT_FIRST} primeiras estão marcadas.`}
            </p>
            <ul className="mt-3 grid gap-2 sm:grid-cols-2">
              {screens.map(({ path, name }) => (
                <li key={path}>
                  <label className={`${option} h-full rounded-lg border border-line bg-panel px-3 py-2 hover:border-accent/60`}>
                    <input type="checkbox" className={box} checked={chosen.has(path)} onChange={() => toggle(path)} />
                    <span className="min-w-0">
                      <span className="block truncate font-medium text-ink" title={name}>{name}</span>
                      <code className="block truncate font-mono text-[11px] text-muted">#{path}</code>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
          </section>
        )}
        {look && (
          <section aria-labelledby={`${title}-colors`}>
            <h3 id={`${title}-colors`} className="mb-2 font-semibold text-ink">Cores</h3>
            <label className={option}>
              <input type="checkbox" className={box} checked={colors} onChange={() => setColors(!colors)} />
              <span>Usar as cores e o modo do design no app</span>
            </label>
            {colors && <LookPreview look={look} />}
          </section>
        )}
        {screens.length > 0 && (
          <section aria-labelledby={`${title}-agent`}>
            <h3 id={`${title}-agent`} className="mb-2 font-semibold text-ink">Implementação</h3>
            <label className={option}>
              <input type="checkbox" className={box} checked={implement && picked.length > 0} disabled={picked.length === 0}
                onChange={() => setImplement(!implement)} />
              <span>
                Implementar as páginas marcadas com {agentName}, uma de cada vez
                <span className="mt-0.5 block text-xs text-muted">
                  São {picked.length === 1 ? "1 pedido" : `${picked.length} pedidos`} ao agente em Code. Você acompanha e pode parar quando quiser.
                </span>
              </span>
            </label>
          </section>
        )}
      </fieldset>
      </div>
      {error && <p role="alert" className="shrink-0 px-6 pb-3 text-[13px] text-danger">{error}</p>}
      <div className="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
        {busy && (
          <p role="status" className="mr-auto flex items-center gap-2 font-normal text-body">
            <LoaderCircle size={15} className="motion-safe:animate-spin" aria-hidden="true" />Escrevendo os arquivos…
          </p>
        )}
        <button type="button" disabled={busy} className="rounded-lg px-4 py-2 enabled:hover:bg-hover" onClick={onSkip}>Pular</button>
        <button type="button" disabled={busy || (!picked.length && !colors)} onClick={() => void apply()}
          className="rounded-lg bg-action px-4 py-2 text-white enabled:hover:bg-action-hover">
          Aplicar ao app
        </button>
      </div>
    </dialog>
  );
}
