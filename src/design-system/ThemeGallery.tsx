import { useEffect, useRef } from "react";
import { themeBackground, themeFontFamily } from "./ThemeCanvasPreview";
import { Check, RotateCcw, Star } from "lucide-react";
import { SHADCN_ACCENT_THEMES } from "../lib/shadcnTheme";
import type { ThemeGalleryEntry } from "../lib/themeDraft";
import type { ThemeSample } from "../types";
import type { useThemeDraft } from "./useThemeDraft";

type ThemeEditor = ReturnType<typeof useThemeDraft>;

export function Miniature({ sample, mode }: { sample: ThemeGalleryEntry["sample"]; mode: "light" | "dark" }) {
  const colors = mode === "light" ? sample.lightTokens : sample.darkTokens;
  const m = sample.metrics;
  const control = {
    borderRadius: m.radiusControl / 2, height: m.sizeControlMd / 2,
    paddingInline: m.spacingControlX / 2,
  };
  return <span aria-hidden="true" className="flex h-12 items-center justify-center overflow-hidden rounded-md border border-line" style={themeBackground(colors["--background"])}>
    <span className="flex items-center border text-[10px] font-medium" style={{
      borderColor: colors["--border"], backgroundColor: colors["--card"], color: colors["--card-foreground"] ?? colors["--foreground"],
      fontFamily: themeFontFamily(m.fontSans),
      gap: m.spacingGap / 2, padding: m.spacingCard / 3, borderRadius: m.radiusCard / 2,
    }}>
      <span className="inline-flex items-center" style={{ ...control, backgroundColor: colors["--secondary"] ?? colors["--border"], color: colors["--secondary-foreground"] }}>Aa</span>
      <span className="inline-flex items-center" style={{ ...control, backgroundColor: colors["--primary"], color: colors["--primary-foreground"] }}>Criar</span>
    </span>
  </span>;
}

export function ThemeSwitchPrompt({ editor, preview }: { editor: ThemeEditor; preview: ThemeSample | null }) {
  const { state, dispatch } = editor;
  const { gallery } = state;
  const prompt = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (state.pending) prompt.current?.focus();
  }, [state.pending]);
  return <>
    {state.pending && <div ref={prompt} tabIndex={-1} role="group" aria-label="Trocar de tema" className="space-y-2 rounded-xl border border-edge bg-workspace p-3 text-xs text-body">
      <p>Quer manter seus ajustes ao mudar para <strong>{gallery.find((item) => item.id === state.pending)?.name}</strong>?</p>
      <div className="flex flex-wrap items-center gap-2">
        {([["keep", "Manter ajustes"], ["replace", "Usar novo tema"], ["cancel", "Voltar"]] as const).map(([choice, label]) =>
          <button key={choice} type="button" disabled={choice === "keep" && !preview} className="rounded-lg border border-line bg-panel px-2 py-1.5 font-medium hover:bg-hover"
            onClick={() => {
              if (choice !== "keep") dispatch({ type: "resolve", choice });
              else if (preview) dispatch({ type: "resolve", choice, sample: preview });
            }}>{label}</button>)}
      </div>
    </div>}
  </>;
}

export function ThemeGallery({ editor, preview }: { editor: ThemeEditor; preview: ThemeSample | null }) {
  const { state, dispatch, accent, customized } = editor;
  const { selection, gallery, mode, draft } = state;
  const suggestions = gallery.filter((entry) => entry.origin === "Figmify");
  const official = gallery.filter((entry) => entry.origin === "shadcn/ui");
  const color = SHADCN_ACCENT_THEMES.find((value) => value.id === draft.accentTheme);
  const card = (entry: ThemeGalleryEntry) => {
    const current = entry.id === "current";
    const selected = selection.id === entry.id;
    const verified = entry.origin === "shadcn/ui";
    return (
      <button key={entry.id} type="button" aria-label={entry.name} aria-pressed={selected}
        aria-describedby={`theme-description-${entry.id}`} onClick={() => dispatch({ type: "select", id: entry.id })}
        className={`relative rounded-xl border p-2 text-left transition-colors ${selected
          ? "border-accent bg-selected ring-1 ring-accent" : "border-line bg-panel hover:border-edge hover:bg-workspace"}
          ${current || verified ? "col-span-2 grid grid-cols-[124px_1fr] items-center gap-3" : ""}`}>
        <Miniature sample={entry.sample} mode={mode} />
        <span className={`block px-0.5 ${current ? "" : "mt-1.5"}`}>
          <span className="flex items-center justify-between gap-1 text-[13px] font-semibold text-ink">
            {entry.name}
            {entry.favorite && <Star aria-hidden="true" className="ml-auto size-3.5 fill-current text-accent" />}
            {selected && <Check className="size-4 text-accent" aria-hidden="true" />}
          </span>
          <span id={`theme-description-${entry.id}`} className="block text-xs text-muted">
            {current ? `${entry.origin} · ${entry.description}` : entry.description}
            {verified && <span className="mt-1 block">Adaptação ao kit local com raio e destaque padrão. Não inclui menus nem paleta de gráficos.</span>}
          </span>
        </span>
      </button>
    );
  };
  return <div className="space-y-3">
    <ThemeSwitchPrompt editor={editor} preview={preview} />
    <div className="grid grid-cols-2 gap-2.5">
      {card(gallery[0])}
      <h3 className="col-span-2 mt-0.5 text-xs font-medium text-muted">Sugestões do Figmify</h3>
      {suggestions.length ? suggestions.map(card) : <p className="col-span-2 text-xs text-body">
        Nenhuma sugestão passou em todos os pares de contraste com as cores desta biblioteca.
      </p>}
    </div>
    <section aria-label="Cor de destaque" className="space-y-2.5 border-t border-line pt-3">
      <div className="flex items-center justify-between">
        <h3 className="text-[13px] font-semibold text-ink">Cor de destaque</h3>
        <span className="text-xs text-muted">{color?.label ?? "Do projeto"}</span>
      </div>
      <div className="flex flex-wrap justify-between gap-1.5 px-1">
        {SHADCN_ACCENT_THEMES.map((item) => <button key={item.id} title={item.label} type="button"
          aria-label={item.label} aria-pressed={item === color} onClick={() => accent(item.id)}
          style={{ backgroundColor: item.hex }} className="size-6 rounded-full border border-edge/60 hover:scale-110 aria-pressed:outline-2 aria-pressed:outline-offset-2 aria-pressed:outline-ink" />)}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
        <label className="flex items-center gap-2 text-xs text-body">
          <input type="checkbox" checked={state.keepColor} onChange={(event) => dispatch({ type: "keepColor", value: event.target.checked })} />
          Manter minha cor ao trocar de tema
        </label>
        <button type="button" disabled={!customized} onClick={() => dispatch({ type: "restore" })}
          className="flex items-center gap-1.5 text-xs font-medium text-accent enabled:hover:underline">
          <RotateCcw className="size-3.5" aria-hidden="true" /> Restaurar tema
        </button>
      </div>
    </section>
    {official.length > 0 && <section className="grid grid-cols-2 gap-2.5 border-t border-line pt-3">
      <h3 className="col-span-2 text-xs font-medium text-muted">Presets oficiais do shadcn/ui</h3>
      {official.map(card)}
    </section>}
  </div>;
}
