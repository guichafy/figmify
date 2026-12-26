import { useState } from "react";
import type { ShadcnThemeDraft } from "../lib/shadcnTheme";
import { contrastFor, contrastPairs, toOklch } from "../lib/themeStudio";
import type { ShadcnThemePreview } from "../types";

const field = "rounded-md border border-line bg-workspace p-1 text-xs text-ink";

export function ThemeStudio({ draft, preview, change }: {
  draft: ShadcnThemeDraft;
  preview: ShadcnThemePreview;
  change: (changes: Partial<ShadcnThemeDraft>) => void;
}) {
  const [token, setToken] = useState("--primary");
  const [mode, setMode] = useState<"light" | "dark">("light");
  const [invert, setInvert] = useState(false);
  const tokens = mode === "light" ? preview.lightTokens : preview.darkTokens;
  const color = draft.swatches?.[mode]?.[token] ?? toOklch(tokens[token] ?? "#000000");
  const other = mode === "light" ? "dark" : "light";
  return (
    <fieldset className="space-y-2 rounded-xl border border-line p-3 text-[11px] text-body">
      <legend className="px-1 font-semibold">Editar em OKLCH</legend>
      <div className="flex items-center gap-2">
        <span className="size-5 rounded border border-line" style={{ backgroundColor: tokens[token] }} />
        <select aria-label="Cor semântica" className={field + " min-w-0 flex-1"} value={token} onChange={(e) => setToken(e.target.value)}>
          {Object.keys(tokens).map((name) => <option key={name}>{name}</option>)}
        </select>
        <select aria-label="Modo de edição da cor" className={field} value={mode} onChange={(e) => setMode(e.target.value as typeof mode)}>
          <option value="light">Light</option><option value="dark">Dark</option>
        </select>
      </div>
      {([["l", "Luminosidade", 1, .001], ["c", "Croma", .4, .001], ["h", "Matiz", 360, 1], ["a", "Opacidade", 1, .01]] as const)
        .map(([channel, label, max, step]) => (
          <label key={channel} className="grid grid-cols-[85px_1fr_44px] items-center gap-2">
            {label}
            <input type="range" aria-label={label} className="min-w-0 accent-action" min="0" max={max} step={step} value={color[channel]}
              onChange={(e) => {
                const next = { ...color, [channel]: e.target.valueAsNumber };
                change({ swatches: {
                  ...draft.swatches,
                  [mode]: { ...draft.swatches?.[mode], [token]: next },
                  ...(invert ? { [other]: { ...draft.swatches?.[other], [token]: { ...next, l: Number((1 - next.l).toFixed(4)) } } } : {}),
                } });
              }} />
            <span className="text-right tabular-nums">{color[channel]}</span>
          </label>
        ))}
      <label className="flex items-center gap-2"><input type="checkbox" checked={invert} onChange={(e) => setInvert(e.target.checked)} />Inverter luminosidade no outro modo ao editar</label>
      <div className="flex flex-wrap items-center gap-2">
        <label>Fonte <select aria-label="Fonte" className={field} value={draft.font ?? ""} onChange={(e) => change({ font: e.target.value || undefined })}>
          <option value="">Do estilo</option>
          {["Inter", "JetBrains Mono", "Arial", "Georgia", "system-ui"].map((font) => <option key={font}>{font}</option>)}
        </select></label>
        <label>Sombras <select aria-label="Sombras" className={field} value={draft.shadow ?? ""} onChange={(e) => change({ shadow: e.target.value ? Number(e.target.value) : undefined })}>
          <option value="">Do estilo</option><option value="0">Sem sombra</option><option value="1">Suaves</option><option value="3">Médias</option><option value="6">Fortes</option>
        </select></label>
        <button className="text-accent hover:underline" onClick={() => change({ swatches: {}, font: undefined, shadow: undefined })}>Limpar ajustes</button>
      </div>
    </fieldset>
  );
}

export function ThemeReport({ preview }: { preview: ShadcnThemePreview }) {
  return <>
    <table className="w-full text-left text-[11px] tabular-nums text-body">
      <caption className="mb-1 text-left font-semibold">Contraste WCAG · texto normal</caption>
      <thead><tr><th>Par</th><th>Light</th><th>Dark</th></tr></thead>
      <tbody>{contrastPairs.map((key) => (
        <tr key={key} className="border-t border-line"><td className="py-1" title={key === "background" ? "foreground" : key + "-foreground"}>{key}</td>
          {[preview.lightTokens, preview.darkTokens].map((tokens, index) => {
            const result = contrastFor(tokens, key);
            return <td key={index} className={result?.grade === "Falha" ? "text-danger" : ""}>{result ? `${result.ratio.toFixed(2)} ${result.grade}` : "—"}</td>;
          })}
        </tr>
      ))}</tbody>
    </table>
    <p className="text-[10px] text-muted">AA ≥ 4,5∶1 · AAA ≥ 7∶1</p>
  </>;
}

export function ThemeChanges({ preview }: { preview: ShadcnThemePreview }) {
  return <section className="space-y-1 rounded-lg border border-line p-2 text-[11px] text-body">
    <h3 className="font-semibold">Alterações no .fig ({preview.changes.length})</h3>
    <div className="figmify-scroll max-h-40 overflow-auto">
      {preview.changes.map((item) => <div key={item.mode + item.token} className="border-t border-line py-1">
        <code>{item.mode} · {item.token}</code>
        <div className="break-all">{item.before ?? "Novo"} → {item.after}</div>
      </div>)}
    </div>
    {preview.ignoredTokens.length > 0 && <p className="break-words text-muted">Ignorados · {preview.ignoredTokens.join(", ")}</p>}
  </section>;
}
