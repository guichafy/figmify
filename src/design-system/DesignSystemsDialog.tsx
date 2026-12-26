import { useEffect, useId, useRef, useState } from "react";
import {
  Check,
  Copy,
  Download,
  Layers,
  Plus,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { designSystemOptions, detectedLibraries, libraryNames, shadcnLibrary } from "../lib/designSystems";
import { componentImport } from "../lib/componentSnippet";
import { api } from "../lib/tauri";
import type {
  DesignGuide,
  ComponentLibraries,
  CreateDesignSystemInput,
  DesignSystemProfile,
  DesignSystemSpec,
  DetectedShadcnConfig,
  ImportRegistryResponse,
  PrimitiveEngine,
  ScannedComponent,
  UpdateDesignSystemInput,
} from "../types";

// `switched` is whether the profile is the active one afterwards: the person may keep the current one.
export interface ProfileSwitch {
  switched: boolean;
  warning: string;
}

interface DesignSystemsDialogProps {
  open: boolean;
  profiles: DesignSystemProfile[];
  activeId: string;
  detectedShadcn: DetectedShadcnConfig | null;
  componentLibraries?: ComponentLibraries;
  onClose: () => void;
  onSelectActive: (id: string) => Promise<ProfileSwitch>;
  // Whether Tokens opened.
  onManageTokens?: (profileId: string) => Promise<boolean>;
  // `warning` is about the new profile, which is the active one now.
  onCreate: (input: CreateDesignSystemInput) => Promise<{ id: string; warning: string }>;
  onUpdate: (input: UpdateDesignSystemInput) => Promise<void>;
  // The warning about the profile that became the active one, or nothing.
  onDelete: (id: string) => Promise<string>;
  onAddComponent: (comp: ScannedComponent) => Promise<void>;
  onImportRegistry: (source: string) => Promise<ImportRegistryResponse>;
}

const PRIMITIVE_HINT: Record<string, string> = {
  proprietary: "Use a API do Design System documentada no Code Connect e no catálogo de componentes.",
  "radix-ui": "Use asChild para composição e data-state para os estados.",
  "base-ui": "Use a prop render para composição e data-open ou data-checked para os estados.",
  "react-aria": "Use onPress para ações e data-hovered ou data-pressed para os estados.",
  native: "Use elementos semânticos do navegador, como button e dialog.",
};

export function DesignSystemsDialog({
  open,
  profiles,
  activeId,
  detectedShadcn,
  componentLibraries,
  onClose,
  onSelectActive,
  onCreate,
  onUpdate,
  onDelete,
  onAddComponent,
  onImportRegistry,
  onManageTokens,
}: DesignSystemsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [guide, setGuide] = useState<DesignGuide | null>(null);
  useEffect(() => {
    let current = true;
    setGuide(null);
    if (open) void api.designGuide().then((value) => { if (current) setGuide(value); }, () => {});
    return () => { current = false; };
  }, [open]);
  const [mode, setMode] = useState<"edit" | "create">("edit");
  const [selectedId, setSelectedId] = useState<string>(activeId);

  // Layer 1: Design System / Visual Brand
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [brandColor, setBrandColor] = useState("#4F46E5");

  // Layer 2: Architecture / Spec
  const [spec, setSpec] = useState<DesignSystemSpec>("shadcn-registry");
  const [registryUrl, setRegistryUrl] = useState("");
  const [packageScope, setPackageScope] = useState("@/components/ui");
  const [utilsImport, setUtilsImport] = useState("@/lib/utils");
  const [styling, setStyling] = useState("tailwind");

  // Layer 3: Headless Primitives Engine
  const [primitives, setPrimitives] = useState<PrimitiveEngine>("base-ui");

  // Accuracy guidelines & clone source
  const [promptGuidelines, setPromptGuidelines] = useState("");
  const [cloneFromId, setCloneFromId] = useState<string>("");

  // Registry importer & quick-add component
  const [registryInput, setRegistryInput] = useState("");
  const [pending, setPending] = useState(false);
  const [newCompName, setNewCompName] = useState("");
  const [newCompPath, setNewCompPath] = useState("");
  const [newCompExport, setNewCompExport] = useState("named");
  const [newCompVariants, setNewCompVariants] = useState("");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [warning, setWarning] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const selectedButton = useRef<HTMLButtonElement>(null);
  const actionFocus = useRef<Element | null>(null);

  const selectedProfile =
    profiles.find((p) => p.id === selectedId) ?? profiles[0] ?? null;

  const library = mode === "edit" && selectedProfile && shadcnLibrary(selectedProfile);
  const { options, libraries } = designSystemOptions(profiles, mode === "create" && cloneFromId ? cloneFromId : library ? selectedId : activeId);
  const previousLibrary = useRef<DesignSystemProfile | null>(null);
  const activeLibrary = libraries.find(item => item.id === activeId);
  const detected = detectedLibraries(componentLibraries, detectedShadcn);
  const registries = detectedShadcn?.registries?.filter(name => name !== "@shadcn") ?? [];

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setSelectedId(activeId);
      setMode("edit");
      clearNotices();
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open, activeId]);

  useEffect(() => {
    if (mode === "edit" && selectedProfile) {
      // Keep unsaved fields when switching libraries inside the same Design System.
      const before = previousLibrary.current;
      previousLibrary.current = null;
      const load = (value: string, old?: string | null) => (draft: string) =>
        before && draft !== (old ?? "") ? draft : value;
      if (!before) {
        setNewCompName("");
        setNewCompVariants("");
        setNewCompExport("named");
      }
      setNewCompPath(load(selectedProfile.packageScope, before?.packageScope));
      setName(load(selectedProfile.name, before?.name));
      setDescription(load(selectedProfile.description, before?.description));
      setBrandColor(load(selectedProfile.brandColor, before?.brandColor));
      setSpec(load(selectedProfile.spec, before?.spec));
      setRegistryUrl(load(selectedProfile.registryUrl ?? "", before?.registryUrl));
      setRegistryInput(load(selectedProfile.registryUrl ?? "", before?.registryUrl));
      setPackageScope(load(selectedProfile.packageScope, before?.packageScope));
      setUtilsImport(load(selectedProfile.utilsImport ?? "", before?.utilsImport));
      setPrimitives(selectedProfile.primitives);
      setStyling(load(selectedProfile.styling, before?.styling));
      setPromptGuidelines(load(selectedProfile.promptGuidelines, before?.promptGuidelines));
    }
  }, [mode, selectedProfile?.id, selectedProfile?.packageScope, open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const handleClose = () => {
      dialog.returnValue = "";
      onClose();
    };
    dialog.addEventListener("close", handleClose);

    let cleanupFallback: (() => void) | undefined;
    if (!("closedBy" in HTMLDialogElement.prototype)) {
      let pressedOutside = false;
      const isOutside = (e: PointerEvent) => {
        const r = dialog.getBoundingClientRect();
        return (
          e.clientX < r.left ||
          e.clientX > r.right ||
          e.clientY < r.top ||
          e.clientY > r.bottom
        );
      };
      const onDown = (e: PointerEvent) => {
        pressedOutside = isOutside(e);
      };
      const onUp = (e: PointerEvent) => {
        if (pressedOutside && isOutside(e)) dialog.close();
      };
      dialog.addEventListener("pointerdown", onDown);
      dialog.addEventListener("pointerup", onUp);
      cleanupFallback = () => {
        dialog.removeEventListener("pointerdown", onDown);
        dialog.removeEventListener("pointerup", onUp);
      };
    }

    return () => {
      dialog.removeEventListener("close", handleClose);
      cleanupFallback?.();
    };
  }, [onClose]);

  const startCreate = (fromProfile?: DesignSystemProfile) => {
    setMode("create");
    clearNotices();
    if (fromProfile) {
      setName(`${fromProfile.name} Custom`);
      setDescription(fromProfile.description);
      setBrandColor(fromProfile.brandColor);
      setSpec(fromProfile.spec);
      setRegistryUrl(fromProfile.registryUrl ?? "");
      setPackageScope(fromProfile.packageScope);
      setUtilsImport(fromProfile.utilsImport ?? "");
      setPrimitives(fromProfile.primitives);
      setStyling(fromProfile.styling);
      setPromptGuidelines(fromProfile.promptGuidelines);
      setCloneFromId(fromProfile.id);
    } else {
      setName("");
      setDescription("");
      setBrandColor("#4F46E5");
      setSpec("npm-package");
      setRegistryUrl("");
      setPackageScope("");
      setUtilsImport("");
      setPrimitives("proprietary");
      setStyling("tokens_css");
      setPromptGuidelines("Confira os exports e as propriedades no código instalado. Use os vínculos do Code Connect e os tokens do projeto. Sinalize componentes indisponíveis.");
      setCloneFromId("");
    }
  };

  const chooseLibrary = async (id: string) => {
    if (id === selectedId) return true;
    if (activeLibrary) {
      const choice = await onSelectActive(id);
      if (!choice.switched) return false;
      setWarning(choice.warning);
    }
    previousLibrary.current = selectedProfile;
    setSelectedId(id);
    return true;
  };

  const applyDetectedShadcn = async () => {
    if (!detectedShadcn) return;
    const detected = detectedShadcn.base && { radix: "radix-ui", base: "base-ui", aria: "react-aria" }[detectedShadcn.base];
    const match = libraries.find(item => item.primitives === detected);
    if (library && match && !await chooseLibrary(match.id)) return;
    setSpec("shadcn-registry");
    setPackageScope(detectedShadcn.uiAlias);
    if (detectedShadcn.utilsAlias) setUtilsImport(detectedShadcn.utilsAlias);
    // A namespaced item template is not a registry index.
    if (detected && !library) setPrimitives(detected);
    setFeedback("Configuração do components.json aplicada. O índice de importação foi mantido.");
  };

  const clearNotices = () => {
    setFeedback(null);
    setWarning("");
    setErrorMsg(null);
  };

  // The content is inert during an action, so it loses the focus. What was used may also be gone.
  useEffect(() => {
    const dialog = dialogRef.current;
    if (pending || !dialog?.open) return;
    for (const element of [actionFocus.current, selectedButton.current]) {
      if (dialog.contains(document.activeElement)) break;
      if (element instanceof HTMLElement) element.focus();
    }
  }, [pending]);

  const runAction = async (action: () => Promise<void>) => {
    if (pending) return;
    actionFocus.current = document.activeElement;
    setPending(true);
    clearNotices();
    try {
      await action();
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setPending(false);
    }
  };

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    void runAction(async () => {
      if (mode === "create") {
        const created = await onCreate({
          name: name.trim(),
          description: description.trim(),
          brandColor,
          spec,
          registryUrl: registryUrl.trim() || null,
          packageScope: packageScope.trim(),
          utilsImport: utilsImport.trim() || null,
          primitives,
          styling,
          promptGuidelines,
          cloneFromId: cloneFromId || null,
        });
        setSelectedId(created.id);
        setMode("edit");
        setFeedback(`Design System "${name.trim()}" criado e ativado!`);
        setWarning(created.warning);
      } else if (selectedProfile) {
        await onUpdate({
          id: selectedProfile.id,
          name: name.trim(),
          description: description.trim(),
          brandColor,
          spec,
          registryUrl: registryUrl.trim() || null,
          packageScope: packageScope.trim(),
          utilsImport: utilsImport.trim() || null,
          primitives,
          styling,
          promptGuidelines,
        });
        setFeedback(`Perfil "${name.trim()}" atualizado.`);
      }
    });
  };

  const handleImportRegistry = async () => {
    const src = (registryInput || registryUrl).trim();
    if (!src || !selectedProfile) return;
    // What follows changes the active profile.
    const choice = await onSelectActive(selectedProfile.id);
    if (!choice.switched) return;
    const res = await onImportRegistry(src);
    const bases = res.detectedBases.map(base => libraryNames[base]);
    setFeedback(
      `${res.importedCount} componente(s) importado(s) do registry.json.` +
      (bases.length ? ` O índice usa ${bases.join(", ")}. A base do projeto foi mantida.` : "")
    );
    setWarning(choice.warning);
  };

  const handleQuickAddComp = async () => {
    const clean = newCompName.trim();
    const importPath = newCompPath.trim();
    if (!clean || !selectedProfile || !importPath) return;
    if (/[\s'"\\`]/.test(importPath)) {
      setErrorMsg("Informe apenas o módulo, como @studio/ui ou @/components/Button.");
      return;
    }
    if (!/^[A-Z][A-Za-z0-9_$]*$/.test(clean)) {
      setErrorMsg("Use um nome de componente válido, como Button ou UserCard.");
      return;
    }
    // What follows changes the active profile.
    const choice = await onSelectActive(selectedProfile.id);
    if (!choice.switched) return;
    const variants = newCompVariants
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const target = { name: clean, importPath, exportType: newCompExport };
    await onAddComponent({
      id: `${selectedProfile.id}-${clean.toLowerCase()}-${Date.now()}`,
      ...target,
      filePath: "",
      description: `Componente cadastrado no perfil ${selectedProfile.name}.`,
      props: variants.length ? [{
        name: "variant",
        propType: variants.map((v) => JSON.stringify(v)).join(" | "),
        required: false,
        options: variants,
        defaultValue: null,
      }] : [],
      sourcePreview: componentImport(target),
    });
    setNewCompName("");
    setNewCompVariants("");
    setFeedback(`Componente <${clean} /> adicionado ao catálogo de ${selectedProfile.name}.`);
    setWarning(choice.warning);
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      style={{ maxWidth: "min(960px, calc(100vw - 32px))" }}
      className="figmify-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex items-center justify-between border-b border-line px-5 py-3.5">
        <div className="flex items-center gap-2">
          <Layers className="h-4 w-4 text-accent" aria-hidden="true" />
          <h1 id={titleId} className="text-sm font-semibold text-ink">
            Design Systems
          </h1>
        </div>
        <button
          type="button"
          aria-label="Fechar gerenciador de Design Systems"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-muted hover:bg-hover hover:text-ink"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <div aria-busy={pending} inert={pending} className="flex min-h-[540px] max-h-[78vh] overflow-hidden">
        {/* Left Profile List */}
        <div className="flex w-68 shrink-0 flex-col border-r border-line bg-workspace p-3">
          <button
            type="button"
            autoFocus
            onClick={() => startCreate()}
            className="mb-3 flex min-h-8 w-full items-center justify-center gap-1.5 rounded-lg bg-action px-3 py-1.5 text-xs font-semibold text-white hover:bg-action-hover"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Novo Design System</span>
          </button>

          {guide && (
            <section aria-label="Guia do projeto" className="mb-3 rounded-lg border border-line bg-panel p-3 text-xs">
              <div className="font-mono text-[10px] text-muted">DESIGN.md</div>
              <h2 className="mt-1 truncate font-medium">{guide.name}</h2>
              <div className="mt-2 flex gap-1">
                {guide.swatches.map((hex) => <span key={hex} title={hex} aria-label={hex} role="img"
                  className="h-5 flex-1 rounded border border-edge" style={{ backgroundColor: hex }} />)}
              </div>
              <p className="mt-2 text-muted">Referência para os agentes de Canvas e Code.</p>
            </section>
          )}
          <ul aria-label="Design Systems disponíveis" className="figmify-scroll flex-1 space-y-1.5 overflow-y-auto">
            {options.map((p) => {
              const isSelected = mode === "edit" && selectedId === p.id;
              const isActive = activeId === p.id || (!!activeLibrary && !!shadcnLibrary(p));
              return (
                <li key={p.id}>
                  <button
                    ref={isSelected ? selectedButton : undefined}
                    type="button"
                    onClick={() => {
                      setMode("edit");
                      setSelectedId(p.id);
                      clearNotices();
                    }}
                    className={`flex w-full flex-col gap-1 rounded-xl border p-2.5 text-left text-xs transition-colors ${
                      isSelected
                        ? "border-accent/70 bg-selected text-accent"
                        : "border-transparent bg-panel text-body hover:border-edge"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="flex min-w-0 items-center gap-2 font-semibold">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-edge"
                          style={{ backgroundColor: p.brandColor }}
                        />
                        <span className="truncate">{p.name}</span>
                      </span>
                      {isActive && (
                        <span className="rounded bg-success/15 px-1.5 py-0.5 text-[9px] font-semibold uppercase text-success">
                          Ativo
                        </span>
                      )}
                    </div>
                    <span className="ml-[18px] text-[11px] text-muted">
                      {shadcnLibrary(p) ? "Detecção automática" : `${p.spec} · ${p.primitives}`}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>

        {/* Right 3-Layer Editor Form */}
        <form
          onSubmit={handleSave}
          className="figmify-scroll flex flex-1 flex-col gap-4 overflow-y-auto p-5 text-xs"
        >
          {(feedback || warning) && (
            <div role="status" className="sticky top-0 z-10 space-y-2 break-words rounded-lg bg-panel">
              {feedback && (
                <p className="rounded-lg border border-success/35 bg-panel px-3 py-2 text-success">{feedback}</p>
              )}
              {warning && (
                <p className="rounded-lg border border-warning/35 bg-panel px-3 py-2 text-warning">{warning}</p>
              )}
            </div>
          )}

          {errorMsg && (
            <div
              role="alert"
              className="sticky top-0 z-10 break-words rounded-lg border border-danger/40 bg-panel px-3 py-2 text-danger"
            >
              {errorMsg}
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-sm font-semibold text-ink">
                {mode === "create"
                  ? "Novo Design System"
                  : selectedProfile?.name}
              </h2>
              <p className="text-[11px] text-muted">
                Configure a marca, a distribuição e os componentes do projeto.
              </p>
            </div>

            {mode === "edit" && selectedProfile && (
              <div className="flex items-center gap-1.5">
                {selectedProfile.id !== activeId && (
                  <button
                    type="button"
                    onClick={() => void runAction(async () => {
                      // The notice of the window stays behind this dialog.
                      setWarning((await onSelectActive(selectedProfile.id)).warning);
                    })}
                    className="flex min-h-7 items-center gap-1 rounded-lg bg-action px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-action-hover"
                  >
                    <Check className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Usar este DS</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => startCreate(selectedProfile)}
                  className="flex min-h-7 items-center gap-1 rounded-lg border border-line bg-workspace px-2.5 py-1 text-[11px] text-body hover:border-edge"
                >
                  <Copy className="h-3 w-3" aria-hidden="true" />
                  <span>Clonar</span>
                </button>
                {!selectedProfile.isBuiltin && (
                  <button
                    type="button"
                    onClick={() => void runAction(async () => {
                      const notice = await onDelete(selectedProfile.id);
                      setSelectedId(profiles.find((p) => p.id !== selectedProfile.id)?.id ?? "");
                      setWarning(notice);
                    })}
                    aria-label={`Excluir ${selectedProfile.name}`}
                    className="flex h-7 w-7 items-center justify-center rounded-lg border border-danger/35 text-danger hover:bg-danger/8"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                )}
              </div>
            )}
          </div>

          {spec === "shadcn-registry" && (
            <section aria-label="Bibliotecas detectadas" className="space-y-2 rounded-xl border border-line bg-workspace p-3.5">
              <h3 className="font-semibold text-body">Bibliotecas detectadas</h3>
              {detected.length ? (
                <div className="divide-y divide-line">
                  {detected.map(({ id, label, sources, paths }) => (
                    <div key={id} className="flex flex-wrap items-center justify-between gap-2 py-1.5">
                      <span className="font-medium text-ink">{label}</span>
                      <span className="text-[11px] text-muted" title={paths.join("\n")}>{sources.join(" · ")}</span>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="text-[11px] text-muted">Nenhuma biblioteca identificada. O Figmify verifica os imports e a configuração do projeto automaticamente.</p>
              )}
            </section>
          )}

          {library && libraries.length > 1 && (
            <details className="rounded-lg border border-line p-3">
              <summary className="cursor-pointer font-medium text-body">Opções avançadas</summary>
              <fieldset className="mt-3 space-y-2">
                <legend className="font-semibold text-body">Padrão de geração</legend>
                <div className="grid grid-cols-2 gap-2">
                  {libraries.map(item => (
                    <button key={item.id} type="button" aria-pressed={item.id === selectedId}
                      onClick={() => void runAction(async () => { await chooseLibrary(item.id); })}
                      className="rounded-lg border border-line bg-panel px-3 py-2 text-left font-medium text-body hover:border-edge aria-pressed:border-accent/60 aria-pressed:bg-selected aria-pressed:text-accent">
                      {item.label}
                    </button>
                  ))}
                </div>
                <p className="text-[11px] leading-relaxed text-muted">
                  {PRIMITIVE_HINT[library.primitives]} Cada base mantém seus vínculos e tokens. A troca preserva o código instalado.
                </p>
                {detectedShadcn?.base && detectedShadcn.base !== (library.primitives === "base-ui" ? "base" : "radix") && (
                  <p className="text-[11px] text-warning">O components.json usa outra base. A troca não converte os componentes existentes.</p>
                )}
              </fieldset>
            </details>
          )}

          {spec === "shadcn-registry" && (
            <div className="space-y-2">
              <h3 className="font-semibold text-body">Registries do projeto</h3>
              <ul aria-label="Registries do projeto" className="flex flex-wrap gap-1.5">
                {["@shadcn", ...registries].map(name => (
                  <li key={name} className="break-all rounded-md border border-line bg-workspace px-2 py-1 font-mono text-[11px]">{name}</li>
                ))}
              </ul>
              <p className="text-[11px] text-muted">Você pode combinar bibliotecas de vários registries em Code → Componentes → Registries.</p>
            </div>
          )}

          {detectedShadcn && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-success/30 bg-success/8 px-3 py-2 text-[11px] text-success">
              <span>
                <code>components.json</code> detectado no repositório (ui: <code>{detectedShadcn.uiAlias}</code>)
              </span>
              <button
                type="button"
                onClick={() => void runAction(applyDetectedShadcn)}
                className="rounded bg-action px-2 py-0.5 text-[10px] font-semibold text-white hover:bg-action-hover"
              >
                Aplicar configuração
              </button>
            </div>
          )}

          {mode === "create" && (
            <div>
              <label htmlFor="ds-clone" className="block font-medium text-body">
                Base inicial (opcional)
              </label>
              <select
                id="ds-clone"
                value={cloneFromId}
                onChange={(e) => startCreate(profiles.find(p => p.id === e.target.value))}
                className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-2 text-xs text-ink"
              >
                <option value="">Começar do zero</option>
                {options.map((p) => (
                  <option key={p.id} value={p.id}>
                    Clonar de: {p.name} ({p.spec} + {p.primitives})
                  </option>
                ))}
              </select>
            </div>
          )}

          {/* LAYER 1: Design System / Visual Brand */}
          <fieldset className="space-y-3 rounded-xl border border-line bg-workspace p-3.5">
            <legend className="px-1.5 text-xs font-semibold text-body">
              Identidade visual
            </legend>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
              <div className="sm:col-span-5">
                <label htmlFor="ds-name" className="block font-medium text-body">
                  Nome do Design System
                </label>
                <input
                  id="ds-name"
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="Nome da biblioteca"
                  className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 text-xs text-ink"
                />
              </div>

              <div className="sm:col-span-5">
                <label htmlFor="ds-desc" className="block font-medium text-body">
                  Descrição
                </label>
                <input
                  id="ds-desc"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 text-xs text-ink"
                />
              </div>

              <div className="sm:col-span-2">
                <label htmlFor="ds-color" className="block font-medium text-body">
                  Cor da marca
                </label>
                <input
                  id="ds-color"
                  type="color"
                  value={brandColor}
                  onChange={(e) => setBrandColor(e.target.value)}
                  className="mt-1 h-8 w-full cursor-pointer rounded border border-line bg-panel p-0.5"
                />
              </div>
            </div>
          </fieldset>

          {/* LAYER 2: Architecture / Spec */}
          <fieldset className="space-y-3 rounded-xl border border-line bg-workspace p-3.5">
            <legend className="px-1.5 text-xs font-semibold text-body">
              Distribuição
            </legend>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <div>
                <label htmlFor="ds-spec" className="block font-medium text-body">
                  Especificação
                </label>
                <select
                  id="ds-spec"
                  value={spec}
                  onChange={(e) => setSpec(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 text-xs text-ink"
                >
                  <option value="proprietary-ds">Proprietária</option>
                  <option value="shadcn-registry">shadcn Registry</option>
                  <option value="npm-package">Pacote npm</option>
                  <option value="local-custom">Biblioteca local</option>
                </select>
              </div>

              <div>
                <label htmlFor="ds-scope" className="block font-medium text-body">
                  Prefixo de importação
                </label>
                <input
                  id="ds-scope"
                  required
                  value={packageScope}
                  onChange={(e) => setPackageScope(e.target.value)}
                  placeholder="@studio/ui ou @/components/ui"
                  className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 font-mono text-xs text-ink"
                />
              </div>

              <div>
                <label htmlFor="ds-styling" className="block font-medium text-body">
                  Estilização
                </label>
                <select
                  id="ds-styling"
                  value={styling}
                  onChange={(e) => setStyling(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 text-xs text-ink"
                >
                  <option value="tokens_css">Tokens e CSS próprio</option>
                  <option value="tailwind">Tailwind CSS v4</option>
                  <option value="css_modules">CSS Modules</option>
                  <option value="styled_components">Styled Components</option>
                  <option value="web_components">Web Components</option>
                </select>
              </div>
            </div>

            {spec === "shadcn-registry" && (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
                <div className="sm:col-span-8">
                  <label htmlFor="ds-reg-url" className="block font-medium text-body">
                    Registry URL / Arquivo <code>registry.json</code>
                  </label>
                  <input
                    id="ds-reg-url"
                    value={registryUrl}
                    onChange={(e) => {
                      setRegistryUrl(e.target.value);
                      setRegistryInput(e.target.value);
                    }}
                    placeholder="https://www.cupertino-ui.com/r/registry.json"
                    className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 font-mono text-[11px] text-ink"
                  />
                </div>
                <div className="sm:col-span-4">
                  <label htmlFor="ds-utils" className="block font-medium text-body">
                    Helper <code>cn()</code>
                  </label>
                  <input
                    id="ds-utils"
                    value={utilsImport}
                    onChange={(e) => setUtilsImport(e.target.value)}
                    placeholder="@/lib/utils"
                    className="mt-1 w-full rounded-lg border border-line bg-panel px-2.5 py-1.5 font-mono text-[11px] text-ink"
                  />
                </div>
              </div>
            )}
          </fieldset>

          {/* Built-in variants already select their primitives above. */}
          {!library && <fieldset className="space-y-2.5 rounded-xl border border-line bg-workspace p-3.5">
            <legend className="px-1.5 text-xs font-semibold text-body">
              Biblioteca de primitivos
            </legend>

            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {(
                [
                  ["proprietary", "Próprio do DS", "API própria"],
                  ["radix-ui", "Radix UI", "asChild"],
                  ["base-ui", "Base UI", "render prop"],
                  ["react-aria", "React Aria", "onPress"],
                  ["native", "HTML5 / WC", "semântico"],
                ] as const
              ).map(([id, label, sub]) => {
                const active = primitives === id;
                return (
                  <button
                    key={id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setPrimitives(id)}
                    className={`rounded-lg border px-2.5 py-2 text-left transition-colors ${
                      active
                        ? "border-accent/60 bg-selected text-accent"
                        : "border-line bg-panel text-body hover:border-edge"
                    }`}
                  >
                    <div className="font-semibold">{label}</div>
                    <div className="font-mono text-[10px] opacity-75">{sub}</div>
                  </button>
                );
              })}
            </div>

            <p className="text-[11px] leading-relaxed text-muted">
              {PRIMITIVE_HINT[primitives] ?? PRIMITIVE_HINT.native}
            </p>
          </fieldset>}

          {/* Brand & Accuracy Guidelines */}
          <div>
            <label
              htmlFor="ds-guidelines"
              className="flex items-center gap-1.5 font-medium text-body"
            >
              <Sparkles className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
              <span>Diretrizes de marca para o agente</span>
            </label>
            <textarea
              id="ds-guidelines"
              rows={4}
              value={promptGuidelines}
              onChange={(e) => setPromptGuidelines(e.target.value)}
              className="figmify-scroll mt-1 w-full rounded-xl border border-line bg-workspace p-2.5 font-mono text-[11px] leading-relaxed text-body"
            />
          </div>

          {/* Design Tokens Integration Summary (in Edit mode) */}
          {mode === "edit" && selectedProfile && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line bg-workspace p-3.5">
              <div className="min-w-0">
                <div className="text-[11px] font-semibold text-body">
                  Tokens do Design System
                </div>
                <p className="mt-0.5 text-[11px] text-muted">
                  Formato{" "}
                  <code className="font-mono text-body">
                    {selectedProfile.tokenConfig?.format ?? (selectedProfile.styling === "tailwind" ? "tailwind-v4" : "css-vars")}
                  </code>
                  {" · "}
                  {selectedProfile.referenceTokens.length} referência(s) ·{" "}
                  {selectedProfile.tokenConfig?.mappings.length ?? 0} vínculo(s) Figma → DS
                  {selectedProfile.tokenConfig?.targetFiles.length ? (
                    <>
                      {" · "}
                      <code className="font-mono text-body">
                        {selectedProfile.tokenConfig.targetFiles.join(", ")}
                      </code>
                    </>
                  ) : null}
                </p>
              </div>
              {onManageTokens && (
                <button
                  type="button"
                  onClick={() =>
                    void runAction(async () => {
                      if (await onManageTokens(selectedProfile.id)) dialogRef.current?.close();
                    })
                  }
                  className="flex shrink-0 items-center gap-1.5 rounded-lg bg-selected px-3 py-1.5 text-[11px] font-semibold text-accent hover:bg-accent/20"
                >
                  <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Gerenciar tokens com o agente</span>
                </button>
              )}
            </div>
          )}

          {/* Registry Importer & Quick-add Components (in Edit mode) */}
          {mode === "edit" && selectedProfile && (
            <div className="space-y-3 rounded-xl border border-line bg-workspace p-3.5">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold text-body">
                  Componentes ({selectedProfile.catalogComponents.length})
                </span>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {selectedProfile.catalogComponents.map((c) => (
                  <span
                    key={c.id}
                    title={componentImport(c)}
                    className="rounded-md border border-edge bg-panel px-2 py-0.5 font-mono text-[10px] text-success"
                  >
                    &lt;{c.name} /&gt;
                  </span>
                ))}
              </div>

              <p className="text-[11px] text-muted">Vincule os componentes às camadas em Code → Code Connect. Os arquivos React detectados no projeto também aparecem lá.</p>
              {spec === "shadcn-registry" && (
                <div className="flex gap-2 border-t border-line pt-2.5">
                  <input
                    aria-label="URL, caminho ou JSON do shadcn registry.json"
                    value={registryInput}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.preventDefault();
                        void runAction(handleImportRegistry);
                      }
                    }}
                    onChange={(e) => setRegistryInput(e.target.value)}
                    placeholder="Cole URL de registry.json, caminho local ou JSON bruto..."
                    className="flex-1 rounded-md border border-line bg-panel px-2.5 py-1.5 font-mono text-[11px] text-ink"
                  />
                  <button
                    type="button"
                    disabled={!registryInput.trim() && !registryUrl.trim()}
                    onClick={() => void runAction(handleImportRegistry)}
                    className="flex shrink-0 items-center gap-1.5 rounded-md bg-action px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
                  >
                    <Download className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Importar registry.json</span>
                  </button>
                </div>
              )}

              <div className="grid grid-cols-12 gap-2 border-t border-line pt-2.5"
                onKeyDown={(event) => {
                  if (event.key === "Enter" && event.target instanceof HTMLInputElement) {
                    event.preventDefault();
                    void runAction(handleQuickAddComp);
                  }
                }}>
                <input
                  aria-label="Nome do novo componente do DS"
                  placeholder="Componente React"
                  value={newCompName}
                  onChange={(e) => setNewCompName(e.target.value)}
                  className="col-span-5 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px]"
                />
                <input
                  aria-label="Caminho de importação do componente"
                  placeholder="Pacote ou caminho local"
                  value={newCompPath}
                  onChange={(e) => setNewCompPath(e.target.value)}
                  className="col-span-7 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px]"
                />
                <select
                  aria-label="Exportação do componente"
                  value={newCompExport}
                  onChange={(e) => setNewCompExport(e.target.value)}
                  className="col-span-5 rounded-md border border-line bg-panel px-2 py-1.5 text-[11px]"
                >
                  <option value="named">Exportação nomeada</option>
                  <option value="default">Exportação padrão</option>
                </select>
                <input
                  aria-label="Variantes separadas por vírgula"
                  placeholder="Variantes opcionais"
                  value={newCompVariants}
                  onChange={(e) => setNewCompVariants(e.target.value)}
                  className="col-span-4 rounded-md border border-line bg-panel px-2 py-1.5 font-mono text-[11px]"
                />
                <button
                  type="button"
                  onClick={() => void runAction(handleQuickAddComp)}
                  disabled={!newCompName.trim() || !newCompPath.trim()}
                  className="col-span-3 rounded-md bg-surface px-2 py-1.5 text-[11px] font-semibold text-accent hover:bg-hover disabled:opacity-40"
                >
                  + Cadastrar
                </button>
                <div className="col-span-12 break-all text-[11px] text-muted">
                  {newCompName.trim() && newCompPath.trim()
                    ? <code>{componentImport({ name: newCompName.trim(), importPath: newCompPath.trim(), exportType: newCompExport })}</code>
                    : "Use o caminho exato do import no projeto. O cadastro não instala pacotes."}
                </div>
              </div>
            </div>
          )}

          <div className="mt-auto flex items-center justify-end gap-2 border-t border-line pt-3.5">
            <button
              type="button"
              onClick={() => dialogRef.current?.close()}
              className="min-h-8 rounded-lg border border-line px-3.5 py-1.5 text-xs text-body hover:bg-surface"
            >
              Fechar
            </button>
            <button
              type="submit"
              className="min-h-8 rounded-lg bg-action px-4 py-1.5 text-xs font-semibold text-white hover:bg-action-hover"
            >
              {mode === "create"
                ? "Criar e ativar"
                : "Salvar alterações"}
            </button>
          </div>
        </form>
      </div>
    </dialog>
  );
}
