import { ThemeChanges, ThemeReport, ThemeStudio } from "./ThemeStudio";
import { useEffect, useMemo, useRef, useState } from "react";
import { AlertTriangle, Check, Copy, Palette, Sparkles, X } from "lucide-react";
import { api } from "../lib/tauri";
import {
  SHADCN_ACCENT_THEMES,
  SHADCN_BASE_COLORS,
  SHADCN_ICON_LIBRARIES,
  SHADCN_RADIUS_OPTIONS,
  SHADCN_STYLE_OPTIONS,
  buildThemeInput,
  formatThemePreviewCss,
  type ShadcnThemeDraft,
} from "../lib/shadcnTheme";
import type {
  ApplyShadcnThemeResult,
  DesignSystemProfile,
  DetectedShadcnConfig,
  ShadcnThemePreview,
} from "../types";

interface ShadcnThemeDialogProps {
  open: boolean;
  onClose: () => void;
  activeDesignSystem: DesignSystemProfile | null;
  detectedShadcn?: DetectedShadcnConfig | null;
  hasRepo: boolean;
  isFigmifyApp?: boolean;
  currentColorMode?: "dark" | "light";
  onApplied: (res: ApplyShadcnThemeResult) => void;
  notify: (message: string) => void;
}

function parseInitialStyle(detected?: DetectedShadcnConfig | null): string {
  const raw = detected?.style?.trim().toLowerCase() ?? "";
  const cleaned = raw.replace(/^(radix|base)-/, "");
  const hit = SHADCN_STYLE_OPTIONS.find((s) => s.id === cleaned);
  return hit?.id ?? "vega";
}

function parseInitialBase(detected?: DetectedShadcnConfig | null, primitives?: string): "radix" | "base" {
  const raw = detected?.base?.toLowerCase() || detected?.style?.toLowerCase() || primitives || "";
  return raw.startsWith("base") ? "base" : "radix";
}

function ThemeModeCard({
  label,
  tokens,
  styleTokens,
  radius,
}: {
  label: string;
  tokens: Record<string, string>;
  styleTokens: Record<string, string>;
  radius: string;
}) {
  const bg = tokens["--background"] ?? "#09090B";
  const fg = tokens["--foreground"] ?? "#FAFAFA";
  const card = tokens["--card"] ?? bg;
  const cardFg = tokens["--card-foreground"] ?? fg;
  const primary = tokens["--primary"] ?? "#18181B";
  const primaryFg = tokens["--primary-foreground"] ?? "#FAFAFA";
  const secondary = tokens["--secondary"] ?? "#27272A";
  const secondaryFg = tokens["--secondary-foreground"] ?? fg;
  const mutedFg = tokens["--muted-foreground"] ?? fg;
  const border = tokens["--border"] ?? "#27272A";
  const destructive = tokens["--destructive"] ?? "#EF4444";

  return (
    <div
      className="rounded-xl border p-3 transition-colors"
      style={{ backgroundColor: bg, color: fg, borderColor: border, fontFamily: styleTokens?.["--font-sans"] }}
    >
      <div className="mb-2 flex items-center justify-between text-[10px] font-semibold">
        <span>{label}</span>
        <span className="font-mono opacity-70">{radius}</span>
      </div>
      <div
        className="space-y-2 border p-2.5"
        style={{
          backgroundColor: card,
          boxShadow: styleTokens?.["--shadow-md"],
          color: cardFg,
          borderColor: border,
          borderRadius: radius,
        }}
      >
        <div className="text-xs font-semibold">Resumo da conta</div>
        <div className="text-[10px]" style={{ color: mutedFg }}>
          Prévia em tempo real dos tokens semânticos.
        </div>
        <div className="flex items-center gap-1.5 pt-1">
          <span
            className="inline-flex items-center px-2.5 py-1 text-[10px] font-semibold"
            style={{
              backgroundColor: primary,
              color: primaryFg,
              borderRadius: radius,
            }}
          >
            Salvar
          </span>
          <span
            className="inline-flex items-center border px-2 py-1 text-[10px] font-medium"
            style={{
              backgroundColor: secondary,
              color: secondaryFg,
              borderColor: border,
              borderRadius: radius,
            }}
          >
            Secundário
          </span>
          <span
            className="ml-auto inline-block h-3.5 w-3.5 rounded-full"
            title="--destructive"
            style={{ backgroundColor: destructive }}
          />
        </div>
      </div>
    </div>
  );
}

export function ShadcnThemeDialog({
  open,
  onClose,
  activeDesignSystem,
  detectedShadcn,
  hasRepo,
  isFigmifyApp = true,
  currentColorMode = "dark",
  onApplied,
  notify,
}: ShadcnThemeDialogProps) {
  const [draft, setDraft] = useState<ShadcnThemeDraft>(() => ({
    mode: "presets",
    style: parseInitialStyle(detectedShadcn),
    baseColor: "neutral",
    accentTheme: "default",
    radius: "0.5rem",
    iconLibrary: detectedShadcn?.iconLibrary || "lucide",
    base: parseInitialBase(detectedShadcn, activeDesignSystem?.primitives),
    activeColorMode: currentColorMode,
    syncToCode: false,
    css: "",
    presetText: "",
  }));

  const [preview, setPreview] = useState<ShadcnThemePreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reviewed, setReviewed] = useState<ReturnType<typeof buildThemeInput>>();
  const [applying, setApplying] = useState(false);
  const [copiedCss, setCopiedCss] = useState(false);
  const reqIdRef = useRef(0);
  const openerRef = useRef<HTMLElement | null>(null);

  // Capture trigger element on open and restore focus on close
  useEffect(() => {
    if (open) {
      openerRef.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
      return;
    }
    openerRef.current?.focus();
    openerRef.current = null;
  }, [open]);

  // A live components.json update must not replace a draft while the dialog is open.
  const wasOpen = useRef(false);
  useEffect(() => {
    const opening = open && !wasOpen.current;
    wasOpen.current = open;
    if (!opening) return;
    setError(null);
    setPreview(null);
    setDraft({
      mode: "presets",
      style: parseInitialStyle(detectedShadcn),
      baseColor: "neutral",
      accentTheme: "default",
      radius: "0.5rem",
      iconLibrary: detectedShadcn?.iconLibrary || "lucide",
      base: parseInitialBase(detectedShadcn, activeDesignSystem?.primitives),
      activeColorMode: currentColorMode,
      syncToCode: false,
      css: "",
      presetText: "",
    });
  }, [open, detectedShadcn, activeDesignSystem?.primitives, hasRepo, isFigmifyApp, currentColorMode]);

  // Close on Escape
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  const themeInput = useMemo(() => buildThemeInput(draft), [draft]);

  const loadingPreview = reviewed !== themeInput;

  // Live preview debounce
  useEffect(() => {
    if (!open) return;
    const id = ++reqIdRef.current;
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
  }, [open, themeInput]);

  if (!open) return null;

  const isLyra = draft.style.toLowerCase() === "lyra";
  const effectiveRadius = preview?.radius ?? (isLyra ? "0rem" : draft.radius);

  const handleCopyCss = async () => {
    if (!preview) return;
    try {
      await navigator.clipboard.writeText(formatThemePreviewCss(preview));
      setCopiedCss(true);
      notify("CSS do tema (`:root`, `.dark` e `@theme inline`) copiado.");
      window.setTimeout(() => setCopiedCss(false), 1500);
    } catch {
      notify("Não foi possível copiar o CSS para a área de transferência.");
    }
  };

  const handleApply = async () => {
    if (applying || error || loadingPreview) return;
    setApplying(true);
    try {
      const res = await api.applyShadcnTheme(themeInput);
      onApplied(res);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setApplying(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="shadcn-theme-dialog-title"
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-line bg-panel shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-selected text-accent">
              <Palette className="h-4 w-4" aria-hidden="true" />
            </div>
            <div>
              <h2
                id="shadcn-theme-dialog-title"
                className="text-sm font-semibold text-ink"
              >
                Tema shadcn/ui
              </h2>
              <p className="text-[11px] text-muted">
                {activeDesignSystem?.name ?? "shadcn/ui"} · Presets oficiais ou CSS do{" "}
                <code className="font-mono text-body">tweakcn</code>
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Fechar diálogo de tema shadcn"
            className="rounded-lg p-1.5 text-muted hover:bg-hover hover:text-ink"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        {/* Mode Tabs */}
        <div className="flex items-center justify-between border-b border-line bg-workspace px-5 py-2">
          <div role="tablist" aria-label="Origem do tema shadcn" className="flex gap-1">
            <button
              type="button"
              role="tab"
              aria-selected={draft.mode === "presets"}
              onClick={() => {
                setError(null);
                setDraft((d) => ({ ...d, mode: "presets" }));
              }}
              className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                draft.mode === "presets"
                  ? "bg-panel text-ink shadow-control"
                  : "text-muted hover:text-body"
              }`}
            >
              <Sparkles className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
              Presets (shadcn/ui Create)
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={draft.mode === "css"}
              onClick={() => {
                setError(null);
                setDraft((d) => ({ ...d, mode: "css" }));
              }}
              className={`rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                draft.mode === "css"
                  ? "bg-panel text-ink shadow-control"
                  : "text-muted hover:text-body"
              }`}
            >
              Importar tweakcn CSS
            </button>
          </div>

          <div className="flex items-center gap-1.5 text-[11px] text-muted">
            <span>Modo padrão:</span>
            <select
              aria-label="Modo de cor padrão"
              value={draft.activeColorMode}
              onChange={(e) =>
                setDraft((d) => ({
                  ...d,
                  activeColorMode: e.target.value as "dark" | "light",
                }))
              }
              className="rounded-md border border-line bg-panel px-2 py-0.5 text-[11px] text-ink"
            >
              <option value="dark">Dark</option>
              <option value="light">Light</option>
            </select>
          </div>
        </div>

        {/* Body */}
        <div className="figmify-scroll grid flex-1 grid-cols-1 gap-5 overflow-y-auto p-5 md:grid-cols-12">
          {/* Left Controls */}
          <div className="space-y-4 md:col-span-7">
            {draft.mode === "presets" ? (
              <>
                <div className="space-y-1.5">
                  <div className="text-[11px] font-semibold text-body">
                    Estilo visual (8 estilos oficiais)
                  </div>
                  <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                    {SHADCN_STYLE_OPTIONS.map((opt) => {
                      const active = draft.style === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          aria-pressed={active}
                          onClick={() =>
                            setDraft((d) => ({
                              ...d,
                              style: opt.id,
                              radius: opt.lockedRadius ?? d.radius,
                            }))
                          }
                          className={`rounded-lg border px-2.5 py-2 text-left transition-colors ${
                            active
                              ? "border-accent bg-selected text-accent"
                              : "border-line bg-workspace text-body hover:border-edge hover:text-ink"
                          }`}
                        >
                          <div className="text-xs font-semibold">{opt.label}</div>
                          <div className="mt-0.5 line-clamp-1 text-[9px] text-muted">
                            {opt.description}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="text-[11px] font-semibold text-body">Cor base</div>
                  <div className="flex flex-wrap gap-1.5">
                    {SHADCN_BASE_COLORS.map((c) => {
                      const active = draft.baseColor === c.id;
                      return (
                        <button
                          key={c.id}
                          type="button"
                          aria-pressed={active}
                          onClick={() => setDraft((d) => ({ ...d, baseColor: c.id }))}
                          className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-medium ${
                            active
                              ? "border-accent bg-selected text-accent"
                              : "border-line bg-workspace text-body hover:border-edge"
                          }`}
                        >
                          <span
                            className="h-3 w-3 rounded-full border border-white/20"
                            style={{ backgroundColor: c.hex }}
                          />
                          {c.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="text-[11px] font-semibold text-body">Cor de destaque</div>
                  <div className="flex flex-wrap gap-1.5">
                    {SHADCN_ACCENT_THEMES.map((c) => {
                      const active = draft.accentTheme === c.id;
                      return (
                        <button
                          key={c.id}
                          type="button"
                          aria-pressed={active}
                          onClick={() => setDraft((d) => ({ ...d, accentTheme: c.id }))}
                          className={`flex items-center gap-1.5 rounded-lg border px-2 py-1 text-[11px] font-medium ${
                            active
                              ? "border-accent bg-selected text-accent"
                              : "border-line bg-workspace text-body hover:border-edge"
                          }`}
                        >
                          <span
                            className="h-3 w-3 rounded-full border border-white/20"
                            style={{ backgroundColor: c.hex }}
                          />
                          {c.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <label
                      htmlFor="shadcn-radius-select"
                      className="block text-[11px] font-semibold text-body"
                    >
                      Raio de borda
                    </label>
                    <select
                      id="shadcn-radius-select"
                      disabled={isLyra}
                      value={isLyra ? "0rem" : draft.radius}
                      onChange={(e) =>
                        setDraft((d) => ({ ...d, radius: e.target.value }))
                      }
                      className="w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink disabled:opacity-60"
                    >
                      {SHADCN_RADIUS_OPTIONS.map((r) => (
                        <option key={r.value} value={r.value}>
                          {r.label}
                        </option>
                      ))}
                    </select>
                    {isLyra && (
                      <p className="text-[10px] text-muted">
                        O estilo Lyra fixa o raio em 0rem.
                      </p>
                    )}
                  </div>

                  <div className="space-y-1">
                    <label
                      htmlFor="shadcn-icon-lib-select"
                      className="block text-[11px] font-semibold text-body"
                    >
                      Biblioteca de ícones
                    </label>
                    <select
                      id="shadcn-icon-lib-select"
                      value={draft.iconLibrary}
                      onChange={(e) =>
                        setDraft((d) => ({ ...d, iconLibrary: e.target.value }))
                      }
                      className="w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                    >
                      {SHADCN_ICON_LIBRARIES.map((lib) => (
                        <option key={lib.id} value={lib.id}>
                          {lib.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="space-y-1">
                  <label
                    htmlFor="shadcn-preset-text"
                    className="block text-[11px] font-semibold text-body"
                  >
                    URL ou flags do shadcn/ui Create (opcional, leitura offline)
                  </label>
                  <input
                    id="shadcn-preset-text"
                    type="text"
                    value={draft.presetText}
                    onChange={(e) =>
                      setDraft((d) => ({ ...d, presetText: e.target.value }))
                    }
                    placeholder={"Ex.: ?style=nova&theme=blue&radius=0.5rem ou --style lyra"}
                    className="w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-[11px] text-ink placeholder:text-muted focus:border-accent focus:outline-none"
                  />
                </div>
              </>
            ) : (
              <div className="space-y-2">
                <label
                  htmlFor="tweakcn-css-input"
                  className="block text-[11px] font-semibold text-body"
                >
                  Cole o CSS de <code className="font-mono text-ink">:root</code> e{" "}
                  <code className="font-mono text-ink">.dark</code> (OKLCH, HSL, RGB ou HEX)
                </label>
                <textarea
                  id="tweakcn-css-input"
                  aria-label="CSS do tema tweakcn ou shadcn"
                  rows={12}
                  value={draft.css}
                  onChange={(e) => setDraft((d) => ({ ...d, css: e.target.value, swatches: {} }))}
                  placeholder={`:root {\n  --background: oklch(1 0 0);\n  --foreground: oklch(0.145 0 0);\n  --primary: oklch(0.55 0.22 260);\n  --primary-foreground: oklch(0.985 0 0);\n  --radius: 0.5rem;\n}\n\n.dark {\n  --background: oklch(0.145 0 0);\n  --foreground: oklch(0.985 0 0);\n}`}
                  className="figmify-scroll w-full rounded-xl border border-line bg-workspace p-3 font-mono text-[11px] leading-relaxed text-ink placeholder:text-muted focus:border-accent focus:outline-none"
                />
                <p className="text-[10px] text-muted">
                  Apenas blocos <code className="font-mono">:root</code>,{" "}
                  <code className="font-mono">.dark</code> e{" "}
                  <code className="font-mono">@theme inline</code> com custom properties{" "}
                  <code className="font-mono">--*</code> são aceitos (sem{" "}
                  <code className="font-mono">@import</code> ou{" "}
                  <code className="font-mono">url()</code>).
                </p>
              </div>
            )}

            {preview && <ThemeStudio draft={draft} preview={preview} change={(patch) => setDraft((d) => ({ ...d, ...patch }))} />}
            {preview && !loadingPreview && !error && <ThemeChanges preview={preview} />}

            {/* Alerts (Validation, WCAG Contrast, Base Mismatch) */}
            {error && (
              <div
                role="alert"
                className="flex items-start gap-2 rounded-xl border border-danger/40 bg-danger/10 p-3 text-xs text-danger"
              >
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                <span>{error}</span>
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

            {preview && preview.contrastWarnings.length > 0 && (
              <div
                role="alert"
                className="space-y-1 rounded-xl border border-warning/40 bg-warning/10 p-3 text-xs text-warning"
              >
                <div className="flex items-center gap-1.5 font-semibold">
                  <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>Avisos de contraste WCAG ({preview.contrastWarnings.length})</span>
                </div>
                <ul className="list-disc space-y-0.5 pl-4 text-[11px]">
                  {preview.contrastWarnings.slice(0, 4).map((w, idx) => (
                    <li key={idx}>{w}</li>
                  ))}
                </ul>
              </div>
            )}
          </div>

          {/* Right Live Preview */}
          <div className="self-start space-y-3 md:sticky md:top-0 md:col-span-5">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-semibold text-body">
                Prévia ao vivo {loadingPreview && "…"}
              </span>
              {preview && (
                <span className="rounded bg-selected px-1.5 py-0.5 font-mono text-[10px] text-accent">
                  {preview.style}
                </span>
              )}
            </div>

            {preview ? (
              <div className="space-y-2.5">
                <ThemeModeCard
                  label="Dark"
                  tokens={preview.darkTokens}
                  styleTokens={preview.styleTokens}
                  radius={effectiveRadius}
                />
                <ThemeModeCard
                  label="Light"
                  tokens={preview.lightTokens}
                  styleTokens={preview.styleTokens}
                  radius={effectiveRadius}
                />
                <ThemeReport preview={preview} />
              </div>
            ) : (
              <div className="rounded-xl border border-line bg-workspace p-6 text-center text-xs text-muted">
                Carregando prévia do tema…
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line bg-workspace px-5 py-3">
          <label
            className={`flex items-center gap-2 text-xs ${
              hasRepo ? "cursor-pointer text-body" : "cursor-not-allowed text-muted opacity-60"
            }`}
          >
            <input
              type="checkbox"
              disabled={!hasRepo}
              checked={hasRepo && draft.syncToCode}
              onChange={(e) =>
                setDraft((d) => ({ ...d, syncToCode: e.target.checked }))
              }
              className="accent-action"
            />
            <span>Sincronizar com o código do projeto</span>
          </label>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={!preview || loadingPreview || Boolean(error)}
              onClick={() => void handleCopyCss()}
              className="flex items-center gap-1.5 rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-medium text-body hover:border-edge hover:text-ink disabled:opacity-40"
            >
              {copiedCss ? (
                <Check className="h-3.5 w-3.5 text-success" aria-hidden="true" />
              ) : (
                <Copy className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              <span>{copiedCss ? "Copiado" : "Copiar CSS"}</span>
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-medium text-body hover:border-edge hover:text-ink"
            >
              Cancelar
            </button>
            <button
              type="button"
              disabled={applying || loadingPreview || Boolean(error) || !preview || (draft.mode === "css" && !draft.css.trim())}
              onClick={() => void handleApply()}
              className="rounded-lg bg-action px-4 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-40"
            >
              {applying ? "Aplicando…" : "Aplicar tema"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
