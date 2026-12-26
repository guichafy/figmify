import { useThemeImport } from "./ThemeImport";
import { ContrastSummary } from "./ThemeStudio";
import { SavedThemes } from "./SavedThemes";
import { ThemeGallery } from "./ThemeGallery";
import { useThemeDraft } from "./useThemeDraft";
import { ThemeCanvasPreview } from "./ThemeCanvasPreview";
import { ThemeReactPreview } from "./ThemeReactPreview";
import { ThemeReview } from "./ThemeReview";
import { ThemeAdvanced } from "./ThemeAdvanced";
import { isFontMissing } from "../lib/fonts";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { AlertTriangle, LayoutGrid, Moon, Palette, SlidersHorizontal, Star, Sun, X } from "lucide-react";
import { api } from "../lib/tauri";
import {
  buildThemeInput,
  formatThemePreviewCss,
  type ShadcnThemeDraft,
} from "../lib/shadcnTheme";
import type {
  ApplyShadcnThemeResult,
  DesignSystemProfile,
  ThemeContext,
  WorkspaceSnapshot,
  ShadcnThemePreview,
} from "../types";

interface ShadcnThemeDialogProps {
  open: boolean;
  onClose: () => void;
  activeDesignSystem: DesignSystemProfile | null;
  docId?: string;
  frameId?: string;
  repoPath: string | null;
  catalog: WorkspaceSnapshot["componentCatalog"]["localComponents"];
  contextKey: string;
  documents: WorkspaceSnapshot["documents"];
  closeState: RefObject<"editing" | "applying" | null>;
  onApplied: (res: ApplyShadcnThemeResult) => void;
  notify: (message: string) => void;
}

function ThemeModal({ children, close, label = "Tema shadcn/ui", full = false }: {
  children: ReactNode; close: () => void; label?: string; full?: boolean;
}) {
  const modal = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const node = modal.current!;
    node.showModal();
    node.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
    return () => node.close();
  }, []);
  return (
    <dialog ref={modal} aria-label={label} aria-modal="true" onCancel={(e) => { e.stopPropagation(); e.preventDefault(); close(); }}
      onClick={(e) => {
        e.stopPropagation();
        if (e.target !== e.currentTarget) return;
        const box = e.currentTarget.getBoundingClientRect();
        if (e.clientX < box.left || e.clientX > box.right || e.clientY < box.top || e.clientY > box.bottom) close();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        const root = e.currentTarget;
        if (e.key === "Tab") {
          const items = [...root.querySelectorAll<HTMLElement>("button, input, select, textarea, summary, [tabindex]")]
            .filter((item) => item.tabIndex >= 0 && !item.matches(":disabled") && !item.closest("[inert]") &&
              item.getClientRects().length && getComputedStyle(item).visibility !== "hidden");
          const start = e.shiftKey ? items[0] : items.at(-1);
          if (!start || e.target === start || e.target === root) {
            e.preventDefault();
            (e.shiftKey ? items.at(-1) : items[0])?.focus();
          }
        }
        if (e.target instanceof HTMLElement && e.target.role === "tab" && ["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
          e.preventDefault();
          const tabs = [...e.target.parentElement!.querySelectorAll<HTMLElement>('[role="tab"]')];
          const index = e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 :
            (tabs.indexOf(e.target) + (e.key === "ArrowLeft" ? -1 : 1) + tabs.length) % tabs.length;
          tabs[index]?.focus();
          tabs[index]?.click();
        }
      }}
      className={`m-auto overflow-hidden rounded-2xl border border-line bg-panel text-body shadow-2xl backdrop:bg-black/60 backdrop:backdrop-blur-xs
        ${full ? "h-[min(730px,94vh)] w-[min(1040px,96vw)] open:flex open:flex-col" : "max-w-sm p-5 text-sm"}`}>
      {children}
    </dialog>
  );
}

export function ShadcnThemeDialog(props: ShadcnThemeDialogProps) {
  return props.open ? <OpenThemeDialog {...props} /> : null;
}

function OpenThemeDialog(props: ShadcnThemeDialogProps) {
  const [context, setContext] = useState<ThemeContext>();
  const [error, setError] = useState<string>();
  const { onClose } = props;
  const [opener] = useState(() => document.activeElement);
  // Closing both dialogs together can leave focus on a removed discard prompt.
  useEffect(() => () => {
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus({ preventScroll: true });
  }, [opener]);
  // Capture the opening selection only. Catalog updates must not replace a draft.
  const [{ docId, frameId }] = useState(() => ({ docId: props.docId, frameId: props.frameId }));
  useEffect(() => {
    let current = true;
    api.getShadcnThemeContext(docId, frameId).then(
      (value) => { if (current) setContext(value); },
      (err) => { if (current) setError(String(err)); },
    );
    return () => {
      current = false;
    };
  }, [docId, frameId]);

  if (context) return <ThemeEditor {...props} context={context} />;
  return <ThemeModal close={onClose}>
    <p role={error ? "alert" : "status"}>{error ?? "Lendo tema atual…"}</p>
    <button className="mt-3 text-accent" onClick={onClose}>Cancelar</button>
  </ThemeModal>;
}

function ThemeEditor({
  context: original, onClose: close, activeDesignSystem, onApplied, notify, documents, closeState, repoPath, catalog, contextKey,
}: ShadcnThemeDialogProps & { context: ThemeContext }) {
  const editor = useThemeDraft(original);
  const { state, dispatch, setDraft } = editor;
  const { source: context, draft, mode, view, selection } = state;
  const [react, setReact] = useState(false);
  const [tab, setTab] = useState("Temas prontos");
  const advanced = tab === "Avançado";
  const saved = tab === "Meus temas";
  const controls = useRef<HTMLDivElement>(null);
  const showTab = (name: string) => {
    setTab(name);
    controls.current?.scrollTo(0, 0);
  };
  const reviewPanel = useRef<HTMLDivElement>(null);
  const [token, setToken] = useState("--primary");
  const [discard, setDiscard] = useState(false);
  const accessibility = useRef<HTMLDetailsElement>(null);
  const writing = useRef(false);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const detectedStyle = context.detectedShadcn?.style;
  const legacy = detectedStyle && ["default", "new-york", "new-york-v4"].includes(detectedStyle);
  const session = useThemeImport(draft);
  const [sliderDraft, setSliderDraft] = useState<ShadcnThemeDraft>();
  const [lastPreview, setPreview] = useState<ShadcnThemePreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reviewed, setReviewed] = useState<ReturnType<typeof buildThemeInput>>();
  const [applying, setApplying] = useState(false);
  const [saving, setSaving] = useState(false);
  const busy = applying || saving;
  const [copiedCss, setCopiedCss] = useState(false);
  const reqIdRef = useRef(0);
  const proposal = session.state ? session.candidate : draft;
  const invalidMeasure = Object.values(proposal?.metricOverrides ?? {}).some((value) => !Number.isFinite(value) || value < 0);
  const densityError = invalidMeasure ? "Informe uma medida finita e não negativa." :
    error?.includes("alturas positivas") ? error : undefined;
  // Workspace changes invalidate the review while preserving all draft fields.
  const themeInput = useMemo(() => !invalidMeasure && proposal ? buildThemeInput(proposal) : undefined,
    [proposal, invalidMeasure, documents, activeDesignSystem?.id]);

  const loadingPreview = !!themeInput && reviewed !== themeInput;
  const preview = themeInput && !loadingPreview && !error ? lastPreview : null;
  // Slider edits already supply the full color. Keep focus during their debounce only.
  const editingSlider = loadingPreview && sliderDraft === draft;
  const shown = view === "current" && !session.state && !densityError ? context : preview;
  const dirty = !!session.state || editor.customized || selection.id !== "current" || draft.syncToCode || !!draft.activeColorMode;
  useLayoutEffect(() => {
    closeState.current = busy ? "applying" : dirty ? "editing" : null;
    return () => { closeState.current = null; };
  }, [closeState, busy, dirty]);
  const onClose = () => {
    if (writing.current) return;
    if (dirty) setDiscard(true);
    else close();
  };
  useEffect(() => {
    if (!state.reviewed) return;
    reviewPanel.current?.scrollIntoView({ block: "center" });
    reviewPanel.current?.focus({ preventScroll: true });
  }, [state.reviewed]);
  // Live preview debounce
  useEffect(() => {
    const id = ++reqIdRef.current;
    dispatch({ type: "review" });
    setError(null);
    if (!themeInput) {
      setSliderDraft(undefined);
      setReviewed(undefined);
      return;
    }
    const timer = window.setTimeout(async () => {
      try {
        const res = await api.previewShadcnTheme(themeInput);
        if (reqIdRef.current !== id) return;
        setPreview(res);
        setError(null);
      } catch (err) {
        if (reqIdRef.current !== id) return;
        setError(String(err));
      } finally {
        if (reqIdRef.current === id) setReviewed(themeInput);
      }
    }, 120);
    return () => { ++reqIdRef.current; window.clearTimeout(timer); };
  }, [themeInput]);

  const fileCount = preview?.codeReview?.files.length ?? 0;
  const blocked = draft.syncToCode && !preview?.codeReview?.compatible;
  const ready = !state.pending && !session.state && !busy && !blocked && preview && preview.reviewId &&
    (preview.changes.length > 0 || preview.profileChanges.length > 0 || fileCount > 0);
  const needsReview = ready && preview?.requiresReview && state.reviewed !== preview;

  const refresh = async () => {
    const id = ++reqIdRef.current;
    try {
      const next = await api.getShadcnThemeContext(context.docId ?? undefined, context.frameId ?? undefined);
      if (reqIdRef.current !== id) return;
      dispatch({ type: "refresh", source: next });
    } catch (err) {
      if (reqIdRef.current === id) setError(String(err));
    }
  };

  const handleCopyCss = async () => {
    if (!preview || session.state) return;
    try {
      await navigator.clipboard.writeText(formatThemePreviewCss(preview));
      if (!mounted.current) return;
      setCopiedCss(true);
      notify("CSS do tema (`:root`, `.dark` e `@theme inline`) copiado.");
      window.setTimeout(() => setCopiedCss(false), 1500);
    } catch {
      if (mounted.current) notify("Não foi possível copiar o CSS para a área de transferência.");
    }
  };

  const handleApply = async () => {
    if (writing.current || !ready || !preview || !themeInput) return;
    if (needsReview) {
      dispatch({ type: "review", preview });
      return;
    }
    writing.current = true;
    setApplying(true);
    try {
      const res = await api.applyShadcnTheme(themeInput, preview.reviewId);
      if (!mounted.current) return;
      onApplied(res);
      close();
    } catch (err) {
      dispatch({ type: "review" });
      setError(String(err));
    } finally {
      writing.current = false;
      setApplying(false);
    }
  };

  const canvas = <>
    {shown ? (
      <ThemeCanvasPreview preview={shown} mode={mode} token={advanced ? token : undefined} />
    ) : (
      <div className="flex min-h-[min(42vh,360px)] items-center justify-center rounded-xl border border-line p-6 text-center text-xs text-muted">
        {densityError ? "Confira as medidas em Aparência." : error ? "Prévia indisponível." : session.state && !session.candidate
          ? "Conclua a leitura ou cancele a importação para ver a prévia." : "Carregando prévia do tema…"}
      </div>
    )}
    {shown && <div className="space-y-1 text-xs text-muted">
      <p className="font-medium text-body">
        <span>Prévia ao vivo</span> · {shown.style} · Botões de {shown.metrics.sizeControlMd} px · {shown.metrics.fontSans}
      </p>
      {shown.metrics.fontSans !== "system-ui" && shown.metrics.fontSans !== "Inter" && isFontMissing(shown.metrics.fontSans) &&
        <p className="break-words text-warning">{shown.metrics.fontSans} indisponível. A amostra usa {shown.metrics.fontSans === "JetBrains Mono" ? "a fonte monoespaçada do sistema" : "Figmify Inter"}.</p>}
      <p>Os modos Claro e Escuro mudam só a prévia.</p>
    </div>}
  </>;
  return (
    <ThemeModal close={onClose} full>
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-selected text-accent">
              <Palette className="h-4 w-4" aria-hidden="true" />
            </div>
            <div>
              <h2
                id="shadcn-theme-dialog-title"
                className="text-base font-semibold text-ink"
              >
                Tema shadcn/ui
              </h2>
              <p className="text-xs text-muted">
                {activeDesignSystem?.name ?? "shadcn/ui"} · {context.themeCollectionId
                  ? context.targetName : context.targetName ? `Sem biblioteca · Criar coleções em ${context.targetName}` : "Sem biblioteca · Perfil atual"}
                {context.mixedModes && " · Vários modos nas telas"}
                {legacy && ` · Estilo legado no código (${detectedStyle})`}
                {legacy && !context.styleCollectionId && ` · Amostra em ${preview?.style ?? context.style}`}
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            aria-label="Fechar diálogo de tema shadcn"
            className="rounded-lg p-1.5 text-muted hover:bg-hover hover:text-ink"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div inert={busy} className="grid min-h-0 flex-1 grid-cols-[45%_55%]">
          <div className="flex min-h-0 min-w-0 flex-col border-r border-line">
            <div role="tablist" aria-label="Personalização do tema" className="mx-5 mt-4 grid grid-cols-[1.15fr_1fr_1fr] rounded-lg bg-surface p-1">
              {([["Temas prontos", LayoutGrid], ["Avançado", SlidersHorizontal], ["Meus temas", Star]] as const).map(([title, Icon]) =>
                <button role="tab" type="button" key={title} aria-selected={tab === title} tabIndex={tab === title ? 0 : -1} onClick={() => showTab(title)}
                  className="flex items-center justify-center gap-1.5 rounded-md px-1 py-2 text-[13px] font-medium text-muted hover:text-ink aria-selected:bg-panel aria-selected:text-ink aria-selected:shadow-control">
                  <Icon className="size-4" aria-hidden="true" />{title}
                </button>)}
            </div>
            <div ref={controls} role="tabpanel" aria-label={tab}
              className="figmify-scroll min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
              {!advanced && !saved && <>
                {session.state && <p className="text-xs text-body">Volte a Avançado para concluir ou cancelar a importação.</p>}
                <div inert={!!session.state}><ThemeGallery editor={editor} preview={preview} /></div>
              </>}
              {saved && session.state && <p className="text-xs text-body">Volte a Avançado para concluir ou cancelar a importação.</p>}
              <div hidden={!saved} inert={!!session.state}>
                <SavedThemes editor={editor} preview={preview} active={saved} lock={(value) => {
                  writing.current = value;
                  setSaving(value);
                }} />
              </div>
              <div hidden={!advanced}>
                <ThemeAdvanced editor={editor} session={session} preview={preview} lastPreview={lastPreview}
                  colorReady={!session.state && (!!preview || editingSlider)} token={token} select={setToken}
                  accessibility={accessibility} error={densityError} copied={copiedCss} copy={() => void handleCopyCss()}
                  change={(patch) => {
                    if (patch.previewMode) return dispatch({ type: "mode", mode: patch.previewMode });
                    if (patch.swatches) {
                      const next = { ...draft, ...patch };
                      setSliderDraft(next);
                      setDraft(next);
                    } else dispatch({ type: "editField", patch });
                  }} />
              </div>
              {preview && <div hidden={!advanced && !preview.codeReview && !state.reviewed}
                ref={reviewPanel} tabIndex={-1}>
                <ThemeReview preview={preview} canvasOnly={() => setDraft((d) => ({ ...d, syncToCode: false }))} />
              </div>}
              {/* Validation and base mismatch */}
              {error && !densityError && (
                <div
                  role="alert"
                  className="flex items-start gap-2 rounded-xl border border-danger/40 bg-danger/10 p-3 text-xs text-danger"
                >
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{error}</span>
                  <button className="font-semibold underline" onClick={() => void refresh()}>Atualizar revisão</button>
                </div>
              )}
              {preview?.baseMismatchWarning && (
                <div
                  role="alert"
                  className="flex items-start gap-2 rounded-xl border border-warning/40 bg-warning/10 p-3 text-xs text-warning"
                >
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{preview.baseMismatchWarning}</span>
                </div>
              )}
            </div>
          </div>
          <section aria-label={react ? "Prévia React do projeto" : "Prévia do Canvas"} className="figmify-scroll min-w-0 space-y-2.5 overflow-y-auto bg-workspace px-6 py-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div role="group" aria-label="Origem da prévia" className="flex gap-1 rounded-lg border border-line bg-panel p-1">
                {["Canvas", "React do projeto"].map((name, index) =>
                  <button key={name} type="button" aria-pressed={react === !!index} onClick={() => setReact(!!index)}
                    className="rounded-md px-2.5 py-1 text-xs font-medium text-muted hover:text-ink aria-pressed:bg-selected aria-pressed:text-accent">
                    {name}
                  </button>)}
              </div>
              <div role="group" aria-label="Modo da prévia" className="flex gap-1 rounded-lg border border-line bg-panel p-1">
                {([["light", "Claro", Sun], ["dark", "Escuro", Moon]] as const).map(([value, title, Icon]) =>
                  <button key={value} type="button" aria-pressed={mode === value} onClick={() => dispatch({ type: "mode", mode: value })}
                    className="flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium text-muted hover:text-ink aria-pressed:bg-selected aria-pressed:text-accent">
                    <Icon className="size-3.5" aria-hidden="true" />{title}
                  </button>)}
              </div>
            </div>
            <div role="group" aria-label="Comparar temas" className="flex gap-1 rounded-lg bg-hover/70 p-1">
              {([["current", "Atual"], ["proposal", "Proposta"]] as const).map(([value, label]) =>
                <button key={value} type="button" aria-pressed={view === value} onClick={() => dispatch({ type: "compare", view: value })}
                  className="flex-1 rounded-md py-1.5 text-xs font-medium text-muted hover:text-ink aria-pressed:bg-panel aria-pressed:text-ink aria-pressed:shadow-control">
                  {label}
                </button>)}
            </div>
            {preview && (view === "proposal" || session.state ? <ContrastSummary preview={preview} open={() => {
              const issue = preview.contrastPairs.find((pair) => pair.grade === "fail");
              if (issue) {
                dispatch({ type: "mode", mode: issue.mode });
                setToken(issue.foreground);
              }
              showTab("Avançado");
              if (accessibility.current) accessibility.current.open = true;
              requestAnimationFrame(() => {
                const heading = accessibility.current?.querySelector("summary");
                heading?.focus();
                heading?.scrollIntoView({ block: "start" });
                accessibility.current?.querySelector("button")?.scrollIntoView({ block: "nearest" });
              });
            }} /> : <p className="rounded-lg border border-line bg-panel px-3 py-2 text-xs text-muted">
              Volte à Proposta para conferir o contraste dos ajustes.
            </p>)}
            {react ? (
              <ThemeReactPreview key={contextKey} repoPath={repoPath} catalog={catalog} contextKey={contextKey}
                mode={mode} sample={shown ?? (loadingPreview ? lastPreview : null)} pending={!shown}>
                {canvas}
              </ThemeReactPreview>
            ) : canvas}
          </section>
        </div>

        <div className="flex items-center justify-between gap-3 border-t border-line px-5 py-3">
          <div className="min-w-0 text-xs text-muted" role="status">
            <p className="font-semibold text-ink">
              {editor.customized ? "Personalizado · " : ""}{selection.name} · {draft.syncToCode ? "Canvas e código" : "Somente no Canvas"}
            </p>
            {preview ? <>
              {preview.changes.length || preview.profileChanges.length || fileCount
                ? <>
                  {preview.changes.length} {preview.changes.length === 1 ? "alteração" : "alterações"} no Canvas
                  {" · "}{preview.affectedFrames.length} {preview.affectedFrames.length === 1 ? "camada" : "camadas"}
                  {" · "}{preview.profileChanges.length} no perfil
                </>
                : "Nenhuma alteração para aplicar"}
              {fileCount > 0 && ` · ${fileCount} em disco · Desfazer no Canvas não reverte os arquivos.`}
              {blocked && <span role="alert" className="text-warning"> · {preview.codeReview?.warnings[0]}</span>}
            </> : loadingPreview ? "Atualizando prévia…" : "Revise os ajustes antes de aplicar."}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={onClose}
              className="rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-medium text-body hover:border-edge hover:text-ink"
            >
              Cancelar
            </button>
            <button
              type="button"
              disabled={!ready}
              onClick={() => void handleApply()}
              className="rounded-lg bg-action px-4 py-2.5 text-[13px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
            >
              {saving ? "Salvando…" : applying ? "Aplicando…" : needsReview ? "Revisar alterações" : "Aplicar tema"}
            </button>
          </div>
        </div>
        {discard && <ThemeModal close={() => setDiscard(false)} label="Descartar ajustes?">
          <h3 className="font-semibold text-ink">Descartar ajustes?</h3>
          <p className="mt-2 text-xs text-muted">Ao fechar, você perde as alterações que ainda não aplicou.</p>
          <div className="mt-4 flex gap-2 text-xs font-medium">
            <button className="rounded-lg border border-line px-3 py-2 hover:bg-hover" onClick={() => setDiscard(false)}>Continuar editando</button>
            <button className="rounded-lg bg-danger px-3 py-2 text-white" onClick={close}>Descartar ajustes</button>
          </div>
        </ThemeModal>}
    </ThemeModal>
  );
}
