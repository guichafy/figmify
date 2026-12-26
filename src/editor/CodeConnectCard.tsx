import { useMemo } from "react";
import { AlertTriangle, CheckCircle2, Copy, Link2 } from "lucide-react";
import { findCodeConnectEntry, isComponentLike } from "../lib/figmaGeometry";
import { componentImport, mappedProps } from "../lib/componentSnippet";
import { DesignSystemPreview } from "../design-system/DesignSystemPreview";
import type { CodeConnectRegistry, DesignSystemProfile, FigNode } from "../types";

interface Props {
  node: FigNode;
  registry: CodeConnectRegistry;
  profile: DesignSystemProfile | null;
  onCopy: (text: string) => void;
  copied: boolean;
  onCreateMapping: (node: FigNode) => void;
  onOpenMapping: (entryId: string) => void;
}

/** The React component behind the selected layer, or the way to link one. */
export function CodeConnectCard({ node, registry, profile, onCopy, copied, onCreateMapping, onOpenMapping }: Props) {
  const entry = useMemo(() => findCodeConnectEntry(node, registry), [node, registry]);
  const previewProps = useMemo(
    () =>
      entry
        ? mappedProps(
            entry.propMappings,
            node.instanceRef?.overrides,
            node.variantProperties,
            node.instanceRef?.componentPropValues
          )
        : {},
    [entry, node]
  );
  if (!node.instanceRef && !isComponentLike(node)) return null;

  return (
    <section aria-label="Code Connect da camada" className="p-3.5">
      <h3 className="mb-2 text-[11px] font-semibold text-body">Code Connect</h3>
      {entry ? (
        <div className="rounded-xl border border-component/30 bg-component/8 p-2.5">
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-1.5 font-mono text-xs font-semibold text-success">
              <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span className="truncate">&lt;{entry.componentName} /&gt;</span>
            </div>
            <button
              type="button"
              onClick={() => onCopy(componentImport({ ...entry, name: entry.componentName }))}
              className="flex shrink-0 items-center gap-1 rounded bg-panel px-1.5 py-0.5 text-[10px] text-body hover:text-ink"
            >
              <Copy className="h-3 w-3" aria-hidden="true" />
              {copied ? "Copiado" : "Copiar import"}
            </button>
          </div>
          <p className="mt-1 truncate font-mono text-[10px] text-body">{entry.importPath}</p>
          <div className="figmify-canvas-grid mt-2.5 flex items-center justify-center rounded-lg border border-line p-3">
            <DesignSystemPreview componentName={entry.componentName} props={previewProps} profile={profile} compact />
          </div>
          <button
            type="button"
            onClick={() => onOpenMapping(entry.id)}
            className="mt-2 flex items-center gap-1 text-[11px] font-medium text-component hover:text-ink"
          >
            <Link2 className="h-3 w-3" aria-hidden="true" />
            Comparar lado a lado no Code Connect
          </button>
        </div>
      ) : (
        <div className="rounded-xl border border-warning/35 bg-warning/8 p-2.5">
          <div className="flex items-center gap-1.5 text-xs font-medium text-warning">
            <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            Componente sem vínculo com o código
          </div>
          <button
            type="button"
            onClick={() => onCreateMapping(node)}
            className="mt-2 rounded-lg bg-warning/8 px-2.5 py-1 text-[11px] font-semibold text-warning hover:bg-warning/15"
          >
            + Mapear no Code Connect
          </button>
        </div>
      )}
    </section>
  );
}
