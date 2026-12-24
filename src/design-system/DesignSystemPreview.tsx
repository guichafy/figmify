import { StoryPreview } from "./StoryPreview";
import { AlertTriangle, FileQuestion, Play } from "lucide-react";
import type { DesignSystemProfile, StorybookStoryEntry } from "../types";

interface DesignSystemPreviewProps {
  componentName: string;
  props: Record<string, string>;
  profile?: DesignSystemProfile | null;
  storybookStory?: StorybookStoryEntry | null;
  preferStorybookIframe?: boolean;
  /** Whether the component actually exists in the scanned repo, active DS catalog, or Storybook */
  existsInCatalog?: boolean;
  compact?: boolean;
  unavailableHint?: string;
  onStartLivePreview?: () => void;
  livePreviewActionLabel?: string;
  livePreviewPending?: boolean;
}

/**
 * Live preview of a Design System React component — either via a real connected Storybook
 * iframe or via Figmify's built-in interactive Workbench renderer themed to the active DS profile
 * Never fabricates a preview when `existsInCatalog` is false.
 */
export function DesignSystemPreview({
  componentName,
  props,
  profile,
  storybookStory,
  preferStorybookIframe = true,
  existsInCatalog = true,
  compact = false,
  unavailableHint,
  onStartLivePreview,
  livePreviewActionLabel = "Iniciar prévia real",
  livePreviewPending = false,
}: DesignSystemPreviewProps) {
  if (storybookStory && preferStorybookIframe) {
    return (
      <div className="flex h-full w-full flex-col overflow-hidden rounded-lg border border-line bg-white">
        <StoryPreview
          story={storybookStory}
          className={compact ? "h-28 w-full border-0" : "h-44 w-full border-0"}
        />
      </div>
    );
  }

  const name = componentName.trim();
  if (!name) {
    return (
      <div className="flex max-w-56 flex-col items-center gap-2 text-center text-xs text-muted">
        <FileQuestion className="size-5" aria-hidden="true" />
        Escolha um componente do catálogo ou informe o nome e a importação abaixo.
      </div>
    );
  }

  if (!existsInCatalog) {
    return (
      <div className="flex max-w-xs flex-col items-center gap-2 text-center text-xs text-muted">
        <AlertTriangle className="size-5 text-warning" aria-hidden="true" />
        <span className="break-all">Prévia indisponível para &lt;{name} /&gt;</span>
      </div>
    );
  }

  const lower = name.toLowerCase();
  const isShadcn = profile?.id === "shadcn-ui";
  const isCupertino = profile?.id === "cupertino-ui";
  const isMaterial =
    profile?.spec === "material-design" || profile?.id === "material-design-3";
  const brand = profile?.brandColor || "#6366F1";

  // Only the built-in workbench has to supply a surface for transparent controls.
  // Keep the active profile's actual brand paint on filled components.
  const brandText = `color-mix(in srgb, ${brand} 60%, var(--color-ink))`;

  if (lower.includes("segmented")) {
    const activeOpt = props.value || "week";
    return (
      <div className="inline-flex rounded-lg border border-line bg-surface p-0.5 backdrop-blur">
        {["Day", "Week", "Month"].map((opt) => {
          const active = opt.toLowerCase() === activeOpt.toLowerCase();
          return (
            <span
              key={opt}
              className={`rounded-md px-3 py-1 text-xs font-medium ${
                active ? "bg-panel text-ink shadow-sm" : "text-body"
              }`}
            >
              {opt}
            </span>
          );
        })}
      </div>
    );
  }

  if (lower.includes("button") || lower === "btn") {
    const variant = (props.variant || "primary").toLowerCase();
    const size = (props.size || "md").toLowerCase();
    const disabled = props.disabled === "true";

    const isSecondary =
      variant === "secondary" || variant === "outline";
    const isGhost = variant === "ghost" || variant === "link";
    const isDanger = variant === "danger" || variant === "destructive";

    const sizeCls =
      size === "sm"
        ? "px-3 py-1.5 text-xs"
        : size === "lg"
          ? "px-6 py-3 text-sm"
          : "px-5 py-2.5 text-[13px]";

    if (isShadcn) {
      const cls = isDanger
        ? "bg-red-600 text-zinc-50 hover:bg-red-500"
        : isSecondary
          ? "border border-edge bg-panel text-ink hover:bg-surface"
          : isGhost
            ? "bg-transparent text-body hover:bg-hover"
            : "bg-ink text-panel hover:opacity-90 shadow-sm";
      return (
        <button
          type="button"
          disabled={disabled}
          className={`rounded-md font-medium transition ${cls} ${sizeCls} disabled:opacity-40`}
        >
          {props.children || props.label || "Continue"}
        </button>
      );
    }

    if (isMaterial) {
      const isOutlined = variant === "outlined" || variant === "outline" || variant === "secondary";
      const isText = variant === "text" || variant === "ghost";
      return (
        <button
          type="button"
          disabled={disabled}
          className={`rounded-full font-medium tracking-wide transition ${
            isOutlined
              ? "border border-[#8E918F] bg-transparent text-[light-dark(#174ea6,#A8C7FA)] hover:bg-[#4285F4]/10"
              : isText
                ? "bg-transparent text-[light-dark(#174ea6,#A8C7FA)] hover:bg-[#4285F4]/10"
                : "bg-[light-dark(#0b57d0,#A8C7FA)] text-[light-dark(#fff,#062E6F)] shadow-sm hover:brightness-105"
          } ${sizeCls} disabled:opacity-40`}
        >
          {props.children || props.label || "Continue"}
        </button>
      );
    }

    if (isCupertino) {
      return (
        <button
          type="button"
          disabled={disabled}
          style={{
            color: isSecondary || isGhost ? brandText : "white",
            backgroundColor: isSecondary
              ? "var(--color-panel)"
              : isGhost
                ? "transparent"
                : isDanger
                  ? "#FF453A"
                  : brand,
          }}
          className={`rounded-lg border border-line font-medium shadow-sm backdrop-blur transition hover:brightness-110 ${sizeCls} disabled:opacity-40`}
        >
          {props.children || props.label || "Continue"}
        </button>
      );
    }

    if (isSecondary) {
      return (
        <button
          type="button"
          disabled={disabled}
          style={{ borderColor: `${brand}88` }}
          className={`rounded-[10px] border bg-panel font-semibold text-ink transition hover:bg-hover ${sizeCls} disabled:opacity-40`}
        >
          {props.children || props.label || "Export PDF"}
        </button>
      );
    }

    if (isGhost) {
      return (
        <button
          type="button"
          disabled={disabled}
          style={{ color: brandText }}
          className={`rounded-[10px] bg-transparent font-semibold transition hover:bg-hover ${sizeCls} disabled:opacity-40`}
        >
          {props.children || props.label || "Action"}
        </button>
      );
    }

    return (
      <button
        type="button"
        disabled={disabled}
        style={{ backgroundColor: isDanger ? "#E11D48" : brand }}
        className={`rounded-[10px] font-semibold text-white shadow-lg transition hover:brightness-110 ${sizeCls} disabled:opacity-40`}
      >
        {props.children || props.label || "Continue"}
      </button>
    );
  }

  if (
    lower.includes("badge") ||
    lower.includes("pill") ||
    lower.includes("tag") ||
    lower.includes("chip")
  ) {
    const tone = (props.tone || props.color || props.variant || "success").toLowerCase();
    if (isMaterial) {
      const cls =
        tone === "success"
          ? "border-success/40 bg-success/10 text-success"
          : tone === "warning"
            ? "border-warning/40 bg-warning/10 text-warning"
            : "border-edge bg-panel text-body";
      return (
        <span
          className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1 text-xs font-medium ${cls}`}
        >
          {props.label || props.children || "Pro Active"}
        </span>
      );
    }
    if (isShadcn) {
      const cls =
        tone === "destructive"
          ? "bg-red-600/90 text-white border-transparent"
          : tone === "outline"
            ? "bg-transparent text-ink border-edge"
            : tone === "default"
              ? "bg-ink text-panel border-transparent"
              : "bg-surface text-ink border-transparent";
      return (
        <span
          className={`inline-flex items-center rounded-md border px-2.5 py-0.5 text-xs font-semibold ${cls}`}
        >
          {props.children || props.label || "Pro Active"}
        </span>
      );
    }

    if (tone === "brand") {
      return (
        <span
          style={{
            backgroundColor: `${brand}26`,
            borderColor: `${brand}80`,
            color: brandText,
          }}
          className="inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-semibold"
        >
          <span className="h-1.5 w-1.5 rounded-full bg-current" aria-hidden="true" />
          {props.children || props.label || "Destaque"}
        </span>
      );
    }

    const toneCls =
      tone === "warning" || tone === "amber"
        ? "bg-warning/8 text-warning border-warning/40"
        : tone === "danger" || tone === "error"
          ? "bg-danger/8 text-danger border-danger/40"
          : tone === "neutral" || tone === "info"
            ? "bg-surface text-body border-edge"
            : "bg-success/8 text-success border-success/40";
    return (
      <span
        className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-semibold ${toneCls}`}
      >
        <span className="h-1.5 w-1.5 rounded-full bg-current" aria-hidden="true" />
        {props.children || props.label || "Pro Active"}
      </span>
    );
  }

  if (lower.includes("metric") || lower.includes("card") || lower.includes("kpi")) {
    return (
      <article
        style={{
          borderTopColor: isShadcn || isMaterial ? undefined : `${brand}aa`,
          borderTopWidth: isShadcn || isMaterial ? undefined : 2,
        }}
        className={`rounded-xl border border-line bg-panel shadow-control ${compact ? "w-52 p-3.5" : "w-68 p-5"}`}
      >
        <p className="text-xs font-medium text-muted">
          {props.label || props.title || "Monthly Spend"}
        </p>
        <p
          className={`font-bold tabular-nums text-ink ${
            compact ? "mt-1 text-lg" : "mt-2 text-2xl"
          }`}
        >
          {props.value || "$2,480"}
        </p>
        {props.delta && (
          <span className="mt-1 inline-block text-xs font-medium text-success">
            {props.delta}
          </span>
        )}
      </article>
    );
  }

  if (lower.includes("field") || lower.includes("input")) {
    return (
      <div className={`flex flex-col gap-1.5 ${compact ? "w-56" : "w-76"}`}>
        {props.label && (
          <span className="text-xs font-medium text-body">{props.label}</span>
        )}
        <div
          className={`border border-edge bg-panel px-3 py-2 text-xs text-muted ${isShadcn ? "rounded-md" : "rounded-lg"}`}
        >
          {props.value || props.placeholder || "billing@acme.dev"}
        </div>
        {props.error && <span className="text-xs text-danger">{props.error}</span>}
      </div>
    );
  }

  if (lower.includes("quickaction") || lower.includes("tile")) {
    return (
      <div
        style={{ borderColor: `${brand}66` }}
        className="flex w-24 flex-col items-center gap-2 rounded-2xl border bg-panel px-3 py-3 text-center shadow-lg"
      >
        <div
          style={{ backgroundColor: `${brand}26`, color: brand }}
          className="flex h-10 w-10 items-center justify-center rounded-xl text-sm font-bold"
        >
          ✦
        </div>
        <span className="truncate text-[11px] font-semibold text-ink">
          {props.label || props.children || "Área Pix"}
        </span>
      </div>
    );
  }

  if (lower.includes("alert") || lower.includes("banner")) {
    if (isMaterial) {
      return (
        <div className="max-w-sm rounded-xl border border-warning/40 bg-warning/10 px-4 py-3 text-xs text-warning shadow">
          {props.children ||
            props.message ||
            "Save 20% by switching to annual enterprise billing."}
        </div>
      );
    }
    if (isShadcn) {
      return (
        <div className="max-w-sm rounded-lg border border-edge bg-panel px-4 py-3 text-xs text-body shadow">
          <div className="font-semibold text-ink">Alert</div>
          <p className="mt-1 text-muted">
            {props.children ||
              props.message ||
              "Save 20% by switching to annual enterprise billing."}
          </p>
        </div>
      );
    }
    return (
      <div
        style={{
          borderColor: `${brand}88`,
          backgroundColor: `${brand}1f`,
        }}
        className="flex max-w-sm items-center justify-between gap-3 rounded-xl border px-4 py-3 text-xs text-ink"
      >
        <span>
          {props.children ||
            props.message ||
            "Economize 20% no plano corporativo anual."}
        </span>
      </div>
    );
  }

  return (
    <div
      style={{ borderColor: `${brand}55` }}
      className={`flex flex-col items-center gap-2 rounded-xl border bg-panel text-center shadow ${
        compact ? "px-4 py-2.5" : "max-w-md px-6 py-5"
      }`}
    >
      <div className="font-mono text-xs font-semibold text-ink">
        &lt;{name} /&gt;
      </div>
      {Object.keys(props).length > 0 && (
        <div className="flex flex-wrap justify-center gap-1">
          {Object.entries(props)
            .filter(([, v]) => v)
            .slice(0, 4)
            .map(([k, v]) => (
              <span
                key={k}
                className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] text-accent"
              >
                {k}=&quot;{v}&quot;
              </span>
            ))}
        </div>
      )}
      {!compact && (
        <p className="max-w-sm text-xs leading-relaxed text-muted">
          {unavailableHint ??
            "O Workbench estático não executa o código TSX/CSS deste componente."}
        </p>
      )}
      {!compact && onStartLivePreview && (
        <button
          type="button"
          disabled={livePreviewPending}
          onClick={onStartLivePreview}
          className="mt-1 inline-flex items-center gap-1.5 rounded-lg bg-action px-3 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50"
        >
          <Play className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{livePreviewPending ? "Iniciando prévia…" : livePreviewActionLabel}</span>
        </button>
      )}
    </div>
  );
}
