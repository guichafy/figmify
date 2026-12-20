import { useEffect, useState } from "react";
import { AlertTriangle, Copy, Download, Palette } from "lucide-react";
import type { DesignIRDocument, DesignSystemProfile, TokenExportBundle } from "../types";

interface TokensViewProps {
  onUseInAgent: () => void;
  activeDesignSystem?: DesignSystemProfile | null;
  bundle: TokenExportBundle | null;
  frameIr: DesignIRDocument | null;
  onExportTokensFile: (relativePath: string, content: string) => Promise<void>;
}

export function TokensView({
  onUseInAgent,
  activeDesignSystem,
  bundle,
  frameIr,
  onExportTokensFile,
}: TokensViewProps) {
  const [format, setFormat] = useState<"tailwind" | "css" | "dtcg">(
    activeDesignSystem && activeDesignSystem.styling !== "tailwind" ? "css" : "tailwind"
  );
  const [feedback, setFeedback] = useState<string | null>(null);

  useEffect(() => {
    if (!activeDesignSystem) return;
    setFormat(activeDesignSystem.styling === "tailwind" ? "tailwind" : "css");
  }, [activeDesignSystem?.id, activeDesignSystem?.styling]);

  if (!bundle) {
    return (
      <section className="flex flex-1 items-center justify-center p-8 text-xs text-slate-400">
        Carregando Design Tokens...
      </section>
    );
  }

  const codeContent =
    format === "tailwind"
      ? bundle.tailwindTheme
      : format === "css"
        ? bundle.cssVariables
        : bundle.dtcgJson;

  const targetFile =
    format === "tailwind"
      ? "src/styles/theme.tokens.css"
      : format === "css"
        ? "src/styles/tokens.css"
        : "tokens/design-tokens.dtcg.json";

  const copyCode = async () => {
    await navigator.clipboard.writeText(codeContent);
    setFeedback("Tokens copiados para a área de transferência.");
    setTimeout(() => setFeedback(null), 2000);
  };

  const exportFile = async () => {
    await onExportTokensFile(targetFile, codeContent);
    setFeedback(`Arquivo exportado para ${targetFile} no repositório alvo.`);
    setTimeout(() => setFeedback(null), 3000);
  };

  const colorTokens = bundle.tokens.filter((t) => t.tokenType === "color");
  const otherTokens = bundle.tokens.filter((t) => t.tokenType !== "color");
  const drifts = frameIr?.audit.driftFindings ?? [];

  return (
    <section
      aria-label="Design Tokens W3C DTCG e Detector de Drift"
      className="ff-scroll flex flex-1 flex-col gap-6 overflow-y-auto p-6"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-slate-100">
            Design Tokens (W3C DTCG) &amp; Token Drift
          </h1>
          <p className="mt-0.5 text-xs text-slate-400">
            Variáveis extraídas offline dos arquivos <code>.fig</code> carregados no workspace ({bundle.tokens.length} tokens).
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button type="button" disabled={!frameIr} className="rounded-lg bg-indigo-500/15 px-3 py-2 text-xs text-indigo-200" onClick={onUseInAgent}>
            Revisar frame no Agent
          </button>
          <button
            type="button"
            onClick={copyCode}
            className="flex min-h-8 items-center gap-1.5 rounded-lg border border-[var(--ff-border)] bg-[var(--ff-surface)] px-3 py-1.5 text-xs text-slate-200 hover:border-slate-500"
          >
            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Copiar</span>
          </button>
          <button
            type="button"
            onClick={exportFile}
            className="flex min-h-8 items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Exportar para Repo</span>
          </button>
        </div>
      </div>

      {feedback && (
        <div
          role="status"
          className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-200"
        >
          {feedback}
        </div>
      )}

      {/* Color Swatches */}
      <div>
        <h2 className="mb-3 flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
          <Palette className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
          <span>Tokens de Cor ({colorTokens.length})</span>
        </h2>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {colorTokens.map((tok) => (
            <div
              key={tok.id}
              className="flex items-center gap-3 rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-3"
            >
              <div
                className="h-10 w-10 shrink-0 rounded-lg border border-white/15 shadow-inner"
                style={{ backgroundColor: tok.value }}
              />
              <div className="min-w-0">
                <div className="truncate text-xs font-semibold text-slate-100">
                  {tok.name}
                </div>
                <div className="truncate font-mono text-[11px] text-indigo-300">
                  {tok.cssVar}
                </div>
                <div className="font-mono text-[10px] text-slate-400">
                  {tok.value} · {tok.sourceDoc}
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* Dimensions & Other Tokens */}
      {otherTokens.length > 0 && (
        <div>
          <h2 className="mb-3 text-xs font-semibold uppercase tracking-wider text-slate-400">
            Dimensões, Espaçamento &amp; Raios ({otherTokens.length})
          </h2>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            {otherTokens.map((tok) => (
              <div
                key={tok.id}
                className="rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-3"
              >
                <div className="text-xs font-semibold text-slate-200">{tok.name}</div>
                <div className="mt-1 font-mono text-sm font-bold text-sky-300">
                  {tok.value}
                </div>
                <div className="mt-0.5 font-mono text-[10px] text-slate-500">
                  {tok.cssVar}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Drift Audit + Multi-format Exporter */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
        <div className="rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-4 lg:col-span-7">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Exportação ({targetFile})
            </h2>
            <div className="flex rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-0.5 text-xs">
              {(
                [
                  ["tailwind", "Tailwind v4 @theme"],
                  ["css", "CSS :root"],
                  ["dtcg", "W3C DTCG JSON"],
                ] as const
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setFormat(id)}
                  className={`rounded-md px-2.5 py-1 text-[11px] font-medium ${
                    format === id
                      ? "bg-indigo-600 text-white"
                      : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <pre className="ff-scroll mt-3 max-h-72 overflow-auto rounded-xl border border-[var(--ff-border)] bg-[#080a10] p-3 font-mono text-xs text-slate-200">
            {codeContent}
          </pre>
        </div>

        <div className="rounded-xl border border-[var(--ff-border)] bg-[var(--ff-panel)] p-4 lg:col-span-5">
          <h2 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-amber-300">
            <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Detector de Token Drift ({drifts.length})</span>
          </h2>
          <p className="mt-1 text-[11px] text-slate-400">
            Valores hardcoded detectados no frame <strong>{frameIr?.frameName ?? "—"}</strong> sem vínculo com variáveis do Design System.
          </p>

          {drifts.length === 0 ? (
            <p className="mt-4 rounded-lg bg-emerald-500/10 p-3 text-xs text-emerald-300">
              Nenhum valor hardcoded encontrado neste frame!
            </p>
          ) : (
            <ul className="mt-3 space-y-2">
              {drifts.map((d, idx) => (
                <li
                  key={`${d.nodeId}-${idx}`}
                  className="rounded-lg border border-amber-500/25 bg-[#0c0f18] p-2.5 text-xs"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-semibold text-slate-100">{d.nodeName}</span>
                    <span className="rounded bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] text-amber-200">
                      {d.property}
                    </span>
                  </div>
                  <div className="mt-1.5 flex items-center gap-2 font-mono text-[11px]">
                    <span
                      className="h-3.5 w-3.5 rounded border border-white/20"
                      style={{ backgroundColor: d.rawValue }}
                    />
                    <span className="text-rose-300">{d.rawValue}</span>
                    {d.suggestedToken && (
                      <>
                        <span className="text-slate-500">→</span>
                        <span className="text-emerald-300">{d.suggestedToken}</span>
                      </>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </section>
  );
}
