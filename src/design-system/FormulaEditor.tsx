import type { ColorFormula, DesignToken, ParsedFigDocument } from "../types";

function colors(doc: ParsedFigDocument | undefined, token: DesignToken) {
  return doc?.variables.filter((v) => v.collectionId === token.collectionId && v.valueType === "COLOR" && v.id !== token.id) ?? [];
}

export function formulaAt(doc: ParsedFigDocument | undefined, token: DesignToken, mode: string) {
  const collection = doc?.variableCollections?.find((c) => c.id === token.collectionId);
  const mid = collection?.modes.find((m) => m.name === mode)?.modeId ?? mode;
  const variable = doc?.variables.find((v) => v.id === token.id);
  return variable?.colorFormulas?.[mid];
}

export function FormulaEditor({ doc, token, value, onChange }: {
  doc?: ParsedFigDocument;
  token: DesignToken;
  value?: ColorFormula;
  onChange: (v?: ColorFormula) => void;
}) {
  const choices = colors(doc, token);
  if (!choices.length) return null;
  const field = "max-w-36 rounded border border-line bg-workspace p-1 text-[11px] text-ink";
  const base = value?.base ?? choices[0].id;
  const percent = value && value.kind !== "alias" ? value.percent : 50;
  const options = choices.map((v) => <option key={v.id} value={v.id}>{v.name}</option>);
  return <div className="flex flex-wrap items-center gap-1">
    <select className={field} aria-label="Tipo de cor" value={value?.kind ?? "fixed"} onChange={(e) => {
      const kind = e.target.value;
      if (kind === "alpha") onChange({ kind, base, percent });
      else if (kind === "alias") onChange({ kind, base });
      else if (kind === "mix") onChange({ kind, base, percent, other: choices.find((v) => v.id !== base)?.id ?? base });
      else onChange();
    }}>
      <option value="fixed">Cor fixa</option><option value="alias">Alias</option><option value="alpha">Alpha</option><option value="mix">Mix</option>
    </select>
    {value && <>
      <select className={field} aria-label="Cor de origem" value={value.base} onChange={(e) => onChange({ ...value, base: e.target.value })}>{options}</select>
      {value.kind === "mix" && <select className={field} aria-label="Segunda cor" value={value.other} onChange={(e) => onChange({ ...value, other: e.target.value })}>{options}</select>}
      {value.kind !== "alias" && <label>{value.kind === "mix" ? "Segunda cor" : "Opacidade"} <input className={field + " w-14"} type="number" min={0} max={100} value={percent}
        onChange={(e) => onChange({ ...value, percent: Number(e.target.value) })} />%</label>}
    </>}
  </div>;
}
