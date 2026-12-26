import { useEffect, useRef, useState } from "react";
import { ChevronDown, SunMoon } from "lucide-react";
import { resolveActiveCollectionModeId } from "../lib/shadcnAssets";
import type { FigNode, VariableCollection } from "../types";

/** The mode of each collection of variables. More than one goes in a menu, so the actions next to it stay on screen. */
export function CollectionModesMenu({ collections, frame, onApply }: {
  collections: VariableCollection[];
  frame: FigNode;
  onApply: (collectionId: string, modeId: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", closeOutside, true);
    return () => document.removeEventListener("pointerdown", closeOutside, true);
  }, [open]);
  const select = (collection: VariableCollection, className: string) => (
    <select
      aria-label={`Modo da coleção ${collection.name}`}
      value={resolveActiveCollectionModeId(frame, collection)}
      onChange={(e) => onApply(collection.id, e.target.value)}
      className={className}
    >
      {collection.modes.map((mode) => (
        <option key={mode.modeId} value={mode.modeId}>{mode.name}</option>
      ))}
    </select>
  );

  if (collections.length === 1) {
    return (
      <label className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-1.5 py-0.5 text-[10px] text-muted">
        <span className="hidden font-medium min-[1400px]:inline">{collections[0].name}</span>
        {select(collections[0], "max-w-24 truncate bg-transparent text-[10px] font-medium text-ink focus:outline-none")}
      </label>
    );
  }

  return (
    <div
      ref={root}
      className="relative"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.stopPropagation();
        setOpen(false);
      }}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-label={`Modos de ${collections.length} coleções`}
        title={collections.map((c) => `${c.name}: ${c.modes.find((m) => m.modeId === resolveActiveCollectionModeId(frame, c))?.name ?? "—"}`).join("\n")}
        onClick={() => setOpen((value) => !value)}
        className="flex min-h-6 items-center gap-1 rounded-md border border-line bg-workspace px-2 py-0.5 text-[11px] text-body hover:border-accent/60"
      >
        <SunMoon className="h-3 w-3 text-warning" aria-hidden="true" />
        <span className="hidden min-[1400px]:inline">Modos</span>
        <ChevronDown className="h-3 w-3 text-muted" aria-hidden="true" />
      </button>
      {open && (
        <div role="group" aria-label="Modos das coleções"
          className="figmify-scroll absolute top-8 right-0 z-40 max-h-80 w-64 space-y-1 overflow-y-auto rounded-xl border border-line bg-panel p-2 text-xs shadow-popover">
          {collections.map((collection) => (
            <label key={collection.id} className="flex items-center gap-2 text-[11px] text-muted">
              <span className="min-w-0 flex-1 truncate" title={collection.name}>{collection.name}</span>
              {select(collection, "h-7 w-32 shrink-0 rounded-md border border-line bg-workspace px-1.5 text-[11px] font-medium text-ink")}
            </label>
          ))}
        </div>
      )}
    </div>
  );
}
