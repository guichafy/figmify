import { useEffect, useState } from "react";
import { ArrowRight, RefreshCw, Undo2 } from "lucide-react";
import { colorSuggestions, replacementFor, type StyleEvidence, type ComponentColors } from "../lib/connectColor";
import { api } from "../lib/tauri";
import { sameValue, metricSuggestions } from "../lib/connectMetrics";
import type { ComponentStyleChange, ComponentStylePlan, MetricValues, StyleChannel } from "../types";

export type Difference = {
  channel: StyleChannel;
  label: string;
  target: string;
  actual: string;
  preferred?: string | null;
};

export type Correction = Difference & {
  edit: number;
  token: string;
  before: string;
  after: string;
  line: number;
  property: string;
  channels: StyleChannel[];
  fontRelative: boolean;
};

type Applied = { id: string; paths: string[]; count: number; batch: true } | { id: string; instance: string; path: string; items: Correction[]; batch: boolean };

export function useStyleChanges(componentId: string | undefined, instance: string, onCodeChanged: () => void) {
  const [revision, setRevision] = useState(0);
  const [loaded, setLoaded] = useState<{ key: string; plan: ComponentStylePlan } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [last, setLast] = useState<Applied | null>(null);
  const key = JSON.stringify([componentId, revision]);
  const plan = loaded?.key === key ? loaded.plan : null;
  const refresh = () => setRevision((n) => n + 1);

  useEffect(() => {
    let canceled = false;
    setError("");
    setLoaded(null);
    if (!componentId) return;
    api.planComponentStyles(componentId).then((plan) => {
      if (!canceled) setLoaded({ key, plan });
    }).catch((err) => {
      if (!canceled) setError(String(err));
    });
    return () => { canceled = true; };
  }, [componentId, key]);

  async function change(action: () => Promise<Applied | null>) {
    if (busy) return "Uma alteração já está em andamento.";
    setBusy(true);
    setError("");
    try {
      setLast(await action());
      refresh();
      onCodeChanged();
      return null;
    } catch (err) {
      setError(String(err));
      setLoaded(null);
      return String(err);
    } finally {
      setBusy(false);
    }
  }

  function apply(items: Correction[], batch = false) {
    if (!plan || !componentId || !items.length) return;
    void change(async () => {
      const edits = items.map(({ edit, token }) => ({ edit, token }));
      const id = await api.applyComponentStyle({ componentId, revision: plan.revision, edits });
      return { id, instance, path: plan.filePath, items, batch };
    });
  }

  function applyLinked(inputs: ComponentStyleChange[], paths: string[]) {
    return change(async () => ({
      id: await api.applyLinkedStyles(inputs), paths, count: inputs.length, batch: true,
    }));
  }

  function undo() {
    if (!last) return;
    return change(async () => {
      await api.undoComponentStyle(last.id);
      return null;
    });
  }

  const linked = last && "paths" in last ? last : null;
  return { plan, instance, error, busy, last: last && "items" in last ? last : null, linked, apply, applyLinked, refresh, undo };
}

export type StyleChanges = ReturnType<typeof useStyleChanges>;

export function StyleChangeStatus({ changes, measured }: { changes: StyleChanges; measured: Partial<ComponentColors> & MetricValues }) {
  const { error, last, linked, busy, undo, refresh, plan } = changes;
  const sameInstance = last && last.instance === changes.instance && plan?.filePath === last.path;
  const verified = last?.items.filter(({ channels, target }) =>
    channels.every((key) => measured[key] && sameValue(measured[key], target))).length ?? 0;
  const first = last?.items[0];
  const color = first && ["text", "background", "border"].includes(first.channel);
  if (!last && !linked && !error) return null;
  return <div className="sticky top-2 z-10 space-y-1">
    {(last || linked) && (
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-panel px-4 py-2 text-xs text-body">
        <span role="status" className="min-w-0 flex-1 wrap-anywhere">
          {linked && <>Lote aplicado · {linked.count} {linked.count === 1 ? "correção" : "correções"} em {linked.paths.length} {linked.paths.length === 1 ? "arquivo" : "arquivos"}.</>}
          {last && (last.batch ? <>
            {last.items.length === 1 ? "1 correção aplicada" : last.items.length + " correções aplicadas"} em <code>{last.path}</code>.
            {sameInstance && <strong className={verified === last.items.length ? "text-success" : "text-warning"}>
              {" "}{verified} de {last.items.length} {last.items.length === 1 ? "conferida" : "conferidas"} no React.
            </strong>}
          </> : first && <>
            <code>{first.token}</code> aplicado em <code>{last.path}:{first.line}</code>.
            {sameInstance && !verified && <span className="text-muted"> A prévia ainda não confirmou o ajuste.</span>}
            {sameInstance && verified > 0 && <strong className="text-success"> {color ? "Cor conferida no React." : "Medida conferida no React."}</strong>}
          </>)}
        </span>
        <button className="inline-flex items-center gap-1.5 font-medium text-accent disabled:opacity-50" disabled={busy} onClick={undo}>
          <Undo2 size={14} /> {linked || last?.batch ? "Desfazer tudo" : "Desfazer"}
        </button>
      </div>
    )}
    {error && (
      <div role="alert" className="flex items-center justify-between gap-2 rounded-lg border border-warning/40 bg-panel px-4 py-2 text-xs text-warning">
        <span>{error.replace(/^Invalid input: /, "")}</span>
        <button className="inline-flex shrink-0 items-center gap-2 text-body" disabled={busy} onClick={refresh}>
          <RefreshCw size={13} /> Reler sugestões
        </button>
      </div>
    )}
  </div>;
}

// Resolve once for the row and the batch, including choices made before a group was collapsed.
export function useStyleFixes(changes: StyleChanges, evidence: StyleEvidence | null,
  differences: Difference[], targets: MetricValues, layer: string) {
  const [choices, setChoices] = useState<Record<string, string>>({});
  const { plan, instance } = changes;
  const rows = new Map<StyleChannel, Fix>();
  const ready = new Map<number, Correction>();
  const pending: string[] = [];
  if (plan && evidence && plan.revision === evidence.revision && !changes.error) {
    for (const diff of differences) {
      const { channel, target, preferred, actual, label } = diff;
      const options = channel === "background" || channel === "border" || channel === "text"
        ? colorSuggestions(plan, evidence, channel, target, preferred)
        : metricSuggestions(plan, evidence, channel, targets, preferred);
      if (!options) continue;
      const index = options.edit;
      const edit = index === null ? null : plan.edits[index];
      const key = JSON.stringify([layer, instance, plan.revision, index ?? channel, actual, target, preferred]);
      const choice = choices[key];
      const token = options.options.includes(choice) ? choice : options.suggested;
      const reason = "conflict" in options && options.conflict ? "Esta declaração controla medidas diferentes no Figma. Revise os lados separadamente."
        : !options.options.length ? "Nenhum token CSS compatível no tema atual."
        : !edit ? "Origem incerta no TSX. Use “Pedir ajuste ao agente”."
        : !token ? "Há mais de um token com esse valor. Escolha qual usar." : null;
      const correction = edit && index !== null && token ? {
        ...diff, edit: index, token, before: edit.before, after: replacementFor(edit, token),
        property: edit.property, line: edit.line,
        fontRelative: evidence.fontRelative.includes(token),
        channels: edit.metric?.affects.filter((k) => targets[k] != null) ?? [channel],
      } : null;
      rows.set(channel, { label, reason, options: options.options, suggested: options.suggested, token, correction,
        choose: (name) => setChoices((prev) => ({ ...prev, [key]: name })) });
      if (!correction) pending.push(label);
      else {
        // A single shorthand slot can appear in more than one comparison row.
        const previous = ready.get(correction.edit);
        ready.set(correction.edit, previous
          ? { ...previous, label: previous.label + " / " + label }
          : correction);
      }
    }
  }
  return { rows, ready: [...ready.values()], pending };
}

type Fix = {
  label: string;
  reason: string | null;
  options: string[];
  suggested: string;
  token: string;
  correction: Correction | null;
  choose: (name: string) => void;
};

export type StyleFixes = ReturnType<typeof useStyleFixes>;

export function ComponentStyleFix({ changes, fix }: { changes: StyleChanges; fix?: Fix }) {
  const { plan, busy, apply } = changes;
  if (changes.error) return null;
  if (!plan || !fix) return <p className="px-4 pb-2 text-muted">Conferindo estilos e tokens na prévia…</p>;
  const { options, suggested, token, choose, label, reason, correction } = fix;
  return (
    <div className="mx-3 mb-2 space-y-1.5 rounded-lg bg-surface px-3 py-2.5">
      <div className="flex flex-wrap items-center gap-2">
        {options.length > 0 && <>
          <span className="text-body">Token do DS</span>
          <select className="max-w-60 truncate rounded-md border border-line bg-panel px-2 py-1 font-mono text-ink"
            aria-label={`Token para ${label.toLowerCase()}`} value={token} disabled={busy} onChange={(e) => choose(e.target.value)}>
            {!suggested && <option value="">Escolher token</option>}
            {options.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </>}
        {reason && <span className="text-muted">{reason}</span>}
        {correction && <>
          <code className="inline-flex min-w-0 flex-wrap items-center gap-1.5 break-all text-muted">
            {correction.before}<ArrowRight size={13} /><span className="text-success">{correction.after}</span>
          </code>
          <button className="ml-auto rounded-md bg-action px-3 py-1.5 font-semibold text-white hover:bg-action-hover disabled:opacity-50"
            aria-label={`Aplicar token de ${label.toLowerCase()}`} disabled={busy} onClick={() => apply([correction])}>
            {busy ? "Aguarde…" : "Aplicar no código"}
          </button>
        </>}
      </div>
      {correction && <p className="wrap-anywhere text-[11px] text-muted">
        {plan.filePath}:{correction.line} · {correction.property} · Afeta todos os usos desta declaração.
      </p>}
    </div>
  );
}
