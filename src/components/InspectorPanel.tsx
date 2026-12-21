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
import { DesignEditorPanel } from "./DesignEditorPanel";
import type { ImportImages } from "./ImagePicker";
import { DesignSystemPreview } from "./DesignSystemPreview";
import type {
  AutoLayout,
  CodeConnectRegistry,
  ComponentSetInfo,
  DesignIRDocument,
  DesignSystemProfile,
  DesignToken,
  EditorOp,
  FigNode,
  Paint,
  VariableMode,
} from "../types";

interface InspectorPanelProps {
  onImportImages: ImportImages;
  notify: (message: string) => void;
  activeDesignSystem: DesignSystemProfile | null;
  selectedNode: FigNode | null;
  isRootFrame: boolean;
  parentHasAutoLayout: boolean;
  tokens: DesignToken[];
  componentSets: ComponentSetInfo[];
  availableModes: VariableMode[];
  frameIr: DesignIRDocument | null;
  codeConnect: CodeConnectRegistry;
  onSelectNode: (nodeId: string) => void;
  onCreateMappingForNode: (node: FigNode) => void;
  onGenerateWithDevin: () => void;
  onJumpToCodeConnect: (entryId?: string) => void;
  onDispatchOps: (
    label: string,
    ops: EditorOp[],
    coalesceKey?: string
  ) => Promise<string | null>;
  onSwitchVariant: (nodeId: string, variantProps: Record<string, string>) => void;
  onApplyVariableMode: (nodeId: string, modeId: string) => void;
  onInstantiateComponent: (symbolDocId: string, symbolNodeId: string) => void;
  onExportAsset: (node: FigNode, format: "png" | "svg" | "pdf", scale?: number) => void;
}

type InspectorTab = "inspect" | "design" | "ir";
type CodeFormat = "tailwind" | "css" | "tsx";

export function InspectorPanel({
  onImportImages,
  notify,
  activeDesignSystem,
  selectedNode,
  isRootFrame,
  parentHasAutoLayout,
  tokens,
  componentSets,
  availableModes,
  frameIr,
  codeConnect,
  onSelectNode,
  onCreateMappingForNode,
  onGenerateWithDevin,
  onJumpToCodeConnect,
  onDispatchOps,
  onSwitchVariant,
  onApplyVariableMode,
  onInstantiateComponent,
  onExportAsset,
}: InspectorPanelProps) {
  const [tab, setTab] = useState<InspectorTab>("design");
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
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      notify("Não foi possível copiar para a área de transferência.");
      return;
    }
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
      className="flex w-[340px] shrink-0 flex-col border-l border-line bg-panel"
    >
      {/* Top Figma Segmented Inspector Tabs */}
      <div className="flex h-11 shrink-0 items-center justify-between border-b border-line px-2.5">
        <div role="tablist" aria-label="Modo do inspetor" className="flex items-center gap-1">
          {(
            [
              ["design", "Design"],
              ["inspect", "Inspect"],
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
                    ? "bg-selected text-accent"
                    : "text-muted hover:text-body"
                }`}
              >
                {label}
                {id === "ir" && frameIr && frameIr.audit.unmappedInstances > 0 && (
                  <span className="ml-1.5 rounded-full bg-warning/15 px-1.5 py-px font-mono text-[9px] text-warning">
                    {frameIr.audit.unmappedInstances}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <span
          className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold ${
            tab === "design"
              ? "bg-selected text-accent"
              : "bg-success/8 text-success"
          }`}
        >
          {tab === "design" ? "Edit" : "</> Dev"}
        </span>
      </div>

      {/* Selected Layer Identity Header */}
      {selectedNode && (
        <div className="flex items-center justify-between gap-2 border-b border-line px-3.5 py-2.5">
          <div className="flex min-w-0 items-center gap-2">
            {compLike ? (
              <Component className="h-3.5 w-3.5 shrink-0 text-component" aria-hidden="true" />
            ) : selectedNode.nodeType === "TEXT" ? (
              <Type className="h-3.5 w-3.5 shrink-0 text-accent" aria-hidden="true" />
            ) : (
              <Frame className="h-3.5 w-3.5 shrink-0 text-accent" aria-hidden="true" />
            )}
            <h2
              className={`truncate text-xs font-semibold ${
                compLike ? "text-component" : "text-ink"
              }`}
            >
              {selectedNode.name}
            </h2>
          </div>

          <button
            type="button"
            onClick={() => copyValue("guid", selectedNode.id)}
            title="Copiar Node GUID"
            className="flex shrink-0 items-center gap-1 rounded bg-workspace px-1.5 py-0.5 font-mono text-[10px] text-muted hover:text-ink"
          >
            <span>{copiedKey === "guid" ? "Copiado" : selectedNode.id}</span>
          </button>
        </div>
      )}

      {/* Scrollable Tab Body */}
      <div className="ff-scroll flex-1 overflow-y-auto">
        {!selectedNode ? (
          <div className="p-6 text-center text-xs text-muted">
            Clique em qualquer camada no canvas para inspecionar suas propriedades, tokens e código.
          </div>
        ) : tab === "inspect" ? (
          <div className="divide-y divide-line">
            {/* 1. Code Connect (Figma Dev Mode Top Card) */}
            {selectedNode.instanceRef && (
              <section className="p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[11px] font-semibold text-body">
                    Code Connect
                  </span>
                  <span className="rounded bg-workspace px-1.5 py-0.5 font-mono text-[10px] text-muted">
                    {selectedNode.instanceRef.resolution}
                  </span>
                </div>

                {matchedEntry ? (
                  <div className="rounded-xl border border-component/30 bg-component/8 p-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 font-mono text-xs font-semibold text-success">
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
                        className="flex items-center gap-1 rounded bg-panel px-1.5 py-0.5 text-[10px] text-body hover:text-ink"
                      >
                        {copiedKey === "cc-import" ? (
                          <Check className="h-3 w-3 text-success" aria-hidden="true" />
                        ) : (
                          <Copy className="h-3 w-3" aria-hidden="true" />
                        )}
                        <span>Import</span>
                      </button>
                    </div>
                    <p className="mt-1 truncate font-mono text-[10px] text-body">
                      {matchedEntry.importPath}
                    </p>
                    <div className="ff-canvas-grid mt-2.5 flex items-center justify-center rounded-lg border border-line p-3">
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
                      className="mt-2 flex items-center gap-1 text-[11px] font-medium text-component hover:text-ink"
                    >
                      <Link2 className="h-3 w-3" aria-hidden="true" />
                      <span>Comparar lado a lado no Code Connect</span>
                    </button>
                  </div>
                ) : (
                  <div className="rounded-xl border border-warning/35 bg-warning/8 p-2.5">
                    <div className="flex items-center gap-1.5 text-xs font-medium text-warning">
                      <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                      <span>Instância não conectada ao DS</span>
                    </div>
                    <button
                      type="button"
                      onClick={() => onCreateMappingForNode(selectedNode)}
                      className="mt-2 rounded-lg bg-warning/8 px-2.5 py-1 text-[11px] font-semibold text-warning hover:bg-warning/15"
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
                <h3 className="text-[11px] font-semibold text-body">Layout</h3>
                <span className="text-[10px] text-muted">Clique p/ copiar</span>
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
                  <h3 className="text-[11px] font-semibold text-body">
                    Typography
                  </h3>
                  <button
                    type="button"
                    onClick={() => copyValue("txt", selectedNode.text!.characters)}
                    className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] text-muted hover:bg-hover hover:text-ink"
                  >
                    {copiedKey === "txt" ? (
                      <Check className="h-3 w-3 text-success" aria-hidden="true" />
                    ) : (
                      <Copy className="h-3 w-3" aria-hidden="true" />
                    )}
                    <span>Texto</span>
                  </button>
                </div>

                <div className="rounded-lg border border-line bg-workspace p-2 text-xs text-body">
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
                <h3 className="mb-2 text-[11px] font-semibold text-body">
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
                  <Code2 className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
                  <h3 className="text-[11px] font-semibold text-body">Code</h3>
                </div>

                <div className="flex items-center gap-1">
                  <div className="flex rounded-md bg-workspace p-0.5 text-[10px]">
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
                            ? "bg-action text-white"
                            : "text-muted hover:text-body"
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
                    className="rounded p-1 text-muted hover:bg-hover hover:text-ink"
                  >
                    {copiedKey === "code" ? (
                      <Check className="h-3.5 w-3.5 text-success" aria-hidden="true" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                    )}
                  </button>
                </div>
              </div>

              <pre className="ff-scroll max-h-44 overflow-auto rounded-lg border border-line bg-workspace p-2.5 font-mono text-[11px] leading-relaxed text-accent">
                {codeSnippet || "/* Sem estilos explícitos */"}
              </pre>
            </section>
          </div>
        ) : tab === "design" ? (
          /* Live Editable Figma Design Properties Tab */
          <DesignEditorPanel
            onImportImages={onImportImages}
            node={selectedNode}
            isRootFrame={isRootFrame}
            parentHasAutoLayout={parentHasAutoLayout}
            activeDesignSystem={activeDesignSystem}
            tokens={tokens}
            componentSets={componentSets}
            availableModes={availableModes}
            onDispatchOps={onDispatchOps}
            onSwitchVariant={onSwitchVariant}
            onApplyVariableMode={onApplyVariableMode}
            onInstantiateComponent={onInstantiateComponent}
            onExportAsset={onExportAsset}
          />
        ) : (
          /* IR & Design System Audit Tab */
          <div className="divide-y divide-line">
            {frameIr && (
              <>
                <section className="p-3.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[11px] font-semibold text-body">
                      Cobertura do Design System
                    </h3>
                    <span className="font-mono text-xs font-bold text-success">
                      {frameIr.audit.coveragePercent.toFixed(1)}%
                    </span>
                  </div>

                  <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-surface">
                    <div
                      className="h-full rounded-full bg-success transition-all"
                      style={{
                        width: `${Math.min(100, frameIr.audit.coveragePercent)}%`,
                      }}
                    />
                  </div>

                  <div className="mt-2.5 grid grid-cols-3 gap-1.5 text-center">
                    <div className="rounded-lg bg-workspace p-2">
                      <div className="font-mono text-sm font-bold text-success">
                        {frameIr.audit.mappedInstances}
                      </div>
                      <div className="text-[10px] text-muted">Mapeados</div>
                    </div>
                    <div className="rounded-lg bg-workspace p-2">
                      <div className="font-mono text-sm font-bold text-warning">
                        {frameIr.audit.unmappedInstances}
                      </div>
                      <div className="text-[10px] text-muted">Sem Connect</div>
                    </div>
                    <div className="rounded-lg bg-workspace p-2">
                      <div className="font-mono text-sm font-bold text-danger">
                        {frameIr.audit.hardcodedValuesCount}
                      </div>
                      <div className="text-[10px] text-muted">Token Drift</div>
                    </div>
                  </div>

                  {frameIr.audit.unmappedComponents.length > 0 && (
                    <div className="mt-3">
                      <div className="mb-1.5 text-[10px] font-semibold text-warning">
                        Instâncias sem Code Connect (clique p/ focar)
                      </div>
                      <div className="space-y-1">
                        {frameIr.audit.unmappedComponents.map((u) => (
                          <button
                            key={u.nodeId}
                            type="button"
                            onClick={() => onSelectNode(u.nodeId)}
                            className="flex w-full items-center justify-between rounded-lg border border-warning/30 bg-warning/8 px-2.5 py-1.5 text-left text-[11px] text-warning hover:bg-warning/15"
                          >
                            <span className="truncate font-medium">{u.figmaName}</span>
                            <span className="font-mono text-[10px] text-warning">
                              {u.nodeId}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {frameIr.audit.driftFindings.length > 0 && (
                    <div className="mt-3">
                      <div className="mb-1.5 flex items-center gap-1 text-[10px] font-semibold text-danger">
                        <Sparkles className="h-3 w-3" aria-hidden="true" />
                        <span>Token Drift ({frameIr.audit.driftFindings.length})</span>
                      </div>
                      <div className="space-y-1">
                        {frameIr.audit.driftFindings.map((d, idx) => (
                          <button
                            key={`${d.nodeId}-${idx}`}
                            type="button"
                            onClick={() => onSelectNode(d.nodeId)}
                            className="flex w-full items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-left text-[11px] hover:border-danger/50"
                          >
                            <span className="flex min-w-0 items-center gap-1.5">
                              <span
                                className="h-3 w-3 shrink-0 rounded border border-edge"
                                style={{ backgroundColor: d.rawValue }}
                              />
                              <span className="truncate text-body">{d.nodeName}</span>
                            </span>
                            <span className="shrink-0 font-mono text-[10px] text-danger">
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
                    <h3 className="text-[11px] font-semibold text-body">
                      Semantic Design IR (ACP/MCP)
                    </h3>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setIrView("markdown")}
                        className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                          irView === "markdown"
                            ? "bg-action text-white"
                            : "text-muted hover:bg-surface"
                        }`}
                      >
                        MD
                      </button>
                      <button
                        type="button"
                        onClick={() => setIrView("json")}
                        className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                          irView === "json"
                            ? "bg-action text-white"
                            : "text-muted hover:bg-surface"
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
                        className="rounded p-1 text-muted hover:bg-hover hover:text-ink"
                      >
                        {copiedKey === "ir" ? (
                          <Check className="h-3.5 w-3.5 text-success" aria-hidden="true" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                        )}
                      </button>
                    </div>
                  </div>

                  <pre className="ff-scroll max-h-72 overflow-auto rounded-lg border border-line bg-workspace p-2.5 font-mono text-[10px] leading-relaxed text-body">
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
      <div className="shrink-0 border-t border-line bg-panel p-3">
        <button
          type="button"
          onClick={onGenerateWithDevin}
          disabled={!frameIr}
          className="flex w-full min-h-9 items-center justify-center gap-2 rounded-xl bg-action px-3 py-2 text-xs font-semibold text-white shadow-sm transition-colors hover:bg-action-hover disabled:opacity-40"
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
      className="flex h-7 items-center justify-between gap-2 rounded-md border border-transparent bg-workspace px-2 text-left transition-colors hover:border-edge"
    >
      <span className="font-mono text-[10px] text-muted">{prefix}</span>
      <span className="truncate font-mono text-[11px] text-body">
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
    <div className="mt-3 rounded-xl border border-line bg-workspace p-2.5">
      <div className="mb-2 flex items-center justify-between text-[10px]">
        <span className="flex items-center gap-1 font-medium text-accent">
          {isVert ? (
            <ArrowDown className="h-3 w-3" aria-hidden="true" />
          ) : (
            <ArrowRight className="h-3 w-3" aria-hidden="true" />
          )}
          Auto Layout · {isVert ? "Vertical" : "Horizontal"}
        </span>
        <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-body">
          gap {Math.round(autoLayout.spacing)}
        </span>
      </div>

      {/* Concentric Figma Dev Mode Box Model */}
      <div className="flex items-center gap-2.5">
        <div className="relative flex flex-1 flex-col items-center justify-center rounded-lg border border-dashed border-accent/50 bg-accent/5 px-6 py-4 font-mono text-[10px] text-muted">
          <span className="absolute top-1 left-1/2 -translate-x-1/2 text-[9px] text-accent">
            {Math.round(autoLayout.paddingTop)}
          </span>
          <span className="absolute bottom-1 left-1/2 -translate-x-1/2 text-[9px] text-accent">
            {Math.round(autoLayout.paddingBottom)}
          </span>
          <span className="absolute top-1/2 left-1.5 -translate-y-1/2 text-[9px] text-accent">
            {Math.round(autoLayout.paddingLeft)}
          </span>
          <span className="absolute top-1/2 right-1.5 -translate-y-1/2 text-[9px] text-accent">
            {Math.round(autoLayout.paddingRight)}
          </span>
          <div className="rounded border border-accent/60 bg-panel px-2.5 py-1 text-[10px] font-semibold text-ink">
            {Math.round(width)} × {Math.round(height)}
          </div>
        </div>

        {/* Miniature 3x3 Figma Alignment Matrix */}
        <div
          aria-label={`Alinhamento ${autoLayout.primaryAlign} / ${autoLayout.counterAlign}`}
          className="grid h-12 w-12 shrink-0 grid-cols-3 grid-rows-3 place-items-center rounded-lg border border-line bg-panel p-1"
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
                    active ? "bg-accent" : "bg-hover"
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
      className="flex w-full items-center justify-between gap-2 rounded-lg border border-transparent bg-workspace px-2 py-1.5 text-left transition-colors hover:border-edge"
    >
      <div className="flex min-w-0 items-center gap-2">
        <span
          className="h-4 w-4 shrink-0 rounded border border-edge shadow-inner"
          style={{ backgroundColor: css }}
        />
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[11px] font-medium text-ink">
              {copied ? "Copiado!" : hex}
            </span>
            <span className="text-[10px] text-muted">{opacityPct}%</span>
          </div>
          {paint.boundVariable ? (
            <span className="mt-0.5 inline-block truncate rounded bg-selected px-1.5 py-px font-mono text-[9px] text-accent">
              {paint.boundVariable}
            </span>
          ) : (
            <span className="mt-0.5 inline-block text-[9px] text-warning">
              {label} · Hardcoded
            </span>
          )}
        </div>
      </div>
      <Copy className="h-3 w-3 shrink-0 text-muted" aria-hidden="true" />
    </button>
  );
}
