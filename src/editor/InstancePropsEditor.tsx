import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, Plus, Search, Unlink } from "lucide-react";
import {
  collectSwappableIcons,
  type SwappableSymbolOption,
} from "../lib/shadcnAssets";
import { api } from "../lib/tauri";
import type {
  ComponentPropDef,
  ComponentSetInfo,
  FigNode,
  ParsedFigDocument,
} from "../types";

interface InstancePropsEditorProps {
  node: FigNode;
  componentSets: ComponentSetInfo[];
  documents: ParsedFigDocument[];
  onSwitchVariant: (nodeId: string, variantProps: Record<string, string>) => void;
  onSetInstanceProperty: (nodeId: string, propName: string, value: unknown) => void;
  onCreateComponentSet: () => void;
  onDetachInstance: () => void;
}

function IconGlyph({
  option,
  className = "h-3.5 w-3.5",
}: {
  option: SwappableSymbolOption | null;
  className?: string;
}) {
  if (!option || option.vectorPaths.length === 0) {
    return (
      <span className="inline-block h-3.5 w-3.5 rounded-sm border border-line bg-surface" />
    );
  }
  const vw = Math.max(option.width, 16);
  const vh = Math.max(option.height, 16);
  return (
    <svg
      viewBox={`0 0 ${vw} ${vh}`}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className}
      aria-hidden="true"
    >
      {option.vectorPaths.map((vp, idx) => (
        <path key={idx} d={vp.data} />
      ))}
    </svg>
  );
}

function TextPropField({
  propDef,
  value,
  onCommit,
}: {
  propDef: ComponentPropDef;
  value: string;
  onCommit: (next: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => {
    setDraft(value);
  }, [value]);

  const commit = () => {
    if (draft !== value) {
      onCommit(draft);
    }
  };

  return (
    <div className="flex items-center justify-between gap-2">
      <label
        htmlFor={`inst-prop-text-${propDef.id}`}
        className="truncate font-mono text-[10px] text-muted"
      >
        {propDef.name}
      </label>
      <input
        id={`inst-prop-text-${propDef.id}`}
        aria-label={`Propriedade de texto ${propDef.name}`}
        type="text"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            (e.target as HTMLInputElement).blur();
          }
        }}
        className="w-32 rounded border border-line bg-panel px-1.5 py-0.5 text-[10px] text-ink focus:border-accent focus:outline-none"
      />
    </div>
  );
}

function InstanceSwapPicker({
  propDef,
  currentValue,
  options,
  onSelect,
}: {
  propDef: ComponentPropDef;
  currentValue: string;
  options: SwappableSymbolOption[];
  onSelect: (nextValue: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const triggerRef = useRef<HTMLButtonElement | null>(null);

  const closePopover = (restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      window.requestAnimationFrame(() => triggerRef.current?.focus());
    }
  };

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        closePopover(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const currentOpt = useMemo(
    () =>
      options.find(
        (o) =>
          o.value === currentValue ||
          o.componentKey === currentValue ||
          o.id === currentValue ||
          o.name === currentValue
      ) ?? null,
    [options, currentValue]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (o) =>
        o.name.toLowerCase().includes(q) ||
        o.value.toLowerCase().includes(q)
    );
  }, [options, query]);

  const displayLabel =
    currentOpt?.name ??
    (currentValue ? currentValue.replace(/^shadcn:icon\//, "") : "Escolher");

  return (
    <div className="relative flex items-center justify-between gap-2">
      <span className="truncate font-mono text-[10px] text-muted">
        {propDef.name}
      </span>
      <button
        ref={triggerRef}
        type="button"
        aria-label={`Trocar instância ${propDef.name}`}
        aria-expanded={open}
        onClick={() => {
          setOpen((v) => !v);
          setQuery("");
        }}
        className="flex max-w-36 items-center gap-1.5 rounded border border-line bg-panel px-2 py-0.5 text-[10px] text-ink hover:border-accent/60"
      >
        <IconGlyph option={currentOpt} className="h-3 w-3 shrink-0 text-accent" />
        <span className="truncate">{displayLabel}</span>
        <ChevronDown className="h-2.5 w-2.5 shrink-0 text-muted" aria-hidden="true" />
      </button>

      {open && (
        <>
          <div
            className="fixed inset-0 z-30"
            onClick={() => closePopover(false)}
          />
          <div
            role="dialog"
            aria-label={`Selecionar ícone para ${propDef.name}`}
            className="absolute right-0 top-7 z-40 w-56 rounded-xl border border-line bg-panel p-2 shadow-popover"
          >
            <div className="relative mb-2">
              <Search
                className="pointer-events-none absolute top-1/2 left-2 h-3 w-3 -translate-y-1/2 text-muted"
                aria-hidden="true"
              />
              <input
                type="search"
                autoFocus
                aria-label={`Buscar ícone para ${propDef.name}`}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Buscar ícone..."
                className="w-full rounded-md border border-line bg-workspace py-1 pr-2 pl-6 text-[10px] text-ink placeholder:text-muted focus:border-accent focus:outline-none"
              />
            </div>
            <div className="figmify-scroll grid max-h-44 grid-cols-2 gap-1 overflow-y-auto">
              {filtered.map((opt) => {
                const selected =
                  opt.value === currentValue ||
                  opt.componentKey === currentValue ||
                  opt.id === currentValue;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    aria-label={`Ícone ${opt.name}`}
                    onClick={() => {
                      onSelect(opt.value);
                      closePopover(true);
                    }}
                    className={`flex items-center gap-1.5 rounded-md border px-1.5 py-1 text-left text-[10px] transition-colors ${
                      selected
                        ? "border-accent bg-selected text-accent"
                        : "border-transparent bg-workspace text-body hover:border-line hover:text-ink"
                    }`}
                  >
                    <IconGlyph option={opt} className="h-3.5 w-3.5 shrink-0" />
                    <span className="truncate">{opt.name}</span>
                  </button>
                );
              })}
              {filtered.length === 0 && (
                <div className="col-span-2 py-3 text-center text-[10px] text-muted">
                  Nenhum símbolo encontrado.
                </div>
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}

export function InstancePropsEditor({
  node,
  componentSets,
  documents,
  onSwitchVariant,
  onSetInstanceProperty,
  onCreateComponentSet,
  onDetachInstance,
}: InstancePropsEditorProps) {
  const symId = node.instanceRef?.symbolId;
  const ckey = node.componentKey ?? node.instanceRef?.componentKey;
  const matchedSet =
    componentSets.find(
      (cs) =>
        cs.docId === node.instanceRef?.sourceDocId &&
        cs.variants.some(
          (v) => v.symbolId === symId && (!ckey || v.componentKey === ckey)
        )
    ) ??
    componentSets.find(
      (cs) => ckey && cs.variants.some((v) => v.componentKey === ckey)
    );

  const currentVariants = node.variantProperties ?? {};
  const currentCompProps = node.instanceRef?.componentPropValues ?? {};
  const propDefs = matchedSet?.propDefs ?? [];

  const nonVariantDefs = propDefs.filter((d) => d.propType !== "VARIANT");
  const swaps = nonVariantDefs.filter((def) => def.propType === "INSTANCE_SWAP");
  // Without a list of preferred components, any one of them can be chosen.
  const preferred = swaps.every((def) => def.preferredValues?.length) ? swaps.flatMap((def) => def.preferredValues!) : [];
  const wanted = swaps.length ? JSON.stringify([...new Set(preferred)]) : null;
  const [library, setLibrary] = useState<FigNode[]>([]);
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    api.listSwapOptions(JSON.parse(wanted)).then(
      (options) => { if (current) setLibrary(options); },
      () => { /* The components of the pages are still offered. */ },
    );
    return () => { current = false; };
  }, [wanted]);
  const swapOptionsByProp = useMemo(() => {
    const map = new Map<string, SwappableSymbolOption[]>();
    for (const def of nonVariantDefs) {
      if (def.propType === "INSTANCE_SWAP") {
        map.set(def.id, collectSwappableIcons(documents, def.preferredValues, library));
      }
    }
    return map;
  }, [nonVariantDefs, documents, library]);

  const resolveCurrentText = (def: ComponentPropDef): string => {
    const fromProp = currentCompProps[def.name];
    if (typeof fromProp === "string") return fromProp;
    const fromDef = def.defaultValue;
    return typeof fromDef === "string" ? fromDef : "";
  };

  const resolveCurrentBool = (def: ComponentPropDef): boolean => {
    const fromProp = currentCompProps[def.name];
    if (typeof fromProp === "boolean") return fromProp;
    return typeof def.defaultValue === "boolean" ? def.defaultValue : false;
  };

  const resolveCurrentSwap = (def: ComponentPropDef): string => {
    const fromProp = currentCompProps[def.name];
    if (typeof fromProp === "string") return fromProp;
    return typeof def.defaultValue === "string" ? def.defaultValue : "";
  };

  return (
    <div className="space-y-2 rounded-lg border border-component/30 bg-workspace p-2">
      {matchedSet ? (
        <>
          <div className="text-[10px] font-semibold text-component">
            Propriedades · {matchedSet.setName}
          </div>

          {/* VARIANT selectors */}
          {Object.keys(matchedSet.properties).length > 0 && (
            <div className="space-y-1.5">
              {Object.entries(matchedSet.properties).map(([propName, values]) => (
                <div
                  key={propName}
                  className="flex items-center justify-between gap-2"
                >
                  <span className="font-mono text-[10px] text-muted">
                    {propName}
                  </span>
                  <select
                    aria-label={`Propriedade ${propName}`}
                    value={currentVariants[propName] ?? values[0] ?? ""}
                    onChange={(e) =>
                      onSwitchVariant(node.id, {
                        ...currentVariants,
                        [propName]: e.target.value,
                      })
                    }
                    className="rounded border border-line bg-panel px-2 py-0.5 text-[10px] text-ink"
                  >
                    {values.map((v) => (
                      <option key={v} value={v}>
                        {v}
                      </option>
                    ))}
                  </select>
                </div>
              ))}
            </div>
          )}

          {/* Native BOOLEAN, TEXT & INSTANCE_SWAP properties */}
          {nonVariantDefs.length > 0 && (
            <div className="space-y-1.5 border-t border-line pt-2">
              {nonVariantDefs.map((def) => {
                if (def.propType === "BOOLEAN") {
                  const checked = resolveCurrentBool(def);
                  return (
                    <div
                      key={def.id}
                      className="flex items-center justify-between gap-2"
                    >
                      <span className="truncate font-mono text-[10px] text-muted">
                        {def.name}
                      </span>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={checked}
                        aria-label={`Alternar ${def.name}`}
                        onClick={() =>
                          onSetInstanceProperty(node.id, def.name, !checked)
                        }
                        className={`relative inline-flex h-4 w-7 shrink-0 items-center rounded-full border transition-colors ${
                          checked
                            ? "border-accent bg-action"
                            : "border-line bg-panel"
                        }`}
                      >
                        <span
                          className={`inline-block h-2.5 w-2.5 rounded-full bg-white transition-transform ${
                            checked ? "translate-x-3.5" : "translate-x-0.5"
                          }`}
                        />
                      </button>
                    </div>
                  );
                }
                if (def.propType === "TEXT") {
                  return (
                    <TextPropField
                      key={def.id}
                      propDef={def}
                      value={resolveCurrentText(def)}
                      onCommit={(next) =>
                        onSetInstanceProperty(node.id, def.name, next)
                      }
                    />
                  );
                }
                if (def.propType === "INSTANCE_SWAP") {
                  return (
                    <InstanceSwapPicker
                      key={def.id}
                      propDef={def}
                      currentValue={resolveCurrentSwap(def)}
                      options={swapOptionsByProp.get(def.id) ?? []}
                      onSelect={(nextVal) =>
                        onSetInstanceProperty(node.id, def.name, nextVal)
                      }
                    />
                  );
                }
                return null;
              })}
            </div>
          )}
        </>
      ) : (
        <button
          type="button"
          onClick={onCreateComponentSet}
          className="flex w-full items-center justify-center gap-1 rounded border border-component/30 bg-component/8 px-2 py-1 text-[10px] font-medium text-component hover:bg-component/15"
        >
          <Plus className="h-3 w-3" /> Converter em Component Set (Variantes)
        </button>
      )}

      <button
        type="button"
        onClick={onDetachInstance}
        className="flex w-full items-center justify-center gap-1 rounded border border-line bg-panel px-2 py-1 text-[10px] text-muted hover:border-warning/40 hover:text-warning"
      >
        <Unlink className="h-3 w-3" /> Desvincular instância
      </button>
    </div>
  );
}
