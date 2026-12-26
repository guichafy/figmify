import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUpRight, Check, Component, Copy, Frame, Pipette, ShieldCheck, X } from "lucide-react";
import type { DesignIRDocument, DesignSystemAudit } from "../types";

import { FrameChecks, type CheckActions } from "./FrameChecks";

interface FrameAuditProps {
  checks: CheckActions;
  frameIr: DesignIRDocument;
  onInspectNode: (id: string) => void;
  onClose: () => void;
}

const views = ["Auditoria", "Qualidade", "Markdown", "JSON"] as const;

export function FrameAuditDialog({ frameIr, checks, onInspectNode, onClose }: FrameAuditProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [view, setView] = useState<typeof views[number]>("Auditoria");
  const { audit } = frameIr;
  const text = useMemo(() => view === "JSON" ? JSON.stringify(frameIr.root, null, 2) : frameIr.llmMarkdown,
    [frameIr, view]);

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  function inspect(id: string) {
    dialog.current?.close();
    onInspectNode(id);
  }

  return (
    <dialog
      ref={dialog}
      aria-labelledby="frame-audit-title"
      className="figmify-dialog text-xs"
      style={{ maxWidth: "min(840px, calc(100vw - 32px))", maxHeight: "min(600px, calc(100vh - 48px))" }}
      onClose={onClose}
    >
      <div className="flex shrink-0 items-center gap-3 px-5 pt-5">
        <ShieldCheck className="size-5 shrink-0 text-accent" aria-hidden="true" />
        <h2 id="frame-audit-title" className="shrink-0 text-base font-semibold">IR &amp; Audit</h2>
        <span className="h-4 w-px bg-line" aria-hidden="true" />
        <span className="flex min-w-0 items-center gap-1.5 text-muted">
          <Frame size={14} className="shrink-0" aria-hidden="true" />
          <span className="truncate" title={frameIr.frameName}>{frameIr.frameName}</span>
          <span className="shrink-0">· {audit.totalNodes} {audit.totalNodes === 1 ? "camada" : "camadas"}</span>
        </span>
        <button type="button" aria-label="Fechar" onClick={() => dialog.current?.close()}
          className="ml-auto rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink">
          <X size={16} aria-hidden="true" />
        </button>
      </div>
      <div className="flex h-14 shrink-0 items-center gap-1 border-b border-line px-5">
        {views.map((item) => (
          <button type="button" key={item} aria-pressed={view === item} onClick={() => setView(item)}
            className="rounded-md px-3 py-1.5 font-medium text-muted hover:bg-hover aria-pressed:bg-selected aria-pressed:text-accent">
            {item}
          </button>
        ))}
        {(view === "Markdown" || view === "JSON") && <CopyIr key={view} text={text} />}
      </div>
      {view === "Auditoria" ? (
        <AuditReport audit={audit} inspect={inspect} />
      ) : view === "Qualidade" ? (
        <FrameChecks frameIr={frameIr} {...checks} inspect={inspect} />
      ) : (
        <pre key={view} tabIndex={0} aria-label={`Design IR em ${view}`}
          className="figmify-scroll h-[480px] overflow-auto bg-workspace p-5 font-mono leading-relaxed text-body">{text}</pre>
      )}
    </dialog>
  );
}

function CopyIr({ text }: { text: string }) {
  const [status, setStatus] = useState("");
  useEffect(() => {
    if (!status) return;
    const timer = setTimeout(() => setStatus(""), 2200);
    return () => clearTimeout(timer);
  }, [status]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setStatus("Copiado");
    } catch {
      setStatus("Não foi possível copiar");
    }
  }

  return (
    <button type="button" className="ml-auto flex items-center gap-2 rounded-md border border-line px-3 py-1.5 font-medium text-body hover:bg-hover"
      onClick={copy}>
      {status === "Copiado" ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
      <span aria-live="polite">{status || "Copiar IR"}</span>
    </button>
  );
}

const row = "group flex w-full items-center gap-3 border-b border-line px-5 py-3 text-left text-body last:border-b-0 hover:bg-surface focus-visible:-outline-offset-2";
const arrow = <ArrowUpRight size={15} aria-hidden="true" className="ml-auto shrink-0 text-muted group-hover:text-accent" />;

function AuditReport({ audit, inspect }: { audit: DesignSystemAudit; inspect: (id: string) => void }) {
  const { totalInstances, mappedInstances, coveragePercent, unmappedComponents, driftFindings } = audit;
  return (
    <>
      <section aria-label="Cobertura do Design System" className="shrink-0 space-y-3 border-b border-line bg-workspace px-5 py-4">
        <div className="flex items-center gap-3">
          <span className={`text-xl font-semibold tabular-nums ${coveragePercent === null ? "text-muted" : ""}`}>
            {coveragePercent === null ? "Sem componentes" : `${coveragePercent.toLocaleString("pt-BR")}%`}
          </span>
          <div>
            <h3 className="font-semibold">Cobertura do Code Connect</h3>
            <p className="mt-0.5 text-muted">{totalInstances
              ? `${mappedInstances} de ${totalInstances} instâncias com vínculo`
              : "Este frame não contém instâncias."}
              {!!audit.iconInstances && ` ${audit.iconInstances === 1 ? "Um ícone ou logo não entra" : `${audit.iconInstances} ícones e logos não entram`} na conta.`}</p>
          </div>
          <span className="ml-auto text-muted">Vínculos com tokens <strong className="ml-1 text-ink">{audit.boundTokensCount}</strong></span>
        </div>
        {coveragePercent !== null && <div className="h-1.5 overflow-hidden rounded-full bg-edge" aria-hidden="true">
          <div className={`h-full rounded-full ${coveragePercent >= 80 ? "bg-success" : "bg-warning"}`}
            style={{ width: `${coveragePercent}%` }} />
        </div>}
      </section>
      <div className="grid min-h-0 grid-cols-2 divide-x divide-line">
        <section className="flex min-h-0 flex-col" aria-label="Instâncias sem vínculo">
          <h3 className="flex shrink-0 items-center gap-2 border-b border-line px-5 py-3 font-semibold">
            <Component size={15} className="text-component" aria-hidden="true" />
            Sem Code Connect <span className="ml-auto tabular-nums text-muted">{audit.unmappedInstances}</span>
          </h3>
          <div className="figmify-scroll overflow-y-auto">
            {unmappedComponents.length === 0 && <p className="p-5 text-muted">Nenhuma instância sem vínculo.</p>}
            {unmappedComponents.map((item) => (
              <button type="button" key={item.nodeId} onClick={() => inspect(item.nodeId)} className={row}>
                <span className="min-w-0">
                  <span className="block truncate font-medium">{item.figmaName}</span>
                  <span className="mt-1 block truncate text-[11px] text-muted" title={item.variant ?? undefined}>
                    {item.variant ?? <span className="font-mono">{item.nodeId}</span>}
                  </span>
                </span>
                {arrow}
              </button>
            ))}
          </div>
        </section>
        <section className="flex min-h-0 flex-col" aria-label="Cores sem token">
          <h3 className="flex shrink-0 items-center gap-2 border-b border-line px-5 py-3 font-semibold">
            <Pipette size={15} className="text-accent" aria-hidden="true" />
            Cores sem token <span className="ml-auto tabular-nums text-muted">{audit.hardcodedValuesCount}</span>
          </h3>
          <div className="figmify-scroll overflow-y-auto">
            {driftFindings.length === 0 && <p className="p-5 text-muted">Nenhum desvio de cor encontrado.</p>}
            {driftFindings.map((item, index) => (
              <button type="button" key={`${item.nodeId}-${index}`} onClick={() => inspect(item.nodeId)} className={row}>
                <span className="size-6 shrink-0 rounded-md border border-edge" style={{ backgroundColor: item.rawValue }} />
                <span className="min-w-0">
                  <span className="block truncate font-medium">{item.nodeName}</span>
                  <span className="mt-1 block text-[11px] text-muted">
                    {item.property === "stroke" ? "Contorno" : "Preenchimento"} · {item.rawValue}
                  </span>
                  {item.suggestedToken && <span className="mt-1 block wrap-anywhere text-[11px] text-accent">
                    Sugestão: {item.suggestedToken} {item.suggestedValue}
                  </span>}
                </span>
                {arrow}
              </button>
            ))}
          </div>
        </section>
      </div>
      {(unmappedComponents.length > 0 || driftFindings.length > 0) && (
        <p className="shrink-0 border-t border-line px-5 py-3 text-muted">Selecione um item para abrir a camada no painel de Design.</p>
      )}
    </>
  );
}
