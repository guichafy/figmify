import { useEffect, useRef, useState } from "react";
import { GitBranch, History, LoaderCircle } from "lucide-react";
import { api } from "../lib/tauri";
import type { CodeChange, CodeCheckpoint, ExperimentStatus, WorkspaceSnapshot } from "../types";

function describe(files: CodeChange[]) {
  const labels = { added: "Criado", modified: "Alterado", deleted: "Excluído" };
  return files.map(({ path, kind }) => `${labels[kind]} · ${path}`);
}

function summary(files: CodeChange[]) {
  const lines = describe(files);
  return [...lines.slice(0, 20), ...(lines.length > 20 ? [`E mais ${lines.length - 20} arquivos.`] : [])].join("\n");
}

export function CheckpointCard({ point }: { point: CodeCheckpoint }) {
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState("");
  const [restored, setRestored] = useState(false);
  if (!point.files.length) return <small>Ponto de restauração · sem alterações</small>;

  async function restore() {
    setPending(true);
    setMessage("");
    try {
      const approved = await api.confirmCodeChange(
        "Restaurar ponto anterior",
        "Reverter as alterações deste pedido? Arquivos criados nele serão removidos. Se algum deles mudou depois, a restauração será bloqueada.\n\n" + summary(point.files),
        "Restaurar",
      );
      if (!approved) return;
      await api.restoreCodeCheckpoint(point.id);
      setRestored(true);
      setMessage("Arquivos restaurados.");
      window.dispatchEvent(new Event("figmify:code-restored"));
    } catch (err) { setMessage(String(err)); }
    finally { setPending(false); }
  }

  return (
    <div className="my-2 space-y-1.5 rounded-lg border border-line bg-surface p-2 text-xs">
      <details>
        <summary>{point.files.length === 1 ? "1 arquivo alterado" : `${point.files.length} arquivos alterados`} neste pedido</summary>
        <ul className="figmify-scroll max-h-40 overflow-auto">
          {describe(point.files).map((label) => <li className="break-all py-1" key={label}>{label}</li>)}
        </ul>
      </details>
      <button disabled={pending || restored} onClick={() => void restore()}><History /> Restaurar ponto anterior</button>
      {message && <p role="status" className={restored ? "text-success" : "text-warning"}>{message}</p>}
    </div>
  );
}

export function CodeExperiment({ active, busy, onSwitch }: { active: boolean; busy: boolean; onSwitch: (snap: WorkspaceSnapshot, warning: string | null) => void }) {
  const [status, setStatus] = useState<ExperimentStatus | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  useEffect(() => {
    if (!active) return;
    let current = true;
    void api.codeExperimentStatus(false).then((next) => {
      if (current) setStatus(next);
    }).catch((err) => { if (current) setError(String(err)); });
    return () => { current = false; };
  }, [active]);

  async function change(action: "start" | "apply" | "discard") {
    setPending(true);
    setError("");
    try {
      const review = action === "start" ? status : await api.codeExperimentStatus(true);
      if (!review || !mounted.current) return;
      const failure = review.reviewFailure;
      if (action === "apply" && failure) {
        setError(`Não foi possível revisar as alterações. ${failure.reason} A aplicação foi bloqueada.`);
        return;
      }
      if (action !== "start" && !review.revision && !failure) {
        setError("O worktree mudou. Confira o experimento novamente.");
        return;
      }
      const start = status?.resume ? "Retomar experimento" : "Experimentar em worktree isolado";
      const fromOrigin = action === "discard" && review.resume;
      const labels = { start, apply: "Aplicar no projeto original", discard: failure ? "Descartar sem revisão" : "Descartar worktree" };
      const details = action === "start"
        ? "Uma sessão separada usará uma cópia dos arquivos locais e dos perfis de Design System em um worktree privado. Dependências, arquivos de ambiente, links, arquivos .fig e saídas de compilação ficam de fora. Use Rodar projeto para preparar o servidor nesse ambiente."
        : action === "apply"
          ? "Aplicar os arquivos abaixo na pasta original e excluir o worktree? Alterações posteriores nos mesmos arquivos bloqueiam a operação."
          : failure
            ? `Não foi possível revisar as alterações. ${failure.reason}\n\nExcluir definitivamente o worktree sem revisar? Todas as alterações da cópia serão perdidas. A pasta original será preservada.`
            : "Excluir o worktree e todas as alterações do experimento? A pasta original será preservada.";
      const approved = await api.confirmCodeChange(labels[action],
        [details, !fromOrigin && "A sessão atual e o servidor gerenciado serão encerrados.", summary(review.files)].filter(Boolean).join("\n\n"), labels[action]);
      if (!approved || !mounted.current) return;
      const next = action === "discard" && failure
        ? await api.switchCodeExperiment("discardWithoutReview", failure.discardToken, fromOrigin)
        : await api.switchCodeExperiment(action, review.revision, fromOrigin);
      if (!mounted.current) return;
      if (fromOrigin) {
        setStatus({ ...review, resume: false, files: [], revision: null, reviewFailure: null });
      } else {
        onSwitch(next.workspace, next.warning);
      }
    } catch (err) { if (mounted.current) setError(String(err)); }
    finally { if (mounted.current) setPending(false); }
  }

  if (!active || (!status?.available && !error)) return null;
  return (
    <div className="agent-root shrink-0 flex-col">
      <div className="agent-bar flex-wrap text-xs" aria-label="Experimento de Code">
        {pending ? <LoaderCircle className="animate-spin" /> : <GitBranch />}
        {status?.active ? (
          <>
            <strong className="text-accent">Worktree isolado</strong>
            <button className="ml-auto" disabled={busy || pending} onClick={() => void change("apply")}>Aplicar no projeto original</button>
            <button disabled={busy || pending} onClick={() => void change("discard")}>Descartar worktree</button>
          </>
        ) : status?.available ? (
          <>
            <span>Pontos de restauração ativos</span>
            <button className="ml-auto" disabled={busy || pending} onClick={() => void change("start")}>
              {status.resume ? "Retomar experimento" : "Experimentar em worktree isolado"}
            </button>
            {status.resume && (
              <button disabled={busy || pending} onClick={() => void change("discard")}>Descartar worktree</button>
            )}
          </>
        ) : null}
      </div>
      {error && <p role="alert" className="p-2 text-xs text-warning">{error}</p>}
    </div>
  );
}
