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
import type {
  CreateDesignSystemInput,
  DesignSystemProfile,
  DesignSystemSpec,
  DetectedShadcnConfig,
  ImportRegistryResponse,
  PrimitiveEngine,
  ScannedComponent,
  UpdateDesignSystemInput,
} from "../types";

interface DesignSystemsDialogProps {
  open: boolean;
  profiles: DesignSystemProfile[];
  activeId: string;
  detectedShadcn: DetectedShadcnConfig | null;
  onClose: () => void;
  onSelectActive: (id: string) => Promise<void>;
  onCreate: (input: CreateDesignSystemInput) => Promise<void>;
  onUpdate: (input: UpdateDesignSystemInput) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
  onAddComponent: (comp: ScannedComponent) => Promise<void>;
  onImportRegistry: (source: string) => Promise<ImportRegistryResponse>;
}

const PRIMITIVE_HINT: Record<string, string> = {
  proprietary:
    "Primitivos próprios do DS → API exclusiva documentada no Code Connect/Storybook (zero Radix, Base UI ou shadcn).",
  "material-ui":
    "Material UI / M3 → `variant` (contained/outlined/text), `slotProps`, `sx` na grade 8px e `theme.palette`.",
  "radix-ui":
    "Radix UI → composição polimórfica via `asChild`, estados via `data-[state=...]`.",
  "base-ui":
    "Base UI → composição via prop `render` (NÃO usa `asChild`), estados via `data-open` / `data-checked`.",
  "react-aria":
    "React Aria → eventos via `onPress`, estados via `data-hovered` / `data-pressed`.",
  native:
    "HTML5 / Web Components nativos → elementos semânticos (`<button>`, `<dialog>`, `popover`) sem wrapper externo.",
};

export function DesignSystemsDialog({
  open,
  profiles,
  activeId,
  detectedShadcn,
  onClose,
  onSelectActive,
  onCreate,
  onUpdate,
  onDelete,
  onAddComponent,
  onImportRegistry,
}: DesignSystemsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [mode, setMode] = useState<"edit" | "create">("edit");
  const [selectedId, setSelectedId] = useState<string>(activeId);

  // Layer 1: Design System / Visual Brand
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [brandColor, setBrandColor] = useState("#EC7000");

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
  const [importingReg, setImportingReg] = useState(false);
  const [newCompName, setNewCompName] = useState("");
  const [newCompVariants, setNewCompVariants] = useState("primary, secondary");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const selectedProfile =
    profiles.find((p) => p.id === selectedId) ?? profiles[0] ?? null;

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setSelectedId(activeId);
      setMode("edit");
      setFeedback(null);
      setErrorMsg(null);
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open, activeId]);

  useEffect(() => {
    if (mode === "edit" && selectedProfile) {
      setName(selectedProfile.name);
      setDescription(selectedProfile.description);
      setBrandColor(selectedProfile.brandColor);
      setSpec(selectedProfile.spec);
      setRegistryUrl(selectedProfile.registryUrl ?? "");
      setRegistryInput(selectedProfile.registryUrl ?? "");
      setPackageScope(selectedProfile.packageScope);
      setUtilsImport(selectedProfile.utilsImport ?? "");
      setPrimitives(selectedProfile.primitives);
      setStyling(selectedProfile.styling);
      setPromptGuidelines(selectedProfile.promptGuidelines);
    }
  }, [mode, selectedProfile]);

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
    setFeedback(null);
    setErrorMsg(null);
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
      setDescription("Stack proprietária e independente da organização.");
      setBrandColor("#EC7000");
      setSpec("proprietary-ds");
      setRegistryUrl("");
      setPackageScope("@meu-ds/ui");
      setUtilsImport("");
      setPrimitives("proprietary");
      setStyling("tokens_css");
      setPromptGuidelines(
        "- Stack proprietária independente: importe componentes exclusivamente do pacote oficial do Design System.\n- Utilize somente os Design Tokens oficiais da marca.\n- Garanta acessibilidade WCAG AA e navegação por teclado."
      );
      setCloneFromId("");
    }
  };

  const applyDetectedShadcn = () => {
    if (!detectedShadcn) return;
    setSpec("shadcn-registry");
    setPackageScope(detectedShadcn.uiAlias);
    if (detectedShadcn.utilsAlias) setUtilsImport(detectedShadcn.utilsAlias);
    const firstReg = Object.values(detectedShadcn.registries)[0];
    if (firstReg) setRegistryUrl(firstReg);
    setFeedback("Aliases do components.json aplicados ao formulário.");
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    setErrorMsg(null);
    try {
      if (mode === "create") {
        await onCreate({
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
        setMode("edit");
        setFeedback(`Design System "${name.trim()}" criado e ativado!`);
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
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleImportRegistry = async () => {
    const src = (registryInput || registryUrl).trim();
    if (!src || !selectedProfile) return;
    setImportingReg(true);
    setErrorMsg(null);
    setFeedback(null);
    try {
      if (selectedProfile.id !== activeId) {
        await onSelectActive(selectedProfile.id);
      }
      const res = await onImportRegistry(src);
      setFeedback(
        `${res.importedCount} componente(s) importado(s) do registry.json${
          res.detectedPrimitives
            ? ` · Primitivos detectados: ${res.detectedPrimitives}`
            : ""
        }.`
      );
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setImportingReg(false);
    }
  };

  const handleQuickAddComp = async () => {
    const clean = newCompName.trim().replace(/[^A-Za-z0-9_]/g, "");
    if (!clean || !selectedProfile) return;
    if (selectedProfile.id !== activeId) {
      await onSelectActive(selectedProfile.id);
    }
    const variants = newCompVariants
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const scope = selectedProfile.packageScope.trim().replace(/\/$/, "");
    const fileSlug =
      selectedProfile.spec === "shadcn-registry" ? clean.toLowerCase() : clean;
    await onAddComponent({
      id: `${selectedProfile.id}-${clean.toLowerCase()}-${Date.now()}`,
      name: clean,
      filePath: `src/components/ui/${fileSlug}.tsx`,
      importPath: scope ? `${scope}/${fileSlug}` : `@/components/ui/${fileSlug}`,
      exportType: "named",
      description: `Componente cadastrado no perfil ${selectedProfile.name}.`,
      props: [
        ...(variants.length > 0
          ? [
              {
                name: "variant",
                propType: variants.map((v) => `'${v}'`).join(" | "),
                required: false,
                options: variants,
                defaultValue: variants[0],
              },
            ]
          : []),
        {
          name: "children",
          propType: "ReactNode",
          required: false,
          options: [],
          defaultValue: clean,
        },
      ],
      storyFile: null,
      storybookId: null,
      sourcePreview: `import { ${clean} } from '${scope ? `${scope}/${fileSlug}` : `@/components/ui/${fileSlug}`}';`,
    });
    setNewCompName("");
    setFeedback(`Componente <${clean} /> adicionado ao catálogo de ${selectedProfile.name}.`);
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      style={{ maxWidth: "min(960px, calc(100vw - 32px))" }}
      className="ff-dialog"
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="flex items-center justify-between border-b border-[var(--ff-border)] px-5 py-3.5">
        <div className="flex items-center gap-2">
          <Layers className="h-4 w-4 text-indigo-400" aria-hidden="true" />
          <h1 id={titleId} className="text-sm font-semibold text-slate-100">
            Perfis de Design System — Modelagem em 3 Camadas
          </h1>
        </div>
        <button
          type="button"
          aria-label="Fechar gerenciador de Design Systems"
          onClick={() => dialogRef.current?.close()}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-slate-800 hover:text-white"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <div className="flex min-h-[540px] max-h-[78vh] overflow-hidden">
        {/* Left Profile List */}
        <div className="flex w-68 shrink-0 flex-col border-r border-[var(--ff-border)] bg-[#0d1019] p-3">
          <button
            type="button"
            autoFocus
            onClick={() => startCreate()}
            className="mb-3 flex min-h-8 w-full items-center justify-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Novo Design System</span>
          </button>

          <ul className="ff-scroll flex-1 space-y-1.5 overflow-y-auto">
            {profiles.map((p) => {
              const isSelected = mode === "edit" && selectedId === p.id;
              const isActive = activeId === p.id;
              return (
                <li key={p.id}>
                  <button
                    type="button"
                    onClick={() => {
                      setMode("edit");
                      setSelectedId(p.id);
                      setFeedback(null);
                      setErrorMsg(null);
                    }}
                    className={`flex w-full flex-col gap-1 rounded-xl border p-2.5 text-left text-xs transition-colors ${
                      isSelected
                        ? "border-indigo-500/70 bg-indigo-600/15 text-white"
                        : "border-transparent bg-[#141824] text-slate-300 hover:border-slate-700"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="flex min-w-0 items-center gap-2 font-semibold">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-white/25"
                          style={{ backgroundColor: p.brandColor }}
                        />
                        <span className="truncate">{p.name}</span>
                      </span>
                      {isActive && (
                        <span className="rounded bg-emerald-500/20 px-1.5 py-0.5 text-[9px] font-semibold uppercase text-emerald-300">
                          Ativo
                        </span>
                      )}
                    </div>
                    <div className="flex flex-wrap gap-1 font-mono text-[9px]">
                      <span className="rounded bg-slate-800 px-1.5 py-0.5 text-sky-300">
                        {p.spec}
                      </span>
                      <span className="rounded bg-slate-800 px-1.5 py-0.5 text-violet-300">
                        {p.primitives}
                      </span>
                    </div>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>

        {/* Right 3-Layer Editor Form */}
        <form
          onSubmit={handleSave}
          className="ff-scroll flex flex-1 flex-col gap-4 overflow-y-auto p-5 text-xs"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-sm font-semibold text-slate-100">
                {mode === "create"
                  ? "Criar Novo Design System"
                  : selectedProfile?.name}
              </h2>
              <p className="text-[11px] text-slate-400">
                Separe a identidade visual (Marca), a spec de distribuição (ex: shadcn Registry vs NPM) e o motor de primitivos (Radix vs Base UI).
              </p>
            </div>

            {mode === "edit" && selectedProfile && (
              <div className="flex items-center gap-1.5">
                {selectedProfile.id !== activeId && (
                  <button
                    type="button"
                    onClick={() => onSelectActive(selectedProfile.id)}
                    className="flex min-h-7 items-center gap-1 rounded-lg bg-emerald-600 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-emerald-500"
                  >
                    <Check className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Usar este DS</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => startCreate(selectedProfile)}
                  className="flex min-h-7 items-center gap-1 rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-1 text-[11px] text-slate-200 hover:border-slate-500"
                >
                  <Copy className="h-3 w-3" aria-hidden="true" />
                  <span>Clonar</span>
                </button>
                {!selectedProfile.isBuiltin && (
                  <button
                    type="button"
                    onClick={async () => {
                      await onDelete(selectedProfile.id);
                      setSelectedId(profiles[0]?.id ?? "shadcn-ui");
                    }}
                    aria-label={`Excluir ${selectedProfile.name}`}
                    className="flex h-7 w-7 items-center justify-center rounded-lg border border-rose-500/35 text-rose-300 hover:bg-rose-500/15"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                )}
              </div>
            )}
          </div>

          {detectedShadcn && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-200">
              <span>
                <code>components.json</code> detectado no repositório (ui: <code>{detectedShadcn.uiAlias}</code>)
              </span>
              <button
                type="button"
                onClick={applyDetectedShadcn}
                className="rounded bg-emerald-600 px-2 py-0.5 text-[10px] font-semibold text-white hover:bg-emerald-500"
              >
                Aplicar aliases
              </button>
            </div>
          )}

          {feedback && (
            <div
              role="status"
              className="rounded-lg border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-emerald-200"
            >
              {feedback}
            </div>
          )}

          {errorMsg && (
            <div
              role="alert"
              className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-rose-200"
            >
              {errorMsg}
            </div>
          )}

          {mode === "create" && (
            <div>
              <label htmlFor="ds-clone" className="block font-medium text-slate-300">
                Base inicial (opcional)
              </label>
              <select
                id="ds-clone"
                value={cloneFromId}
                onChange={(e) => setCloneFromId(e.target.value)}
                className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#0b0d14] px-2.5 py-2 text-xs text-slate-100"
              >
                <option value="">Começar do zero</option>
                {profiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    Clonar de: {p.name} ({p.spec} + {p.primitives})
                  </option>
                ))}
              </select>
            </div>
          )}

          {/* LAYER 1: Design System / Visual Brand */}
          <fieldset className="space-y-3 rounded-xl border border-[var(--ff-border)] bg-[#0d1019] p-3.5">
            <legend className="px-1.5 text-[10px] font-semibold uppercase tracking-wider text-indigo-300">
              Camada 1 · Design System (Marca &amp; Visual)
            </legend>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
              <div className="sm:col-span-5">
                <label htmlFor="ds-name" className="block font-medium text-slate-300">
                  Nome do Design System
                </label>
                <input
                  id="ds-name"
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="ex: Cupertino UI, Banco Laranja DS"
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 text-xs text-slate-100"
                />
              </div>

              <div className="sm:col-span-5">
                <label htmlFor="ds-desc" className="block font-medium text-slate-300">
                  Descrição
                </label>
                <input
                  id="ds-desc"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 text-xs text-slate-100"
                />
              </div>

              <div className="sm:col-span-2">
                <label htmlFor="ds-color" className="block font-medium text-slate-300">
                  Cor Marca
                </label>
                <input
                  id="ds-color"
                  type="color"
                  value={brandColor}
                  onChange={(e) => setBrandColor(e.target.value)}
                  className="mt-1 h-8 w-full cursor-pointer rounded border border-[var(--ff-border)] bg-[#141824] p-0.5"
                />
              </div>
            </div>
          </fieldset>

          {/* LAYER 2: Architecture / Spec */}
          <fieldset className="space-y-3 rounded-xl border border-[var(--ff-border)] bg-[#0d1019] p-3.5">
            <legend className="px-1.5 text-[10px] font-semibold uppercase tracking-wider text-sky-300">
              Camada 2 · Arquitetura / Spec de Distribuição
            </legend>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <div>
                <label htmlFor="ds-spec" className="block font-medium text-slate-300">
                  Especificação
                </label>
                <select
                  id="ds-spec"
                  value={spec}
                  onChange={(e) => setSpec(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 text-xs text-slate-100"
                >
                  <option value="proprietary-ds">Stack Proprietária Independente</option>
                  <option value="material-design">Google Material Design 3 / MUI</option>
                  <option value="shadcn-registry">shadcn Registry (Open-Code)</option>
                  <option value="npm-package">Pacote NPM (@org/ui)</option>
                  <option value="local-custom">Biblioteca Local Custom</option>
                </select>
              </div>

              <div>
                <label htmlFor="ds-scope" className="block font-medium text-slate-300">
                  Prefixo de Import
                </label>
                <input
                  id="ds-scope"
                  required
                  value={packageScope}
                  onChange={(e) => setPackageScope(e.target.value)}
                  placeholder="@banco-laranja/ui, @mui/material ou @/components/ui"
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 font-mono text-xs text-slate-100"
                />
              </div>

              <div>
                <label htmlFor="ds-styling" className="block font-medium text-slate-300">
                  Estilização
                </label>
                <select
                  id="ds-styling"
                  value={styling}
                  onChange={(e) => setStyling(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 text-xs text-slate-100"
                >
                  <option value="tokens_css">Design Tokens + CSS Próprio (sem Tailwind)</option>
                  <option value="mui_sx">MUI sx / Emotion Theme</option>
                  <option value="tailwind">Tailwind CSS v4 (cva / cn)</option>
                  <option value="css_modules">CSS Modules (*.module.css)</option>
                  <option value="styled_components">Styled Components / Emotion</option>
                  <option value="web_components">Web Components / Shadow DOM</option>
                </select>
              </div>
            </div>

            {spec === "shadcn-registry" && (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
                <div className="sm:col-span-8">
                  <label htmlFor="ds-reg-url" className="block font-medium text-slate-300">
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
                    className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 font-mono text-[11px] text-slate-100"
                  />
                </div>
                <div className="sm:col-span-4">
                  <label htmlFor="ds-utils" className="block font-medium text-slate-300">
                    Helper <code>cn()</code>
                  </label>
                  <input
                    id="ds-utils"
                    value={utilsImport}
                    onChange={(e) => setUtilsImport(e.target.value)}
                    placeholder="@/lib/utils"
                    className="mt-1 w-full rounded-lg border border-[var(--ff-border)] bg-[#141824] px-2.5 py-1.5 font-mono text-[11px] text-slate-100"
                  />
                </div>
              </div>
            )}
          </fieldset>

          {/* LAYER 3: Headless Primitives Engine */}
          <fieldset className="space-y-2.5 rounded-xl border border-[var(--ff-border)] bg-[#0d1019] p-3.5">
            <legend className="px-1.5 text-[10px] font-semibold uppercase tracking-wider text-violet-300">
              Camada 3 · Motor de Primitivos Headless
            </legend>

            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {(
                [
                  ["proprietary", "Próprio do DS", "API própria"],
                  ["material-ui", "Material UI / M3", "sx / slotProps"],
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
                    onClick={() => setPrimitives(id)}
                    className={`rounded-lg border px-2.5 py-2 text-left transition-colors ${
                      active
                        ? "border-violet-500 bg-violet-500/20 text-white"
                        : "border-[var(--ff-border)] bg-[#141824] text-slate-300 hover:border-slate-600"
                    }`}
                  >
                    <div className="font-semibold">{label}</div>
                    <div className="font-mono text-[10px] opacity-75">{sub}</div>
                  </button>
                );
              })}
            </div>

            <p className="rounded-lg bg-[#141824] px-2.5 py-1.5 font-mono text-[10px] text-violet-200">
              Regra automática para o Devin: {PRIMITIVE_HINT[primitives] ?? PRIMITIVE_HINT.native}
            </p>
          </fieldset>

          {/* Brand & Accuracy Guidelines */}
          <div>
            <label
              htmlFor="ds-guidelines"
              className="flex items-center gap-1.5 font-medium text-slate-200"
            >
              <Sparkles className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
              <span>Diretrizes de Marca &amp; Acurácia (injetadas via ACP + MCP)</span>
            </label>
            <textarea
              id="ds-guidelines"
              rows={4}
              value={promptGuidelines}
              onChange={(e) => setPromptGuidelines(e.target.value)}
              className="ff-scroll mt-1 w-full rounded-xl border border-[var(--ff-border)] bg-[#0b0d14] p-2.5 font-mono text-[11px] leading-relaxed text-slate-200"
            />
          </div>

          {/* Registry Importer & Quick-add Components (in Edit mode) */}
          {mode === "edit" && selectedProfile && (
            <div className="space-y-3 rounded-xl border border-[var(--ff-border)] bg-[#0d1019] p-3.5">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold text-slate-300">
                  Catálogo de Componentes do Perfil ({selectedProfile.catalogComponents.length})
                </span>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {selectedProfile.catalogComponents.map((c) => (
                  <span
                    key={c.id}
                    className="rounded-md border border-slate-700 bg-[#161925] px-2 py-0.5 font-mono text-[10px] text-emerald-300"
                  >
                    &lt;{c.name} /&gt;
                  </span>
                ))}
              </div>

              {spec === "shadcn-registry" && (
                <div className="flex gap-2 border-t border-[var(--ff-border)] pt-2.5">
                  <input
                    aria-label="URL, caminho ou JSON do shadcn registry.json"
                    value={registryInput}
                    onChange={(e) => setRegistryInput(e.target.value)}
                    placeholder="Cole URL de registry.json, caminho local ou JSON bruto..."
                    className="flex-1 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2.5 py-1.5 font-mono text-[11px] text-slate-100"
                  />
                  <button
                    type="button"
                    disabled={importingReg || !registryInput.trim()}
                    onClick={handleImportRegistry}
                    className="flex shrink-0 items-center gap-1.5 rounded-md bg-sky-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-sky-500 disabled:opacity-40"
                  >
                    <Download className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{importingReg ? "Importando..." : "Importar registry.json"}</span>
                  </button>
                </div>
              )}

              <div className="grid grid-cols-12 gap-2 border-t border-[var(--ff-border)] pt-2.5">
                <input
                  aria-label="Nome do novo componente do DS"
                  placeholder="Cadastrar componente manual (ex: Window)"
                  value={newCompName}
                  onChange={(e) => setNewCompName(e.target.value)}
                  className="col-span-5 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px]"
                />
                <input
                  aria-label="Variantes separadas por vírgula"
                  placeholder="Variantes (ex: primary, secondary)"
                  value={newCompVariants}
                  onChange={(e) => setNewCompVariants(e.target.value)}
                  className="col-span-4 rounded-md border border-[var(--ff-border)] bg-[#161925] px-2 py-1.5 font-mono text-[11px]"
                />
                <button
                  type="button"
                  onClick={handleQuickAddComp}
                  disabled={!newCompName.trim()}
                  className="col-span-3 rounded-md bg-slate-800 px-2 py-1.5 text-[11px] font-semibold text-indigo-300 hover:bg-slate-700 disabled:opacity-40"
                >
                  + Cadastrar
                </button>
              </div>
            </div>
          )}

          <div className="mt-auto flex items-center justify-end gap-2 border-t border-[var(--ff-border)] pt-3.5">
            <button
              type="button"
              onClick={() => dialogRef.current?.close()}
              className="min-h-8 rounded-lg border border-[var(--ff-border)] px-3.5 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
            >
              Fechar
            </button>
            <button
              type="submit"
              className="min-h-8 rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              {mode === "create"
                ? "Criar e Ativar Design System"
                : "Salvar Alterações"}
            </button>
          </div>
        </form>
      </div>
    </dialog>
  );
}
