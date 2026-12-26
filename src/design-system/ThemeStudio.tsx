import { useState } from "react";
import type { ShadcnThemeDraft } from "../lib/shadcnTheme";
import { formatContrast, toOklch } from "../lib/themeStudio";
import type { ShadcnThemePreview, ThemeContrastPair, ThemeSample } from "../types";

const field = "rounded-md border border-line bg-workspace p-1 text-xs text-ink";

export function ThemeStudio({ draft, preview, token, select, colorReady, change }: {
  token: string;
  select: (name: string) => void;
  draft: ShadcnThemeDraft;
  preview: ThemeSample;
  colorReady: boolean;
  change: (changes: Partial<ShadcnThemeDraft>) => void;
}) {
  const mode = draft.previewMode;
  const [invert, setInvert] = useState(false);
  const tokens = mode === "light" ? preview.lightTokens : preview.darkTokens;
  const fixed = draft.contrastFixes?.[mode]?.[token];
  const color = fixed ? toOklch(fixed) : draft.swatches?.[mode]?.[token] ?? toOklch(tokens[token] ?? "#000000");
  const other = mode === "light" ? "dark" : "light";
  return (
    <fieldset className="space-y-2 rounded-xl border border-line p-3 text-[11px] text-body">
      <legend className="px-1 font-semibold">Editar em OKLCH</legend>
      <div className="flex items-center gap-2">
        <span className="size-5 rounded border border-line" style={{ backgroundColor: colorReady ? tokens[token] : undefined }} />
        <select aria-label="Cor semântica" className={field + " min-w-0 flex-1"} value={token} onChange={(e) => select(e.target.value)}>
          {Object.keys(tokens).map((name) => <option key={name}>{name}</option>)}
        </select>
        <select aria-label="Modo de edição da cor" className={field} value={mode} onChange={(e) => change({ previewMode: e.target.value as typeof mode })}>
          <option value="light">Claro</option><option value="dark">Escuro</option>
        </select>
      </div>
      {([["l", "Luminosidade", 1, .001], ["c", "Croma", .4, .001], ["h", "Matiz", 360, 1], ["a", "Opacidade", 1, .01]] as const)
        .map(([channel, label, max, step]) => (
          <label key={channel} className={`grid grid-cols-[85px_1fr_44px] items-center gap-2 ${colorReady ? "" : "invisible"}`}>
            {label}
            <input type="range" disabled={!colorReady} aria-label={label} className="min-w-0 accent-action" min="0" max={max} step={step} value={color[channel]}
              onChange={(e) => {
                const next = { ...color, [channel]: e.target.valueAsNumber };
                const contrastFixes = { ...draft.contrastFixes };
                for (const side of invert ? [mode, other] as const : [mode] as const) {
                  contrastFixes[side] = { ...contrastFixes[side] };
                  delete contrastFixes[side][token];
                }
                change({ contrastFixes, swatches: {
                  ...draft.swatches,
                  [mode]: { ...draft.swatches?.[mode], [token]: next },
                  ...(invert ? { [other]: { ...draft.swatches?.[other], [token]: { ...next, l: Number((1 - next.l).toFixed(4)) } } } : {}),
                } });
              }} />
            <span className="text-right tabular-nums">{color[channel]}</span>
          </label>
        ))}
      <label className="flex items-center gap-2"><input type="checkbox" checked={invert} onChange={(e) => setInvert(e.target.checked)} />Inverter luminosidade no outro modo ao editar</label>
    </fieldset>
  );
}

const elements: Record<string, string> = {
  "--foreground": "Página", "--primary-foreground": "Botão principal", "--secondary-foreground": "Botão secundário",
  "--card-foreground": "Cartão", "--popover-foreground": "Painel flutuante", "--muted-foreground": "Texto suave",
  "--accent-foreground": "Destaque", "--destructive-foreground": "Erro", "--sidebar-foreground": "Barra lateral",
  "--input": "Borda do campo", "--ring": "Foco",
};
const modeLabel = { light: "Claro", dark: "Escuro" };
const grades = { fail: "Falha", pass: "Passa", AA: "AA", AAA: "AAA" };

export function ContrastSummary({ preview, open }: { preview: ShadcnThemePreview; open: () => void }) {
  const failures = preview.contrastPairs.filter((pair) => pair.grade === "fail");
  const first = failures[0];
  return <button type="button" onClick={open} aria-label="Ver contraste da proposta" aria-describedby="contrast-result"
    className="flex w-full flex-wrap items-center justify-between gap-x-2 rounded-lg border border-line bg-panel px-3 py-2 text-left text-xs font-medium hover:border-edge">
    <span id="contrast-result" className={first ? "text-warning" : "text-body"}>
      {first ? <>Contraste baixo · {elements[first.foreground] ?? first.foreground} · {modeLabel[first.mode]} · {formatContrast(first.ratio)}
        {failures.length > 1 && ` (+${failures.length - 1})`}</>
        : `Contraste da proposta · ${preview.contrastPairs.length} pares verificados`}
    </span>
    <span className="text-accent">{first ? "Conferir" : "Ver pares"}</span>
  </button>;
}

export function ThemeReport({ preview, fixes, importing, adjust, edit }: {
  preview: ShadcnThemePreview; fixes: ShadcnThemeDraft["contrastFixes"]; importing: boolean;
  adjust: (pair: ThemeContrastPair, undo: boolean) => void;
  edit: (pair: ThemeContrastPair, token: string) => void;
}) {
  const pairs = preview.contrastPairs;
  const action = "block rounded text-left text-[11px] font-medium text-accent hover:underline";
  const cell = (pair: ThemeContrastPair) => {
    const { foreground, background, mode, suggestion, grade } = pair;
    const label = foreground + " · " + modeLabel[mode];
    return <td key={mode} id={`contrast-${mode}-${foreground}`} className="py-2 align-top">
      <span className={grade === "fail" ? "font-semibold text-danger" : ""}>{formatContrast(pair.ratio)} {grades[grade]}</span>
      {!importing && <>
        {fixes?.[mode]?.[foreground] && <button type="button" className={action} aria-label={"Desfazer correção de " + label}
          onClick={() => adjust(pair, true)}>Desfazer</button>}
        {suggestion && <button type="button" className={action + " mt-1"} aria-label={"Usar " + suggestion.color + " em " + label}
          onClick={() => adjust(pair, false)}>Usar {suggestion.color}<br />→ {formatContrast(suggestion.ratio)}</button>}
        {grade === "fail" && !suggestion && <>
          <button type="button" className={action} aria-label={"Editar " + label}
            onClick={() => edit(pair, foreground)}>Editar {pair.minimum === 3 ? "indicador" : "texto"}</button>
          <button type="button" className={action} aria-label={`Editar ${background} para ${label}`}
            onClick={() => edit(pair, background)}>Editar fundo</button>
        </>}
      </>}
    </td>;
  };
  const group = (minimum: number, title: string) => {
    const rows = pairs.filter((pair) => pair.minimum === minimum);
    return <tbody>
      <tr><th colSpan={3} className="bg-workspace px-1 py-1.5 font-medium">{title}</th></tr>
      {[...new Set(rows.map((p) => p.foreground))].map((token) => {
        const pair = rows.filter((p) => p.foreground === token);
        return <tr key={token} className="border-t border-line">
          <th scope="row" className="py-2 pr-1 text-left align-top font-medium">
            {elements[token] ?? token}
            <span className="block break-words text-[10px] font-normal text-muted">{token} sobre <span className="whitespace-nowrap">{pair[0].background}</span></span>
          </th>
          {(["light", "dark"] as const).map((mode) => {
            const result = pair.find((p) => p.mode === mode);
            return result ? cell(result) : <td key={mode}>—</td>;
          })}
        </tr>;
      })}
    </tbody>;
  };
  return <>
    {importing && <p>Incorpore a importação para ajustar o contraste.</p>}
    <table className="w-full table-fixed text-left text-[11px] tabular-nums text-body">
      <caption className="mb-1 text-left font-semibold">Contraste WCAG · pares avaliados</caption>
      <thead className="sticky top-0 bg-panel"><tr><th className="w-[44%] py-1">Par avaliado</th><th>Claro</th><th>Escuro</th></tr></thead>
      {group(4.5, "Texto normal · AA ≥ 4,5∶1 · AAA ≥ 7∶1")}
      {group(3, "Borda e foco · mínimo 3∶1")}
    </table>
  </>;
}

export function ThemeChanges({ preview }: { preview: ShadcnThemePreview }) {
  const rows = (changes: ShadcnThemePreview["changes"]) => changes.map((item) => (
    <div key={JSON.stringify([item.docId, item.collectionId, item.frameId, item.variableId, item.mode, item.token])}
      className="break-words border-t border-line py-1">
      <div>{[item.docName, item.frameName, item.mode, item.token].filter(Boolean).join(" · ")}</div>
      {item.conversion && <strong className="text-warning">{item.conversion} será convertido em valor fixo</strong>}
      {item.derived && <span>{/^--(size-control|spacing|radius)/.test(item.token) ? "Recalculado pelo alias" : "Recalculado pela fórmula"}</span>}
      <div className="break-all">{item.before ?? "Novo"} → {item.after}</div>
    </div>
  ));
  return <section className="space-y-1 rounded-lg border border-line p-2 text-[11px] text-body">
    <h3 className="font-semibold">Alterações no .fig ({preview.changes.length})</h3>
    <div className="figmify-scroll max-h-48 overflow-auto">
      {rows(preview.changes)}
      {preview.affectedFrames.length > 0 && <>
        <h4 className="mt-2 font-semibold">Quadros e camadas afetados</h4>
        {preview.affectedFrames.map((f) => <div key={JSON.stringify([f.docId, f.frameId])}>{f.docName} · {f.frameName}</div>)}
      </>}
      {preview.profileChanges.length > 0 && <>
        <h4 className="mt-2 font-semibold">Referências do perfil em memória</h4>
        {rows(preview.profileChanges)}
      </>}
    </div>
    {preview.warnings.map((warning) => <p key={warning}>{warning}</p>)}
    {preview.ignoredTokens.length > 0 && <p className="break-words text-muted">Ignorados · {preview.ignoredTokens.join(", ")}</p>}
  </section>;
}
