import { useState } from "react";
import { Code2, Component, Frame, Type } from "lucide-react";
import { isComponentLike } from "../lib/figmaGeometry";
import { CodeConnectCard } from "./CodeConnectCard";
import { DesignEditorPanel } from "./DesignEditorPanel";
import type { ImportImages } from "./ImagePicker";
import type {
  CodeConnectRegistry,
  ComponentSetInfo,
  DesignSystemProfile,
  DesignToken,
  EditorOp,
  FigNode,
  ParsedFigDocument,
  VariableCollection,
  VariableMode,
} from "../types";

interface InspectorPanelProps {
  prototype: React.ReactElement | null | false;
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
  canImplement: boolean;
  codeConnect: CodeConnectRegistry;
  onCreateMappingForNode: (node: FigNode) => void;
  onGenerateWithDevin: () => void;
  onBaseline?: () => void;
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

export function InspectorPanel({
  prototype,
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
  canImplement,
  codeConnect,
  onCreateMappingForNode,
  onGenerateWithDevin,
  onBaseline,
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
      id="canvas-inspector"
      aria-label="Inspetor de propriedades"
      className="studio-sidebar flex shrink-0 flex-col border-l border-line bg-panel"
    >
      {/* Selected Layer Identity Header */}
      {selectedNode && (
        <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b border-line px-3.5">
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

      <div key={prototype ? "prototype" : "design"} className="figmify-scroll flex-1 overflow-y-auto">
        {!selectedNode ? (
          <div className="p-6 text-center text-xs text-muted">
            Selecione uma camada no Canvas para começar.
          </div>
        ) : prototype || (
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
        )}
      </div>

      {selectedNode && !prototype && (
        <div className="shrink-0 border-t border-line bg-panel p-3">
          {onBaseline && (
            <button type="button" className="mb-2 w-full rounded-lg border border-line p-1.5 text-xs text-body hover:bg-hover"
              onClick={onBaseline}>Marcar baseline</button>
          )}
          <button
            type="button"
            onClick={onGenerateWithDevin}
            disabled={!canImplement}
            className="flex w-full min-h-9 items-center justify-center gap-2 rounded-xl bg-action px-3 py-2 text-xs font-semibold text-white shadow-sm transition-colors hover:bg-action-hover disabled:opacity-40"
          >
            <Code2 className="h-4 w-4" aria-hidden="true" />
            <span>Implementar em Code</span>
          </button>
        </div>
      )}
    </aside>
  );
}
