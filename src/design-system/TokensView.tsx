import { useEffect, useState } from "react";
import { AlertTriangle, Copy, Download, Palette } from "lucide-react";
import type { DesignIRDocument, DesignSystemProfile, TokenExportBundle } from "../types";

interface TokensViewProps {
  error: string | null;
  onRetry: () => void;
  notify: (message: string) => void;
  onUseInAgent: () => void;
  activeDesignSystem?: DesignSystemProfile | null;
  bundle: TokenExportBundle | null;
  frameIr: DesignIRDocument | null;
  onExportTokensFile: (relativePath: string, content: string) => Promise<void>;
}

export function TokensView({
  error,
  onRetry,
  notify,
  onUseInAgent,
  activeDesignSystem,
  bundle,
  frameIr,
  onExportTokensFile,
}: TokensViewProps) {
  const [format, setFormat] = useState<"tailwind" | "css" | "dtcg">(
    activeDesignSystem && activeDesignSystem.styling !== "tailwind" ? "css" : "tailwind"
  );
  const [exporting, setExporting] = useState(false);

  useEffect(() => {
    if (!activeDesignSystem) return;
    setFormat(activeDesignSystem.styling === "tailwind" ? "tailwind" : "css");
  }, [activeDesignSystem?.id, activeDesignSystem?.styling]);

  if (!bundle) {
    return (
      <section className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-xs text-muted">
        {error ? (
          <>
            <p role="alert" className="max-w-lg break-words text-danger">Não foi possível carregar os tokens. {error}</p>
            <button onClick={onRetry} className="rounded-lg border border-line bg-panel px-3 py-2 text-ink hover:bg-surface">
              Tentar novamente
            </button>
          </>
        ) : <p role="status">Carregando tokens…</p>}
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
    try {
      await navigator.clipboard.writeText(codeContent);
      notify("Tokens copiados.");
    } catch {
      notify("Não foi possível copiar. Selecione o código e copie manualmente.");
    }
  };

  const exportFile = async () => {
    if (exporting) return;
    setExporting(true);
    try {
      await onExportTokensFile(targetFile, codeContent);
    } catch (err) {
      notify(`Falha ao exportar tokens: ${String(err)}`);
    } finally {
      setExporting(false);
    }
  };

  const colorTokens = bundle.tokens.filter((t) => t.tokenType === "color");
  const otherTokens = bundle.tokens.filter((t) => t.tokenType !== "color");
  const drifts = frameIr?.audit.driftFindings ?? [];

  return (
    <section
      aria-label="Design Tokens W3C DTCG e Detector de Drift"
      className="figmify-scroll flex flex-1 flex-col gap-6 overflow-y-auto p-6"
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-ink">
            Design tokens
          </h1>
          <p className="mt-0.5 text-xs text-muted">
            {bundle.tokens.length} tokens dos arquivos abertos e do Design System ativo.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button type="button" disabled={!frameIr} className="rounded-lg bg-selected px-3 py-2 text-xs text-accent disabled:opacity-50" onClick={onUseInAgent}>
            Revisar frame em Code
          </button>
          <button
            type="button"
            onClick={copyCode}
            className="flex min-h-8 items-center gap-1.5 rounded-lg border border-line bg-surface px-3 py-1.5 text-xs text-body hover:border-edge"
          >
            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Copiar</span>
          </button>
          <button
            type="button"
            onClick={exportFile}
            disabled={exporting}
            title={targetFile}
            className="flex min-h-8 items-center gap-1.5 rounded-lg bg-action px-3 py-1.5 text-xs font-semibold text-white hover:bg-action-hover"
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{exporting ? "Exportando…" : "Exportar para o projeto"}</span>
          </button>
        </div>
      </div>

      {/* Color Swatches */}
      <div>
        <h2 className="mb-3 flex items-center gap-2 text-xs font-semibold text-muted">
          <Palette className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
          <span>Cores ({colorTokens.length})</span>
        </h2>
        <div className="grid grid-cols-4 gap-3">
          {colorTokens.map((tok) => (
            <div
              key={tok.id}
              className="flex items-center gap-3 rounded-xl border border-line bg-panel p-3"
            >
              <div
                className="h-10 w-10 shrink-0 rounded-lg border border-edge shadow-inner"
                style={{ backgroundColor: tok.value }}
              />
              <div className="min-w-0">
                <div className="truncate text-xs font-semibold text-ink">
                  {tok.name}
                </div>
                <div className="truncate font-mono text-[11px] text-accent">
                  {tok.cssVar}
                </div>
                <div className="truncate font-mono text-[10px] text-muted" title={tok.sourceDoc}>
                  {tok.value}<span className="hidden xl:inline"> · {tok.sourceDoc}</span>
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* Dimensions & Other Tokens */}
      {otherTokens.length > 0 && (
        <div>
          <h2 className="mb-3 text-xs font-semibold text-muted">
            Dimensões, espaçamentos e raios ({otherTokens.length})
          </h2>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            {otherTokens.map((tok) => (
              <div
                key={tok.id}
                className="rounded-xl border border-line bg-panel p-3"
              >
                <div className="text-xs font-semibold text-body">{tok.name}</div>
                <div className="mt-1 font-mono text-sm font-bold text-accent">
                  {tok.value}
                </div>
                <div className="mt-0.5 font-mono text-[10px] text-muted">
                  {tok.cssVar}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Drift Audit + Multi-format Exporter */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
        <div className="rounded-xl border border-line bg-panel p-4 lg:col-span-7">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-xs font-semibold text-muted">
              Exportação ({targetFile})
            </h2>
            <div className="flex rounded-lg bg-surface p-1 text-xs">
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
                  aria-pressed={format === id}
                  onClick={() => setFormat(id)}
                  className={`rounded-md px-2.5 py-1 text-[11px] font-medium ${
                    format === id
                      ? "bg-panel text-ink shadow-control"
                      : "text-muted hover:text-body"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <pre className="figmify-scroll mt-3 max-h-72 overflow-auto rounded-xl border border-line bg-workspace p-3 font-mono text-xs text-body">
            {codeContent}
          </pre>
        </div>

        <div className="rounded-xl border border-line bg-panel p-4 lg:col-span-5">
          <h2 className="flex items-center gap-1.5 text-xs font-semibold text-body">
            {drifts.length > 0 && <AlertTriangle className="size-3.5 text-warning" aria-hidden="true" />}
            Valores sem token {frameIr && `(${drifts.length})`}
          </h2>
          {!frameIr ? (
            <p className="mt-2 text-xs text-muted">Selecione um frame no Canvas para conferir os valores.</p>
          ) : drifts.length === 0 ? (
            <p className="mt-4 rounded-lg bg-success/8 p-3 text-xs text-success">
              Nenhum valor sem token encontrado em {frameIr.frameName}.
            </p>
          ) : (
            <ul className="figmify-scroll mt-3 max-h-72 space-y-2 overflow-y-auto">
              <li className="text-[11px] text-muted">{frameIr.frameName}</li>
              {drifts.map((d, idx) => (
                <li
                  key={`${d.nodeId}-${idx}`}
                  className="rounded-lg border border-warning/25 bg-workspace p-2.5 text-xs"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-semibold text-ink">{d.nodeName}</span>
                    <span className="rounded bg-warning/15 px-1.5 py-0.5 font-mono text-[10px] text-warning">
                      {d.property}
                    </span>
                  </div>
                  <div className="mt-1.5 flex items-center gap-2 font-mono text-[11px]">
                    <span
                      className="h-3.5 w-3.5 rounded border border-edge"
                      style={{ backgroundColor: d.rawValue }}
                    />
                    <span className="text-danger">{d.rawValue}</span>
                    {d.suggestedToken && (
                      <>
                        <span className="text-muted">→</span>
                        <span className="text-success">{d.suggestedToken}</span>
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
