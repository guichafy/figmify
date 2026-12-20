import { useEffect, useId, useRef, useState } from "react";
import { ClipboardPaste, X } from "lucide-react";

interface ClipboardDialogProps {
  open: boolean;
  onClose: () => void;
  onImport: (payload: string, name?: string) => Promise<void>;
}

export function ClipboardDialog({
  open,
  onClose,
  onImport,
}: ClipboardDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [name, setName] = useState("");
  const [payload, setPayload] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setError(null);
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const handleClose = () => {
      dialog.returnValue = "";
      onClose();
    };
    dialog.addEventListener("close", handleClose);
    return () => dialog.removeEventListener("close", handleClose);
  }, [onClose]);

  const handlePaste = (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const html = e.clipboardData.getData("text/html");
    if (html && html.includes("<!--(figma)")) {
      e.preventDefault();
      setPayload(html);
      setError(null);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!payload.trim()) return;
    setError(null);
    try {
      await onImport(payload, name.trim() || undefined);
      setPayload("");
      setName("");
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      className="ff-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex items-center justify-between border-b border-[var(--ff-border)] px-5 py-4">
        <div className="flex items-center gap-2">
          <ClipboardPaste className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          <h1 id={titleId} className="text-sm font-semibold text-slate-100">
            Importar do Clipboard do Figma (Kiwi Offline)
          </h1>
        </div>
        <button
          type="button"
          aria-label="Fechar importação de clipboard"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-slate-800 hover:text-white"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-3.5 p-5 text-xs">
        <p className="text-slate-400">
          Selecione qualquer frame na Figma, pressione <code>Cmd+C</code> (ou <code>Ctrl+C</code>) e cole no campo abaixo. O FigForge extrai o payload binário <code>&lt;!--(figma)...(/figma)--&gt;</code> diretamente sem precisar de API ou token da Figma.
        </p>

        <div>
          <label htmlFor="clip-name" className="block font-medium text-slate-300">
            Nome do snapshot (opcional)
          </label>
          <input
            id="clip-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="ex: Checkout Modal"
            className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 text-xs text-slate-100"
          />
        </div>

        <div>
          <label htmlFor="clip-payload" className="block font-medium text-slate-300">
            Payload do Clipboard Figma (cole aqui com Cmd+V)
          </label>
          <textarea
            id="clip-payload"
            autoFocus
            rows={5}
            value={payload}
            onPaste={handlePaste}
            onChange={(e) => setPayload(e.target.value)}
            placeholder="Pressione Cmd+V após copiar um frame no Figma..."
            className="ff-scroll mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] p-2.5 font-mono text-[11px] text-slate-200"
          />
        </div>

        {error && (
          <div
            role="alert"
            className="rounded-lg border border-rose-500/40 bg-rose-500/10 p-2.5 text-rose-200"
          >
            {error}
          </div>
        )}

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={() => dialogRef.current?.close()}
            className="min-h-8 rounded-lg border border-[var(--ff-border)] px-3.5 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
          >
            Cancelar
          </button>
          <button
            type="submit"
            className="min-h-8 rounded-lg bg-emerald-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500"
          >
            Decodificar Kiwi e Importar
          </button>
        </div>
      </form>
    </dialog>
  );
}
