import { useEffect, useRef, useState } from "react";
import { Pencil, Star, Trash2 } from "lucide-react";
import { api } from "../lib/tauri";
import { favoriteKey } from "../lib/themeDraft";
import type { SavedThemeOperation, ShadcnThemePreview } from "../types";
import type { useThemeDraft } from "./useThemeDraft";
import { Miniature, ThemeSwitchPrompt } from "./ThemeGallery";

const field = "min-w-0 flex-1 rounded-md border border-edge bg-panel px-2 py-1.5 text-ink";
const control = "rounded-md border border-line px-2 py-1.5 font-medium hover:bg-hover disabled:opacity-50";
const icon = "rounded-md p-1.5 text-muted hover:bg-hover hover:text-ink";

export function SavedThemes({ editor, preview, active, lock }: {
  editor: ReturnType<typeof useThemeDraft>;
  preview: ShadcnThemePreview | null;
  active: boolean;
  lock: (value: boolean) => void;
}) {
  const { state: { catalog, gallery, draft, mode, selection, pending }, dispatch } = editor;
  const [name, setName] = useState("");
  const [action, setAction] = useState<{ id: string; rename?: string }>();
  const [favorites, filter] = useState(false);
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const [loading, setLoading] = useState(true);
  const errorBox = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let current = true;
    setLoading(true);
    setError("");
    api.listSavedShadcnThemes().then(
      (catalog) => { if (current) dispatch({ type: "catalog", catalog }); },
      (err) => { if (current) setError(String(err)); },
    ).finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [reload, dispatch]);
  useEffect(() => {
    if (error && active) errorBox.current?.focus();
  }, [error, active]);

  const update = async (operation: SavedThemeOperation) => {
    if (!catalog || loading) return;
    lock(true);
    setError("");
    try {
      const next = await api.updateSavedShadcnThemes({ revision: catalog.revision, operation });
      dispatch({ type: "catalog", catalog: next });
      if (operation.type === "saveCopy") {
        setName("");
        filter(false);
      }
      setAction(undefined);
    } catch (err) {
      setError(String(err));
    } finally {
      lock(false);
    }
  };

  if (!active) return null;
  const ordered = [...gallery.filter((entry) => entry.values.saved).reverse(),
    ...gallery.filter((entry) => !entry.values.saved && entry.id !== "current")];
  const items = favorites ? ordered.filter((entry) => entry.favorite) : ordered;
  return <div className="space-y-3 text-xs">
    <ThemeSwitchPrompt editor={editor} preview={preview} />
    {loading && <p role="status">Lendo temas…</p>}
    {error && <div ref={errorBox} tabIndex={-1} role="alert" className="rounded-lg border border-danger p-2 text-danger">
      {error} <button className="underline" onClick={() => { setAction(undefined); setReload((i) => i + 1); }}>Recarregar lista</button>
    </div>}
    {catalog && !loading && <>
      <p className="text-muted">{catalog.temporary
        ? "Sem repositório. Temas e favoritos duram só nesta sessão, até trocar de projeto ou fechar o aplicativo."
        : "Cópias, favoritos e alterações nesta lista são gravados no projeto em .figmify/shadcn-themes.json."}</p>
      <form className="space-y-1.5" onSubmit={(event) => {
        event.preventDefault();
        if (!preview || !name.trim() || pending) return;
        const { style, metrics, lightTokens, darkTokens, shadow } = preview;
        void update({ type: "saveCopy", name, values: { style, metrics, lightTokens, darkTokens, shadow: shadow ?? 0, iconLibrary: draft.iconLibrary } });
      }}>
        <label htmlFor="theme-copy" className="font-medium text-ink">Salvar a proposta sem aplicar</label>
        <div className="flex gap-2">
          <input id="theme-copy" aria-label="Nome da cópia" placeholder="Nome da cópia" className={field} maxLength={64}
            value={name} onChange={(event) => setName(event.target.value)} />
          <button className={control + " text-accent"} disabled={!name.trim() || !preview || !!pending}>Salvar cópia</button>
        </div>
      </form>
      <div className="flex gap-1 border-t border-line pt-3">
        {[false, true].map((value) => <button key={String(value)} aria-pressed={favorites === value}
          className="rounded-md px-2.5 py-1.5 font-medium hover:bg-hover aria-pressed:bg-selected aria-pressed:text-accent"
          onClick={() => { setAction(undefined); filter(value); }}>{value ? "Favoritos" : "Todos"}</button>)}
      </div>
      {!items.length && <p className="text-muted">Use a estrela ao lado do tema para adicioná-lo aos favoritos.</p>}
      <ul className="space-y-2">
        {items.map((entry) => {
          const { id, name, favorite } = entry;
          const selected = id === selection.id;
          const star = favorite ? `Remover ${name} dos favoritos` : `Favoritar ${name}`;
          return <li key={id} className={`rounded-xl border p-1.5 ${selected ? "border-accent bg-selected" : "border-line"}`}>
            <div className="flex items-center gap-1">
              <button aria-pressed={selected} aria-label={name} onClick={() => dispatch({ type: "select", id })}
                className="grid min-w-0 flex-1 grid-cols-[118px_1fr] items-center gap-2 rounded-lg text-left hover:bg-hover">
                <Miniature sample={entry.sample} mode={mode} />
                <span className="min-w-0">
                  <strong className="block break-words text-ink">{name}</strong>
                  <span className="text-[11px] text-muted">{entry.origin}{entry.values.saved && " · " + entry.values.saved.style}</span>
                </span>
              </button>
              <button aria-label={star} title={star} className={icon}
                onClick={() => void update({ type: "favorite", ...favoriteKey(entry), value: !favorite })}>
                <Star className={`size-4 ${favorite ? "fill-current text-accent" : ""}`} aria-hidden="true" />
              </button>
              {entry.values.saved && <>
                <button className={icon} aria-label={"Renomear " + name} title="Renomear" onClick={() => setAction({ id, rename: name })}><Pencil className="size-4" aria-hidden="true" /></button>
                <button className={icon} aria-label={"Excluir " + name} title="Excluir" onClick={() => setAction({ id })}><Trash2 className="size-4" aria-hidden="true" /></button>
              </>}
            </div>
            {action?.id === id && (action.rename !== undefined
              ? <form className="mt-2 flex gap-1" onSubmit={(event) => {
                event.preventDefault();
                if (action.rename?.trim()) void update({ type: "rename", id, name: action.rename });
              }}>
                <input autoFocus aria-label="Novo nome" maxLength={64} className={field} value={action.rename} onChange={(event) => setAction({ id, rename: event.target.value })} />
                <button disabled={!action.rename.trim()} className={control}>Confirmar nome</button>
                <button type="button" className={control} onClick={() => setAction(undefined)}>Voltar</button>
              </form>
              : <div className="mt-2 space-y-2 p-1">
                <p className="break-words">Excluir “{name}” da lista? O rascunho será mantido.</p>
                <button autoFocus className={control} onClick={() => setAction(undefined)}>Manter tema</button>
                <button className={control + " ml-2 text-danger"} onClick={() => void update({ type: "delete", id })}>Confirmar exclusão</button>
              </div>)}
          </li>;
        })}
      </ul>
    </>}
  </div>;
}
