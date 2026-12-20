import { AlertTriangle, FileQuestion } from "lucide-react";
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
}

/**
 * Live preview of a Design System React component — either via a real connected Storybook
 * iframe or via FigForge's built-in interactive Workbench renderer themed to the active DS profile
 * (e.g. `shadcn/ui`, `Banco Laranja DS` `#EC7000`, or any custom brand DS).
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
}: DesignSystemPreviewProps) {
  if (storybookStory && preferStorybookIframe) {
    return (
      <div className="flex h-full w-full flex-col overflow-hidden rounded-lg border border-[var(--ff-border)] bg-white">
        <iframe
          title={`Storybook preview: ${storybookStory.title} - ${storybookStory.name}`}
          src={storybookStory.iframeUrl}
          className={compact ? "h-28 w-full border-0" : "h-44 w-full border-0"}
        />
      </div>
    );
  }

  const name = componentName.trim();
  if (!name) {
    return (
      <div className="flex max-w-xs flex-col items-center justify-center rounded-xl border border-dashed border-amber-500/45 bg-amber-500/5 px-5 py-5 text-center">
        <FileQuestion className="h-6 w-6 text-amber-400" aria-hidden="true" />
        <span className="mt-2 text-xs font-semibold text-amber-200">
          Nenhum componente DS vinculado
        </span>
        <span className="mt-1 text-[11px] leading-relaxed text-slate-400">
          Escolha um componente existente de{" "}
          <strong>{profile?.name ?? "seu Design System"}</strong> ou crie um novo via Devin (ACP).
        </span>
      </div>
    );
  }

  if (!existsInCatalog) {
    return (
      <div className="flex max-w-sm flex-col items-center justify-center rounded-xl border border-dashed border-amber-500/55 bg-amber-500/10 px-5 py-5 text-center">
        <AlertTriangle className="h-6 w-6 text-amber-400" aria-hidden="true" />
        <span className="mt-2 font-mono text-xs font-semibold text-amber-200">
          &lt;{name} /&gt; não encontrado em {profile?.name ?? "Design System"}
        </span>
        <span className="mt-1 text-[11px] leading-relaxed text-amber-100/75">
          Este componente ainda não existe no catálogo deste Design System, no repositório escaneado nem no Storybook.
        </span>
      </div>
    );
  }

  const lower = name.toLowerCase();
  const isShadcn = profile?.id === "shadcn-ui";
  const isCupertino = profile?.id === "cupertino-ui";
  const isMaterial =
    profile?.spec === "material-design" || profile?.id === "material-design-3";
  const brand = profile?.brandColor || "#6366F1";

  if (lower.includes("segmented")) {
    const activeOpt = props.value || "week";
    return (
      <div className="inline-flex rounded-lg border border-white/15 bg-white/10 p-0.5 backdrop-blur">
        {["Day", "Week", "Month"].map((opt) => {
          const active = opt.toLowerCase() === activeOpt.toLowerCase();
          return (
            <span
              key={opt}
              className={`rounded-md px-3 py-1 text-xs font-medium ${
                active ? "bg-white/20 text-white shadow-sm" : "text-slate-300"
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
          ? "border border-zinc-700 bg-zinc-950 text-zinc-100 hover:bg-zinc-900"
          : isGhost
            ? "bg-transparent text-zinc-200 hover:bg-zinc-800"
            : "bg-zinc-50 text-zinc-950 hover:bg-zinc-200 shadow-sm";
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
              ? "border border-[#8E918F] bg-transparent text-[#A8C7FA] hover:bg-[#A8C7FA]/10"
              : isText
                ? "bg-transparent text-[#A8C7FA] hover:bg-[#A8C7FA]/10"
                : "bg-[#A8C7FA] text-[#062E6F] shadow-sm hover:brightness-105"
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
            backgroundColor: isSecondary
              ? "rgba(255,255,255,0.12)"
              : isGhost
                ? "transparent"
                : isDanger
                  ? "#FF453A"
                  : brand,
          }}
          className={`rounded-lg border border-white/15 font-medium text-white shadow-sm backdrop-blur transition hover:brightness-110 ${sizeCls} disabled:opacity-40`}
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
          className={`rounded-[10px] border bg-[#1a1e2c] font-semibold text-slate-100 transition hover:bg-slate-800 ${sizeCls} disabled:opacity-40`}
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
          style={{ color: brand }}
          className={`rounded-[10px] bg-transparent font-semibold transition hover:bg-white/5 ${sizeCls} disabled:opacity-40`}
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
          ? "border-[#81C995]/50 bg-[#81C995]/15 text-[#81C995]"
          : tone === "warning"
            ? "border-[#FDD663]/50 bg-[#FDD663]/15 text-[#FDD663]"
            : "border-[#8E918F] bg-[#1E1F20] text-[#E3E3E3]";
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
            ? "bg-transparent text-zinc-100 border-zinc-700"
            : tone === "default"
              ? "bg-zinc-50 text-zinc-950 border-transparent"
              : "bg-zinc-800 text-zinc-100 border-transparent";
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
            color: brand,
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
        ? "bg-amber-500/15 text-amber-300 border-amber-500/40"
        : tone === "danger" || tone === "error"
          ? "bg-rose-500/15 text-rose-300 border-rose-500/40"
          : tone === "neutral" || tone === "info"
            ? "bg-slate-700/40 text-slate-200 border-slate-600"
            : "bg-emerald-500/15 text-emerald-300 border-emerald-500/40";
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
        className={`rounded-xl border ${
          isMaterial
            ? "border-[#444746] bg-[#1E1F20]"
            : isShadcn
              ? "border-zinc-800 bg-zinc-950"
              : "border-slate-700/90 bg-[#171b26]"
        } shadow-xl ${compact ? "w-52 p-3.5" : "w-68 p-5"}`}
      >
        <p className="text-xs font-medium text-slate-400">
          {props.label || props.title || "Monthly Spend"}
        </p>
        <p
          className={`font-bold tabular-nums text-slate-50 ${
            compact ? "mt-1 text-lg" : "mt-2 text-2xl"
          }`}
        >
          {props.value || "$2,480"}
        </p>
        {props.delta && (
          <span className="mt-1 inline-block text-xs font-medium text-emerald-400">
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
          <span className="text-xs font-medium text-slate-200">{props.label}</span>
        )}
        <div
          className={`border px-3 py-2 text-xs text-slate-400 ${
            isShadcn
              ? "rounded-md border-zinc-800 bg-zinc-950"
              : "rounded-lg border-slate-700 bg-[#10131e]"
          }`}
        >
          {props.value || props.placeholder || "billing@acme.dev"}
        </div>
        {props.error && <span className="text-xs text-rose-400">{props.error}</span>}
      </div>
    );
  }

  if (lower.includes("quickaction") || lower.includes("tile")) {
    return (
      <div
        style={{ borderColor: `${brand}66` }}
        className="flex w-24 flex-col items-center gap-2 rounded-2xl border bg-[#1F1B18] px-3 py-3 text-center shadow-lg"
      >
        <div
          style={{ backgroundColor: `${brand}26`, color: brand }}
          className="flex h-10 w-10 items-center justify-center rounded-xl text-sm font-bold"
        >
          ✦
        </div>
        <span className="truncate text-[11px] font-semibold text-slate-100">
          {props.label || props.children || "Área Pix"}
        </span>
      </div>
    );
  }

  if (lower.includes("alert") || lower.includes("banner")) {
    if (isMaterial) {
      return (
        <div className="max-w-sm rounded-xl border border-[#FDD663]/40 bg-[#332B14] px-4 py-3 text-xs text-[#FDE293] shadow">
          {props.children ||
            props.message ||
            "Save 20% by switching to annual enterprise billing."}
        </div>
      );
    }
    if (isShadcn) {
      return (
        <div className="max-w-sm rounded-lg border border-zinc-800 bg-zinc-950 px-4 py-3 text-xs text-zinc-200 shadow">
          <div className="font-semibold text-zinc-50">Alert</div>
          <p className="mt-1 text-zinc-400">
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
        className="flex max-w-sm items-center justify-between gap-3 rounded-xl border px-4 py-3 text-xs text-slate-100"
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
      style={{ borderColor: `${brand}77` }}
      className="rounded-xl border bg-[#151926] px-5 py-3.5 text-center shadow"
    >
      <div className="font-mono text-xs font-semibold text-emerald-300">
        &lt;{name} /&gt;
      </div>
      {Object.keys(props).length > 0 && (
        <div className="mt-1.5 flex flex-wrap justify-center gap-1">
          {Object.entries(props)
            .filter(([, v]) => v)
            .slice(0, 4)
            .map(([k, v]) => (
              <span
                key={k}
                className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-sky-300"
              >
                {k}=&quot;{v}&quot;
              </span>
            ))}
        </div>
      )}
    </div>
  );
}
