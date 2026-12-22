import { useEffect, useId, useRef, useState } from "react";
import { ClipboardPaste, X } from "lucide-react";
import { clipboardError, figmaSelection } from "../lib/figmaClipboard";
import { api, isTauriRuntime, pickFigFileDialog } from "../lib/tauri";

interface ClipboardDialogProps {
  open: boolean;
  sourcePath: string | null;
  onSourceChange: (path: string | null) => void;
  onClose: () => void;
  onImport: (payload: string, name?: string) => Promise<void>;
}

export function ClipboardDialog({
  open,
  sourcePath,
  onSourceChange,
  onClose,
  onImport,
}: ClipboardDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const pasteId = useRef(0);
  const [importing, setImporting] = useState(false);
  const [name, setName] = useState("");
  const [payload, setPayload] = useState("");
  const hasSelection = payload.includes("<!--(figma)");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setError(null);
      dialog.showModal();
      inputRef.current?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const handleClose = () => {
      pasteId.current++;
      dialog.returnValue = "";
      onClose();
    };
    dialog.addEventListener("close", handleClose);
    return () => dialog.removeEventListener("close", handleClose);
  }, [onClose]);

  const handlePaste = async (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const id = ++pasteId.current;
    const selection = figmaSelection(e.clipboardData);
    const nativePaste = e.isTrusted && isTauriRuntime();
    if (!selection && !nativePaste && !hasSelection) return;
    e.preventDefault();
    const plain = e.clipboardData.getData("text/plain");
    const { selectionStart, selectionEnd } = e.currentTarget;
    setError(null);
    try {
      const data = selection ?? (nativePaste ? await api.readFigmaSelection() : null);
      if (id !== pasteId.current) return;
      const fallback = hasSelection
        ? plain
        : payload.slice(0, selectionStart) + plain + payload.slice(selectionEnd);
      setPayload(data ?? fallback);
    } catch (err) {
      if (id === pasteId.current) setError(String(err));
    }
  };

  const chooseSource = async () => {
    try {
      const path = await pickFigFileDialog("Escolher o .fig de origem das colagens");
      if (path) {
        onSourceChange(path);
        setError(null);
      }
      inputRef.current?.focus();
    } catch (err) {
      setError(String(err));
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (importing || !payload.trim()) return;
    setImporting(true);
    setError(null);
    try {
      await onImport(payload, name.trim() || undefined);
      setPayload("");
      setName("");
      dialogRef.current?.close();
    } catch (err) {
      const message = clipboardError(err);
      setError(message.includes("valid Figma base64")
        ? "Copie uma camada ou um frame no Figma e cole novamente. Se estiver editando um texto, pressione Esc antes de copiar."
        : message);
    } finally {
      setImporting(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      className="figmify-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex items-center justify-between border-b border-line px-5 py-4">
        <div className="flex items-center gap-2">
          <ClipboardPaste className="h-4 w-4 text-success" aria-hidden="true" />
          <h1 id={titleId} className="text-sm font-semibold text-ink">
            Colar do Figma
          </h1>
        </div>
        <button
          type="button"
          aria-label="Fechar importação"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-muted hover:bg-hover hover:text-ink"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-3.5 p-5 text-xs">
        <p className="text-muted">
          Copie um frame no Figma e cole a seleção abaixo. O arquivo será processado neste computador.
        </p>

        <div>
          <label htmlFor="clip-name" className="block font-medium text-body">
            Nome do documento (opcional)
          </label>
          <input
            id="clip-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="ex: Checkout Modal"
            className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 text-xs text-ink"
          />
        </div>

        <div>
          <label htmlFor="clip-payload" className="block font-medium text-body">
            Seleção do Figma
          </label>
          {hasSelection && (
            <button type="button" className="float-right -mt-4 text-accent" onClick={() => {
              pasteId.current++;
              setPayload("");
              setError(null);
              inputRef.current?.focus();
            }}>
              Limpar seleção
            </button>
          )}
          <textarea
            id="clip-payload"
            ref={inputRef}
            rows={3}
            value={hasSelection ? "" : payload}
            onPaste={handlePaste}
            onChange={(e) => {
              pasteId.current++;
              setError(null);
              setPayload(e.target.value);
            }}
            placeholder={hasSelection ? "Seleção pronta. Cole novamente para substituir." : "Cole aqui com ⌘V ou Ctrl+V"}
            className="figmify-scroll mt-1 w-full rounded-lg border border-line bg-workspace p-2.5 font-mono text-[11px] text-body"
          />
        </div>

        <div className="rounded-lg border border-line bg-workspace p-3">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium text-body" title={sourcePath ?? undefined}>
              {sourcePath ? sourcePath.split(/[/\\]/).pop() : "Imagens ausentes"}
            </span>
            <button type="button" className="shrink-0 font-semibold text-accent hover:underline"
              disabled={importing} onClick={chooseSource}>
              {sourcePath ? "Trocar arquivo" : "Usar somente um .fig"}
            </button>
          </div>
          <p className="mt-1.5 leading-relaxed text-muted">
            {sourcePath
              ? "As próximas colagens, inclusive com ⌘V, buscarão imagens ausentes só neste arquivo, sem usar o cache."
              : "As imagens ausentes serão lidas diretamente dos arquivos .fig abertos. Escolha uma origem para limitar a busca a um único arquivo."}
          </p>
          {sourcePath && (
            <button type="button" className="mt-1.5 text-accent hover:underline"
              disabled={importing} onClick={() => { onSourceChange(null); setError(null); }}>
              Voltar à busca automática
            </button>
          )}
        </div>

        {error && (
          <div
            role="alert"
            className="rounded-lg border border-danger/40 bg-danger/8 p-2.5 text-danger"
          >
            {error}
          </div>
        )}

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={() => dialogRef.current?.close()}
            className="min-h-8 rounded-lg border border-line px-3.5 py-1.5 text-xs text-body hover:bg-surface"
          >
            Fechar
          </button>
          <button
            type="submit"
            disabled={importing || !payload.trim()}
            className="min-h-8 rounded-lg bg-action px-4 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50"
          >
            {importing ? "Importando…" : "Importar"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
