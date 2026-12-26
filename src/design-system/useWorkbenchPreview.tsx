import { useEffect, useId, useRef, useState } from "react";
import { LoaderCircle, ShieldAlert } from "lucide-react";
import { api, isTauriRuntime } from "../lib/tauri";
import { plainError } from "../agent/runProject";
import type { WorkbenchPreviewSnapshot } from "../types";

export function useWorkbenchPreview(enabled: boolean, catalogRevision?: number | string) {
  const [livePreview, setLivePreview] = useState<WorkbenchPreviewSnapshot | null>(null);
  const manifestRevision = useRef(catalogRevision);
  const [manifestNonce, setManifestNonce] = useState(0);
  const [liveActionPending, setLiveActionPending] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [confirmError, setConfirmError] = useState<string | null>(null);
  const [logsOpen, setLogsOpen] = useState(false);

  const trustDialogRef = useRef<HTMLDialogElement>(null);
  // The comparison and the component explorer can both be mounted.
  const titleId = useId();
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  useEffect(() => {
    if (!enabled || !isTauriRuntime()) {
      setLivePreview(null);
      setConfirmOpen(false);
      return;
    }
    setErrorMsg(null);
    let active = true;
    let updated = false;
    let unlisten: (() => void) | undefined;

    void api
      .workbenchPreviewState()
      .then((snap) => {
        if (!active) return;
        if (!updated) setLivePreview(snap);
        // The Rust state request writes the running server's manifest before it resolves.
        if (manifestRevision.current !== catalogRevision && snap.status === "running") {
          setManifestNonce((value) => value + 1);
        }
        manifestRevision.current = catalogRevision;
      })
      .catch(() => { if (active && !updated) setErrorMsg("Não foi possível consultar a prévia Vite."); });

    void api
      .listenWorkbenchPreviewUpdates((snap) => {
        if (active) {
          updated = true;
          setLivePreview(snap);
        }
      })
      .then((fn) => {
        if (!active) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      active = false;
      unlisten?.();
    };
  }, [enabled, catalogRevision]);

  useEffect(() => {
    const dialog = trustDialogRef.current;
    if (!dialog) return;
    if (confirmOpen && !dialog.open) {
      dialog.showModal();
    } else if (!confirmOpen && dialog.open) {
      dialog.close();
    }
  }, [confirmOpen]);

  const startLivePreview = async (trust: boolean) => {
    const plan = livePreview?.plan;
    if (!plan || liveActionPending) return;
    setLiveActionPending(true);
    setErrorMsg(null);
    setConfirmError(null);
    try {
      const snap = await api.startWorkbenchPreview(plan.revision, trust);
      setLivePreview(snap);
      setConfirmOpen(false);
      if (snap.status === "error") {
        setLogsOpen(true);
      }
    } catch (err) {
      const message = plainError(err);
      // The refusal may be about a change in the project. Without its current plan, every new
      // attempt would send the previous revision and be refused too.
      const current = await api.workbenchPreviewState().catch(() => null);
      if (current) setLivePreview(current);
      const asksAgain = current?.plan?.repoPath === plan.repoPath && !current.plan.trusted;
      if (confirmOpen || asksAgain) {
        setConfirmError(message);
        setConfirmOpen(true);
      } else {
        setErrorMsg(message);
      }
    } finally {
      setLiveActionPending(false);
    }
  };

  const requestStartLivePreview = () => {
    const plan = livePreview?.plan;
    if (!plan || liveActionPending) return;
    setConfirmError(null);
    if (!plan.trusted) {
      setConfirmOpen(true);
      return;
    }
    void startLivePreview(false);
  };

  const handleStopLivePreview = async () => {
    if (liveActionPending) return;
    setLiveActionPending(true);
    setErrorMsg(null);
    try {
      const snap = await api.stopWorkbenchPreview();
      setLivePreview(snap);
    } catch (err) {
      setErrorMsg(plainError(err));
    } finally {
      setLiveActionPending(false);
    }
  };

  const liveBusy =
    liveActionPending ||
    livePreview?.status === "starting" ||
    livePreview?.status === "stopping";

  const trustDialog = (
    <dialog
      ref={trustDialogRef}
      className="figmify-dialog"
      aria-labelledby={titleId}
      onKeyDown={(event) => event.stopPropagation()}
      onCancel={(event) => {
        event.stopPropagation();
        if (liveActionPending) {
          event.preventDefault();
          return;
        }
        setConfirmOpen(false);
        setConfirmError(null);
      }}
    >
      {livePreview?.plan && (
        <>
          <div className="figmify-scroll space-y-4 overflow-y-auto p-6 text-[13px] leading-relaxed text-body">
            <div>
              <h2
                id={titleId}
                className="text-base font-semibold text-ink"
              >
                Iniciar prévia real com inspetor React ({livePreview.plan.frameworkLabel})
              </h2>
              <p className="mt-1 wrap-anywhere text-muted">
                {livePreview.plan.repoPath}
                {livePreview.plan.projectRootRelative
                  ? ` / ${livePreview.plan.projectRootRelative}`
                  : ""}
              </p>
            </div>

            <p>
              A prévia real executa a aplicação completa (<code>{livePreview.plan.entryHtmlFile}</code>)
              com a configuração do Vite deste repositório em <code>127.0.0.1</code> e adiciona
              um inspetor visual da árvore React. Em <strong>Analisar todos</strong> e <strong>React do projeto</strong>, o Vite também
              executa os componentes isolados com as props mapeadas e os providers configurados.
              Essa montagem pode executar efeitos do projeto. Confirme que você confia neste
              repositório antes da primeira execução.
            </p>

            <div className="space-y-2 rounded-lg bg-surface p-4">
              <div className="text-xs font-medium text-muted">Ambiente</div>
              <pre className="rounded-md border border-line bg-panel p-3 text-xs wrap-anywhere whitespace-pre-wrap">
                <code>{livePreview.plan.displayCommand}</code>
              </pre>
              {livePreview.plan.viteConfigFile && (
                <p className="text-xs text-muted">
                  Configuração detectada:{" "}
                  <code>{livePreview.plan.viteConfigFile}</code>
                </p>
              )}
              <p className="text-xs text-muted">
                Entrada da aplicação: <code>{livePreview.plan.entryHtmlFile}</code>
              </p>
            </div>

            {livePreview.plan.warnings.length > 0 && (
              <div className="space-y-1.5 rounded-lg border border-warning/30 bg-warning/10 p-3 text-xs text-warning">
                {livePreview.plan.warnings.map((warning, idx) => (
                  <p key={idx} className="flex items-start gap-2">
                    <ShieldAlert
                      size={14}
                      className="mt-0.5 shrink-0"
                      aria-hidden="true"
                    />
                    <span>{warning}</span>
                  </p>
                ))}
              </div>
            )}

            {confirmError && (
              <p role="alert" className="text-xs text-danger">
                {confirmError}
              </p>
            )}

            <p className="text-xs text-muted">
              {livePreview.plan.approvalLasts && <>
                O Figmify lembra esta aprovação neste computador enquanto{" "}
                <code>package.json</code> e a configuração do Vite não mudarem.{" "}
              </>}
              Ao trocar de projeto ou fechar o aplicativo, o servidor da prévia é
              encerrado automaticamente.
            </p>
          </div>

          <div className="flex shrink-0 justify-end gap-2 border-t border-line px-6 py-4 text-[13px] font-medium">
            <button
              type="button"
              className="rounded-lg px-4 py-2 hover:bg-hover"
              disabled={liveActionPending}
              onClick={() => {
                setConfirmOpen(false);
                setConfirmError(null);
              }}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="flex items-center gap-2 rounded-lg bg-action px-4 py-2 text-white hover:bg-action-hover"
              disabled={liveActionPending}
              onClick={() => void startLivePreview(true)}
            >
              {liveActionPending && (
                <LoaderCircle
                  className="animate-spin"
                  size={15}
                  aria-hidden="true"
                />
              )}
              {liveActionPending ? "Iniciando…" : "Confiar e iniciar"}
            </button>
          </div>
        </>
      )}
    </dialog>
  );

  return {
    livePreview, liveBusy, requestStartLivePreview, handleStopLivePreview, manifestNonce,
    errorMsg, setErrorMsg, logsOpen, setLogsOpen, trustDialog,
  };
}
