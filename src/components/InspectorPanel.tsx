import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowRight,
  Bot,
  Check,
  CheckCircle2,
  Code2,
  Component,
  Copy,
  Frame,
  Link2,
  Sparkles,
  Type,
} from "lucide-react";
import {
  findCodeConnectEntry,
  generateNodeCss,
  generateNodeTailwind,
  generateNodeTsx,
  isComponentLike,
  paintToCssColor,
  paintToHex,
  tokenToCssVar,
} from "../lib/figmaGeometry";
import { DesignSystemPreview } from "./DesignSystemPreview";
import type {
  AutoLayout,
  CodeConnectRegistry,
  DesignIRDocument,
  DesignSystemProfile,
  FigNode,
  Paint,
} from "../types";

interface InspectorPanelProps {
  activeDesignSystem: DesignSystemProfile | null;
  selectedNode: FigNode | null;
  frameIr: DesignIRDocument | null;
  codeConnect: CodeConnectRegistry;
  onSelectNode: (nodeId: string) => void;
  onCreateMappingForNode: (node: FigNode) => void;
  onGenerateWithDevin: () => void;
  onJumpToCodeConnect: (entryId?: string) => void;
}

type InspectorTab = "inspect" | "design" | "ir";
type CodeFormat = "tailwind" | "css" | "tsx";

export function InspectorPanel({
  activeDesignSystem,
  selectedNode,
  frameIr,
  codeConnect,
  onSelectNode,
  onCreateMappingForNode,
  onGenerateWithDevin,
  onJumpToCodeConnect,
}: InspectorPanelProps) {
  const [tab, setTab] = useState<InspectorTab>("inspect");
  const [codeFormat, setCodeFormat] = useState<CodeFormat>("tailwind");
  const [irView, setIrView] = useState<"markdown" | "json">("markdown");
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  // Align Inspector default code format to the active Design System's styling stack
  useEffect(() => {
    const styling = activeDesignSystem?.styling;
    if (styling === "tailwind") {
      setCodeFormat("tailwind");
    } else if (styling === "mui_sx") {
      setCodeFormat("tsx");
    } else if (styling) {
      setCodeFormat("css");
    }
  }, [activeDesignSystem?.id, activeDesignSystem?.styling]);

  const matchedEntry = useMemo(
    () => findCodeConnectEntry(selectedNode, codeConnect),
    [selectedNode, codeConnect]
  );

  const copyValue = async (key: string, text: string) => {
    await navigator.clipboard.writeText(text);
    setCopiedKey(key);
    setTimeout(() => {
      setCopiedKey((curr) => (curr === key ? null : curr));
    }, 1300);
  };

  const codeSnippet = useMemo(() => {
    if (!selectedNode) return "";
    if (codeFormat === "css") return generateNodeCss(selectedNode);
    if (codeFormat === "tsx") return generateNodeTsx(selectedNode, matchedEntry);
    return generateNodeTailwind(selectedNode);
  }, [selectedNode, codeFormat, matchedEntry]);

  const matchedPreviewProps = useMemo(() => {
    const out: Record<string, string> = {};
    if (!matchedEntry || !selectedNode) return out;
    const overrides = selectedNode.instanceRef?.overrides ?? {};
    for (const pm of matchedEntry.propMappings) {
      if (pm.fixedValue) out[pm.codeProp] = pm.fixedValue;
      else if (typeof overrides[pm.figmaProp] === "string") {
        out[pm.codeProp] = overrides[pm.figmaProp] as string;
      } else if (pm.defaultValue) {
        out[pm.codeProp] = pm.defaultValue;
      }
    }
    return out;
  }, [matchedEntry, selectedNode]);

  const compLike = selectedNode ? isComponentLike(selectedNode) : false;

  return (
    <aside
      aria-label="Inspetor de propriedades estilo Figma Dev Mode"
      className="flex w-[340px] shrink-0 flex-col border-l border-[var(--ff-border)] bg-[#161925]"
    >
      {/* Top Figma Segmented Inspector Tabs */}
      <div className="flex h-9 shrink-0 items-center justify-between border-b border-[var(--ff-border)] px-2.5">
        <div role="tablist" aria-label="Modo do inspetor" className="flex items-center gap-1">
          {(
            [
              ["inspect", "Inspect"],
              ["design", "Design"],
              ["ir", "IR & Audit"],
            ] as const
          ).map(([id, label]) => {
            const active = tab === id;
            return (
              <button
                key={id}
                role="tab"
                type="button"
                aria-selected={active}
                onClick={() => setTab(id)}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  active
                    ? "bg-[#242a3d] text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                {label}
                {id === "ir" && frameIr && frameIr.audit.unmappedInstances > 0 && (
                  <span className="ml-1.5 rounded-full bg-amber-500/20 px-1.5 py-px font-mono text-[9px] text-amber-300">
                    {frameIr.audit.unmappedInstances}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-emerald-300">
          &lt;/&gt; Dev
        </span>
      </div>

      {/* Selected Layer Identity Header */}
      {selectedNode && (
        <div className="flex items-center justify-between gap-2 border-b border-[var(--ff-border)] px-3.5 py-2.5">
          <div className="flex min-w-0 items-center gap-2">
            {compLike ? (
              <Component className="h-3.5 w-3.5 shrink-0 text-[#c084fc]" aria-hidden="true" />
            ) : selectedNode.nodeType === "TEXT" ? (
              <Type className="h-3.5 w-3.5 shrink-0 text-sky-400" aria-hidden="true" />
            ) : (
              <Frame className="h-3.5 w-3.5 shrink-0 text-[#38bdf8]" aria-hidden="true" />
            )}
            <h2
              className={`truncate text-xs font-semibold ${
                compLike ? "text-[#d8b4fe]" : "text-slate-100"
              }`}
            >
              {selectedNode.name}
            </h2>
          </div>

          <button
            type="button"
            onClick={() => copyValue("guid", selectedNode.id)}
            title="Copiar Node GUID"
            className="flex shrink-0 items-center gap-1 rounded bg-[#0f121b] px-1.5 py-0.5 font-mono text-[10px] text-slate-400 hover:text-slate-100"
          >
            <span>{copiedKey === "guid" ? "Copiado" : selectedNode.id}</span>
          </button>
        </div>
      )}

      {/* Scrollable Tab Body */}
      <div className="ff-scroll flex-1 overflow-y-auto">
        {!selectedNode ? (
          <div className="p-6 text-center text-xs text-slate-400">
            Clique em qualquer camada no canvas para inspecionar suas propriedades, tokens e código.
          </div>
        ) : tab === "inspect" ? (
          <div className="divide-y divide-[var(--ff-border)]">
            {/* 1. Code Connect (Figma Dev Mode Top Card) */}
            {selectedNode.instanceRef && (
              <section className="p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[11px] font-semibold text-slate-300">
                    Code Connect
                  </span>
                  <span className="rounded bg-[#0f121b] px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
                    {selectedNode.instanceRef.resolution}
                  </span>
                </div>

                {matchedEntry ? (
                  <div className="rounded-xl border border-[#9747FF]/35 bg-[#9747FF]/10 p-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 font-mono text-xs font-semibold text-emerald-300">
                        <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                        <span>&lt;{matchedEntry.componentName} /&gt;</span>
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          copyValue(
                            "cc-import",
                            matchedEntry.exportType === "default"
                              ? `import ${matchedEntry.componentName} from '${matchedEntry.importPath}';`
                              : `import { ${matchedEntry.componentName} } from '${matchedEntry.importPath}';`
                          )
                        }
                        className="flex items-center gap-1 rounded bg-[#161925] px-1.5 py-0.5 text-[10px] text-slate-300 hover:text-white"
                      >
                        {copiedKey === "cc-import" ? (
                          <Check className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                        ) : (
                          <Copy className="h-3 w-3" aria-hidden="true" />
                        )}
                        <span>Import</span>
                      </button>
                    </div>
                    <p className="mt-1 truncate font-mono text-[10px] text-slate-300">
                      {matchedEntry.importPath}
                    </p>
                    <div className="ff-canvas-grid mt-2.5 flex items-center justify-center rounded-lg border border-[var(--ff-border)] p-3">
                      <DesignSystemPreview
                        componentName={matchedEntry.componentName}
                        props={matchedPreviewProps}
                        profile={activeDesignSystem}
                        compact
                      />
                    </div>
                    <button
                      type="button"
                      onClick={() => onJumpToCodeConnect(matchedEntry.id)}
                      className="mt-2 flex items-center gap-1 text-[11px] font-medium text-[#c084fc] hover:text-white"
                    >
                      <Link2 className="h-3 w-3" aria-hidden="true" />
                      <span>Comparar lado a lado no Code Connect</span>
                    </button>
                  </div>
                ) : (
                  <div className="rounded-xl border border-amber-500/35 bg-amber-500/10 p-2.5">
                    <div className="flex items-center gap-1.5 text-xs font-medium text-amber-200">
                      <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                      <span>Instância não conectada ao DS</span>
                    </div>
                    <button
                      type="button"
                      onClick={() => onCreateMappingForNode(selectedNode)}
                      className="mt-2 rounded-lg bg-amber-500/20 px-2.5 py-1 text-[11px] font-semibold text-amber-100 hover:bg-amber-500/30"
                    >
                      + Mapear no Code Connect
                    </button>
                  </div>
                )}
              </section>
            )}

            {/* 2. Figma Layout & Position Readout Grid */}
            <section className="p-3.5">
              <div className="mb-2 flex items-center justify-between">
                <h3 className="text-[11px] font-semibold text-slate-300">Layout</h3>
                <span className="text-[10px] text-slate-500">Clique p/ copiar</span>
              </div>

              <div className="grid grid-cols-2 gap-1.5">
                <FigmaMetricField
                  prefix="X"
                  value={`${Math.round(selectedNode.x)}`}
                  copied={copiedKey === "x"}
                  onCopy={() => copyValue("x", `${Math.round(selectedNode.x)}px`)}
                />
                <FigmaMetricField
                  prefix="Y"
                  value={`${Math.round(selectedNode.y)}`}
                  copied={copiedKey === "y"}
                  onCopy={() => copyValue("y", `${Math.round(selectedNode.y)}px`)}
                />
                <FigmaMetricField
                  prefix="W"
                  value={`${Math.round(selectedNode.width)}`}
                  copied={copiedKey === "w"}
                  onCopy={() => copyValue("w", `${Math.round(selectedNode.width)}px`)}
                />
                <FigmaMetricField
                  prefix="H"
                  value={`${Math.round(selectedNode.height)}`}
                  copied={copiedKey === "h"}
                  onCopy={() => copyValue("h", `${Math.round(selectedNode.height)}px`)}
                />
                <FigmaMetricField
                  prefix="╭"
                  value={
                    selectedNode.cornerRadius >= 999
                      ? "Full"
                      : `${Math.round(selectedNode.cornerRadius)}`
                  }
                  copied={copiedKey === "r"}
                  onCopy={() =>
                    copyValue("r", `${Math.round(selectedNode.cornerRadius)}px`)
                  }
                />
                <FigmaMetricField
                  prefix="%"
                  value={`${Math.round(selectedNode.opacity * 100)}%`}
                  copied={copiedKey === "op"}
                  onCopy={() => copyValue("op", selectedNode.opacity.toFixed(2))}
                />
              </div>

              {/* Figma Dev Mode Box Model Visualizer */}
              {selectedNode.autoLayout && (
                <FigmaBoxModelDiagram
                  autoLayout={selectedNode.autoLayout}
                  width={selectedNode.width}
                  height={selectedNode.height}
                />
              )}
            </section>

            {/* 3. Typography (Text nodes) */}
            {selectedNode.text && (
              <section className="p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-[11px] font-semibold text-slate-300">
                    Typography
                  </h3>
                  <button
                    type="button"
                    onClick={() => copyValue("txt", selectedNode.text!.characters)}
                    className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] text-slate-400 hover:bg-slate-800 hover:text-white"
                  >
                    {copiedKey === "txt" ? (
                      <Check className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                    ) : (
                      <Copy className="h-3 w-3" aria-hidden="true" />
                    )}
                    <span>Texto</span>
                  </button>
                </div>

                <div className="rounded-lg border border-[var(--ff-border)] bg-[#0f121b] p-2 text-xs text-slate-200">
                  “{selectedNode.text.characters}”
                </div>

                <div className="mt-2 grid grid-cols-2 gap-1.5">
                  <FigmaMetricField
                    prefix="Aa"
                    value={selectedNode.text.fontFamily}
                    copied={copiedKey === "ff"}
                    onCopy={() => copyValue("ff", selectedNode.text!.fontFamily)}
                  />
                  <FigmaMetricField
                    prefix="Wt"
                    value={`${selectedNode.text.fontWeight}`}
                    copied={copiedKey === "fw"}
                    onCopy={() => copyValue("fw", String(selectedNode.text!.fontWeight))}
                  />
                  <FigmaMetricField
                    prefix="Sz"
                    value={`${Math.round(selectedNode.text.fontSize)}px`}
                    copied={copiedKey === "fs"}
                    onCopy={() =>
                      copyValue("fs", `${Math.round(selectedNode.text!.fontSize)}px`)
                    }
                  />
                  <FigmaMetricField
                    prefix="LH"
                    value={
                      selectedNode.text.lineHeight
                        ? `${Math.round(selectedNode.text.lineHeight)}px`
                        : "Auto"
                    }
                    copied={copiedKey === "lh"}
                    onCopy={() =>
                      copyValue(
                        "lh",
                        selectedNode.text!.lineHeight
                          ? `${Math.round(selectedNode.text!.lineHeight)}px`
                          : "normal"
                      )
                    }
                  />
                </div>
              </section>
            )}

            {/* 4. Colors (Fills & Strokes in Figma Swatch Style) */}
            {(selectedNode.fills.length > 0 || selectedNode.strokes.length > 0) && (
              <section className="p-3.5">
                <h3 className="mb-2 text-[11px] font-semibold text-slate-300">
                  Colors &amp; Tokens
                </h3>
                <div className="space-y-1.5">
                  {selectedNode.fills
                    .filter((f) => f.visible)
                    .map((paint, idx) => (
                      <ColorSwatchRow
                        key={`fill-${idx}`}
                        label={selectedNode.nodeType === "TEXT" ? "Text" : "Fill"}
                        paint={paint}
                        copied={copiedKey === `fill-${idx}`}
                        onCopy={(v) => copyValue(`fill-${idx}`, v)}
                      />
                    ))}
                  {selectedNode.strokes
                    .filter((s) => s.visible)
                    .map((paint, idx) => (
                      <ColorSwatchRow
                        key={`stroke-${idx}`}
                        label={`Stroke ${Math.max(1, Math.round(selectedNode.strokeWeight))}px`}
                        paint={paint}
                        copied={copiedKey === `stroke-${idx}`}
                        onCopy={(v) => copyValue(`stroke-${idx}`, v)}
                      />
                    ))}
                </div>
              </section>
            )}

            {/* 5. Figma Dev Mode Live Code Snippet */}
            <section className="p-3.5">
              <div className="mb-2 flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <Code2 className="h-3.5 w-3.5 text-[#38bdf8]" aria-hidden="true" />
                  <h3 className="text-[11px] font-semibold text-slate-300">Code</h3>
                </div>

                <div className="flex items-center gap-1">
                  <div className="flex rounded-md bg-[#0f121b] p-0.5 text-[10px]">
                    {(
                      [
                        ["tailwind", "TW"],
                        ["css", "CSS"],
                        ["tsx", "TSX"],
                      ] as const
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        type="button"
                        onClick={() => setCodeFormat(id)}
                        className={`rounded px-1.5 py-0.5 font-medium ${
                          codeFormat === id
                            ? "bg-[#0D99FF] text-white"
                            : "text-slate-400 hover:text-slate-200"
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <button
                    type="button"
                    aria-label="Copiar código da camada"
                    onClick={() => copyValue("code", codeSnippet)}
                    className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-white"
                  >
                    {copiedKey === "code" ? (
                      <Check className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                    )}
                  </button>
                </div>
              </div>

              <pre className="ff-scroll max-h-44 overflow-auto rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-2.5 font-mono text-[11px] leading-relaxed text-sky-200">
                {codeSnippet || "/* Sem estilos explícitos */"}
              </pre>
            </section>
          </div>
        ) : tab === "design" ? (
          /* Full Design Properties Tab */
          <div className="divide-y divide-[var(--ff-border)] text-xs">
            <section className="p-3.5">
              <h3 className="mb-2 text-[11px] font-semibold text-slate-300">
                Frame &amp; Constraints
              </h3>
              <dl className="space-y-1.5 text-[11px]">
                <PropLine k="Tipo" v={selectedNode.nodeType} />
                <PropLine
                  k="Posição"
                  v={`x: ${Math.round(selectedNode.x)}px, y: ${Math.round(selectedNode.y)}px`}
                />
                <PropLine
                  k="Dimensões"
                  v={`${Math.round(selectedNode.width)} × ${Math.round(selectedNode.height)}px`}
                />
                <PropLine k="Corner Radius" v={`${Math.round(selectedNode.cornerRadius)}px`} />
                <PropLine k="Opacity" v={`${Math.round(selectedNode.opacity * 100)}%`} />
                {selectedNode.componentKey && (
                  <PropLine k="Component Key" v={selectedNode.componentKey} mono />
                )}
              </dl>
            </section>

            {selectedNode.autoLayout && (
              <section className="p-3.5">
                <h3 className="mb-2 text-[11px] font-semibold text-slate-300">
                  Auto Layout Details
                </h3>
                <dl className="space-y-1.5 text-[11px]">
                  <PropLine k="Direction" v={selectedNode.autoLayout.mode} />
                  <PropLine k="Gap" v={`${Math.round(selectedNode.autoLayout.spacing)}px`} />
                  <PropLine
                    k="Padding (T/R/B/L)"
                    v={`${selectedNode.autoLayout.paddingTop} / ${selectedNode.autoLayout.paddingRight} / ${selectedNode.autoLayout.paddingBottom} / ${selectedNode.autoLayout.paddingLeft}`}
                  />
                  <PropLine k="Primary Align" v={selectedNode.autoLayout.primaryAlign} />
                  <PropLine k="Counter Align" v={selectedNode.autoLayout.counterAlign} />
                  <PropLine k="Sizing" v={`${selectedNode.autoLayout.primarySizing} · ${selectedNode.autoLayout.counterSizing}`} />
                </dl>
              </section>
            )}

            {selectedNode.instanceRef &&
              Object.keys(selectedNode.instanceRef.overrides).length > 0 && (
                <section className="p-3.5">
                  <h3 className="mb-2 text-[11px] font-semibold text-slate-300">
                    Instance Overrides
                  </h3>
                  <dl className="space-y-1.5 text-[11px]">
                    {Object.entries(selectedNode.instanceRef.overrides).map(([k, v]) => (
                      <PropLine key={k} k={k} v={String(v)} mono />
                    ))}
                  </dl>
                </section>
              )}

            {selectedNode.effects.length > 0 && (
              <section className="p-3.5">
                <h3 className="mb-2 text-[11px] font-semibold text-slate-300">
                  Effects ({selectedNode.effects.length})
                </h3>
                <ul className="space-y-1.5 font-mono text-[11px] text-slate-300">
                  {selectedNode.effects.map((ef, idx) => (
                    <li key={idx} className="rounded bg-[#0f121b] px-2 py-1.5">
                      {ef.effectType} · blur {ef.radius}px ({ef.offsetX}, {ef.offsetY})
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </div>
        ) : (
          /* IR & Design System Audit Tab */
          <div className="divide-y divide-[var(--ff-border)]">
            {frameIr && (
              <>
                <section className="p-3.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[11px] font-semibold text-slate-300">
                      Cobertura do Design System
                    </h3>
                    <span className="font-mono text-xs font-bold text-emerald-300">
                      {frameIr.audit.coveragePercent.toFixed(1)}%
                    </span>
                  </div>

                  <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-slate-800">
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-[#0D99FF] to-emerald-400 transition-all"
                      style={{
                        width: `${Math.min(100, frameIr.audit.coveragePercent)}%`,
                      }}
                    />
                  </div>

                  <div className="mt-2.5 grid grid-cols-3 gap-1.5 text-center">
                    <div className="rounded-lg bg-[#0f121b] p-2">
                      <div className="font-mono text-sm font-bold text-emerald-300">
                        {frameIr.audit.mappedInstances}
                      </div>
                      <div className="text-[10px] text-slate-400">Mapeados</div>
                    </div>
                    <div className="rounded-lg bg-[#0f121b] p-2">
                      <div className="font-mono text-sm font-bold text-amber-300">
                        {frameIr.audit.unmappedInstances}
                      </div>
                      <div className="text-[10px] text-slate-400">Sem Connect</div>
                    </div>
                    <div className="rounded-lg bg-[#0f121b] p-2">
                      <div className="font-mono text-sm font-bold text-rose-300">
                        {frameIr.audit.hardcodedValuesCount}
                      </div>
                      <div className="text-[10px] text-slate-400">Token Drift</div>
                    </div>
                  </div>

                  {frameIr.audit.unmappedComponents.length > 0 && (
                    <div className="mt-3">
                      <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-amber-300">
                        Instâncias sem Code Connect (clique p/ focar)
                      </div>
                      <div className="space-y-1">
                        {frameIr.audit.unmappedComponents.map((u) => (
                          <button
                            key={u.nodeId}
                            type="button"
                            onClick={() => onSelectNode(u.nodeId)}
                            className="flex w-full items-center justify-between rounded-lg border border-amber-500/30 bg-amber-500/10 px-2.5 py-1.5 text-left text-[11px] text-amber-100 hover:bg-amber-500/20"
                          >
                            <span className="truncate font-medium">{u.figmaName}</span>
                            <span className="font-mono text-[10px] text-amber-300">
                              {u.nodeId}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {frameIr.audit.driftFindings.length > 0 && (
                    <div className="mt-3">
                      <div className="mb-1.5 flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider text-rose-300">
                        <Sparkles className="h-3 w-3" aria-hidden="true" />
                        <span>Token Drift ({frameIr.audit.driftFindings.length})</span>
                      </div>
                      <div className="space-y-1">
                        {frameIr.audit.driftFindings.map((d, idx) => (
                          <button
                            key={`${d.nodeId}-${idx}`}
                            type="button"
                            onClick={() => onSelectNode(d.nodeId)}
                            className="flex w-full items-center justify-between gap-2 rounded-lg border border-[var(--ff-border)] bg-[#0f121b] px-2.5 py-1.5 text-left text-[11px] hover:border-rose-400/50"
                          >
                            <span className="flex min-w-0 items-center gap-1.5">
                              <span
                                className="h-3 w-3 shrink-0 rounded border border-white/20"
                                style={{ backgroundColor: d.rawValue }}
                              />
                              <span className="truncate text-slate-200">{d.nodeName}</span>
                            </span>
                            <span className="shrink-0 font-mono text-[10px] text-rose-300">
                              {d.rawValue}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </section>

                <section className="p-3.5">
                  <div className="mb-2 flex items-center justify-between">
                    <h3 className="text-[11px] font-semibold text-slate-300">
                      Semantic Design IR (ACP/MCP)
                    </h3>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setIrView("markdown")}
                        className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                          irView === "markdown"
                            ? "bg-[#0D99FF] text-white"
                            : "text-slate-400 hover:bg-slate-800"
                        }`}
                      >
                        MD
                      </button>
                      <button
                        type="button"
                        onClick={() => setIrView("json")}
                        className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                          irView === "json"
                            ? "bg-[#0D99FF] text-white"
                            : "text-slate-400 hover:bg-slate-800"
                        }`}
                      >
                        JSON
                      </button>
                      <button
                        type="button"
                        aria-label="Copiar Semantic Design IR"
                        onClick={() =>
                          copyValue(
                            "ir",
                            irView === "markdown"
                              ? frameIr.llmMarkdown
                              : JSON.stringify(frameIr.root, null, 2)
                          )
                        }
                        className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-white"
                      >
                        {copiedKey === "ir" ? (
                          <Check className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                        )}
                      </button>
                    </div>
                  </div>

                  <pre className="ff-scroll max-h-72 overflow-auto rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-2.5 font-mono text-[10px] leading-relaxed text-slate-300">
                    {irView === "markdown"
                      ? frameIr.llmMarkdown
                      : JSON.stringify(frameIr.root, null, 2)}
                  </pre>
                </section>
              </>
            )}
          </div>
        )}
      </div>

      {/* Pinned Footer Action Bar */}
      <div className="shrink-0 border-t border-[var(--ff-border)] bg-[#131620] p-3">
        <button
          type="button"
          onClick={onGenerateWithDevin}
          disabled={!frameIr}
          className="flex w-full min-h-9 items-center justify-center gap-2 rounded-xl bg-gradient-to-r from-indigo-600 to-violet-600 px-3 py-2 text-xs font-semibold text-white shadow-md shadow-indigo-950/50 transition hover:from-indigo-500 hover:to-violet-500 disabled:opacity-40"
        >
          <Bot className="h-4 w-4" aria-hidden="true" />
          <span>Gerar código React via Devin (ACP)</span>
        </button>
      </div>
    </aside>
  );
}

function FigmaMetricField({
  prefix,
  value,
  copied,
  onCopy,
}: {
  prefix: string;
  value: string;
  copied: boolean;
  onCopy: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onCopy}
      className="flex h-7 items-center justify-between gap-2 rounded-md border border-transparent bg-[#0f121b] px-2 text-left transition-colors hover:border-slate-700"
    >
      <span className="font-mono text-[10px] text-slate-500">{prefix}</span>
      <span className="truncate font-mono text-[11px] text-slate-200">
        {copied ? "✓" : value}
      </span>
    </button>
  );
}

function FigmaBoxModelDiagram({
  autoLayout,
  width,
  height,
}: {
  autoLayout: AutoLayout;
  width: number;
  height: number;
}) {
  const isVert = autoLayout.mode === "VERTICAL";
  const alignCol =
    autoLayout.primaryAlign === "CENTER"
      ? 1
      : autoLayout.primaryAlign === "MAX"
        ? 2
        : 0;
  const alignRow =
    autoLayout.counterAlign === "CENTER"
      ? 1
      : autoLayout.counterAlign === "MAX"
        ? 2
        : 0;

  return (
    <div className="mt-3 rounded-xl border border-[var(--ff-border)] bg-[#0f121b] p-2.5">
      <div className="mb-2 flex items-center justify-between text-[10px]">
        <span className="flex items-center gap-1 font-medium text-sky-300">
          {isVert ? (
            <ArrowDown className="h-3 w-3" aria-hidden="true" />
          ) : (
            <ArrowRight className="h-3 w-3" aria-hidden="true" />
          )}
          Auto Layout · {isVert ? "Vertical" : "Horizontal"}
        </span>
        <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-slate-300">
          gap {Math.round(autoLayout.spacing)}
        </span>
      </div>

      {/* Concentric Figma Dev Mode Box Model */}
      <div className="flex items-center gap-2.5">
        <div className="relative flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-[#0D99FF]/50 bg-[#0D99FF]/5 px-6 py-4 font-mono text-[10px] text-slate-400">
          <span className="absolute top-1 left-1/2 -translate-x-1/2 text-[9px] text-sky-300">
            {Math.round(autoLayout.paddingTop)}
          </span>
          <span className="absolute bottom-1 left-1/2 -translate-x-1/2 text-[9px] text-sky-300">
            {Math.round(autoLayout.paddingBottom)}
          </span>
          <span className="absolute top-1/2 left-1.5 -translate-y-1/2 text-[9px] text-sky-300">
            {Math.round(autoLayout.paddingLeft)}
          </span>
          <span className="absolute top-1/2 right-1.5 -translate-y-1/2 text-[9px] text-sky-300">
            {Math.round(autoLayout.paddingRight)}
          </span>
          <div className="rounded border border-[#0D99FF]/60 bg-[#161925] px-2.5 py-1 text-[10px] font-semibold text-slate-100">
            {Math.round(width)} × {Math.round(height)}
          </div>
        </div>

        {/* Miniature 3x3 Figma Alignment Matrix */}
        <div
          aria-label={`Alinhamento ${autoLayout.primaryAlign} / ${autoLayout.counterAlign}`}
          className="grid h-12 w-12 shrink-0 grid-cols-3 grid-rows-3 place-items-center rounded-lg border border-[var(--ff-border)] bg-[#161925] p-1"
        >
          {[0, 1, 2].map((r) =>
            [0, 1, 2].map((c) => {
              const active = isVert
                ? r === alignCol && c === alignRow
                : c === alignCol && r === alignRow;
              return (
                <span
                  key={`${r}-${c}`}
                  className={`h-1.5 w-1.5 rounded-full ${
                    active ? "bg-[#0D99FF]" : "bg-slate-700"
                  }`}
                />
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}

function ColorSwatchRow({
  label,
  paint,
  copied,
  onCopy,
}: {
  label: string;
  paint: Paint;
  copied: boolean;
  onCopy: (text: string) => void;
}) {
  const hex = paintToHex(paint) ?? "#000000";
  const css = paintToCssColor(paint) ?? hex;
  const opacityPct = Math.round((paint.color?.a ?? 1) * paint.opacity * 100);
  const copyVal = paint.boundVariable
    ? `var(${tokenToCssVar(paint.boundVariable)}, ${css})`
    : css;

  return (
    <button
      type="button"
      onClick={() => onCopy(copyVal)}
      className="flex w-full items-center justify-between gap-2 rounded-lg border border-transparent bg-[#0f121b] px-2 py-1.5 text-left transition-colors hover:border-slate-700"
    >
      <div className="flex min-w-0 items-center gap-2">
        <span
          className="h-4 w-4 shrink-0 rounded border border-white/20 shadow-inner"
          style={{ backgroundColor: css }}
        />
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[11px] font-medium text-slate-100">
              {copied ? "Copiado!" : hex}
            </span>
            <span className="text-[10px] text-slate-500">{opacityPct}%</span>
          </div>
          {paint.boundVariable ? (
            <span className="mt-0.5 inline-block truncate rounded bg-indigo-500/15 px-1.5 py-px font-mono text-[9px] text-indigo-300">
              {paint.boundVariable}
            </span>
          ) : (
            <span className="mt-0.5 inline-block text-[9px] text-amber-300/90">
              {label} · Hardcoded
            </span>
          )}
        </div>
      </div>
      <Copy className="h-3 w-3 shrink-0 text-slate-500" aria-hidden="true" />
    </button>
  );
}

function PropLine({
  k,
  v,
  mono,
}: {
  k: string;
  v: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-2 rounded bg-[#0f121b] px-2 py-1">
      <dt className="text-slate-400">{k}</dt>
      <dd
        className={`truncate text-slate-100 ${mono ? "font-mono text-[10px]" : ""}`}
      >
        {v}
      </dd>
    </div>
  );
}
