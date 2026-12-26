import { useState } from "react";
import {
  MessageSquare,
  Check,
  Code2,
  Component,
  Copy,
  Frame,
  Sparkles,
  Type,
} from "lucide-react";
import { isComponentLike } from "../lib/figmaGeometry";
import { CodeConnectCard } from "./CodeConnectCard";
import { DesignEditorPanel } from "./DesignEditorPanel";
import type { ImportImages } from "./ImagePicker";
import type {
  CodeConnectRegistry,
  ComponentSetInfo,
  DesignIRDocument,
  DesignSystemProfile,
  DesignToken,
  EditorOp,
  FigNode,
  ParsedFigDocument,
  VariableCollection,
  VariableMode,
} from "../types";

interface InspectorPanelProps {
  chat: React.ReactNode;
  prototype: React.ReactNode;
  tab: InspectorTab;
  setTab: (tab: InspectorTab) => void;
  needsPermission: boolean;
  onImportImages: ImportImages;
  notify: (message: string) => void;
  activeDesignSystem: DesignSystemProfile | null;
  documents?: ParsedFigDocument[];
  selectedNode: FigNode | null;
  isRootFrame: boolean;
  parentHasAutoLayout: boolean;
  tokens: DesignToken[];
  componentSets: ComponentSetInfo[];
  availableModes: VariableMode[];
  variableCollections?: VariableCollection[];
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
  onSetInstanceProperty?: (nodeId: string, propName: string, value: unknown) => void;
  onApplyVariableMode: (nodeId: string, modeId: string) => void;
  onApplyCollectionMode?: (
    nodeId: string,
    collectionId: string,
    modeId: string
  ) => void;
  onOpenShadcnTheme?: () => void;
  onInstantiateComponent: (symbolDocId: string, symbolNodeId: string) => void;
  onExportAsset: (node: FigNode, format: "png" | "svg" | "pdf", scale?: number) => void;
}

export type InspectorTab = "chat" | "design" | "prototype" | "ir";

export function InspectorPanel({
  chat,
  prototype,
  tab,
  setTab,
  needsPermission,
  onImportImages,
  notify,
  activeDesignSystem,
  documents = [],
  selectedNode,
  isRootFrame,
  parentHasAutoLayout,
  tokens,
  componentSets,
  availableModes,
  variableCollections = [],
  frameIr,
  codeConnect,
  onSelectNode,
  onCreateMappingForNode,
  onGenerateWithDevin,
  onJumpToCodeConnect,
  onDispatchOps,
  onSwitchVariant,
  onSetInstanceProperty,
  onApplyVariableMode,
  onApplyCollectionMode,
  onOpenShadcnTheme,
  onInstantiateComponent,
  onExportAsset,
}: InspectorPanelProps) {
  const [irView, setIrView] = useState<"markdown" | "json">("markdown");
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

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

  const compLike = selectedNode ? isComponentLike(selectedNode) : false;

  return (
    <aside
      aria-label="Inspetor de propriedades"
      className="studio-sidebar flex shrink-0 flex-col border-l border-line bg-panel"
    >
      {/* Top Figma Segmented Inspector Tabs */}
      <div className="flex h-11 shrink-0 items-center border-b border-line px-2.5">
        <div role="tablist" aria-label="Modo do inspetor" className="flex w-full items-center justify-between gap-0.5">
          {(
            [
              ["chat", "Chat"],
              ["design", "Design"],
              ["prototype", "Protótipo"],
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
                className={`flex items-center gap-1.5 rounded-md px-2 py-1.5 text-xs font-medium transition-colors ${
                  active
                    ? "bg-selected text-accent"
                    : "text-muted hover:text-body"
                }`}
              >
                {id === "chat" && <MessageSquare size={14} aria-hidden="true" />}
                {label}
                {id === "chat" && needsPermission && <span className="size-2 rounded-full bg-warning" aria-label="Permissão pendente" />}
                {id === "ir" && frameIr && frameIr.audit.unmappedInstances > 0 && (
                  <span className="ml-1.5 rounded-full bg-warning/15 px-1.5 py-px font-mono text-[9px] text-warning">
                    {frameIr.audit.unmappedInstances}
                  </span>
                )}
              </button>
            );
          })}
        </div>

      </div>
      <div className={tab === "chat" ? "flex min-h-0 flex-1" : "hidden"}>{chat}</div>
      {tab !== "chat" && <>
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
      <div className="figmify-scroll flex-1 overflow-y-auto">
        {!selectedNode ? (
          <div className="p-6 text-center text-xs text-muted">
            Clique em qualquer camada no canvas para editar suas propriedades.
          </div>
        ) : tab === "prototype" ? prototype : tab === "design" ? (
          /* Live Editable Figma Design Properties Tab */
          <DesignEditorPanel
            onImportImages={onImportImages}
            node={selectedNode}
            codeConnect={
              <CodeConnectCard
                node={selectedNode}
                registry={codeConnect}
                profile={activeDesignSystem}
                copied={copiedKey === "cc-import"}
                onCopy={(text) => void copyValue("cc-import", text)}
                onCreateMapping={onCreateMappingForNode}
                onOpenMapping={onJumpToCodeConnect}
              />
            }
            isRootFrame={isRootFrame}
            parentHasAutoLayout={parentHasAutoLayout}
            activeDesignSystem={activeDesignSystem}
            documents={documents}
            tokens={tokens}
            componentSets={componentSets}
            availableModes={availableModes}
            variableCollections={variableCollections}
            onDispatchOps={onDispatchOps}
            onSwitchVariant={onSwitchVariant}
            onSetInstanceProperty={onSetInstanceProperty}
            onApplyVariableMode={onApplyVariableMode}
            onApplyCollectionMode={onApplyCollectionMode}
            onOpenShadcnTheme={onOpenShadcnTheme}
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

                  <pre className="figmify-scroll max-h-72 overflow-auto rounded-lg border border-line bg-workspace p-2.5 font-mono text-[10px] leading-relaxed text-body">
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
          <Code2 className="h-4 w-4" aria-hidden="true" />
          <span>Implementar em Code</span>
        </button>
      </div>
      </>}
    </aside>
  );
}
