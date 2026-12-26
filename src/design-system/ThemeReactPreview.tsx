import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { isLivePreviewRunning, isRepoScannedComponent, type InspectorStateSnapshot } from "../lib/componentWorkbench";
import { providerKey, readContext, resolveContext } from "../lib/previewContext";
import type { ScannedComponent, ShadcnThemePreview, ThemeContext } from "../types";
import { LiveComponentPreview, type ThemePreviewOverrides } from "./LiveComponentPreview";
import { useWorkbenchPreview } from "./useWorkbenchPreview";

interface Props {
  repoPath: string | null;
  contextKey: string;
  catalog: ScannedComponent[];
  mode: "light" | "dark";
  sample: ThemeContext | ShadcnThemePreview | null;
  pending: boolean;
  children: ReactNode;
}

const colorNames = new Set([
  "background", "foreground", "border", "ring", "input", "sidebar-border", "sidebar-ring",
  "chart-1", "chart-2", "chart-3", "chart-4", "chart-5",
  ...["card", "popover", "primary", "secondary", "muted", "accent", "destructive", "sidebar", "sidebar-primary", "sidebar-accent"]
    .flatMap((name) => [name, name + "-foreground"]),
].map((name) => "--" + name));

function overrides(sample: NonNullable<Props["sample"]>, mode: Props["mode"], componentKey: string): ThemePreviewOverrides {
  // Use the normalized color map. The CSS declarations and review payload can include imported text.
  const colors = mode === "dark" ? sample.darkTokens : sample.lightTokens;
  const values: Record<string, string> = {};
  for (const [name, value] of Object.entries(colors)) {
    if (colorNames.has(name) && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(value)) values[name] = value;
  }
  const radius = sample.radius?.match(/^(\d*\.?\d+)\s*(rem|px)$/);
  if (radius) values["--radius"] = Number(radius[1]) + radius[2];
  for (const [name, value] of Object.entries(sample.styleTokens)) {
    if (name === "--font-sans" && /^(?:Inter|JetBrains Mono|Arial|Georgia|system-ui)$/.test(value) ||
        /^--shadow-(sm|md|lg)$/.test(name) && /^(?:none|0 \d+px \d+px rgb\(0 0 0 \/ 18%\))$/.test(value)) values[name] = value;
  }
  return { mode, values, componentKey, revision: crypto.randomUUID() };
}

export function ThemeReactPreview({ repoPath, contextKey, catalog, mode, sample, pending, children }: Props) {
  const options = useMemo(() => catalog.filter((item) =>
    isRepoScannedComponent(item) && item.filePath.endsWith(".tsx")), [catalog]);
  const catalogRevision = useMemo(() => JSON.stringify(options.map((item) => [item.id, providerKey(item)])), [options]);
  const [selected, setSelected] = useState<string>();
  const component = selected ? options.find((item) => providerKey(item) === selected)
    : options.find((item) => item.name === "Button") ?? options[0];
  const context = useMemo(() => {
    try { return resolveContext(readContext(contextKey), catalog); }
    catch { return null; }
  }, [contextKey, catalog]);
  const { livePreview, liveBusy, requestStartLivePreview, errorMsg, trustDialog, manifestNonce } =
    useWorkbenchPreview(!!repoPath && !!component && !!context, catalogRevision);
  const current = livePreview?.repoPath === repoPath ? livePreview : null;
  const running = isLivePreviewRunning(current) ? current : null;
  const picker = useRef<HTMLSelectElement>(null);
  useEffect(() => {
    // After approval the start button disappears before the nested dialog restores focus.
    if (running && !liveBusy && document.activeElement === document.body) picker.current?.focus();
  }, [running?.token, liveBusy]);
  const isolate = useMemo(() => {
    const props: Record<string, string> = {};
    if (component && ["Button", "Badge", "Label", "Card"].includes(component.name)) props.children = "Continuar";
    return { props, content: {}, context };
  }, [component, context]);
  const theme = useMemo(() => component && sample ? overrides(sample, mode, providerKey(component)) : null,
    [component, sample, mode, running?.token]);
  const [reading, read] = useState<{ theme: ThemePreviewOverrides; state: InspectorStateSnapshot }>();
  const state = reading?.theme === theme ? reading.state : null;
  const [timeout, setTimeoutFor] = useState<ThemePreviewOverrides>();
  const ready = !!state?.rect && state.rect.width > 0 && state.rect.height > 0;
  const waiting = running && theme && !ready && !state?.issue;
  useEffect(() => {
    if (!waiting || !theme) return;
    const id = window.setTimeout(() => setTimeoutFor(theme), 12000);
    return () => window.clearTimeout(id);
  }, [theme, waiting]);

  const issue = !repoPath || !component ? "Escolha um projeto com componentes TSX instalados." :
    !context ? "Confira os providers no Code Connect." :
    errorMsg || current?.status === "error" || (livePreview && !current) ? "Confira o projeto e a configuração do Vite." :
    current && !running && !current.plan ? "Este projeto precisa de React e Vite." :
    state?.issue || (waiting && timeout === theme) ? "O componente não carregou. Confira o export e os providers no Code Connect." : null;
  const showReact = !!running && !issue && !pending && !!theme;
  return <>
    <div className="space-y-2 text-xs text-body">
      {options.length > 0 && <label className="flex items-center gap-2">
        Componente
        <select ref={picker} aria-label="Componente do projeto" className="min-w-0 flex-1 truncate rounded-md border border-line bg-panel px-2 py-1.5"
          value={component?.id ?? ""} onChange={(event) => {
            const item = options.find(({ id }) => id === event.target.value);
            if (item) setSelected(providerKey(item));
          }}>
          {!component && <option value="">Escolha um componente</option>}
          {options.map((item) => <option key={item.id} value={item.id}>{item.name} · {item.filePath}</option>)}
        </select>
      </label>}
      {issue ? <p role="status" className="text-warning">Prévia React indisponível. {issue}</p> :
        <p className="text-muted">{running ? "Isolado via Vite. O componente usa apenas as variáveis CSS previstas no código. O contraste acima se refere ao tema." :
          current?.plan ? "A prévia executa o app e o componente com os providers do projeto." : "Verificando projeto…"}</p>}
      {!running && current?.plan?.repoPath === repoPath && component && context &&
        <button type="button" disabled={liveBusy || !sample || pending} onClick={requestStartLivePreview}
          className="rounded-md bg-action px-3 py-2 font-medium text-white disabled:opacity-50">
          {liveBusy ? "Iniciando…" : "Iniciar prévia real"}
        </button>}
      {trustDialog}
    </div>
    {running && component && context && theme && <div hidden={!showReact} className="relative overflow-hidden rounded-xl border border-line">
      {!ready && <div role="status" className="absolute inset-0 grid place-items-center text-xs text-muted">Carregando componente…</div>}
      <div className={`flex h-52 ${ready ? "" : "invisible"}`} style={{ backgroundColor: theme.values["--background"] }}>
        <LiveComponentPreview key={running.baseUrl} baseUrl={running.baseUrl} token={running.token} component={component}
          isolate={isolate} themeOverrides={theme} instanceIndex={-1} viewport="desktop" viewMode="focus"
          highlight={false} pickMode={false} rescanNonce={manifestNonce} inspectorState={state}
          onReset={() => read(undefined)} onInspectorState={(state) => read({ theme, state })} onPickComponent={() => {}} />
      </div>
    </div>}
    {!showReact && children}
  </>;
}
