import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { commandMatches, commands, shortcut, type CommandHandlers, type CommandId } from "../lib/commands";

export function CommandPalette({ open, setOpen, handlers }: {
  open: boolean;
  setOpen: (value: boolean) => void;
  handlers: CommandHandlers;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const matches = commandMatches(query).filter((id) => handlers[id]);
  const active = matches[index] ?? matches[0];
  const mod = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl+";

  useEffect(() => {
    const el = dialog.current!;
    if (open) {
      setQuery("");
      setIndex(0);
      el.showModal();
      el.querySelector("input")?.focus();
    } else el.close();
  }, [open]);

  useEffect(() => {
    if (open && active) document.getElementById("command-" + active)?.scrollIntoView({ block: "nearest" });
  }, [open, active]);

  useEffect(() => {
    const handle = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat || event.isComposing || event.altKey || !(event.metaKey || event.ctrlKey)) return;
      const key = (event.shiftKey ? "shift+" : "") + event.key.toLowerCase();
      if (open && key === "k") {
        event.preventDefault();
        setOpen(false);
        return;
      }
      if (open || document.querySelector('dialog[open], [aria-modal="true"]:not(dialog), header button[aria-expanded="true"]')) return;
      if (key === "k") {
        event.preventDefault();
        setOpen(true);
        return;
      }
      if (!/^[1-7]$/.test(key) && event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable=true]")) return;
      const id = key === "y" ? "redo" : commandMatches("").find((item) => shortcut(item) === key);
      const run = id && handlers[id];
      if (run) {
        event.preventDefault();
        run();
      }
    };
    window.addEventListener("keydown", handle, true);
    return () => window.removeEventListener("keydown", handle, true);
  }, [open, handlers, setOpen]);

  function execute(id: CommandId | undefined) {
    const run = id && handlers[id];
    if (!run) return;
    dialog.current?.close();
    setOpen(false);
    run();
  }

  return (
    <dialog ref={dialog} aria-label="Paleta de comandos" className="mx-auto mt-[14vh] w-[min(520px,90vw)] rounded-xl border border-line bg-panel p-0 text-body shadow-popover backdrop:bg-black/40"
      onCancel={() => setOpen(false)} onClick={(event) => { if (event.target === dialog.current) setOpen(false); }}>
      <div className="flex items-center gap-3 border-b border-line px-4 py-3">
        <Search size={16} aria-hidden="true" />
        <input className="flex-1 bg-transparent text-sm text-ink outline-none" placeholder="Buscar comando…"
          role="combobox" aria-label="Buscar comando" aria-expanded={open} aria-controls="command-results"
          aria-activedescendant={active && "command-" + active} value={query}
          onChange={(e) => { setIndex(0); setQuery(e.target.value); }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter") { e.preventDefault(); execute(active); }
            if (matches.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
              e.preventDefault();
              setIndex((index + (e.key === "ArrowUp" ? -1 : 1) + matches.length) % matches.length);
            }
          }} />
        <kbd className="text-[10px] text-muted">Esc</kbd>
      </div>
      <div role="listbox" id="command-results" aria-label="Comandos disponíveis" className="figmify-scroll max-h-[52vh] overflow-auto p-2 text-xs">
        {matches.map((id) => {
          const keys = shortcut(id);
          return <button key={id} type="button" tabIndex={-1} id={"command-" + id} role="option" aria-selected={id === active}
            className="flex w-full items-center gap-3 rounded-md p-2 text-left hover:bg-hover aria-selected:bg-selected aria-selected:text-accent"
            onClick={() => execute(id)}>
            <span className="w-24 text-[11px] text-muted">{commands[id].group}</span>
            <span className="flex-1">{commands[id].label}</span>
            {keys && <kbd>{mod}{keys.toUpperCase()}</kbd>}
          </button>;
        })}
        {!matches.length && <p className="p-3 text-muted">Nenhum comando encontrado.</p>}
      </div>
    </dialog>
  );
}
