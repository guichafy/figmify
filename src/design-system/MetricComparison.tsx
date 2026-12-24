import { useState } from "react";
import { ChevronDown, Radius, Space, Type } from "lucide-react";
import type { ComponentStylePlan, MetricKey, MetricValues } from "../types";
import { metricLabels, paddingKeys, radiusKeys, sameValue, textKeys } from "../lib/connectMetrics";
import type { StyleEvidence } from "../lib/connectColor";
import { ComponentStyleFix, type StyleChanges, type StyleFixes } from "./ComponentStyleFix";

const groups = [
  { title: "Tipografia", Icon: Type, keys: textKeys },
  { title: "Espaçamentos", Icon: Space, keys: [...paddingKeys, "rowGap", "columnGap"] },
  { title: "Raio dos cantos", Icon: Radius, keys: radiusKeys },
] as const;

type Row = {
  group: string;
  key: MetricKey;
  label: string;
  keys: MetricKey[];
  target?: string | null;
  actual?: string | null;
  different: boolean;
};

export function metricRows(targets: MetricValues, measured: MetricValues, plan: ComponentStylePlan | null, evidence: StyleEvidence | null) {
  const rows: Row[] = [];
  for (const group of groups) {
    const seen = new Set<MetricKey>();
    for (const key of group.keys) {
      if (seen.has(key) || targets[key] === undefined) continue;
      const target = targets[key];
      const actual = measured[key];
      const different = !!target && !!actual && !sameValue(target, actual);
      let keys: MetricKey[] = [key];
      let label = metricLabels[key];
      if (key.startsWith("padding") || key.startsWith("border")) {
        const padding = key.startsWith("padding");
        const all = padding ? paddingKeys : radiusKeys;
        const editFor = (k: MetricKey) => evidence?.matches.filter((index) =>
          plan?.edits[index]?.metric?.affects.includes(k)).join(",");
        // Group identical sides only if one action can operate on the entire group.
        const same = (k: MetricKey) => targets[k] === target && measured[k] === actual && (!different || editFor(key) === editFor(k));
        if (all.every(same)) {
          keys = [...all];
          label = padding ? "Padding" : "Raio";
        } else if (padding) {
          const vertical = key === "paddingTop" || key === "paddingBottom";
          const pair: MetricKey[] = vertical ? ["paddingTop", "paddingBottom"] : ["paddingLeft", "paddingRight"];
          if (pair.every(same)) {
            keys = pair;
            label = vertical ? "Padding vertical" : "Padding horizontal";
          }
        }
      }
      keys.forEach((k) => seen.add(k));
      rows.push({ group: group.title, label, keys, key, target, actual, different });
    }
  }
  return rows;
}

interface Props {
  rows: Row[];
  changes: StyleChanges;
  fixes: StyleFixes;
}

export function MetricComparison({ rows, changes, fixes }: Props) {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  return (
    <section aria-label="Medidas do componente" className="divide-y divide-line overflow-hidden rounded-xl border border-line bg-panel text-xs text-body">
      {groups.map(({ title, Icon }) => {
        const entries = rows.filter((r) => r.group === title);
        if (!entries.length) return null;
        const count = entries.filter((r) => r.different).length;
        const unknown = entries.filter((r) => !r.target || !r.actual).length;
        const open = expanded[title] ?? (count > 0 || unknown > 0);
        return (
          <section key={title} aria-label={title}>
            <button type="button" className="flex w-full items-center gap-2 px-4 py-3 text-ink hover:bg-hover"
              aria-expanded={open} onClick={() => setExpanded({ ...expanded, [title]: !open })}>
              <Icon size={15} className="text-muted" />
              <span className="mr-auto font-semibold">{title}</span>
              {unknown > 0 && <span className="text-muted">{unknown} sem comparação</span>}
              {count > 0 ? <span className="font-medium text-warning">{count} {count === 1 ? "diferença" : "diferenças"}</span>
                : !unknown && <span className="text-success">Tudo igual</span>}
              <ChevronDown size={14} className={open ? "rotate-180" : ""} />
            </button>
            {open && entries.map(({ key, label, target, actual, different }) => (
              <div key={key}>
                <div className="grid grid-cols-[1.25fr_1fr_1fr_1fr] items-center gap-2 px-4 py-2">
                  <span>{label}</span>
                  <span className="wrap-anywhere text-muted">Figma <code className="text-ink">{target ?? "—"}</code></span>
                  <span className="wrap-anywhere text-muted">React <code className="text-ink">{actual ?? "—"}</code></span>
                  <strong className={!target || !actual ? "text-muted" : different ? "text-warning" : "text-success"}>
                    {!target || !actual ? "Sem comparação" : different ? "Diferente" : "Igual"}
                  </strong>
                </div>
                {different && <ComponentStyleFix changes={changes} fix={fixes.rows.get(key)} />}
              </div>
            ))}
          </section>
        );
      })}
    </section>
  );
}
