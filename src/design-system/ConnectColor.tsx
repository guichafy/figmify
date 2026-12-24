import { Fragment, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import { figmaMetrics } from "../lib/connectMetrics";
import { MetricComparison, metricRows } from "./MetricComparison";
import type { MetricValues, DesignSystemProfile, DesignToken, FigNode, RepoTokenEntry, UpdateDsTokenConfigInput } from "../types";
import { figmaColors, matchingColorToken, resolveRepoColor, solidBackground, type ComponentColors, type StyleEvidence } from "../lib/connectColor";
import { StyleBatchReview } from "./StyleBatchReview";
import { ComponentStyleFix, useStyleFixes, type Difference, type StyleChanges } from "./ComponentStyleFix";
import { api } from "../lib/tauri";

export interface ColorActions {
  tokens: DesignToken[];
  active: boolean;
  onOpenTokens: (filter?: string) => void;
  onAdjustColor: (prompt: string) => void;
  onSaveTokenConfig: (input: UpdateDsTokenConfigInput) => Promise<void>;
}

// Compare opaque sRGB pixels, including literals such as oklch() used by Tailwind.
function toHex(value: string | null) {
  if (!value || !/^(?:#[\da-f]{3,8}|(?:rgba?|hsla?|oklch|oklab)\([\d.,%+\s/-]+\))$/i.test(value) ||
    !CSS.supports("color", value)) return null;
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return null;
  ctx.fillStyle = value;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
  return a === 255 ? "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase() : null;
}

function swatch(color: string) {
  return <span className="inline-flex items-center gap-1.5 font-mono text-ink">
    <span className="size-4 rounded border border-line" style={{ backgroundColor: color }} />{color}
  </span>;
}

export function useConnectColor({ measured, metrics, changes, evidence, node, profile, component, importPath, tokens, active, onAdjustColor, onOpenTokens, onSaveTokenConfig, notify }: ColorActions & {
  measured: ComponentColors | null;
  metrics: MetricValues | null;
  evidence: StyleEvidence | null;
  changes: StyleChanges;
  node?: FigNode;
  profile: DesignSystemProfile | null;
  component: string;
  importPath: string;
  notify: (message: string) => void;
}) {
  const fill = solidBackground(node);
  const [colors, setColors] = useState<RepoTokenEntry[]>([]);
  const [revision, setRevision] = useState(0);
  const [status, setStatus] = useState("");
  const [choice, setChoice] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const enabled = active && !!fill;
  useEffect(() => {
    if (!enabled) return;
    let canceled = false;
    setChoice(null);
    setColors([]);
    setStatus("Lendo cores…");
    api.scanRepoTokens().then((scan) => {
      if (canceled) return;
      const found = scan.repoTokens.filter((item) => item.tokenType === "color");
      setColors(found);
      setStatus(found.length ? "" : "Nenhum token de cor detectado.");
    }).catch(() => {
      if (!canceled) setStatus("Não foi possível ler as cores do projeto.");
    });
    return () => { canceled = true; };
  }, [enabled, revision]);
  useEffect(() => {
    setChoice(null);
  }, [node?.id, node?.docId, fill?.hex, component, importPath]);

  const matched = fill && matchingColorToken(tokens, fill.hex, fill.variable);
  const slug = fill?.hex.slice(1).toLowerCase();
  // A literal paint can become a local reference only through an explicit save.
  const reference: DesignToken | null = fill && !matched && !fill.variable &&
    !tokens.some((item) => item.cssVar === `--observed-${slug}`) ? {
      id: `observed-${slug}`, name: `Observed/${slug}`, cssVar: `--observed-${slug}`,
      collection: "Cores observadas", tokenType: "color", value: fill.hex,
      sourceDoc: node?.docId ?? "", sourceKind: "profile",
    } : null;
  const token = matched ?? reference;
  const config = profile?.tokenConfig;
  const mapping = config?.mappings.find((m) => m.figmaTokenName.toLowerCase() === token?.name.toLowerCase());
  const mapped = mapping?.codeToken ?? token?.mappedCodeToken;
  const mode = Object.entries(token?.modeValues ?? {}).find(([, value]) => value.toUpperCase() === fill?.hex)?.[0];
  const code = mapped?.replace(/^var\((--[\w-]+)\)$/, "$1");
  const candidates = colors.filter((item) => item.name === code);
  const matching = candidates.filter((item) => item.mode === mode);
  const linked = candidates.length === 1 ? candidates[0] : matching.length === 1 ? matching[0] : null;
  const suggested = useMemo(() => {
    if (mapped || !fill) return null;
    const exact = colors.filter((item) => item.value.toUpperCase() === fill.hex);
    return exact.length === 1 ? exact[0] : null;
  }, [colors, mapped, fill?.hex]);
  const selected = choice === null ? linked : colors[Number(choice)] ?? null;
  const hex = useMemo(() => selected && toHex(resolveRepoColor(selected, colors)), [selected, colors]);
  const button = "rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs font-medium text-body hover:border-accent disabled:opacity-50";

  async function save() {
    if (!config || !selected || !token) return;
    setSaving(true);
    try {
      const next = {
        id: mapping?.id ?? `manual-${token.cssVar.replace(/^--/, "")}`,
        figmaTokenName: token.name, figmaCollection: token.collection || null,
        tokenType: token.tokenType, codeToken: selected.name, modeValues: token.modeValues ?? {},
        usageHint: selected.name.startsWith("--") ? `var(${selected.name})` : null,
        source: "manual", notes: mapping?.notes ?? null,
      };
      await onSaveTokenConfig({
        tokenConfig: { ...config, mappings: [...config.mappings.filter((m) => m !== mapping), next] },
        ...(reference ? { referenceTokens: [...(profile?.referenceTokens ?? []), reference] } : {}),
      });
      notify("Vínculo salvo em Tokens. Os estilos do projeto permanecem iguais.");
    } catch (err) {
      notify(String(err));
    } finally {
      setSaving(false);
    }
  }

  const figma = useMemo(() => node && figmaColors(node), [node]);
  const design = useMemo(() => node && figmaMetrics(node), [node]);
  const rows = design && metrics ? metricRows(design.values, metrics, changes.plan, evidence) : [];
  const channels = [["background", "Fundo"], ["text", "Texto"], ["border", "Borda"]] as const;
  const readings = channels.filter(([key]) => figma?.[key] || measured?.[key]);
  const differences: Difference[] = [];
  for (const [channel, label] of readings) {
    const target = figma?.[channel];
    const actual = measured?.[channel];
    if (!target || !actual || target === actual) continue;
    const reference = channel !== "background" ? matchingColorToken(tokens, target) : null;
    const preferred = channel === "background" ? selected?.name ?? code : config?.mappings.find(
      (m) => m.figmaTokenName === reference?.name)?.codeToken ?? reference?.mappedCodeToken;
    differences.push({ channel, label, target, actual, preferred });
  }
  for (const { key, label, target, actual, different } of rows) {
    if (!design || !different || !target || !actual) continue;
    const affected = evidence?.matches.map((index) => changes.plan?.edits[index]?.metric)
      .find((metric) => metric?.affects.includes(key))?.affects ?? [key];
    const names = affected.filter((k) => design.values[k] != null).map((k) => design.bindings[k]);
    const name = new Set(names).size === 1 ? names[0] : undefined;
    const match = name && tokens.find((t) => [t.id, t.name, t.cssVar].includes(name));
    const preferred = name && (config?.mappings.find((m) => m.figmaTokenName === (match ? match.name : name))?.codeToken
      ?? (match ? match.mappedCodeToken ?? match.cssVar : null));
    differences.push({ channel: key, label, target, actual, preferred });
  }
  const layer = JSON.stringify([node?.docId, node?.id, profile?.id]);
  const fixes = useStyleFixes(changes, evidence, differences, design?.values ?? {}, layer);
  return (
    <div className="space-y-2">
      {active && <StyleBatchReview key={layer} changes={changes} fixes={fixes} component={component} />}
      {figma && measured && (
        <section aria-label="Cores medidas no React" className="overflow-hidden rounded-xl border border-line bg-panel text-xs text-body">
          <div className="flex items-center justify-between gap-3 border-b border-line px-4 py-2.5">
            <h2 className="font-semibold text-ink">Cores da instância React</h2>
            <span className="text-muted">Estilos calculados pelo navegador · sRGB</span>
          </div>
          {readings.map(([key, label]) => {
            const target = figma[key];
            const actual = measured[key];
            const comparable = !!target && !!actual;
            return (
              <Fragment key={key}>
                <div className="grid grid-cols-[1fr_2fr_2fr_1.5fr] items-center gap-2 px-4 py-2">
                  <span className="font-medium">{label}</span>
                  <span className="flex items-center gap-2">Figma {target ? swatch(target) : "—"}</span>
                  <span className="flex items-center gap-2">React {actual ? swatch(actual) : "—"}</span>
                  <strong className={!comparable ? "text-muted" : target === actual ? "text-success" : "text-warning"}>
                    {!comparable ? "Sem comparação" : target === actual ? "Igual" : "Diferente"}
                  </strong>
                </div>
                {target && actual && target !== actual && (
                  <ComponentStyleFix changes={changes} fix={fixes.rows.get(key)} />
                )}
              </Fragment>
            );
          })}
          {!readings.length && <p className="px-4 py-2">Nenhuma cor sólida opaca para comparar.</p>}
        </section>
      )}
      {design && rows.length > 0 && (
        <MetricComparison rows={rows} changes={changes} fixes={fixes} />
      )}
      <section aria-label="Token de fundo" className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-xl border border-line bg-panel px-4 py-3 text-xs text-muted">
        {fill ? <>
          <div className="flex items-center gap-2">
            <strong className="text-body">Fundo no Figma</strong>{swatch(fill.hex)}
            <span className="max-w-40 truncate" title={matched?.name}>{matched?.name ?? "Cor da camada"}</span>
          </div>
          <div className="flex items-center gap-2">
            <select aria-label="Token de cor no código" className="max-w-60 rounded-md border border-line bg-workspace px-2 py-1.5 text-body"
              value={selected ? colors.indexOf(selected) : ""} onChange={(event) => {
                setChoice(event.target.value || null);
              }}>
              <option value="">{status || (mapped ? `${mapped} · verificar modo ou origem` : "Escolher token do código")}</option>
              {colors.map((item, i) => <option key={i} value={i}>{item.name} · {item.mode} · {item.value} · {item.filePath}</option>)}
            </select>
            <button aria-label="Reler cores do repositório" onClick={() => { changes.refresh(); setRevision((v) => v + 1); }}><RefreshCw size={14} /></button>
            {!selected && suggested && <button className={button} onClick={() => {
              setChoice(String(colors.indexOf(suggested)));
            }}>Usar {suggested.name} · mesma cor</button>}
            {hex && swatch(hex)}
            {hex ? <strong className={hex === fill.hex ? "text-success" : "text-warning"}>
              {hex === fill.hex ? "Token igual ao Figma" : "Token diferente do Figma"}
            </strong> : selected && "Cor não resolvida"}
          </div>
          {selected && token && selected.name !== code && <button className={button} disabled={saving || !config} onClick={save}>
            {reference ? "Criar referência e vincular" : mapping ? "Atualizar vínculo de cor" : "Vincular cor"}
          </button>}
        </> : <span>Sem fundo sólido opaco para vincular.</span>}
        {(fill || differences.length > 0) && <button className={button} onClick={() => onAdjustColor(
          [
            `Confira os estilos de ${component} em ${importPath} para “${node?.name}”.`,
            ...differences.map(({ label, target, actual }) => label + " no Figma " + target + " e no React " + actual),
            fill && `Fundo no Figma ${fill.hex}${matched ? " (" + matched.name + ")" : ""}.`,
            selected && `Verifique ${selected.name} em ${selected.filePath} no modo ${selected.mode} (${selected.value}).`,
            "Use os tokens do Design System, preserve outras variantes e modos e valide os estilos renderizados.",
          ].filter(Boolean).join("\n")
        )}>Pedir ajuste ao agente</button>}
        <button className="ml-auto font-medium text-accent" onClick={() => onOpenTokens(matched?.name ?? fill?.hex)}>Ver em Tokens</button>
      </section>
    </div>
  );
}
