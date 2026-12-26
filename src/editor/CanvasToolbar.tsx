import { commands } from "../lib/commands";
import { useState } from "react";
import { Layers, PanelRightClose, PanelRightOpen, ShieldCheck, SwatchBook, Workflow } from "lucide-react";
import type { CanvasPage, DesignIRDocument, DesignSystemProfile } from "../types";
import type { FontUse } from "../lib/fonts";
import type { CheckActions } from "./FrameChecks";
import { FrameAuditDialog } from "./FrameAuditDialog";
import { MissingFontsButton } from "./MissingFontsDialog";

const pages = [
  { id: "canvas", label: commands.canvas.label, icon: Layers },
  { id: "prototype", label: commands.prototype.label, icon: Workflow },
  { id: "tokens", label: commands.tokens.label, icon: SwatchBook },
] as const;

interface CanvasToolbarProps {
  page: CanvasPage;
  onPage: (page: CanvasPage) => void;
  pendingPermission: boolean;
  profile: DesignSystemProfile | null;
  tokenCount: number;
  onOpenDesignSystems: () => void;
  inspectorOpen: boolean;
  onToggleInspector: () => void;
  checks: CheckActions | null;
  frameIr: DesignIRDocument | null;
  onInspectNode: (id: string) => void;
  /** Fonts of the file that this computer does not have. */
  missingFonts: FontUse[];
  onRevealLayer: (id: string) => void;
}

export function CanvasToolbar({
  page, onPage, pendingPermission, profile, tokenCount, onOpenDesignSystems,
  inspectorOpen, onToggleInspector, frameIr, onInspectNode, missingFonts, onRevealLayer, checks,
}: CanvasToolbarProps) {
  const label = page === "prototype" ? "Interações" : "Design";
  const toggle = `${inspectorOpen ? "Recolher" : "Mostrar"} painel de ${label}`;
  const PanelIcon = inspectorOpen ? PanelRightClose : PanelRightOpen;

  return (
    <nav
      aria-label="Ferramentas de Canvas & IR"
      className="@container flex h-11 shrink-0 items-center gap-1 overflow-x-auto border-b border-line bg-panel px-3"
    >
      {pages.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          aria-current={page === id ? "page" : undefined}
          onClick={() => onPage(id)}
          className="flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1.5 text-xs font-medium text-muted hover:bg-hover aria-[current=page]:bg-selected aria-[current=page]:text-accent @min-[850px]:px-3"
        >
          <Icon size={15} aria-hidden="true" />
          {label}
          {id === "tokens" && pendingPermission && page !== "tokens" && (
            <span className="size-1.5 rounded-full bg-warning" title="Permissão pendente em Code" />
          )}
        </button>
      ))}
      <div className="ml-auto flex shrink-0 items-center gap-2">
        {profile && (
          <button
            type="button"
            onClick={onOpenDesignSystems}
            className="hidden max-w-60 min-w-0 items-center gap-2 rounded-md px-3 py-1.5 text-xs text-muted hover:bg-hover @min-[900px]:flex"
            title="Abrir gerenciador de Design Systems"
          >
            <span className="size-2 shrink-0 rounded-full" style={{ background: profile.brandColor }} />
            <span className="truncate">{profile.name} · {tokenCount} tokens</span>
          </button>
        )}
        {page !== "tokens" && (
          <>
            <MissingFontsButton fonts={missingFonts} onInspectNode={onRevealLayer} />
            {frameIr && checks && <AuditButton checks={checks} frameIr={frameIr} onInspectNode={onInspectNode} />}
            <span className="mx-1 h-5 w-px bg-line" aria-hidden="true" />
            <button
              type="button"
              aria-controls="canvas-inspector"
              aria-expanded={inspectorOpen}
              aria-label={toggle}
              title={toggle}
              onClick={onToggleInspector}
              className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-muted hover:bg-hover aria-expanded:bg-surface aria-expanded:text-ink"
            >
              {label}
              <PanelIcon size={16} aria-hidden="true" />
            </button>
          </>
        )}
      </div>
    </nav>
  );
}

function AuditButton({ frameIr, onInspectNode, checks }: Pick<CanvasToolbarProps, "onInspectNode"> & { checks: CheckActions; frameIr: DesignIRDocument }) {
  const [open, setOpen] = useState(false);
  const { coveragePercent } = frameIr.audit;
  return (
    <>
      <button
        type="button"
        aria-haspopup="dialog"
        title="Abrir IR & Audit do frame"
        onClick={() => setOpen(true)}
        className="flex items-center gap-2 rounded-md px-1.5 py-1 text-xs font-medium text-body hover:bg-hover"
      >
        IR &amp; Audit
        <span className={`flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] tabular-nums ${coveragePercent === null
          ? "bg-surface text-muted" : coveragePercent >= 80 ? "bg-success/10 text-success" : "bg-warning/10 text-warning"}`}>
          <ShieldCheck size={13} aria-hidden="true" />
          {coveragePercent === null ? "Sem componentes" : `DS ${coveragePercent.toLocaleString("pt-BR")}%`}
        </span>
      </button>
      {open && <FrameAuditDialog checks={checks} frameIr={frameIr} onInspectNode={onInspectNode} onClose={() => setOpen(false)} />}
    </>
  );
}
