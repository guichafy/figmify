import { useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Check, ChevronDown, CodeXml, Contrast, Copy, Import, Palette, RotateCcw, SlidersHorizontal, Type } from "lucide-react";
import {
  SHADCN_ACCENT_THEMES, SHADCN_BASE_COLORS, SHADCN_ICON_LIBRARIES,
  SHADCN_RADIUS_OPTIONS, SHADCN_STYLE_OPTIONS, type ShadcnColorSwatch, type ShadcnThemeDraft,
} from "../lib/shadcnTheme";
import type { ThemeField } from "../lib/themeDraft";
import type { DensityMetric, ShadcnThemePreview } from "../types";
import { ThemeImport, type useThemeImport } from "./ThemeImport";
import { ThemeReport, ThemeStudio } from "./ThemeStudio";
import type { useThemeDraft } from "./useThemeDraft";

type Editor = ReturnType<typeof useThemeDraft>;
const field = "min-w-0 rounded-md border border-line bg-workspace px-2 py-1.5 text-xs text-ink disabled:opacity-60";
const choice = "rounded-lg border border-line bg-panel text-body hover:border-edge aria-pressed:border-accent aria-pressed:bg-selected aria-pressed:text-accent";
const textButton = "text-xs font-medium text-accent hover:underline disabled:opacity-50";

const icons = { Aparência: SlidersHorizontal, Cores: Palette, "Tipografia e efeitos": Type, Acessibilidade: Contrast, Importar: Import, Código: CodeXml };

function Group({ name, summary, edited, children, section }: {
  name: keyof typeof icons; summary?: string; edited?: boolean; children: ReactNode;
  section?: RefObject<HTMLDetailsElement | null>;
}) {
  const Icon = icons[name];
  return <details ref={section} className="group rounded-xl border border-line bg-panel">
    <summary className="flex list-none items-center gap-2 rounded-xl px-3 py-3 text-[13px] font-semibold text-ink">
      <Icon aria-hidden="true" className="size-4 text-muted" />
      <span>{name}</span>
      {edited && <span className="size-1.5 rounded-full bg-accent" role="img" aria-label="Com ajustes" />}
      <span className="ml-auto truncate text-[11px] font-normal text-muted">{summary}</span>
      <ChevronDown aria-hidden="true" className="size-4 text-muted group-open:rotate-180" />
    </summary>
    <div className="space-y-3 px-3 pb-3">{children}</div>
  </details>;
}

function Reset({ name, reset }: { name: string; reset: () => void }) {
  return <button type="button" aria-label={"Restaurar " + name} title={"Restaurar " + name} onClick={reset}
    className="rounded p-1 text-accent hover:bg-selected"><RotateCcw className="size-3.5" aria-hidden="true" /></button>;
}

const measures = [
  ["sizeControlSm", "Altura pequena"], ["sizeControlMd", "Altura média"], ["sizeControlLg", "Altura grande"],
  ["spacingControlX", "Horizontal"], ["spacingControlY", "Vertical"], ["spacingCard", "Cartão"], ["spacingGap", "Entre itens"],
] as const;

function Appearance({ editor, metrics, error }: {
  editor: Editor; metrics: ShadcnThemePreview["metrics"]; error?: string;
}) {
  const { dispatch, state: { draft, edits } } = editor;
  const lyra = draft.style === "lyra";
  const input = ([key, name]: readonly [DensityMetric, string]) => {
    const manual = draft.metricOverrides?.[key];
    const value = manual ?? metrics[key];
    return <div key={key} className="min-w-0">
      <label className="block text-[11px]" htmlFor={"theme-" + key}>{name}</label>
      <div className="mt-1 flex items-center">
        <input id={"theme-" + key} type="number" step="any" min="0" className={field + " w-full tabular-nums"}
          aria-invalid={!!error && manual !== undefined} aria-describedby={error ? "density-error" : undefined}
          value={Number.isFinite(value) ? value : ""} onChange={(e) => dispatch({
            type: "editField", patch: { metricOverrides: { ...draft.metricOverrides, [key]: e.target.valueAsNumber } },
          })} />
        {manual !== undefined && <Reset name={name} reset={() => dispatch({ type: "resetField", field: key })} />}
      </div>
    </div>;
  };
  return <Group name="Aparência" edited={!!(edits.style || edits.radiusSource || edits.radius || edits.metricOverrides)}
    summary={`${draft.style.charAt(0).toUpperCase() + draft.style.slice(1)} · ${metrics.sizeControlMd} px · raio ${metrics.radiusControl} px`}>
    <div className="flex items-center justify-between">
      <h4 className="font-medium">Estilo dos componentes</h4>
      {edits.style && <Reset name="estilo" reset={() => dispatch({ type: "resetField", field: "style" })} />}
    </div>
    <div className="grid grid-cols-4 gap-1.5">
      {SHADCN_STYLE_OPTIONS.map((item) => <button type="button" key={item.id} aria-pressed={draft.style === item.id}
        title={item.description} onClick={() => dispatch({ type: "editField", patch: { style: item.id } })}
        className={choice + " py-2 font-medium"}>{item.label}</button>)}
    </div>
    <p className="text-[11px] text-muted">O estilo muda as telas com vínculos. Os ajustes de densidade prevalecem sobre os valores da biblioteca.</p>
    <div className="flex items-center gap-2">
      <label htmlFor="theme-radius" className="mr-auto font-medium">Raio de borda</label>
      <select id="theme-radius" className={field} disabled={lyra}
        value={lyra ? "0rem" : draft.radiusSource === "custom" ? draft.radius : draft.radiusSource}
        onChange={(e) => {
          const radius = e.target.value;
          dispatch({ type: "editField", patch: radius === "current" || radius === "style"
            ? { radiusSource: radius } : { radiusSource: "custom", radius } });
        }}>
        <option value="current">{draft.saved?.style.toLowerCase() === draft.style ? "Da cópia" : "Atual da biblioteca"}</option>
        <option value="style">Do estilo</option>
        {draft.radiusSource === "custom" && !SHADCN_RADIUS_OPTIONS.some((r) => r.value === draft.radius) &&
          <option value={draft.radius}>{draft.radius}</option>}
        {SHADCN_RADIUS_OPTIONS.map((r) => <option key={r.value} value={r.value}>{r.label}</option>)}
      </select>
      {!lyra && (edits.radiusSource || edits.radius) && <Reset name="raio" reset={() => dispatch({ type: "resetField", field: "radius" })} />}
    </div>
    <p className="text-[11px] text-muted">{lyra ? "Lyra fixa todos os cantos em 0 px." :
      `Botão ${metrics.radiusControl} px · Cartão ${metrics.radiusCard} px · Etiqueta ${metrics.radiusBadge} px`}</p>
    <fieldset className="space-y-2 border-t border-line pt-2">
      <legend className="pr-2 font-medium">Densidade em px</legend>
      <div className="grid grid-cols-3 gap-2">{measures.slice(0, 3).map(input)}</div>
      <div className="grid grid-cols-4 gap-2">{measures.slice(3).map(input)}</div>
      {error && <p role="alert" id="density-error" className="text-danger">{error}</p>}
      <p className="text-[11px] text-muted">As alturas e os espaçamentos alteram as variáveis do estilo escolhido no Canvas. A amostra usa a altura média.</p>
    </fieldset>
  </Group>;
}

function Colors({ editor, preview, colorReady, token, select, change, section }: {
  section: RefObject<HTMLDetailsElement | null>;
  editor: Editor; preview: ShadcnThemePreview | null; colorReady: boolean;
  token: string; select: (name: string) => void; change: (patch: Partial<ShadcnThemeDraft>) => void;
}) {
  const { dispatch, state: { draft, edits, mode } } = editor;
  const palette = (key: "baseColor" | "accentTheme", title: string, items: readonly ShadcnColorSwatch[]) =>
    <div className="space-y-2">
      <div className="flex items-center justify-between font-medium">
        {title}{draft[key] === "custom" && " · Do projeto"}
        {edits[key] && <Reset name={title} reset={() => dispatch({ type: "resetField", field: key })} />}
      </div>
      <div className="flex flex-wrap gap-1.5">
        {items.map((item) => <button type="button" key={item.id} aria-pressed={draft[key] === item.id}
          onClick={() => key === "accentTheme" ? editor.accent(item.id) : change({ baseColor: item.id })}
          className={choice + " flex items-center gap-1.5 px-2 py-1 text-[11px] font-medium"}>
          <span className="size-3 rounded-full" style={{ backgroundColor: item.hex }} />{item.label}
        </button>)}
      </div>
    </div>;
  const adjusted = (["light", "dark"] as const).flatMap((side) =>
    Object.keys({ ...draft.swatches?.[side], ...draft.literals?.[side], ...draft.contrastFixes?.[side] }).map((key) => ({ side, key })));
  const label = (side: string) => side === "light" ? "Claro" : "Escuro";
  const accent = SHADCN_ACCENT_THEMES.find((item) => item.id === draft.accentTheme)?.label;
  return <Group name="Cores" section={section} summary={`${accent ?? "Do projeto"} · ${label(mode)}`}
    edited={!!(edits.baseColor || edits.accentTheme || adjusted.length)}>
    {palette("baseColor", "Cor base", SHADCN_BASE_COLORS)}
    {palette("accentTheme", "Cor de destaque", SHADCN_ACCENT_THEMES)}
    <ThemeStudio draft={{ ...draft, previewMode: mode }} preview={preview ?? draft.source} token={token}
      select={select} colorReady={colorReady} change={change} />
    {adjusted.length > 0 && <div className="space-y-1">
      <p>Os ajustes manuais e importados prevalecem sobre a paleta.</p>
      <div className="flex flex-wrap gap-1.5">
        {adjusted.map(({ side, key }) => <span key={side + key} className="flex items-center rounded-md bg-workspace pl-2 text-[11px]">
          {label(side)} · {key}
          <Reset name={key + " · " + label(side)} reset={() => dispatch({ type: "resetField", field: key, mode: side })} />
        </span>)}
      </div>
      <button type="button" className={textButton} disabled={!adjusted.some((item) => item.side === mode)}
        onClick={() => dispatch({ type: "resetMode" })}>Restaurar modo {label(mode)}</button>
    </div>}
  </Group>;
}

export function ThemeAdvanced({ editor, session, preview, lastPreview, colorReady, token, select, change, error, copied, copy, accessibility }: {
  editor: Editor; session: ReturnType<typeof useThemeImport>; preview: ShadcnThemePreview | null;
  lastPreview: ShadcnThemePreview | null; colorReady: boolean; token: string; select: (name: string) => void;
  change: (patch: Partial<ShadcnThemeDraft>) => void; error?: string;
  copied: boolean; copy: () => void; accessibility: RefObject<HTMLDetailsElement | null>;
}) {
  const { dispatch, state: { draft, edits } } = editor;
  const [kind, setKind] = useState<"preset" | "css">("preset");
  const metrics = preview && !session.state && preview.style.toLowerCase() === draft.style
    ? preview.metrics : draft.source.styleMetrics[draft.style] ?? draft.source.metrics;
  const reset = (key: ThemeField, name: string) => key in edits && <Reset name={name} reset={() => dispatch({ type: "resetField", field: key })} />;
  const colors = useRef<HTMLDetailsElement>(null);
  const warnings = preview?.contrastWarnings ?? [];
  const adjustedCell = useRef<string | null>(null);
  // The table unmounts while the engine recalculates. Follow the same cell
  // unless the user has already moved focus to another control.
  useLayoutEffect(() => {
    if (!preview || !adjustedCell.current) return;
    const cell = adjustedCell.current;
    adjustedCell.current = null;
    if (document.activeElement === accessibility.current?.querySelector("summary")) {
      document.getElementById(cell)?.querySelector("button")?.focus();
    }
  }, [preview, accessibility]);
  return <div className="space-y-2 text-xs text-body">
    <div className="flex items-center justify-between pb-1">
      <label>Modo das telas{" "}
        <select className={field} value={draft.activeColorMode ?? ""}
          onChange={(e) => change({ activeColorMode: e.target.value as ShadcnThemeDraft["activeColorMode"] || undefined })}>
          <option value="">Manter cada tela</option><option value="light">Claro</option><option value="dark">Escuro</option>
        </select>
      </label>
      <button type="button" className={textButton} disabled={!editor.customized || !!session.state}
        onClick={() => dispatch({ type: "resetTheme" })}>Restaurar tema</button>
    </div>
    <Appearance editor={editor} metrics={metrics} error={error} />
    <Colors section={colors} editor={editor} preview={lastPreview} colorReady={colorReady} token={token} select={select} change={change} />
    <Group name="Tipografia e efeitos" edited={"font" in edits || "shadow" in edits} summary={metrics.fontSans}>
      <div className="flex flex-wrap gap-2">
        <div className="flex items-center gap-1">
          <label>Fonte <select aria-label="Fonte" className={field} value={draft.font ?? ""}
            onChange={(e) => change({ font: e.target.value || undefined })}>
            <option value="">Atual da biblioteca</option><option value="style">Do estilo</option>
            {["Inter", "JetBrains Mono", "Arial", "Georgia", "system-ui"].map((font) => <option key={font}>{font}</option>)}
          </select></label>{reset("font", "fonte")}
        </div>
        <div className="flex items-center gap-1">
          <label>Sombras <select aria-label="Sombras" className={field} value={draft.shadow ?? ""}
            onChange={(e) => change({ shadow: e.target.value ? Number(e.target.value) : undefined })}>
            <option value="">Atual da biblioteca</option><option value="0">Sem sombra</option>
            <option value="1">Suaves</option><option value="3">Médias</option><option value="6">Fortes</option>
          </select></label>{reset("shadow", "sombras")}
        </div>
      </div>
      <p className="text-muted">A fonte afeta textos vinculados e não instala arquivos. As sombras aparecem na amostra e nas variáveis exportadas. Os efeitos das camadas são preservados.</p>
    </Group>
    <Group name="Acessibilidade" section={accessibility} summary={warnings.length === 1 ? "1 aviso" : warnings.length ? `${warnings.length} avisos` : "Contraste WCAG"}>
      {warnings.length > 0 && <div role="alert" className="space-y-1 text-warning">
        <strong>Avisos de contraste WCAG ({warnings.length})</strong>
        <p>Confira os pares com falha nos modos Claro e Escuro.</p>
      </div>}
      {preview ? <ThemeReport preview={preview} fixes={draft.contrastFixes} importing={!!session.state}
        adjust={(pair, undo) => {
          select(pair.foreground);
          adjustedCell.current = `contrast-${pair.mode}-${pair.foreground}`;
          accessibility.current?.querySelector("summary")?.focus({ preventScroll: true });
          dispatch({ type: undo ? "undoContrast" : "fixContrast", pair });
        }}
        edit={(pair, name) => {
          select(name);
          dispatch({ type: "mode", mode: pair.mode });
          dispatch({ type: "compare", view: "proposal" });
          if (colors.current) colors.current.open = true;
          colors.current?.querySelector("select")?.focus();
        }} /> : "Aguardando prévia válida."}
    </Group>
    <Group name="Importar" edited={!!session.state} summary="Create ou tweakcn">
      <div role="tablist" aria-label="Origem do tema shadcn" className="flex gap-1">
        {([["preset", "Presets (shadcn/ui Create)"], ["css", "Importar tweakcn CSS"]] as const).map(([value, title]) =>
          <button role="tab" type="button" key={value} aria-selected={kind === value} tabIndex={kind === value ? 0 : -1}
            onClick={() => setKind(value)} className="rounded-lg px-3 py-1.5 font-medium hover:text-ink aria-selected:bg-selected aria-selected:text-accent">
            {title}
          </button>)}
      </div>
      <ThemeImport kind={kind} session={session} incorporate={editor.setDraft} preview={preview} />
    </Group>
    <Group name="Código" edited={!!edits.iconLibrary || draft.syncToCode} summary={draft.syncToCode ? "Sincronizar" : "Copiar CSS"}>
      {draft.source.canSync && <>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={draft.syncToCode} onChange={(e) => change({ syncToCode: e.target.checked })} />
          Sincronizar com o código do projeto
        </label>
        <div className="flex items-center gap-2">
          <label>Biblioteca de ícones <select className={field} value={draft.iconLibrary} onChange={(e) => change({ iconLibrary: e.target.value })}>
            {SHADCN_ICON_LIBRARIES.map((lib) => <option key={lib.id} value={lib.id}>{lib.label}</option>)}
          </select></label>{reset("iconLibrary", "ícones")}
        </div>
        <p className="text-muted">Ao sincronizar, o estilo e os ícones atualizam a configuração do shadcn para futuras adições. Os componentes instalados ficam intactos. O Canvas mantém os ícones Lucide.</p>
        {draft.syncToCode && <label>Modo inicial do site{" "}
          <select className={field} value={draft.siteMode ?? ""}
            onChange={(e) => change({ siteMode: e.target.value as ShadcnThemeDraft["siteMode"] || undefined })}>
            <option value="">Manter atual</option><option value="light">Claro</option><option value="dark">Escuro</option>
          </select>
        </label>}
      </>}
      <button type="button" disabled={!preview || !!session.state} onClick={copy}
        className="flex items-center gap-1.5 rounded-lg border border-line px-3 py-1.5 font-medium hover:border-edge disabled:opacity-40">
        {copied ? <Check className="size-3.5 text-success" /> : <Copy className="size-3.5" />}{copied ? "Copiado" : "Copiar CSS"}
      </button>
    </Group>
  </div>;
}
