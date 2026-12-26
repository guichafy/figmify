import { useId } from "react";
import { CircleAlert, CircleCheck, LoaderCircle } from "lucide-react";
import { queueLabel } from "../lib/designStart";
import type { ScreenQueueController } from "./useScreenQueue";

const action = "shrink-0 rounded-md px-2 py-1 font-medium text-accent hover:bg-hover";

/** Progress of the screens that the agent writes in sequence, above the chat that shows each one. */
export function ScreenQueueBar({ controller }: { controller: ScreenQueueController }) {
  const { queue, wait, stop, resume, close } = controller;
  const label = useId();
  if (!queue) return null;
  const { status, done, screens, problem } = queue;
  const Icon = status === "running" ? LoaderCircle : status === "finished" ? CircleCheck : CircleAlert;
  return (
    <section aria-label="Telas em sequência" className="shrink-0 border-b border-line bg-panel px-3 py-2.5 text-xs text-body">
      <div className="flex items-center gap-2">
        <Icon size={14} aria-hidden="true"
          className={`shrink-0 ${status === "running" ? "text-accent motion-safe:animate-spin" : status === "finished" ? "text-success" : "text-warning"}`} />
        <p id={label} role="status" className="min-w-0 flex-1 truncate font-medium text-ink" title={queueLabel(queue, wait)}>
          {queueLabel(queue, wait)}
        </p>
        {status === "running" && <button type="button" className={action} onClick={stop}>Parar</button>}
        {status === "stopped" && <button type="button" className={action} onClick={resume}>Continuar</button>}
        {status !== "running" && <button type="button" className={action} onClick={close}>Fechar</button>}
      </div>
      <progress aria-labelledby={label} className="screen-queue-progress" max={screens.length} value={done} />
      {status === "stopped" && problem && <p role="alert" className="mt-1.5 wrap-anywhere text-danger">{problem}</p>}
      {status === "finished" && <p className="mt-1.5 text-muted">Confira cada página no Navegador antes de publicar.</p>}
    </section>
  );
}
