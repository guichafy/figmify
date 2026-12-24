import { useMemo, useState } from "react";
import {
  Check,
  CodeXml,
  Frame,
  MessageSquarePlus,
  Paintbrush,
  Pencil,
  Search,
  SwatchBook,
  Trash2,
  X,
} from "lucide-react";
import type { AgentMode, ChatSummary } from "../types";

interface Props {
  mode: AgentMode;
  history: ChatSummary[];
  loading: boolean;
  activeChatId: string | null;
  locked: boolean;
  onSelect: (chatId: string) => void;
  onNewChat: () => void;
  onRename: (chatId: string, title: string) => Promise<boolean>;
  onDelete: (chatId: string) => Promise<boolean>;
  onClose: () => void;
}

function formatChatTimestamp(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const now = new Date();
  const time = date.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  if (date.toDateString() === now.toDateString()) {
    return `Hoje · ${time}`;
  }
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (date.toDateString() === yesterday.toDateString()) {
    return `Ontem · ${time}`;
  }
  const day = date.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" });
  return `${day} · ${time}`;
}

export function ChatHistoryView({
  mode,
  history,
  loading,
  activeChatId,
  locked,
  onSelect,
  onNewChat,
  onRename,
  onDelete,
  onClose,
}: Props) {
  const design = mode === "design";
  const [query, setQuery] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingTitle, setEditingTitle] = useState("");
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [mutating, setMutating] = useState(false);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return history;
    return history.filter((item) =>
      [item.title, item.lastPreview, item.targetName ?? ""].join(" ").toLowerCase().includes(q),
    );
  }, [history, query]);

  async function saveRename(chatId: string) {
    if (!editingTitle.trim() || mutating) return;
    setMutating(true);
    try {
      const ok = await onRename(chatId, editingTitle);
      if (ok) {
        setEditingId(null);
        setEditingTitle("");
      }
    } finally {
      setMutating(false);
    }
  }

  async function confirmDelete(chatId: string) {
    if (mutating) return;
    setMutating(true);
    try {
      const ok = await onDelete(chatId);
      if (ok) setDeletingId(null);
    } finally {
      setMutating(false);
    }
  }

  return (
    <div className="figmify-scroll flex-1 overflow-auto p-4">
      <div className="mb-3 flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="flex items-center gap-2 text-[16px] font-semibold text-ink">
            {design ? <Paintbrush size={16} className="text-accent" /> : <CodeXml size={16} className="text-accent" />}
            Histórico · {design ? "Canvas & IR" : "Code"}
          </h2>
          <p className="mt-1 text-xs text-muted">
            {design
              ? "Conversas de criação e edição de telas salvas neste projeto."
              : "Conversas de implementação, revisão e tokens salvas neste projeto."}
          </p>
        </div>
        <button type="button" onClick={onClose} title="Voltar à conversa" aria-label="Voltar à conversa">
          <X />
        </button>
      </div>

      <div className="mb-3 flex items-center gap-2">
        {history.length > 0 && (
          <label className="flex min-w-0 flex-1 items-center gap-2 rounded-md border border-line bg-surface px-2.5 focus-within:border-accent">
            <Search size={13} className="shrink-0 text-muted" aria-hidden="true" />
            <input
              type="search"
              aria-label={design ? "Buscar chats de Canvas & IR" : "Buscar chats de Code"}
              placeholder="Buscar no histórico…"
              className="min-w-0 flex-1 bg-transparent py-1.5 text-xs text-ink outline-none"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </label>
        )}
        <button
          type="button"
          className="primary shrink-0"
          disabled={locked}
          onClick={onNewChat}
        >
          <MessageSquarePlus size={14} aria-hidden="true" />
          Novo chat
        </button>
      </div>

      {loading && !history.length ? (
        <p className="py-8 text-center text-xs text-muted" role="status">
          Carregando histórico…
        </p>
      ) : !history.length ? (
        <div className="mt-6 rounded-xl border border-dashed border-line bg-surface/40 px-4 py-6 text-center">
          <div className="mx-auto mb-2 flex size-9 items-center justify-center rounded-lg bg-selected text-accent">
            {design ? <Paintbrush size={18} /> : <CodeXml size={18} />}
          </div>
          <p className="text-xs font-medium text-ink">
            Nenhum chat salvo em {design ? "Canvas & IR" : "Code"}
          </p>
          <p className="mt-1 text-xs leading-relaxed text-muted">
            As conversas desta área são salvas localmente por projeto e ficam separadas do modo{" "}
            {design ? "Code" : "Canvas & IR"}.
          </p>
        </div>
      ) : !filtered.length ? (
        <p className="py-6 text-center text-xs text-muted">
          Nenhuma conversa encontrada para &ldquo;{query.trim()}&rdquo;.
        </p>
      ) : (
        <ul
          className="space-y-2"
          aria-label={design ? "Conversas salvas em Canvas & IR" : "Conversas salvas em Code"}
        >
          {filtered.map((item) => {
            const isCurrent = item.id === activeChatId;
            const isEditing = editingId === item.id;
            const isDeleting = deletingId === item.id;

            return (
              <li
                key={item.id}
                className={`chat-history-item${isCurrent ? " active" : ""}`}
              >
                {isEditing ? (
                  <form
                    className="space-y-2 p-2.5"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void saveRename(item.id);
                    }}
                  >
                    <input
                      type="text"
                      aria-label="Novo título da conversa"
                      className="w-full rounded-md border border-accent bg-surface px-2.5 py-1.5 text-xs text-ink outline-none"
                      value={editingTitle}
                      autoFocus
                      maxLength={120}
                      onChange={(e) => setEditingTitle(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Escape") {
                          setEditingId(null);
                          setEditingTitle("");
                        }
                      }}
                    />
                    <div className="flex items-center justify-end gap-1.5">
                      <button
                        type="button"
                        disabled={mutating}
                        onClick={() => {
                          setEditingId(null);
                          setEditingTitle("");
                        }}
                      >
                        Cancelar
                      </button>
                      <button
                        type="submit"
                        className="primary"
                        disabled={mutating || !editingTitle.trim()}
                      >
                        <Check size={13} />
                        Salvar
                      </button>
                    </div>
                  </form>
                ) : (
                  <>
                    <div className="flex items-start gap-1">
                      <button
                        type="button"
                        className="chat-history-open"
                        disabled={locked && !isCurrent}
                        onClick={() => onSelect(item.id)}
                      >
                        <div className="flex items-center gap-1.5">
                          <span className="min-w-0 flex-1 truncate font-medium text-ink">
                            {item.title}
                          </span>
                          {isCurrent && (
                            <span className="shrink-0 rounded bg-selected px-1.5 py-0.5 text-[10px] font-semibold text-accent">
                              Atual
                            </span>
                          )}
                        </div>
                        {item.lastPreview && item.lastPreview !== item.title && (
                          <p className="mt-1 truncate text-[11px] text-muted">{item.lastPreview}</p>
                        )}
                        <div className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-[10px] text-muted">
                          <span>{formatChatTimestamp(item.updatedAt)}</span>
                          <span>
                            {item.turnCount} {item.turnCount === 1 ? "turno" : "turnos"}
                          </span>
                          {item.targetName && (
                            <span className="inline-flex max-w-[140px] items-center gap-1 truncate">
                              <Frame size={11} aria-hidden="true" />
                              <span className="truncate">{item.targetName}</span>
                            </span>
                          )}
                          {!design && item.taskKind && (
                            <span className="inline-flex items-center gap-1 rounded bg-selected px-1.5 py-0.5 text-accent">
                              <SwatchBook size={10} aria-hidden="true" />
                              Tokens
                            </span>
                          )}
                        </div>
                      </button>
                      <div className="flex shrink-0 items-center gap-0.5 pt-1.5 pr-1.5">
                        <button
                          type="button"
                          className="chat-history-icon-btn"
                          disabled={mutating}
                          title="Renomear conversa"
                          aria-label={`Renomear ${item.title}`}
                          onClick={() => {
                            setDeletingId(null);
                            setEditingId(item.id);
                            setEditingTitle(item.title);
                          }}
                        >
                          <Pencil size={12} />
                        </button>
                        <button
                          type="button"
                          className="chat-history-icon-btn"
                          disabled={mutating || (locked && isCurrent)}
                          title="Excluir conversa"
                          aria-label={`Excluir ${item.title}`}
                          onClick={() => {
                            setEditingId(null);
                            setDeletingId(isDeleting ? null : item.id);
                          }}
                        >
                          <Trash2 size={12} />
                        </button>
                      </div>
                    </div>
                    {isDeleting && (
                      <div className="flex items-center justify-between gap-2 border-t border-line bg-surface/70 px-2.5 py-2 text-[11px]">
                        <span className="text-danger">Excluir esta conversa?</span>
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            disabled={mutating}
                            onClick={() => setDeletingId(null)}
                          >
                            Cancelar
                          </button>
                          <button
                            type="button"
                            className="primary"
                            disabled={mutating}
                            onClick={() => void confirmDelete(item.id)}
                          >
                            Confirmar
                          </button>
                        </div>
                      </div>
                    )}
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
