import { Mail } from "lucide-react";
import type { ThemeSample } from "../types";

// Match the engine’s white backing even when the surrounding editor is dark.
export function themeBackground(hex: string) {
  return /^#[0-9a-f]{8}$/i.test(hex)
    ? { backgroundColor: "#FFFFFF", backgroundImage: `linear-gradient(${hex}, ${hex})` }
    : { backgroundColor: hex };
}

export function themeFontFamily(font: string) {
  return font === "JetBrains Mono"
    ? '"JetBrains Mono", ui-monospace, monospace'
    : `${font}, "Figmify Inter", sans-serif`;
}

function SemanticSample({ colors, token }: { colors: Record<string, string>; token?: string }) {
  if (token?.startsWith("--chart-")) return (
    <div role="group" aria-label="Gráfico" className="flex h-14 items-end gap-2">
      {[45, 85, 55, 100, 65].map((height, i) => <span key={i} className="flex-1 rounded-t" style={{
        height: height + "%", background: colors[`--chart-${i + 1}`],
      }} />)}
    </div>
  );
  if (token?.startsWith("--sidebar")) return (
    <div role="group" aria-label="Barra lateral" className="flex items-center gap-3 rounded-md border p-2" style={{
      backgroundColor: colors["--sidebar"], color: colors["--sidebar-foreground"], borderColor: colors["--sidebar-border"],
    }}>
      <strong>Conta</strong>
      <span className="rounded px-2 py-1" style={{ backgroundColor: colors["--sidebar-primary"], color: colors["--sidebar-primary-foreground"],
        outline: "2px solid " + colors["--sidebar-ring"], outlineOffset: 1 }}>Perfil</span>
      <span className="rounded px-2 py-1" style={{ backgroundColor: colors["--sidebar-accent"], color: colors["--sidebar-accent-foreground"] }}>Acesso</span>
    </div>
  );
  if (token?.startsWith("--destructive")) return (
    <div role="group" aria-label="Erro" className="rounded-md px-3 py-1.5" style={{
      backgroundColor: colors["--destructive"], color: colors["--destructive-foreground"],
    }}>E-mail inválido</div>
  );
  return null;
}

export function ThemeCanvasPreview({ preview, mode, token }: {
  token?: string;
  preview: ThemeSample;
  mode: "light" | "dark";
}) {
  const { metrics, styleTokens } = preview;
  const colors = mode === "light" ? preview.lightTokens : preview.darkTokens;
  const bg = colors["--background"];
  const fg = colors["--foreground"];
  const primary = colors["--primary"];
  const secondary = colors["--secondary"] ?? colors["--border"];
  const secondaryFg = colors["--secondary-foreground"] ?? fg;
  const borderColor = colors["--border"];
  const fontFamily = themeFontFamily(metrics.fontSans);
  const control = {
    height: metrics.sizeControlMd,
    paddingInline: metrics.spacingControlX,
    paddingBlock: metrics.spacingControlY,
    borderRadius: metrics.radiusControl,
    boxShadow: styleTokens["--shadow-sm"],
  };

  return (
    <div className="flex min-h-[min(42vh,360px)] items-center justify-center overflow-hidden rounded-xl border p-6" style={{ borderColor, ...themeBackground(bg), color: fg }}>
      <div
        role="group"
        aria-label="Amostra do Canvas"
        className="flex w-full max-w-sm flex-col border text-[13px]"
        style={{
          backgroundColor: colors["--card"] ?? bg,
          color: colors["--card-foreground"] ?? fg,
          borderColor,
          borderRadius: metrics.radiusCard,
          padding: metrics.spacingCard,
          gap: metrics.spacingGap,
          boxShadow: styleTokens["--shadow-md"],
          fontFamily,
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-1">
          <span className="text-base font-semibold">Meu perfil</span>
          <span
            className="px-2.5 py-0.5 text-[11px] font-medium"
            style={{ backgroundColor: secondary, color: secondaryFg, borderRadius: metrics.radiusBadge }}
          >Ativo</span>
        </div>
        <SemanticSample colors={colors} token={token} />
        <div className="space-y-2" role={token === "--ring" ? "group" : undefined} aria-label={token === "--ring" ? "Foco" : undefined}>
          <div className="font-medium">E-mail</div>
          <div
            className="flex items-center gap-2 border"
            style={{
              ...control,
              backgroundColor: bg,
              borderColor: colors["--input"] ?? borderColor,
              color: fg,
              outline: `2px solid ${colors["--ring"] ?? primary}`,
              outlineOffset: 1,
            }}
          >
            <Mail size={14} className="shrink-0" aria-hidden="true" />
            <span className="truncate">ana@exemplo.com</span>
          </div>
        </div>
        <div className="flex flex-wrap justify-end font-medium" style={{ gap: metrics.spacingGap }}>
          <span className="inline-flex items-center" style={{ ...control, backgroundColor: secondary, color: secondaryFg }}>Voltar</span>
          <span className="inline-flex items-center" style={{ ...control, backgroundColor: primary, color: colors["--primary-foreground"] }}>Salvar</span>
        </div>
      </div>
    </div>
  );
}
