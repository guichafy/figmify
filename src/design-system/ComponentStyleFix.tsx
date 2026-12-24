import { useEffect, useState } from "react";
import { ArrowRight, RefreshCw, Undo2 } from "lucide-react";
import { colorSuggestions, replacementFor, type StyleEvidence, type ComponentColors } from "../lib/connectColor";
import { api } from "../lib/tauri";
import { sameValue, metricSuggestions } from "../lib/connectMetrics";
import type { ComponentStylePlan, MetricValues, StyleChannel } from "../types";

type Channel = StyleChannel;
type Applied = { id: string; instance: string; path: string; line: number; token: string; channel: Channel; target: string };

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
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      setLast(await action());
      refresh();
      onCodeChanged();
    } catch (err) {
      setError(String(err));
      setLoaded(null);
    } finally {
      setBusy(false);
    }
  }

  function apply(edit: number, token: string, target: string, channel: Channel) {
    if (!plan || !componentId) return;
    void change(async () => {
      const id = await api.applyComponentStyle({ componentId, revision: plan.revision, edit, token });
      const { line } = plan.edits[edit];
      return { id, instance, path: plan.filePath, line, token, channel, target };
    });
  }

  function undo() {
    if (!last) return;
    void change(async () => {
      await api.undoComponentStyle(last.id);
      return null;
    });
  }

  return { plan, instance, error, busy, last, apply, refresh, undo };
}

export type StyleChanges = ReturnType<typeof useStyleChanges>;

export function StyleChangeStatus({ changes, measured }: { changes: StyleChanges; measured: Partial<ComponentColors> & MetricValues }) {
  const { error, last, busy, undo, refresh, plan } = changes;
  const sameInstance = last && last.instance === changes.instance && plan?.filePath === last.path;
  const value = last && measured[last.channel];
  const verified = last && sameInstance && value && sameValue(value, last.target);
  const color = last && ["text", "background", "border"].includes(last.channel);
  if (!last && !error) return null;
  return <div className="sticky top-2 z-10 space-y-1">
    {last && (
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-panel px-4 py-2 text-xs text-body">
        <span role="status" className="min-w-0 flex-1 wrap-anywhere">
          <code>{last.token}</code> aplicado em <code>{last.path}:{last.line}</code>.
          {sameInstance && !verified && <span className="text-muted"> A prévia ainda não confirmou o ajuste.</span>}
          {verified && <strong className="text-success"> {color ? "Cor conferida no React." : "Medida conferida no React."}</strong>}
        </span>
        <button className="inline-flex items-center gap-1.5 font-medium text-accent disabled:opacity-50" disabled={busy} onClick={undo}>
          <Undo2 size={14} /> Desfazer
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

interface Props {
  channel: Channel;
  label: string;
  evidence: StyleEvidence | null;
  changes: StyleChanges;
  target: string;
  preferred?: string | null;
  targets?: MetricValues;
}

export function ComponentStyleFix({ changes, evidence, channel, label, target, preferred, targets }: Props) {
  const [choice, setChoice] = useState("");
  const { plan, busy, apply } = changes;
  if (changes.error) return null;
  const color = channel === "background" || channel === "border" || channel === "text";
  const options = plan && evidence && (color
    ? colorSuggestions(plan, evidence, channel, target, preferred)
    : metricSuggestions(plan, evidence, channel, targets ?? {}, preferred));
  if (!plan || !options) return <p className="px-4 pb-2 text-muted">Conferindo estilos e tokens na prévia…</p>;
  const token = options.options.includes(choice) ? choice : options.suggested;
  const index = options.edit;
  const edit = index === null ? null : plan.edits[index];
  const replacement = edit && token ? replacementFor(edit, token) : "";
  const reason = "conflict" in options && options.conflict ? "Esta declaração controla medidas diferentes no Figma. Revise os lados separadamente."
    : !options.options.length ? "Nenhum token CSS compatível no tema atual."
    : !edit ? "Origem incerta no TSX. Use “Pedir ajuste ao agente”."
    : !token ? "Há mais de um token com esse valor. Escolha qual usar." : null;

  return (
    <div className="mx-3 mb-2 space-y-1.5 rounded-lg bg-surface px-3 py-2.5">
      <div className="flex flex-wrap items-center gap-2">
        {options.options.length > 0 && <>
          <span className="text-body">Token do DS</span>
          <select className="max-w-60 truncate rounded-md border border-line bg-panel px-2 py-1 font-mono text-ink"
            aria-label={`Token para ${label.toLowerCase()}`} value={token} disabled={busy} onChange={(e) => setChoice(e.target.value)}>
            {!options.suggested && <option value="">Escolher token</option>}
            {options.options.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </>}
        {reason && <span className="text-muted">{reason}</span>}
        {edit && index !== null && token && <>
          <code className="inline-flex min-w-0 flex-wrap items-center gap-1.5 break-all text-muted">
            {edit.before}<ArrowRight size={13} /><span className="text-success">{replacement}</span>
          </code>
          <button className="ml-auto rounded-md bg-action px-3 py-1.5 font-semibold text-white hover:bg-action-hover disabled:opacity-50"
            aria-label={`Aplicar token de ${label.toLowerCase()}`} disabled={busy} onClick={() => apply(index, token, target, channel)}>
            {busy ? "Aguarde…" : "Aplicar no código"}
          </button>
        </>}
      </div>
      {edit && token && <p className="wrap-anywhere text-[11px] text-muted">
        {plan.filePath}:{edit.line} · {edit.property} · Afeta todos os usos desta declaração.
      </p>}
    </div>
  );
}
