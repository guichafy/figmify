import { useEffect, useState } from "react";
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  ArrowDown,
  ArrowRight,
  Component,
  Copy,
  Download,
  Eye,
  EyeOff,
  Group,
  LayoutGrid,
  Link2,
  Lock,
  Plus,
  Scissors,
  SunMoon,
  Trash2,
  Ungroup,
  Unlock,
  X,
} from "lucide-react";
import { paintToHex } from "../lib/figmaGeometry";
import { isFontMissing, replacementOf } from "../lib/fonts";
import { resolveActiveCollectionModeId } from "../lib/shadcnAssets";
import { ImagePicker, type ImportImages } from "./ImagePicker";
import { GridCell, GridEditor, initialGrid } from "./GridEditor";
import { layerTrail } from "../lib/interactive";
import { InstancePropsEditor } from "./InstancePropsEditor";
import type {
  AutoLayout,
  ComponentSetInfo,
  DesignSystemProfile,
  DesignToken,
  EditorOp,
  FigNode,
  ParsedFigDocument,
  RgbaColor,
  VariableCollection,
  VariableMode,
} from "../types";

interface DesignEditorPanelProps {
  onImportImages: ImportImages;
  node: FigNode;
  codeConnect: React.ReactNode;
  isRootFrame: boolean;
  parentHasAutoLayout: boolean;
  activeDesignSystem: DesignSystemProfile | null;
  documents?: ParsedFigDocument[];
  tokens: DesignToken[];
  componentSets: ComponentSetInfo[];
  availableModes: VariableMode[];
  variableCollections?: VariableCollection[];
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

function hexToRgba(hex: string, alpha = 1): RgbaColor {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length === 6) {
    return {
      r: parseInt(clean.slice(0, 2), 16) / 255,
      g: parseInt(clean.slice(2, 4), 16) / 255,
      b: parseInt(clean.slice(4, 6), 16) / 255,
      a: alpha,
    };
  }
  return { r: 0.39, g: 0.4, b: 0.95, a: alpha };
}

function isHexColor(val: string): boolean {
  return /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(val.trim());
}

export function DesignEditorPanel({
  onImportImages,
  node,
  codeConnect,
  isRootFrame,
  parentHasAutoLayout,
  activeDesignSystem,
  documents = [],
  tokens,
  componentSets,
  availableModes,
  variableCollections = [],
  onDispatchOps,
  onSwitchVariant,
  onSetInstanceProperty,
  onApplyVariableMode,
  onApplyCollectionMode,
  onOpenShadcnTheme,
  onInstantiateComponent,
  onExportAsset,
}: DesignEditorPanelProps) {
  const [nameDraft, setNameDraft] = useState(node.name);
  const [textDraft, setTextDraft] = useState(node.text?.characters ?? "");
  const [newVariantLabel, setNewVariantLabel] = useState("Outline");
  const [newVariantSize, setNewVariantSize] = useState("md");

  useEffect(() => {
    setNameDraft(node.name);
    setTextDraft(node.text?.characters ?? "");
  }, [node.id, node.name, node.text?.characters]);

  const fontMissing = !!node.text && isFontMissing(node.text.fontFamily);
  const parent = parentHasAutoLayout && documents.find((d) => d.id === node.docId)?.pages
    .flatMap((page) => layerTrail(page, node.id)).at(-2);
  const primaryFill = node.fills[0] ?? null;
  const primaryFillHex = primaryFill ? paintToHex(primaryFill) ?? "#6366F1" : "#6366F1";
  const primaryStroke = node.strokes[0] ?? null;
  const primaryStrokeHex = primaryStroke ? paintToHex(primaryStroke) ?? "#334155" : "#334155";

  const colorTokens = tokens.filter((t) => t.tokenType === "color" && isHexColor(t.value));

  const patchNode = (
    label: string,
    patch: Extract<EditorOp, { op: "update_node" }>["patch"],
    coalesceKey?: string
  ) => {
    void onDispatchOps(label, [{ op: "update_node", nodeId: node.id, patch }], coalesceKey);
  };

  const updateAutoLayout = (partial: Partial<AutoLayout>, label = "Editar Auto Layout") => {
    if (!node.autoLayout) return;
    patchNode(
      label,
      { autoLayout: { ...node.autoLayout, ...partial } },
      `al:${node.id}`
    );
  };

  return (
    <div className="divide-y divide-line text-xs">
      {/* 1. Layer Identity & Quick Actions */}
      <section className="space-y-2.5 p-3.5">
        <div className="flex items-center gap-1.5">
          <input
            type="text"
            aria-label="Nome da camada"
            value={nameDraft}
            onChange={(e) => setNameDraft(e.target.value)}
            onBlur={() => {
              if (nameDraft.trim() && nameDraft !== node.name) {
                patchNode("Renomear camada", { name: nameDraft.trim() });
              }
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                (e.target as HTMLInputElement).blur();
              }
            }}
            className="min-w-0 flex-1 rounded-md border border-line bg-workspace px-2 py-1 text-xs font-medium text-ink focus:border-accent focus:outline-none"
          />
          <button
            type="button"
            onClick={() => patchNode("Alternar visibilidade", { visible: !node.visible })}
            title={node.visible ? "Ocultar camada" : "Mostrar camada"}
            aria-label="Alternar visibilidade"
            className="rounded-md border border-line bg-workspace p-1.5 text-body hover:border-edge hover:text-ink"
          >
            {node.visible ? <Eye className="h-3.5 w-3.5" /> : <EyeOff className="h-3.5 w-3.5 text-muted" />}
          </button>
          <button
            type="button"
            onClick={() => patchNode("Alternar bloqueio", { locked: !node.locked })}
            title={node.locked ? "Desbloquear camada" : "Bloquear camada"}
            aria-label="Alternar bloqueio"
            className={`rounded-md border p-1.5 ${
              node.locked
                ? "border-warning/50 bg-warning/8 text-warning"
                : "border-line bg-workspace text-body hover:border-edge hover:text-ink"
            }`}
          >
            {node.locked ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
          </button>
        </div>

        {!isRootFrame && (
          <div className="flex flex-wrap items-center gap-1">
            <button
              type="button"
              onClick={() =>
                void onDispatchOps("Duplicar camada", [
                  { op: "duplicate_nodes", nodeIds: [node.id], offsetX: 24, offsetY: 24 },
                ])
              }
              className="flex items-center gap-1 rounded-md border border-line bg-workspace px-2 py-1 text-[10px] text-body hover:border-edge hover:text-ink"
            >
              <Copy className="h-3 w-3" /> Duplicar
            </button>
            <button
              type="button"
              onClick={() =>
                void onDispatchOps("Agrupar camada", [
                  { op: "group_nodes", nodeIds: [node.id], name: `${node.name} Group` },
                ])
              }
              className="flex items-center gap-1 rounded-md border border-line bg-workspace px-2 py-1 text-[10px] text-body hover:border-edge hover:text-ink"
            >
              <Group className="h-3 w-3" /> Agrupar
            </button>
            {node.children.length > 0 && (
              <button
                type="button"
                onClick={() =>
                  void onDispatchOps("Desagrupar", [
                    { op: "ungroup_node", nodeId: node.id },
                  ])
                }
                className="flex items-center gap-1 rounded-md border border-line bg-workspace px-2 py-1 text-[10px] text-body hover:border-edge hover:text-ink"
              >
                <Ungroup className="h-3 w-3" /> Desagrupar
              </button>
            )}
            <button
              type="button"
              onClick={() =>
                void onDispatchOps("Excluir camada", [
                  { op: "delete_nodes", nodeIds: [node.id] },
                ])
              }
              className="ml-auto flex items-center gap-1 rounded-md border border-danger/30 bg-danger/8 px-2 py-1 text-[10px] text-danger hover:bg-danger/15"
            >
              <Trash2 className="h-3 w-3" /> Excluir
            </button>
          </div>
        )}
      </section>

      {codeConnect}

      {/* 2. Frame Geometry (Scrubbable X / Y / W / H / Radius / Opacity) */}
      <section className="space-y-2 p-3.5">
        <div className="flex items-center justify-between">
          <h3 className="text-[11px] font-semibold text-body">Layout & Geometria</h3>
          {(node.nodeType === "FRAME" || node.nodeType === "INSTANCE") && (
            <label className="flex cursor-pointer items-center gap-1.5 text-[10px] text-muted">
              <input
                type="checkbox"
                checked={!!node.clipsContent}
                onChange={(e) =>
                  patchNode("Alternar Clip Content", { clipsContent: e.target.checked })
                }
                className="accent-action"
              />
              <Scissors className="h-3 w-3" /> Clip
            </label>
          )}
        </div>

        {/* Auto Layout Child Positioning Mode (Figma "Ignore Auto Layout / Absolute Position") */}
        {parentHasAutoLayout && !isRootFrame && (
          <div className="flex items-center justify-between gap-2 rounded-lg border border-accent/30 bg-selected px-2 py-1.5">
            <span className="text-[10px] font-medium text-accent">
              Pai com Auto Layout
            </span>
            <div className="flex rounded-md border border-line bg-workspace p-0.5">
              <button
                type="button"
                onClick={() =>
                  patchNode("Posição no fluxo Auto Layout", { layoutPositioning: "AUTO" })
                }
                className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                  node.layoutPositioning !== "ABSOLUTE"
                    ? "bg-action text-white"
                    : "text-muted hover:text-body"
                }`}
              >
                Fluxo
              </button>
              <button
                type="button"
                onClick={() =>
                  patchNode("Posição Livre (Absoluta)", { layoutPositioning: "ABSOLUTE" })
                }
                className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                  node.layoutPositioning === "ABSOLUTE"
                    ? "bg-amber-500 text-slate-950"
                    : "text-muted hover:text-body"
                }`}
              >
                Livre
              </button>
            </div>
          </div>
        )}

        {parent && parent.autoLayout?.mode === "GRID" && parent.grid && node.layoutPositioning !== "ABSOLUTE" && (
          <GridCell parent={parent.grid} node={node} update={(grid) => patchNode("Editar célula da grade", { grid })} />
        )}

        <div className="grid grid-cols-2 gap-1.5">
          <ScrubNumberField
            label="X"
            value={Math.round(node.x)}
            disabled={isRootFrame || !!node.locked}
            onChange={(val) =>
              patchNode("Ajustar X", { x: val }, `geom-x:${node.id}`)
            }
          />
          <ScrubNumberField
            label="Y"
            value={Math.round(node.y)}
            disabled={isRootFrame || !!node.locked}
            onChange={(val) =>
              patchNode("Ajustar Y", { y: val }, `geom-y:${node.id}`)
            }
          />
          <ScrubNumberField
            label="W"
            value={Math.round(node.width)}
            min={4}
            disabled={!!node.locked}
            onChange={(val) =>
              patchNode("Ajustar largura", { width: Math.max(4, val) }, `geom-w:${node.id}`)
            }
          />
          <ScrubNumberField
            label="H"
            value={Math.round(node.height)}
            min={2}
            disabled={!!node.locked}
            onChange={(val) =>
              patchNode("Ajustar altura", { height: Math.max(2, val) }, `geom-h:${node.id}`)
            }
          />
          <ScrubNumberField
            label="R"
            value={Math.round(node.cornerRadius)}
            min={0}
            max={999}
            disabled={!!node.locked}
            onChange={(val) =>
              patchNode("Ajustar corner radius", { cornerRadius: Math.max(0, val) }, `geom-r:${node.id}`)
            }
          />
          <ScrubNumberField
            label="Op%"
            value={Math.round(node.opacity * 100)}
            min={0}
            max={100}
            disabled={!!node.locked}
            onChange={(val) =>
              patchNode(
                "Ajustar opacidade",
                { opacity: Math.min(100, Math.max(0, val)) / 100 },
                `geom-op:${node.id}`
              )
            }
          />
          <ScrubNumberField
            label="Rot°"
            value={Math.round(node.rotation ?? 0)}
            min={-360}
            max={360}
            disabled={isRootFrame || !!node.locked}
            onChange={(val) =>
              patchNode("Rotacionar camada", { rotation: val }, `geom-rot:${node.id}`)
            }
          />
          <select
            aria-label="Blend Mode"
            value={node.blendMode ?? "NORMAL"}
            onChange={(e) => patchNode("Alterar Blend Mode", { blendMode: e.target.value })}
            className="h-7 rounded-md border border-line bg-workspace px-1.5 font-mono text-[10px] text-body"
          >
            {["NORMAL", "MULTIPLY", "SCREEN", "OVERLAY", "DARKEN", "LIGHTEN", "DIFFERENCE"].map(
              (bm) => (
                <option key={bm} value={bm}>
                  {bm}
                </option>
              )
            )}
          </select>
        </div>
      </section>

      {/* 2B. Component Sets, Variants & Live Variable Modes (M6) */}
      <section className="space-y-2.5 p-3.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <Component className="h-3.5 w-3.5 text-component" />
            <h3 className="text-[11px] font-semibold text-body">
              Componentes, Variantes &amp; Modes
            </h3>
          </div>
          {activeDesignSystem?.spec === "shadcn-registry" && onOpenShadcnTheme && (
            <button
              type="button"
              onClick={onOpenShadcnTheme}
              className="rounded-md border border-accent/45 bg-selected px-2 py-0.5 text-[10px] font-medium text-accent hover:bg-accent/15"
            >
              Tema shadcn
            </button>
          )}
        </div>

        {/* Live Multi-Collection Variable Modes on Frames/Pages */}
        {(node.nodeType === "FRAME" || node.nodeType === "CANVAS" || node.isComponentSet) &&
          (variableCollections.length > 0 && onApplyCollectionMode ? (
            <div className="space-y-1.5">
              {variableCollections.map((col) => (
                <div
                  key={col.id}
                  className="flex items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-2 py-1.5"
                >
                  <span className="flex items-center gap-1 text-[10px] text-muted">
                    <SunMoon className="h-3 w-3 text-warning" />
                    {col.name}
                  </span>
                  <select
                    aria-label={`Inspetor modo ${col.name}`}
                    value={resolveActiveCollectionModeId(node, col)}
                    onChange={(e) =>
                      onApplyCollectionMode(node.id, col.id, e.target.value)
                    }
                    className="rounded border border-line bg-panel px-1.5 py-0.5 text-[10px] text-ink"
                  >
                    {col.modes.map((m) => (
                      <option key={m.modeId} value={m.modeId}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                </div>
              ))}
            </div>
          ) : (
            availableModes.length > 0 && (
              <div className="flex items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-2 py-1.5">
                <span className="flex items-center gap-1 text-[10px] text-muted">
                  <SunMoon className="h-3 w-3 text-warning" />
                  Mode
                </span>
                <select
                  aria-label="Variable Mode ativo"
                  value={node.activeModeId ?? "dark"}
                  onChange={(e) => onApplyVariableMode(node.id, e.target.value)}
                  className="rounded border border-line bg-panel px-1.5 py-0.5 text-[10px] text-ink"
                >
                  {availableModes.map((m) => (
                    <option key={m.modeId} value={m.modeId}>
                      {m.name}
                    </option>
                  ))}
                </select>
              </div>
            )
          ))}

        {/* Promote Frame/Node into Master Component or Component Set */}
        {!isRootFrame &&
          !node.isComponentSet &&
          node.nodeType !== "SYMBOL" &&
          node.nodeType !== "INSTANCE" && (
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={() =>
                  void onDispatchOps("Criar Master Component", [
                    { op: "create_component", nodeId: node.id, name: node.name },
                  ])
                }
                className="flex flex-1 items-center justify-center gap-1 rounded-md border border-component/30 bg-component/8 px-2 py-1 text-[10px] font-medium text-component hover:bg-component/15"
              >
                <Component className="h-3 w-3" /> Componente
              </button>
              <button
                type="button"
                onClick={() =>
                  void onDispatchOps("Criar Component Set (Variantes)", [
                    { op: "create_component_set", nodeId: node.id, name: node.name },
                  ])
                }
                className="flex flex-1 items-center justify-center gap-1 rounded-md border border-accent/45 bg-selected px-2 py-1 text-[10px] font-medium text-accent hover:bg-accent/15"
              >
                <Plus className="h-3 w-3" /> Set Variantes
              </button>
            </div>
          )}

        {/* Component Set Controls: Add Variants & Instantiate */}
        {node.isComponentSet && (
          <div className="space-y-2 rounded-lg border border-component/30 bg-component/8 p-2">
            <div className="flex items-center justify-between text-[10px] text-component">
              <span className="font-semibold">
                Component Set ({node.children.length} variantes)
              </span>
              <button
                type="button"
                onClick={() => onInstantiateComponent(node.docId, node.id)}
                className="rounded bg-action px-1.5 py-0.5 text-[9px] font-semibold text-white hover:bg-action-hover"
              >
                + Instanciar
              </button>
            </div>
            <div className="flex items-center gap-1">
              <input
                type="text"
                value={newVariantLabel}
                onChange={(e) => setNewVariantLabel(e.target.value)}
                placeholder="variant (ex: Danger)"
                className="min-w-0 flex-1 rounded border border-line bg-workspace px-1.5 py-1 text-[10px] text-ink"
              />
              <select
                value={newVariantSize}
                onChange={(e) => setNewVariantSize(e.target.value)}
                className="rounded border border-line bg-workspace px-1 py-1 text-[10px] text-body"
              >
                <option value="sm">sm</option>
                <option value="md">md</option>
                <option value="lg">lg</option>
              </select>
              <button
                type="button"
                onClick={() =>
                  void onDispatchOps("Adicionar variante ao Component Set", [
                    {
                      op: "add_variant_to_set",
                      setId: node.id,
                      variantProps: {
                        variant: newVariantLabel.trim() || "Custom",
                        size: newVariantSize,
                      },
                    },
                  ])
                }
                className="rounded bg-action px-2 py-1 text-[10px] font-semibold text-white hover:bg-action-hover"
              >
                + Var
              </button>
            </div>
          </div>
        )}

        {/* Master SYMBOL quick instantiate */}
        {node.nodeType === "SYMBOL" && (
          <button
            type="button"
            onClick={() => onInstantiateComponent(node.docId, node.id)}
            className="flex w-full items-center justify-center gap-1.5 rounded-md border border-component/30 bg-component/8 px-2.5 py-1.5 text-[10px] font-semibold text-component hover:bg-component/15"
          >
            <Plus className="h-3 w-3" /> Criar Instância deste Master no Canvas
          </button>
        )}

        {/* INSTANCE Variant + Native Component Properties Switcher + Detach */}
        {node.nodeType === "INSTANCE" && (
          <InstancePropsEditor
            node={node}
            componentSets={componentSets}
            documents={documents}
            onSwitchVariant={onSwitchVariant}
            onSetInstanceProperty={(nid, prop, val) =>
              onSetInstanceProperty?.(nid, prop, val)
            }
            onCreateComponentSet={() =>
              void onDispatchOps("Criar Component Set com Variantes", [
                { op: "create_component_set", nodeId: node.id, name: node.name },
              ])
            }
            onDetachInstance={() =>
              void onDispatchOps("Desvincular instância", [
                { op: "detach_instance", nodeId: node.id },
              ])
            }
          />
        )}
      </section>

      {/* 3. Auto Layout (Taffy Rust Engine) */}
      <section className="space-y-2.5 p-3.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <LayoutGrid className="h-3.5 w-3.5 text-accent" />
            <h3 className="text-[11px] font-semibold text-body">Auto Layout</h3>
            {node.autoLayout && (
              <span className="rounded bg-selected px-1 py-px font-mono text-[9px] text-accent">
                taffy
              </span>
            )}
          </div>
          {node.autoLayout ? (
            <button
              type="button"
              onClick={() =>
                void onDispatchOps("Remover Auto Layout", [
                  { op: "toggle_auto_layout", nodeId: node.id, enabled: false },
                ])
              }
              title="Remover Auto Layout"
              className="rounded p-1 text-muted hover:bg-surface hover:text-danger"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          ) : (
            <button
              type="button"
              onClick={() =>
                void onDispatchOps("Ativar Auto Layout", [
                  { op: "toggle_auto_layout", nodeId: node.id, enabled: true },
                ])
              }
              className="flex items-center gap-1 rounded-md border border-accent/40 bg-selected px-2 py-0.5 text-[10px] font-medium text-accent hover:bg-accent/15"
            >
              <Plus className="h-3 w-3" /> Ativar (⇧A)
            </button>
          )}
        </div>

        {node.autoLayout && (
          <div className="space-y-2.5">
            {/* Direction & Wrap */}
            <div className="flex items-center gap-1.5">
              <div className="flex flex-1 rounded-md border border-line bg-workspace p-0.5">
                <button
                  type="button"
                  onClick={() => updateAutoLayout({ mode: "HORIZONTAL" }, "Auto Layout Horizontal")}
                  className={`flex flex-1 items-center justify-center gap-1 rounded py-1 text-[10px] font-medium ${
                    node.autoLayout.mode === "HORIZONTAL"
                      ? "bg-action text-white"
                      : "text-muted hover:text-body"
                  }`}
                >
                  <ArrowRight className="h-3 w-3" /> Row
                </button>
                <button
                  type="button"
                  onClick={() => updateAutoLayout({ mode: "VERTICAL" }, "Auto Layout Vertical")}
                  className={`flex flex-1 items-center justify-center gap-1 rounded py-1 text-[10px] font-medium ${
                    node.autoLayout.mode === "VERTICAL"
                      ? "bg-action text-white"
                      : "text-muted hover:text-body"
                  }`}
                >
                  <ArrowDown className="h-3 w-3" /> Col
                </button>
                <button type="button"
                  onClick={() => patchNode("Organizar em grade", {
                    autoLayout: { ...node.autoLayout!, mode: "GRID", wrap: false, primarySizing: "FIXED", counterSizing: "FIXED" },
                    grid: initialGrid(node),
                  })}
                  aria-pressed={node.autoLayout.mode === "GRID"}
                  className="flex-1 rounded py-1 text-[10px] font-medium text-muted hover:text-body aria-pressed:bg-action aria-pressed:text-white"
                >Grid</button>
              </div>
              {node.autoLayout.mode !== "GRID" && <button
                type="button"
                onClick={() => updateAutoLayout({ wrap: !node.autoLayout!.wrap })}
                className={`rounded-md border px-2 py-1 text-[10px] font-medium ${
                  node.autoLayout.wrap
                    ? "border-accent bg-selected text-accent"
                    : "border-line bg-workspace text-muted hover:text-body"
                }`}
              >
                Wrap
              </button>}
            </div>

            {node.autoLayout.mode === "GRID" ? (
              <GridEditor node={node} update={(grid) => patchNode("Editar grade", { grid })} />
            ) : <div className="flex items-start gap-2.5">
              <AutoLayoutAlignMatrix
                autoLayout={node.autoLayout}
                onSelect={(primaryAlign, counterAlign) =>
                  updateAutoLayout({ primaryAlign, counterAlign }, "Alinhamento Auto Layout")
                }
              />
              <div className="flex-1 space-y-1.5">
                <ScrubNumberField
                  label="Gap"
                  value={Math.round(node.autoLayout.spacing)}
                  min={0}
                  onChange={(val) => updateAutoLayout({ spacing: Math.max(0, val) }, "Ajustar gap")}
                />
                <button
                  type="button"
                  onClick={() =>
                    updateAutoLayout(
                      {
                        primaryAlign:
                          node.autoLayout!.primaryAlign === "SPACE_BETWEEN"
                            ? "MIN"
                            : "SPACE_BETWEEN",
                      },
                      "Alternar Space Between"
                    )
                  }
                  className={`w-full rounded-md border px-2 py-1 text-[10px] font-medium ${
                    node.autoLayout.primaryAlign === "SPACE_BETWEEN"
                      ? "border-accent bg-selected text-accent"
                      : "border-line bg-workspace text-muted hover:text-body"
                  }`}
                >
                  Space Between
                </button>
              </div>
            </div>}

            {/* Padding */}
            <div className="grid grid-cols-4 gap-1">
              <ScrubNumberField
                label="T"
                value={Math.round(node.autoLayout.paddingTop)}
                min={0}
                onChange={(val) => updateAutoLayout({ paddingTop: Math.max(0, val) })}
              />
              <ScrubNumberField
                label="R"
                value={Math.round(node.autoLayout.paddingRight)}
                min={0}
                onChange={(val) => updateAutoLayout({ paddingRight: Math.max(0, val) })}
              />
              <ScrubNumberField
                label="B"
                value={Math.round(node.autoLayout.paddingBottom)}
                min={0}
                onChange={(val) => updateAutoLayout({ paddingBottom: Math.max(0, val) })}
              />
              <ScrubNumberField
                label="L"
                value={Math.round(node.autoLayout.paddingLeft)}
                min={0}
                onChange={(val) => updateAutoLayout({ paddingLeft: Math.max(0, val) })}
              />
            </div>

            {/* Sizing Modes */}
            <div className="grid grid-cols-2 gap-1.5">
              <div>
                <div className="mb-1 text-[10px] text-muted">Eixo Principal</div>
                <select
                  value={node.autoLayout.primarySizing}
                  onChange={(e) => updateAutoLayout({ primarySizing: e.target.value })}
                  className="w-full rounded-md border border-line bg-workspace px-2 py-1 text-[11px] text-body"
                >
                  <option value="FIXED">Fixed</option>
                  <option value="AUTO">Hug</option>
                  <option value="FILL">Fill</option>
                </select>
              </div>
              <div>
                <div className="mb-1 text-[10px] text-muted">Eixo Secundário</div>
                <select
                  value={node.autoLayout.counterSizing}
                  onChange={(e) => updateAutoLayout({ counterSizing: e.target.value })}
                  className="w-full rounded-md border border-line bg-workspace px-2 py-1 text-[11px] text-body"
                >
                  <option value="FIXED">Fixed</option>
                  <option value="AUTO">Hug</option>
                  <option value="FILL">Fill</option>
                </select>
              </div>
            </div>
          </div>
        )}
      </section>

      {/* 4. Fill & Design System Token Binding */}
      <section className="space-y-2.5 p-3.5">
        <div className="flex items-center justify-between">
          <h3 className="text-[11px] font-semibold text-body">
            {node.nodeType === "TEXT" ? "Cor do Texto" : "Fill & Tokens do DS"}
          </h3>
          {!node.locked && node.nodeType !== "TEXT" && node.nodeType !== "LINE" && (
            <ImagePicker label={primaryFill?.paintType === "IMAGE" ? "Trocar imagem" : "Usar imagem"}
              nodeId={node.id} onImport={onImportImages} />
          )}
          {!primaryFill && (
            <button
              type="button"
              onClick={() =>
                patchNode("Adicionar preenchimento", {
                  fills: [
                    {
                      paintType: "SOLID",
                      visible: true,
                      opacity: 1,
                      color: hexToRgba(activeDesignSystem?.brandColor ?? "#6366F1"),
                      imageHash: null,
                      boundVariable: null,
                    },
                  ],
                })
              }
              className="flex items-center gap-1 text-[10px] text-accent hover:underline"
            >
              <Plus className="h-3 w-3" /> Fill
            </button>
          )}
        </div>

        {primaryFill && (
          <div className="flex items-center gap-2 rounded-lg border border-line bg-workspace p-1.5">
            {primaryFill.paintType === "IMAGE" ? (
              <select
                className="min-w-0 flex-1 rounded border border-line bg-panel p-1 text-xs text-ink"
                aria-label="Ajuste da imagem"
                value={primaryFill.imageScaleMode ?? "FILL"}
                onChange={(e) => patchNode("Ajustar imagem", {
                  fills: [{ ...primaryFill, imageScaleMode: e.target.value }, ...node.fills.slice(1)],
                })}
              >
                <option value="FILL">Preencher</option>
                <option value="FIT">Ajustar</option>
                {primaryFill.imageScaleMode && !["FILL", "FIT"].includes(primaryFill.imageScaleMode) &&
                  <option value={primaryFill.imageScaleMode}>{primaryFill.imageScaleMode}</option>}
              </select>
            ) : (
              <>
                <input
                  type="color"
                  aria-label="Cor de preenchimento"
                  value={primaryFillHex.slice(0, 7)}
                  onChange={(e) => {
                    const next = [...node.fills];
                    next[0] = {
                      ...next[0],
                      visible: true,
                      color: hexToRgba(e.target.value, next[0].color?.a ?? 1),
                      boundVariable: null,
                    };
                    patchNode("Alterar cor", { fills: next }, `fill:${node.id}`);
                  }}
                  className="h-6 w-7 cursor-pointer rounded border border-edge bg-transparent p-0"
                />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-mono text-[11px] text-body">
                    {primaryFill.boundVariable ? (
                      <span className="inline-flex items-center gap-1 text-success">
                        <Link2 className="h-3 w-3" />
                        {primaryFill.boundVariable}
                      </span>
                    ) : (
                      primaryFillHex
                    )}
                  </div>
                </div>
              </>
            )}
            <button
              type="button"
              onClick={() => patchNode("Remover preenchimento", { fills: node.fills.slice(1) })}
              title="Remover Fill"
              className="rounded p-1 text-muted hover:text-danger"
            >
              <X className="h-3 w-3" />
            </button>
          </div>
        )}

        {/* Quick DS Token Swatch Binder */}
        {primaryFill?.paintType !== "IMAGE" && colorTokens.length > 0 && (
          <div>
            <div className="mb-1.5 flex items-center justify-between text-[10px] text-muted">
              <span>Vincular Token ({activeDesignSystem?.name ?? "DS"})</span>
              <span className="font-mono text-[9px] text-muted">{colorTokens.length}</span>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {colorTokens.slice(0, 14).map((tk) => {
                const active = primaryFill?.boundVariable === tk.name;
                return (
                  <button
                    key={tk.id}
                    type="button"
                    title={`${tk.name} (${tk.value})`}
                    onClick={() =>
                      void onDispatchOps(`Vincular token ${tk.name}`, [
                        {
                          op: "bind_fill_token",
                          nodeId: node.id,
                          tokenName: tk.name,
                          color: hexToRgba(tk.value),
                        },
                      ])
                    }
                    className={`flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[10px] transition-colors ${
                      active
                        ? "border-success bg-success/8 text-success"
                        : "border-line bg-workspace text-body hover:border-edge"
                    }`}
                  >
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-sm border border-edge"
                      style={{ backgroundColor: tk.value }}
                    />
                    <span className="max-w-20 truncate font-mono text-[9px]">
                      {tk.name.split("/").slice(-1)[0]}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        )}
      </section>

      {/* 5. Stroke */}
      <section className="space-y-2 p-3.5">
        <div className="flex items-center justify-between">
          <h3 className="text-[11px] font-semibold text-body">Borda / Stroke</h3>
          {!primaryStroke && (
            <button
              type="button"
              onClick={() =>
                patchNode("Adicionar borda", {
                  strokes: [
                    {
                      paintType: "SOLID",
                      visible: true,
                      opacity: 1,
                      color: hexToRgba("#334155"),
                      imageHash: null,
                      boundVariable: null,
                    },
                  ],
                  strokeWeight: 1,
                })
              }
              className="flex items-center gap-1 text-[10px] text-accent hover:underline"
            >
              <Plus className="h-3 w-3" /> Stroke
            </button>
          )}
        </div>

        {primaryStroke && (
          <div className="flex items-center gap-2">
            <div className="flex flex-1 items-center gap-1.5 rounded-lg border border-line bg-workspace p-1">
              <input
                type="color"
                aria-label="Cor da borda"
                value={primaryStrokeHex.slice(0, 7)}
                onChange={(e) => {
                  const next = [...node.strokes];
                  next[0] = { ...next[0], visible: true, color: hexToRgba(e.target.value) };
                  patchNode("Alterar borda", { strokes: next }, `stroke:${node.id}`);
                }}
                className="h-5 w-6 cursor-pointer rounded border border-edge bg-transparent p-0"
              />
              <span className="font-mono text-[10px] text-body">{primaryStrokeHex}</span>
            </div>
            <div className="w-20">
              <ScrubNumberField
                label="px"
                value={Math.round(node.strokeWeight)}
                min={0}
                max={32}
                onChange={(val) =>
                  patchNode("Espessura da borda", { strokeWeight: Math.max(0, val) }, `sw:${node.id}`)
                }
              />
            </div>
            <button
              type="button"
              onClick={() => patchNode("Remover borda", { strokes: [], strokeWeight: 0 })}
              title="Remover borda"
              className="rounded p-1 text-muted hover:text-danger"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}
      </section>

      {/* 6. Typography Editor (TEXT nodes) */}
      {node.nodeType === "TEXT" && node.text && (
        <section className="space-y-2.5 p-3.5">
          <h3 className="text-[11px] font-semibold text-body">Tipografia</h3>
          <textarea
            rows={2}
            aria-label="Conteúdo do texto"
            value={textDraft}
            onChange={(e) => {
              setTextDraft(e.target.value);
              patchNode("Editar texto", { text: { characters: e.target.value } }, `txt:${node.id}`);
            }}
            className="w-full rounded-md border border-line bg-workspace px-2 py-1.5 text-xs text-ink focus:border-accent focus:outline-none"
          />

          {node.text.sharedStyle && (
            <p className="truncate text-[10px] text-muted" title="Mudar a fonte, o tamanho ou os espaços desvincula o texto do estilo.">
              Estilo: {node.text.sharedStyle.name ?? "de outro arquivo"}
            </p>
          )}
          <div className="grid grid-cols-2 gap-1.5">
            <select
              aria-label="Família tipográfica"
              value={node.text.fontFamily}
              onChange={(e) => patchNode("Alterar fonte", { text: { fontFamily: e.target.value } })}
              className="rounded-md border border-line bg-workspace px-2 py-1 text-[11px] text-body"
            >
              {[...new Set([node.text.fontFamily, "Inter", "SF Pro Display", "Roboto", "Plus Jakarta Sans", "JetBrains Mono", "System UI"])].map(
                (f) => (
                  <option key={f} value={f}>
                    {f}
                  </option>
                )
              )}
            </select>
            <select
              aria-label="Peso da fonte"
              value={node.text.fontWeight}
              onChange={(e) => {
                const fw = Number(e.target.value);
                const styleMap: Record<number, string> = {
                  400: "Regular",
                  500: "Medium",
                  600: "SemiBold",
                  700: "Bold",
                };
                patchNode("Alterar peso da fonte", {
                  text: { fontWeight: fw, fontStyle: styleMap[fw] ?? "Regular" },
                });
              }}
              className="rounded-md border border-line bg-workspace px-2 py-1 text-[11px] text-body"
            >
              <option value={400}>Regular (400)</option>
              <option value={500}>Medium (500)</option>
              <option value={600}>SemiBold (600)</option>
              <option value={700}>Bold (700)</option>
            </select>
          </div>

          {fontMissing && (
            <p className="text-[10px] leading-relaxed text-warning">
              {node.text.fontFamily} não está neste computador. O Canvas usa {replacementOf(node.text.fontFamily, [node.text])}.
            </p>
          )}

          <div className="grid grid-cols-3 gap-1.5">
            <ScrubNumberField
              label="Sz"
              value={Math.round(node.text.fontSize)}
              min={8}
              max={128}
              onChange={(val) =>
                patchNode("Tamanho da fonte", { text: { fontSize: Math.max(8, val) } }, `fs:${node.id}`)
              }
            />
            <ScrubNumberField
              label="LH"
              value={Math.round(node.text.lineHeight ?? node.text.fontSize * 1.35)}
              min={10}
              max={200}
              onChange={(val) =>
                patchNode("Altura de linha", { text: { lineHeight: Math.max(10, val) } }, `lh:${node.id}`)
              }
            />
            <div className="flex rounded-md border border-line bg-workspace p-0.5">
              {(
                [
                  ["LEFT", AlignLeft],
                  ["CENTER", AlignCenter],
                  ["RIGHT", AlignRight],
                ] as const
              ).map(([align, Icon]) => (
                <button
                  key={align}
                  type="button"
                  onClick={() => patchNode("Alinhamento de texto", { text: { textAlign: align } })}
                  className={`flex flex-1 items-center justify-center rounded ${
                    node.text?.textAlign === align
                      ? "bg-action text-white"
                      : "text-muted hover:text-ink"
                  }`}
                >
                  <Icon className="h-3 w-3" />
                </button>
              ))}
            </div>
          </div>
        </section>
      )}

      {/* 7. Quick Export Layer (PNG @2x / SVG / PDF) */}
      <section className="space-y-2 p-3.5">
        <div className="flex items-center gap-1.5">
          <Download className="h-3.5 w-3.5 text-accent" />
          <h3 className="text-[11px] font-semibold text-body">Exportar Camada</h3>
        </div>
        <div className="grid grid-cols-3 gap-1.5">
          <button
            type="button"
            onClick={() => onExportAsset(node, "png", 2)}
            className="rounded-md border border-line bg-workspace py-1.5 font-mono text-[10px] font-semibold text-body hover:border-accent/60 hover:text-ink"
          >
            PNG @2x
          </button>
          <button
            type="button"
            onClick={() => onExportAsset(node, "svg", 1)}
            className="rounded-md border border-line bg-workspace py-1.5 font-mono text-[10px] font-semibold text-body hover:border-accent/60 hover:text-ink"
          >
            SVG
          </button>
          <button
            type="button"
            onClick={() => onExportAsset(node, "pdf", 2)}
            className="rounded-md border border-line bg-workspace py-1.5 font-mono text-[10px] font-semibold text-body hover:border-accent/60 hover:text-ink"
          >
            PDF
          </button>
        </div>
      </section>
    </div>
  );
}

/** Figma-style numeric field: type directly OR drag horizontally on the label to scrub values. */
function ScrubNumberField({
  label,
  value,
  min,
  max,
  disabled,
  onChange,
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  disabled?: boolean;
  onChange: (next: number) => void;
}) {
  const [text, setText] = useState(String(value));

  useEffect(() => {
    setText(String(value));
  }, [value]);

  const clamp = (n: number) => {
    let out = Math.round(n);
    if (min !== undefined) out = Math.max(min, out);
    if (max !== undefined) out = Math.min(max, out);
    return out;
  };

  const startScrub = (e: React.PointerEvent<HTMLSpanElement>) => {
    if (disabled) return;
    e.preventDefault();
    const startX = e.clientX;
    const startVal = value;
    const onMove = (ev: PointerEvent) => {
      const step = ev.shiftKey ? 5 : 1;
      const delta = Math.round((ev.clientX - startX) / 2) * step;
      onChange(clamp(startVal + delta));
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  return (
    <div
      className={`flex h-7 items-center gap-1 rounded-md border border-line bg-workspace px-1.5 ${
        disabled ? "opacity-50" : "focus-within:border-accent"
      }`}
    >
      <span
        onPointerDown={startScrub}
        title="Arraste para ajustar valor"
        className={`select-none font-mono text-[10px] text-muted ${
          disabled ? "" : "cursor-ew-resize hover:text-body"
        }`}
      >
        {label}
      </span>
      <input
        type="number"
        disabled={disabled}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          const parsed = Number(e.target.value);
          if (!Number.isNaN(parsed)) onChange(clamp(parsed));
        }}
        className="w-full min-w-0 bg-transparent text-right font-mono text-[11px] text-ink outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
      />
    </div>
  );
}

function AutoLayoutAlignMatrix({
  autoLayout,
  onSelect,
}: {
  autoLayout: AutoLayout;
  onSelect: (primary: string, counter: string) => void;
}) {
  const isVert = autoLayout.mode === "VERTICAL";
  const alignKeys = ["MIN", "CENTER", "MAX"] as const;

  return (
    <div
      aria-label="Grade de alinhamento Auto Layout 3x3"
      className="grid h-16 w-16 shrink-0 grid-cols-3 grid-rows-3 gap-1 rounded-lg border border-line bg-workspace p-1.5"
    >
      {alignKeys.map((rowKey) =>
        alignKeys.map((colKey) => {
          const primary = isVert ? rowKey : colKey;
          const counter = isVert ? colKey : rowKey;
          const active =
            autoLayout.primaryAlign === primary && autoLayout.counterAlign === counter;
          return (
            <button
              key={`${rowKey}-${colKey}`}
              type="button"
              onClick={() => onSelect(primary, counter)}
              title={`Alinhar: ${primary} / ${counter}`}
              className="flex items-center justify-center rounded-sm hover:bg-surface"
            >
              <span
                className={`rounded-full transition-all ${
                  active ? "h-2 w-2 bg-accent" : "h-1 w-1 bg-edge"
                }`}
              />
            </button>
          );
        })
      )}
    </div>
  );
}
