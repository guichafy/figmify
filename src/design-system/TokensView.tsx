import { TokenMatches } from "./GroundingReport";
import { FormulaEditor, formulaAt } from "./FormulaEditor";
import type { ColorFormula } from "../types";
import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Download,
  FolderSearch,
  Layers,
  Link2,
  LoaderCircle,
  Palette,
  Pencil,
  Redo2,
  RefreshCw,
  Save,
  Search,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Undo2,
  WandSparkles,
  X,
} from "lucide-react";
import type { Turn } from "../agent/turn";
import { api } from "../lib/tauri";
import {
  defaultTokenExportPath,
  extractTokenProposal,
  isEditableFigmaVariable,
  mergeProposalIntoTokenConfig,
  normalizeHexForColorInput,
  parseVariableEditValue,
  resolveVariableValueType,
  suggestTokenMappings,
} from "../lib/tokenConfig";
import { TokenSuggestions } from "./TokenSuggestions";
import type {
  DesignIRDocument,
  DesignSystemProfile,
  DesignSystemTokenConfig,
  DesignToken,
  HistoryStatus,
  ParsedFigDocument,
  RepoTokensScan,
  TokenExportBundle,
  TokenMappingEntry,
  TokenProposal,
  UpdateDsTokenConfigInput,
} from "../types";

export interface FigmaVariableEditInput {
  docId: string;
  collection: string;
  variableName: string;
  valueType: string;
  mode: string;
  value: string | number | boolean | { formula: ColorFormula };
}

interface TokensViewProps {
  initialFilter?: string;
  error: string | null;
  onRetry: () => void;
  notify: (message: string) => void;
  onUseInAgent: () => void;
  onAskDevinTokens: (kind: "tokens_suggest" | "tokens_configure", prompt: string) => void;
  onToggleAgent: () => void;
  onSelectRepo: () => void;
  onOpenDesignSystems: () => void;
  onOpenShadcnTheme?: () => void;
  onSaveTokenConfig: (input: UpdateDsTokenConfigInput) => Promise<void>;
  onSyncFigmaToDs: () => Promise<void>;
  onExportTokensFile: (relativePath: string, content: string) => Promise<void>;
  onUpdateVariable?: (input: FigmaVariableEditInput) => Promise<void>;
  onUndoDoc?: (docId: string) => Promise<void>;
  onRedoDoc?: (docId: string) => Promise<void>;
  documents?: ParsedFigDocument[];
  historyByDoc?: Record<string, HistoryStatus>;
  lastEditedDocId?: string | null;
  pendingCodeSync?: boolean;
  activeDesignSystem?: DesignSystemProfile | null;
  targetRepoPath: string | null;
  bundle: TokenExportBundle | null;
  frameIr: DesignIRDocument | null;
  agentTurns: Turn[];
  agentOpen: boolean;
  agentBusy: boolean;
}

type TokenFilter = "used" | "all" | "figma" | "mapped" | "unmapped" | "profile" | "observed";

function defaultConfigFor(ds?: DesignSystemProfile | null): DesignSystemTokenConfig {
  if (ds?.tokenConfig) return ds.tokenConfig;
  return {
    format: ds?.styling === "tailwind" ? "tailwind-v4" : "css-vars",
    targetFiles: [],
    cssPrefix: null,
    modeStrategy: ds?.styling === "tailwind" ? "class-dark" : "none",
    mappings: [],
    notes: null,
  };
}

function sourceLabel(kind?: string): string {
  switch (kind) {
    case "figma_variable":
      return "Variável .fig";
    case "figma_style":
      return "Estilo .fig";
    case "inferred_layer":
      return "Inferido";
    case "profile":
      return "Perfil DS";
    case "repo":
      return "Repositório";
    default:
      return "Token";
  }
}

function actionLabel(action: TokenProposal["mappings"][number]["action"]): string {
  switch (action) {
    case "map_existing":
      return "Mapear existente";
    case "create_in_code":
      return "Criar no código";
    case "update_value":
      return "Atualizar valor";
  }
}

export function TokensView({
  initialFilter = "",
  error,
  onRetry,
  notify,
  onUseInAgent,
  onAskDevinTokens,
  onToggleAgent,
  onSelectRepo,
  onOpenDesignSystems,
  onOpenShadcnTheme,
  onSaveTokenConfig,
  onSyncFigmaToDs,
  onExportTokensFile,
  onUpdateVariable,
  onUndoDoc,
  onRedoDoc,
  documents = [],
  historyByDoc = {},
  lastEditedDocId = null,
  pendingCodeSync = false,
  activeDesignSystem,
  targetRepoPath,
  bundle,
  frameIr,
  agentTurns,
  agentOpen,
  agentBusy,
}: TokensViewProps) {
  const savedConfig = useMemo(() => defaultConfigFor(activeDesignSystem), [activeDesignSystem]);

  const isShadcnProfile = activeDesignSystem?.spec === "shadcn-registry";
  const [exportFormat, setExportFormat] = useState<"tailwind" | "shadcn" | "css" | "dtcg">(
    isShadcnProfile
      ? "shadcn"
      : activeDesignSystem && activeDesignSystem.styling !== "tailwind"
        ? "css"
        : "tailwind",
  );
  // Without a choice, starts with what the screens use.
  const [chosenFilter, setFilter] = useState<TokenFilter | null>(
    initialFilter.startsWith("#") ? "observed" : initialFilter ? "all" : null,
  );
  const [search, setSearch] = useState(initialFilter);
  const [selectedMode, setSelectedMode] = useState<string>("default");
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [savingConfig, setSavingConfig] = useState(false);
  const [syncingFigma, setSyncingFigma] = useState(false);
  const [scanResult, setScanResult] = useState<RepoTokensScan | null>(null);
  const [dismissedTurnIds, setDismissedTurnIds] = useState<Record<string, boolean>>({});

  // Editable tokenConfig draft (kept inside the collapsible Advanced panel for power users)
  const [cfgFormat, setCfgFormat] = useState(savedConfig.format);
  const [cfgModeStrategy, setCfgModeStrategy] = useState(savedConfig.modeStrategy);
  const [cfgTargetFiles, setCfgTargetFiles] = useState(savedConfig.targetFiles.join(", "));
  const [cfgCssPrefix, setCfgCssPrefix] = useState(savedConfig.cssPrefix ?? "");
  const [cfgNotes, setCfgNotes] = useState(savedConfig.notes ?? "");

  // Inline row editing state for manual mapping tweaks
  const [editingRow, setEditingRow] = useState<{
    tokenName: string;
    codeToken: string;
    usageHint: string;
  } | null>(null);

  // Inline live editing state for Figma `.fig` variable values
  const [editingValue, setEditingValue] = useState<{
    tokenId: string;
    mode: string;
    draft: string;
    boolDraft: boolean;
    formula?: ColorFormula;
    error: string | null;
  } | null>(null);
  const [savingVariable, setSavingVariable] = useState(false);

  const allTokens = bundle?.tokens ?? [];
  const observedTokens = bundle?.observedTokens ?? [];
  const usedCount = useMemo(() => allTokens.filter((token) => token.inUse).length, [allTokens]);
  const filter = chosenFilter ?? (usedCount > 0 ? "used" : "all");
  const [exportEverything, setExportEverything] = useState(false);
  const [everything, setEverything] = useState<TokenExportBundle | null>(null);
  const [suggestionsHidden, setSuggestionsHidden] = useState(false);
  const formalTokens = useMemo(
    () => allTokens.filter((t) => t.sourceKind === "figma_variable" || t.sourceKind === "figma_style"),
    [allTokens],
  );
  const profileTokensCount = useMemo(
    () => allTokens.filter((t) => t.sourceKind === "profile").length,
    [allTokens],
  );

  useEffect(() => {
    if (!activeDesignSystem) return;
    setExportFormat(
      activeDesignSystem.spec === "shadcn-registry"
        ? "shadcn"
        : activeDesignSystem.styling === "tailwind"
          ? "tailwind"
          : "css",
    );
  }, [activeDesignSystem?.id, activeDesignSystem?.spec, activeDesignSystem?.styling]);

  useEffect(() => {
    setCfgFormat(savedConfig.format);
    setCfgModeStrategy(savedConfig.modeStrategy);
    setCfgTargetFiles(savedConfig.targetFiles.join(", "));
    setCfgCssPrefix(savedConfig.cssPrefix ?? "");
    setCfgNotes(savedConfig.notes ?? "");
    setEditingRow(null);
  }, [activeDesignSystem?.id, savedConfig]);

  useEffect(() => {
    setScanResult(null);
  }, [targetRepoPath, activeDesignSystem?.id]);

  useEffect(() => {
    if (!initialFilter) return;
    setSearch(initialFilter);
    setFilter(initialFilter.startsWith("#") ? "observed" : "all");
  }, [initialFilter]);

  useEffect(() => {
    setSuggestionsHidden(false);
  }, [activeDesignSystem?.id]);

  useEffect(() => {
    setEverything(null);
    if (!exportEverything || !bundle) return;
    let current = true;
    api.getDesignTokens(true).then(
      (whole) => current && setEverything(whole),
      (err) => {
        if (!current) return;
        setExportEverything(false);
        notify(`Não foi possível exportar todos os tokens: ${String(err)}`);
      },
    );
    return () => {
      current = false;
    };
  }, [exportEverything, bundle]);

  // Automatically show observed layer values when there are no formal tokens yet,
  // avoiding an empty table on pasted frames or `.fig` files without Variables/Styles.
  useEffect(() => {
    if (allTokens.length === 0 && observedTokens.length > 0 && filter === "all") {
      setFilter("observed");
    } else if (allTokens.length > 0 && filter === "observed" && observedTokens.length === 0) {
      setFilter("all");
    }
  }, [allTokens.length, observedTokens.length, filter]);

  // Detect the latest valid ACP token proposal across the Canvas and Code chats
  const latestProposal = useMemo(() => {
    for (let i = agentTurns.length - 1; i >= 0; i--) {
      const turn = agentTurns[i];
      if (turn.error || dismissedTurnIds[turn.id]) continue;
      // The result has the links that complete the proposal, so it is only ready with it.
      if (turn.result?.stopReason !== "end_turn") continue;
      const proposal = extractTokenProposal(turn.response, turn.result.tokenBaseline);
      if (proposal) return { turnId: turn.id, proposal };
    }
    return null;
  }, [agentTurns, dismissedTurnIds]);

  const availableModes = useMemo(() => {
    const modes = new Set<string>();
    for (const tok of allTokens) {
      for (const m of Object.keys(tok.modeValues ?? {})) {
        modes.add(m);
      }
    }
    return [...modes];
  }, [allTokens]);

  const mappedByFigmaName = useMemo(() => {
    const map = new Map<string, TokenMappingEntry>();
    for (const entry of savedConfig.mappings) {
      map.set(entry.figmaTokenName.trim().toLowerCase(), entry);
    }
    return map;
  }, [savedConfig.mappings]);

  const mappedCount = useMemo(
    () =>
      allTokens.filter(
        (t) => Boolean(t.mappedCodeToken) || mappedByFigmaName.has(t.name.toLowerCase()),
      ).length,
    [allTokens, mappedByFigmaName],
  );

  const filteredTokens = useMemo(() => {
    const q = search.trim().toLowerCase();
    return allTokens.filter((tok) => {
      const isFigma = tok.sourceKind === "figma_variable" || tok.sourceKind === "figma_style";
      const isMapped = Boolean(tok.mappedCodeToken) || mappedByFigmaName.has(tok.name.toLowerCase());
      if (filter === "used" && !tok.inUse) return false;
      if (filter === "figma" && !isFigma) return false;
      if (filter === "mapped" && !isMapped) return false;
      if (filter === "unmapped" && isMapped) return false;
      if (filter === "profile" && tok.sourceKind !== "profile") return false;
      if (!q) return true;
      return (
        tok.name.toLowerCase().includes(q) ||
        tok.cssVar.toLowerCase().includes(q) ||
        tok.value.toLowerCase().includes(q) ||
        (tok.mappedCodeToken?.toLowerCase().includes(q) ?? false) ||
        (tok.collection?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [allTokens, filter, mappedByFigmaName, search]);

  const filteredObserved = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return observedTokens;
    return observedTokens.filter(
      (obs) =>
        obs.value.toLowerCase().includes(q) ||
        obs.roles.some((r) => r.toLowerCase().includes(q)) ||
        obs.sampleLayers.some((l) => l.toLowerCase().includes(q)),
    );
  }, [observedTokens, search]);

  const suggestions = useMemo(
    () => (isShadcnProfile && !suggestionsHidden ? suggestTokenMappings(allTokens, savedConfig.mappings) : []),
    [allTokens, isShadcnProfile, savedConfig.mappings, suggestionsHidden],
  );

  const configDirty =
    cfgFormat !== savedConfig.format ||
    cfgModeStrategy !== savedConfig.modeStrategy ||
    cfgTargetFiles.trim() !== savedConfig.targetFiles.join(", ") ||
    cfgCssPrefix.trim() !== (savedConfig.cssPrefix ?? "") ||
    cfgNotes.trim() !== (savedConfig.notes ?? "");

  if (!bundle) {
    return (
      <section className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-xs text-muted">
        {error ? (
          <>
            <p role="alert" className="max-w-lg break-words text-danger">
              Não foi possível carregar os tokens. {error}
            </p>
            <button
              onClick={onRetry}
              className="rounded-lg border border-line bg-panel px-3 py-2 text-ink hover:bg-surface"
            >
              Tentar novamente
            </button>
          </>
        ) : (
          <p role="status">Carregando tokens…</p>
        )}
      </section>
    );
  }

  const exported = (exportEverything && everything) || bundle;
  const loadingExport = exportEverything && !everything;
  const codeContent =
    exportFormat === "shadcn"
      ? exported.shadcnCss || exported.tailwindTheme
      : exportFormat === "tailwind"
        ? exported.tailwindTheme
        : exportFormat === "css"
          ? exported.cssVariables
          : exported.dtcgJson;

  const targetFile = defaultTokenExportPath(savedConfig, exportFormat);
  const drifts = frameIr?.audit.driftFindings ?? [];
  const reviewsSuggestions = suggestions.length > 0 && !latestProposal;
  const needsSetupGuide = savedConfig.mappings.length === 0 && !latestProposal && !agentOpen && !reviewsSuggestions;

  const displayValue = (tok: DesignToken) => {
    if (selectedMode !== "default" && tok.modeValues?.[selectedMode]) {
      return tok.modeValues[selectedMode];
    }
    return tok.value;
  };

  const historyTargetDocId = (() => {
    if (lastEditedDocId && historyByDoc[lastEditedDocId]) return lastEditedDocId;
    const variableDocIds = new Set(
      formalTokens
        .map((t) => t.sourceDocId)
        .filter((id): id is string => Boolean(id)),
    );
    for (const docId of variableDocIds) {
      const h = historyByDoc[docId];
      if (h && (h.canUndo || h.canRedo)) return docId;
    }
    return lastEditedDocId;
  })();
  const tokenDocHistory = historyTargetDocId ? historyByDoc[historyTargetDocId] ?? null : null;
  const tokenDocName = historyTargetDocId
    ? documents.find((d) => d.id === historyTargetDocId)?.name ??
      formalTokens.find((t) => t.sourceDocId === historyTargetDocId)?.sourceDoc ??
      "documento .fig"
    : null;

  const startEditingVariable = (tok: DesignToken) => {
    const modeNames = Object.keys(tok.modeValues ?? {});
    const targetMode =
      selectedMode !== "default" && tok.modeValues?.[selectedMode] !== undefined
        ? selectedMode
        : modeNames[0] ?? "default";
    const initialVal =
      (targetMode !== "default" ? tok.modeValues?.[targetMode] : undefined) ?? tok.value;
    setEditingRow(null);
    setEditingValue({
      tokenId: tok.id,
      mode: targetMode,
      formula: formulaAt(documents.find((d) => d.id === tok.sourceDocId), tok, targetMode),
      draft: initialVal,
      boolDraft: initialVal.trim().toLowerCase() === "true",
      error: null,
    });
  };

  const handleSaveVariableValue = async (tok: DesignToken) => {
    if (!editingValue || !onUpdateVariable || !tok.sourceDocId) return;
    const valueType = resolveVariableValueType(tok);
    const parsed = editingValue.formula ? { ok: true as const, value: { formula: editingValue.formula } } : parseVariableEditValue(
      valueType,
      valueType === "BOOLEAN" ? editingValue.boolDraft : editingValue.draft,
    );
    if (!parsed.ok) {
      setEditingValue({ ...editingValue, error: parsed.error });
      return;
    }
    setSavingVariable(true);
    try {
      await onUpdateVariable({
        docId: tok.sourceDocId,
        collection: tok.collectionId || tok.collection,
        variableName: tok.name,
        valueType,
        mode: editingValue.mode,
        value: parsed.value,
      });
      setEditingValue(null);
      const modeHint = editingValue.mode === "default" ? "" : ` (${editingValue.mode})`;
      notify(`Token ${tok.name}${modeHint} atualizado no Figma.`);
    } catch (err) {
      setEditingValue({ ...editingValue, error: String(err) });
    } finally {
      setSavingVariable(false);
    }
  };

  const handleScanRepo = async () => {
    if (!targetRepoPath) {
      notify("Selecione um repositório antes de detectar os tokens.");
      return;
    }
    setScanning(true);
    try {
      const scan = await api.scanRepoTokens();
      setScanResult(scan);
      notify(
        `${scan.repoTokens.length} token(s) encontrados em ${scan.targetFiles.length} arquivo(s) · ${scan.suggestedMappings.length} vínculo(s) sugerido(s).`,
      );
    } catch (err) {
      notify(`Falha ao escanear tokens do repositório: ${String(err)}`);
    } finally {
      setScanning(false);
    }
  };

  const handleApplyScanResult = async () => {
    if (!scanResult) return;
    setSavingConfig(true);
    try {
      const merged = new Map<string, TokenMappingEntry>();
      for (const m of savedConfig.mappings) {
        merged.set(m.figmaTokenName.toLowerCase(), m);
      }
      for (const s of scanResult.suggestedMappings) {
        if (!merged.has(s.figmaTokenName.toLowerCase())) {
          merged.set(s.figmaTokenName.toLowerCase(), s);
        }
      }
      await onSaveTokenConfig({
        tokenConfig: {
          format: scanResult.detectedFormat,
          targetFiles:
            scanResult.targetFiles.length > 0 ? scanResult.targetFiles : savedConfig.targetFiles,
          cssPrefix: scanResult.cssPrefix ?? savedConfig.cssPrefix,
          modeStrategy: scanResult.detectedModeStrategy,
          mappings: [...merged.values()],
          notes: savedConfig.notes,
        },
      });
      notify("Detecção local aplicada ao Design System ativo.");
    } catch (err) {
      notify(`Falha ao aplicar detecção: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const handleSaveConfigForm = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingConfig(true);
    try {
      const files = cfgTargetFiles
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      await onSaveTokenConfig({
        tokenConfig: {
          format: cfgFormat,
          targetFiles: files,
          cssPrefix: cfgCssPrefix.trim() || null,
          modeStrategy: cfgModeStrategy,
          mappings: savedConfig.mappings,
          notes: cfgNotes.trim() || null,
        },
      });
      notify(`Configuração de tokens salva em ${activeDesignSystem?.name ?? "Design System"}.`);
    } catch (err) {
      notify(`Falha ao salvar configuração de tokens: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const handleSaveRowMapping = async (tok: DesignToken) => {
    if (!editingRow || !editingRow.codeToken.trim()) return;
    setSavingConfig(true);
    try {
      const nextMappings = savedConfig.mappings.filter(
        (m) => m.figmaTokenName.toLowerCase() !== tok.name.toLowerCase(),
      );
      nextMappings.push({
        id: `manual-${tok.cssVar.replace(/^--/, "")}`,
        figmaTokenName: tok.name,
        figmaCollection: tok.collection || null,
        tokenType: tok.tokenType,
        codeToken: editingRow.codeToken.trim(),
        usageHint: editingRow.usageHint.trim() || null,
        modeValues: tok.modeValues ?? {},
        source: "manual",
        notes: null,
      });
      await onSaveTokenConfig({
        tokenConfig: { ...savedConfig, mappings: nextMappings },
      });
      setEditingRow(null);
      notify(`Vínculo salvo: ${tok.name} → ${editingRow.codeToken.trim()}`);
    } catch (err) {
      notify(`Falha ao salvar vínculo: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const handleAcceptSuggestions = async (accepted: TokenMappingEntry[]) => {
    setSavingConfig(true);
    try {
      await onSaveTokenConfig({
        tokenConfig: { ...savedConfig, mappings: [...savedConfig.mappings, ...accepted] },
      });
      // What was left out of the review was refused.
      setSuggestionsHidden(true);
      notify(`${accepted.length} vínculo${accepted.length === 1 ? " salvo" : "s salvos"} no Design System.`);
    } catch (err) {
      notify(`Falha ao salvar os vínculos: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const handleDeleteRowMapping = async (figmaTokenName: string) => {
    setSavingConfig(true);
    try {
      const nextMappings = savedConfig.mappings.filter(
        (m) => m.figmaTokenName.toLowerCase() !== figmaTokenName.toLowerCase(),
      );
      await onSaveTokenConfig({
        tokenConfig: { ...savedConfig, mappings: nextMappings },
      });
      notify(`Vínculo removido para ${figmaTokenName}.`);
    } catch (err) {
      notify(`Falha ao remover vínculo: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const handleApplyProposal = async (andConfigureCode = false) => {
    if (!latestProposal) return;
    setSavingConfig(true);
    try {
      const merged = mergeProposalIntoTokenConfig(savedConfig, latestProposal.proposal);
      await onSaveTokenConfig({ tokenConfig: merged });
      setDismissedTurnIds((prev) => ({ ...prev, [latestProposal.turnId]: true }));
      notify(
        `Proposta aplicada: ${merged.mappings.length} vínculo(s) salvo(s) no Design System ${activeDesignSystem?.name ?? ""}.`,
      );
      if (andConfigureCode) {
        triggerDevinConfigure(merged);
      }
    } catch (err) {
      notify(`Falha ao aplicar proposta do agente: ${String(err)}`);
    } finally {
      setSavingConfig(false);
    }
  };

  const triggerDevinSuggest = () => {
    const dsName = activeDesignSystem?.name ?? "o Design System ativo";
    const fallbackNote =
      formalTokens.length === 0 && observedTokens.length > 0
        ? " Os arquivos abertos não possuem Variables/Styles formais; use os valores observados nas camadas como fallback e sinalize-os como inferidos."
        : "";
    onAskDevinTokens(
      "tokens_suggest",
      `Analise os tokens do Figma e o repositório atual para ${dsName} sem editar arquivos. Identifique os arquivos reais de estilo/tema, a estratégia de modos e proponha os mapeamentos entre os tokens do Figma e os tokens do Design System.${fallbackNote}`,
    );
  };

  const triggerDevinConfigure = (cfg: DesignSystemTokenConfig = savedConfig) => {
    const dsName = activeDesignSystem?.name ?? "o Design System ativo";
    const filesNote =
      cfg.targetFiles.length > 0
        ? ` Priorize os arquivos alvo configurados (${cfg.targetFiles.join(", ")}).`
        : " Identifique primeiro o arquivo principal de estilos/tema realmente importado pela aplicação.";
    onAskDevinTokens(
      "tokens_configure",
      `Configure os tokens do Figma no repositório para o Design System ${dsName} (${cfg.format}, modos: ${cfg.modeStrategy}).${filesNote} Atualize os tokens e variáveis nos arquivos reais do projeto sem criar arquivos órfãos, preserve a compatibilidade do app e devolva a proposta estruturada atualizada ao final.`,
    );
  };

  const handlePrimaryDevinAction = () => {
    if (!targetRepoPath) {
      onSelectRepo();
      return;
    }
    if (agentOpen) {
      onToggleAgent();
      return;
    }
    // Configured profiles only open the chat: writing to the code leaves this tab.
    if (savedConfig.mappings.length === 0) {
      triggerDevinSuggest();
    } else {
      onToggleAgent();
    }
  };

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(codeContent);
      notify("Tokens copiados.");
    } catch {
      notify("Não foi possível copiar. Selecione o código e copie manualmente.");
    }
  };

  const exportFile = async () => {
    if (exporting) return;
    setExporting(true);
    try {
      await onExportTokensFile(targetFile, codeContent);
    } catch (err) {
      notify(`Falha ao exportar tokens: ${String(err)}`);
    } finally {
      setExporting(false);
    }
  };

  const handleSyncFigma = async () => {
    if (syncingFigma) return;
    setSyncingFigma(true);
    try {
      await onSyncFigmaToDs();
    } catch (err) {
      notify(String(err));
    } finally {
      setSyncingFigma(false);
    }
  };

  const filterTabs = [
    ...(allTokens.length > 0
      ? ([
          ...(usedCount > 0 ? ([["used", `Em uso (${usedCount})`]] as const) : []),
          ["all", `Todos (${allTokens.length})`],
          ...(formalTokens.length > 0 ? ([["figma", `Figma (${formalTokens.length})`]] as const) : []),
          ["mapped", `Mapeados (${mappedCount})`],
          ["unmapped", `Sem vínculo (${allTokens.length - mappedCount})`],
          ...(profileTokensCount > 0 ? ([["profile", `Perfil DS (${profileTokensCount})`]] as const) : []),
        ] as const)
      : []),
    ...(observedTokens.length > 0
      ? ([["observed", `Observados (${observedTokens.length})`]] as const)
      : []),
  ];

  return (
    <section
      aria-label="Design Tokens e integração com Design System"
      className="figmify-scroll flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-6"
    >
      {/* Clean Header: 1 Primary Agent CTA + 1 Discrete Advanced Toggle */}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="text-lg font-semibold text-ink">Design tokens</h1>
            {activeDesignSystem && (
              <button
                type="button"
                onClick={onOpenDesignSystems}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-panel px-2.5 py-0.5 text-[11px] font-medium text-body hover:border-edge hover:text-ink"
                title="Abrir gerenciador de Design Systems"
              >
                <span
                  className="size-2 rounded-full"
                  style={{ backgroundColor: activeDesignSystem.brandColor }}
                />
                <span>{activeDesignSystem.name}</span>
              </button>
            )}
          </div>
          <p className="mt-1 text-xs text-muted">
            {usedCount > 0 && `${usedCount} em uso nas telas · `}
            {formalTokens.length > 0
              ? `${formalTokens.length} do Figma · ${mappedCount} vinculado${mappedCount === 1 ? "" : "s"} ao DS`
              : observedTokens.length > 0
                ? `${observedTokens.length} valores observados nas camadas · ${mappedCount} vinculado${mappedCount === 1 ? "" : "s"}`
                : `${allTokens.length} tokens · ${mappedCount} vinculado${mappedCount === 1 ? "" : "s"} ao DS`}
            {savedConfig.targetFiles.length > 0 && (
              <>
                {" · "}
                <code className="font-mono text-body">{savedConfig.targetFiles.join(", ")}</code>
              </>
            )}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {historyTargetDocId && tokenDocHistory && (tokenDocHistory.canUndo || tokenDocHistory.canRedo) && (
            <div className="flex items-center gap-1 rounded-lg border border-line bg-panel p-0.5">
              <button
                type="button"
                disabled={!tokenDocHistory.canUndo || savingVariable || !onUndoDoc}
                onClick={() => void onUndoDoc?.(historyTargetDocId)}
                aria-label="Desfazer alteração de token"
                title={
                  tokenDocHistory.undoLabel
                    ? `Desfazer: ${tokenDocHistory.undoLabel} (${tokenDocName})`
                    : `Desfazer em ${tokenDocName}`
                }
                className="flex min-h-7 items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-body hover:bg-hover hover:text-ink disabled:opacity-40"
              >
                <Undo2 className="size-3.5" aria-hidden="true" />
                <span>Desfazer</span>
              </button>
              <button
                type="button"
                disabled={!tokenDocHistory.canRedo || savingVariable || !onRedoDoc}
                onClick={() => void onRedoDoc?.(historyTargetDocId)}
                aria-label="Refazer alteração de token"
                title={
                  tokenDocHistory.redoLabel
                    ? `Refazer: ${tokenDocHistory.redoLabel} (${tokenDocName})`
                    : `Refazer em ${tokenDocName}`
                }
                className="flex min-h-7 items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-body hover:bg-hover hover:text-ink disabled:opacity-40"
              >
                <Redo2 className="size-3.5" aria-hidden="true" />
                <span>Refazer</span>
              </button>
            </div>
          )}
          {isShadcnProfile && onOpenShadcnTheme && (
            <button
              type="button"
              onClick={onOpenShadcnTheme}
              className="flex min-h-8 items-center gap-1.5 rounded-lg border border-accent/45 bg-selected px-3 py-1.5 text-xs font-medium text-accent hover:bg-accent/15"
            >
              <Palette className="size-3.5" aria-hidden="true" />
              <span>Tema shadcn</span>
            </button>
          )}
          <button
            type="button"
            disabled={agentBusy && !agentOpen}
            onClick={handlePrimaryDevinAction}
            className={`flex min-h-8 items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors disabled:opacity-50 ${
              agentOpen
                ? "border border-accent/60 bg-selected text-accent hover:bg-accent/20"
                : "bg-action text-white hover:bg-action-hover"
            }`}
          >
            <Sparkles className="size-3.5" aria-hidden="true" />
            <span>
              {!targetRepoPath
                ? "Selecionar repositório"
                : agentOpen
                  ? "Ocultar agente"
                  : "Configurar com agente"}
            </span>
          </button>

          <button
            type="button"
            aria-expanded={advancedOpen}
            onClick={() => setAdvancedOpen((open) => !open)}
            className={`flex min-h-8 items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium ${
              advancedOpen
                ? "border-accent/50 bg-selected text-accent"
                : "border-line bg-panel text-muted hover:border-edge hover:text-ink"
            }`}
            title="Configuração manual avançada de tokens para usuários experientes"
          >
            <SlidersHorizontal className="size-3.5" aria-hidden="true" />
            <span>Avançado</span>
          </button>
        </div>
      </div>

      {/* Guided ACP Card (shown cleanly until the active DS has token mappings configured) */}
      {needsSetupGuide && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-accent/35 bg-selected/50 px-4 py-3 text-xs">
          <div className="min-w-0">
            <div className="font-semibold text-ink">
              Deixe o agente configurar os tokens de {activeDesignSystem?.name ?? "seu Design System"}
            </div>
            <p className="mt-0.5 text-[11px] leading-relaxed text-muted">
              {formalTokens.length === 0 && observedTokens.length > 0
                ? "Sem Figma Variables neste arquivo — o agente cruza os valores observados nas camadas com os estilos do repositório e gera uma proposta revisável via ACP."
                : "O agente inspeciona os arquivos reais de estilo do repositório via ACP e sugere os vínculos antes de editar qualquer arquivo."}
            </p>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            {targetRepoPath ? (
              <>
                <button
                  type="button"
                  disabled={agentBusy}
                  onClick={triggerDevinSuggest}
                  className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-50"
                >
                  <WandSparkles className="size-3.5" aria-hidden="true" />
                  <span>Analisar e sugerir</span>
                </button>
                <button
                  type="button"
                  disabled={agentBusy}
                  onClick={() => triggerDevinConfigure()}
                  className="rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] font-medium text-body hover:border-edge hover:text-ink disabled:opacity-50"
                >
                  Configurar no código
                </button>
              </>
            ) : (
              <button
                type="button"
                onClick={onSelectRepo}
                className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover"
              >
                <FolderSearch className="size-3.5" aria-hidden="true" />
                <span>Conectar repositório</span>
              </button>
            )}
          </div>
        </div>
      )}

      {reviewsSuggestions && (
        <TokenSuggestions
          suggestions={suggestions}
          tokens={allTokens}
          saving={savingConfig}
          onAccept={(accepted) => void handleAcceptSuggestions(accepted)}
          onDismiss={() => setSuggestionsHidden(true)}
        />
      )}

      {/* ACP Proposal Review Banner */}
      {latestProposal && (
        <section
          aria-label="Proposta de tokens do agente"
          className="rounded-xl border border-accent/50 bg-selected/60 p-4 text-xs"
        >
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <h2 className="flex items-center gap-2 text-sm font-semibold text-ink">
                <Sparkles className="size-4 text-accent" aria-hidden="true" />
                <span>Proposta de configuração do agente ACP</span>
              </h2>
              {latestProposal.proposal.summary && (
                <p className="mt-1 text-body">{latestProposal.proposal.summary}</p>
              )}
              <div className="mt-2 flex flex-wrap gap-2 font-mono text-[11px] text-muted">
                <span className="rounded bg-panel px-2 py-0.5 text-body">
                  formato: {latestProposal.proposal.format}
                </span>
                {latestProposal.proposal.modeStrategy && (
                  <span className="rounded bg-panel px-2 py-0.5 text-body">
                    modos: {latestProposal.proposal.modeStrategy}
                  </span>
                )}
                {latestProposal.proposal.targetFiles.length > 0 && (
                  <span className="rounded bg-panel px-2 py-0.5 text-body">
                    arquivos: {latestProposal.proposal.targetFiles.join(", ")}
                  </span>
                )}
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={savingConfig}
                onClick={() => void handleApplyProposal(false)}
                className="flex min-h-8 items-center gap-1.5 rounded-lg bg-action px-3 py-1.5 text-xs font-semibold text-white hover:bg-action-hover disabled:opacity-50"
              >
                <Check className="size-3.5" aria-hidden="true" />
                <span>Aplicar ao Design System</span>
              </button>
              <button
                type="button"
                disabled={savingConfig || agentBusy}
                onClick={() => void handleApplyProposal(true)}
                className="flex min-h-8 items-center gap-1.5 rounded-lg border border-accent/50 bg-panel px-3 py-1.5 text-xs font-medium text-accent hover:bg-selected disabled:opacity-50"
              >
                <Sparkles className="size-3.5" aria-hidden="true" />
                <span>Aplicar e atualizar código</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  setDismissedTurnIds((prev) => ({ ...prev, [latestProposal.turnId]: true }))
                }
                aria-label="Descartar proposta de tokens"
                className="flex h-8 w-8 items-center justify-center rounded-lg border border-line bg-panel text-muted hover:text-ink"
              >
                <X className="size-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>

          {latestProposal.proposal.mappings.length > 0 && (
            <div className="figmify-scroll mt-3 max-h-52 overflow-auto rounded-lg border border-line bg-panel">
              <table className="w-full border-collapse text-left text-[11px]">
                <thead className="sticky top-0 bg-surface text-muted">
                  <tr>
                    <th className="px-3 py-1.5 font-medium">Token Figma</th>
                    <th className="px-3 py-1.5 font-medium">Token no DS</th>
                    <th className="px-3 py-1.5 font-medium">Ação</th>
                    <th className="px-3 py-1.5 font-medium">Motivo</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-line">
                  {latestProposal.proposal.mappings.map((m, idx) => (
                    <tr key={`${m.figmaTokenName}-${idx}`}>
                      <td className="px-3 py-1.5 font-mono text-ink">
                        {m.figmaTokenName}
                        {m.inferredFromLayers && (
                          <span className="ml-1.5 rounded bg-warning/15 px-1.5 py-0.5 font-sans text-[10px] text-warning">
                            Inferido das camadas
                          </span>
                        )}
                      </td>
                      <td className="px-3 py-1.5 font-mono text-accent">
                        {m.codeToken}
                        {m.usageHint && (
                          <span className="ml-1.5 text-muted">({m.usageHint})</span>
                        )}
                      </td>
                      <td className="px-3 py-1.5 text-body">{actionLabel(m.action)}</td>
                      <td className="px-3 py-1.5 text-muted">{m.reason ?? "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {latestProposal.proposal.plannedCodeChanges.length > 0 && (
            <ul className="mt-2.5 list-disc space-y-0.5 pl-5 text-[11px] text-body">
              {latestProposal.proposal.plannedCodeChanges.map((change, idx) => (
                <li key={idx}>{change}</li>
              ))}
            </ul>
          )}

          {latestProposal.proposal.warnings.length > 0 && (
            <div className="mt-2 space-y-1 text-[11px] text-warning">
              {latestProposal.proposal.warnings.map((w, idx) => (
                <p key={idx}>⚠ {w}</p>
              ))}
            </div>
          )}
        </section>
      )}

      {/* Collapsible Advanced Configuration Panel (hidden by default for clean UX) */}
      {advancedOpen && (
        <section
          aria-label="Configuração avançada de tokens"
          className="space-y-3 rounded-xl border border-line bg-panel p-4 text-xs"
        >
          <form onSubmit={handleSaveConfigForm} className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-xs font-semibold text-ink">
                  Configuração avançada · {activeDesignSystem?.name ?? "Design System"}
                </h2>
                <p className="text-[11px] text-muted">
                  Ajuste manual opcional salvo em <code className="font-mono">.figmify/design-systems.json</code>. Normalmente o agente ACP preenche estes campos automaticamente.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  disabled={scanning || savingConfig}
                  onClick={targetRepoPath ? () => void handleScanRepo() : onSelectRepo}
                  className="flex min-h-7 items-center gap-1.5 rounded-lg border border-line bg-workspace px-2.5 py-1 text-[11px] text-body hover:border-edge hover:text-ink disabled:opacity-50"
                >
                  {scanning ? (
                    <LoaderCircle className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <FolderSearch className="size-3 text-accent" aria-hidden="true" />
                  )}
                  <span>Detectar no repositório</span>
                </button>
                {formalTokens.length > 0 && (
                  <button
                    type="button"
                    disabled={syncingFigma || savingConfig}
                    onClick={() => void handleSyncFigma()}
                    className="flex min-h-7 items-center gap-1.5 rounded-lg border border-line bg-workspace px-2.5 py-1 text-[11px] text-body hover:border-edge hover:text-ink disabled:opacity-50"
                    title="Grava as variáveis e estilos dos arquivos .fig abertos como tokens de referência deste Design System"
                  >
                    <RefreshCw
                      className={`size-3 ${syncingFigma ? "animate-spin" : ""}`}
                      aria-hidden="true"
                    />
                    <span>Salvar .fig como referência</span>
                  </button>
                )}
                <button
                  type="submit"
                  disabled={!configDirty || savingConfig}
                  className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
                >
                  <Save className="size-3" aria-hidden="true" />
                  <span>{savingConfig ? "Salvando…" : "Salvar no DS"}</span>
                </button>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
              <div className="sm:col-span-3">
                <label htmlFor="tok-format" className="block text-[11px] font-medium text-body">
                  Formato no projeto
                </label>
                <select
                  id="tok-format"
                  value={cfgFormat}
                  onChange={(e) => setCfgFormat(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                >
                  <option value="tailwind-v4">Tailwind v4 (@theme)</option>
                  <option value="shadcn-css-vars">shadcn CSS vars (:root / .dark)</option>
                  <option value="css-vars">CSS Custom Properties (:root)</option>
                  <option value="dtcg-json">W3C DTCG JSON</option>
                  <option value="custom">Personalizado</option>
                </select>
              </div>

              <div className="sm:col-span-3">
                <label htmlFor="tok-modes" className="block text-[11px] font-medium text-body">
                  Estratégia de modos
                </label>
                <select
                  id="tok-modes"
                  value={cfgModeStrategy}
                  onChange={(e) => setCfgModeStrategy(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                >
                  <option value="class-dark">Classe .dark</option>
                  <option value="data-theme">Atributo [data-theme]</option>
                  <option value="media">@media prefers-color-scheme</option>
                  <option value="none">Modo único</option>
                </select>
              </div>

              <div className="sm:col-span-4">
                <label htmlFor="tok-files" className="block text-[11px] font-medium text-body">
                  Arquivo(s) alvo no repositório
                </label>
                <input
                  id="tok-files"
                  value={cfgTargetFiles}
                  onChange={(e) => setCfgTargetFiles(e.target.value)}
                  placeholder="src/index.css, src/styles/tokens.css"
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-ink"
                />
              </div>

              <div className="sm:col-span-2">
                <label htmlFor="tok-prefix" className="block text-[11px] font-medium text-body">
                  Prefixo CSS
                </label>
                <input
                  id="tok-prefix"
                  value={cfgCssPrefix}
                  onChange={(e) => setCfgCssPrefix(e.target.value)}
                  placeholder="--color-"
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 font-mono text-xs text-ink"
                />
              </div>

              <div className="sm:col-span-12">
                <label htmlFor="tok-notes" className="block text-[11px] font-medium text-body">
                  Notas de convenção para o agente ACP
                </label>
                <input
                  id="tok-notes"
                  value={cfgNotes}
                  onChange={(e) => setCfgNotes(e.target.value)}
                  placeholder="Ex.: Tokens semânticos vivem em src/index.css com @theme inline e .dark"
                  className="mt-1 w-full rounded-lg border border-line bg-workspace px-2.5 py-1.5 text-xs text-ink"
                />
              </div>
            </div>
          </form>

          {scanResult && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-success/35 bg-workspace px-3 py-2.5 text-xs">
              <div className="min-w-0">
                <div className="font-semibold text-ink">
                  Detecção local: {scanResult.repoTokens.length} token(s) no repositório ·{" "}
                  {scanResult.suggestedMappings.length} vínculo(s) automático(s)
                </div>
                {scanResult.matches?.length ? <TokenMatches items={scanResult.matches} /> : null}
                <div className="mt-0.5 text-[11px] text-muted">
                  Formato: <code className="font-mono text-body">{scanResult.detectedFormat}</code> · Modos:{" "}
                  <code className="font-mono text-body">{scanResult.detectedModeStrategy}</code>
                  {scanResult.targetFiles.length > 0 && (
                    <>
                      {" · "}Arquivos:{" "}
                      <code className="font-mono text-body">{scanResult.targetFiles.join(", ")}</code>
                    </>
                  )}
                </div>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={savingConfig}
                  onClick={() => void handleApplyScanResult()}
                  className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-50"
                >
                  <Check className="size-3.5" aria-hidden="true" />
                  <span>Aplicar detecção ao DS</span>
                </button>
                <button
                  type="button"
                  onClick={() => setScanResult(null)}
                  aria-label="Fechar resumo da detecção"
                  className="rounded-lg p-1 text-muted hover:text-ink"
                >
                  <X className="size-3.5" />
                </button>
              </div>
            </div>
          )}
        </section>
      )}

      {/* Unified Tokens & DS Mappings Table */}
      <div className="rounded-xl border border-line bg-panel p-4 text-xs">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          {filterTabs.length > 0 ? (
            <div className="flex flex-wrap items-center gap-1 rounded-lg bg-surface p-1">
              {filterTabs.map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  aria-pressed={filter === id}
                  onClick={() => setFilter(id as TokenFilter)}
                  className={`rounded-md px-2.5 py-1 text-[11px] font-medium ${
                    filter === id
                      ? "bg-panel text-ink shadow-control"
                      : "text-muted hover:text-body"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          ) : (
            <span className="text-xs font-semibold text-muted">Tokens</span>
          )}

          <div className="flex flex-wrap items-center gap-2">
            {availableModes.length > 1 && filter !== "observed" && (
              <select
                aria-label="Modo de exibição dos tokens"
                value={selectedMode}
                onChange={(e) => setSelectedMode(e.target.value)}
                className="rounded-lg border border-line bg-workspace px-2.5 py-1 text-[11px] text-ink"
              >
                <option value="default">Modo padrão</option>
                {availableModes.map((mode) => (
                  <option key={mode} value={mode}>
                    {mode}
                  </option>
                ))}
              </select>
            )}
            <label className="flex items-center gap-1.5 rounded-lg border border-line bg-workspace px-2.5 py-1 text-muted focus-within:border-accent">
              <Search className="size-3.5" aria-hidden="true" />
              <input
                type="search"
                aria-label="Filtrar tokens"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Buscar token…"
                className="w-40 bg-transparent text-xs text-ink outline-none"
              />
            </label>
          </div>
        </div>

        {filter === "observed" ? (
          <div className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-line bg-workspace px-3 py-2 text-[11px] text-muted">
              <span className="flex items-center gap-1.5">
                <Layers className="size-3.5 text-accent" aria-hidden="true" />
                Valores extraídos das camadas visíveis (colagens ⌘V ou arquivos .fig sem Variables/Styles).
              </span>
              {targetRepoPath && (
                <button
                  type="button"
                  disabled={agentBusy}
                  onClick={triggerDevinSuggest}
                  className="font-medium text-accent hover:underline disabled:opacity-50"
                >
                  Inferir mapeamento com o agente
                </button>
              )}
            </div>
            <div className="figmify-scroll grid max-h-72 grid-cols-1 gap-2 overflow-y-auto sm:grid-cols-2 lg:grid-cols-3">
              {filteredObserved.map((obs, idx) => (
                <div
                  key={`${obs.kind}-${obs.value}-${idx}`}
                  className="flex items-center gap-3 rounded-lg border border-line bg-workspace p-2.5"
                >
                  {obs.kind === "color" ? (
                    <span
                      className="size-8 shrink-0 rounded-md border border-edge"
                      style={{ backgroundColor: obs.value }}
                    />
                  ) : (
                    <span className="flex size-8 shrink-0 items-center justify-center rounded-md border border-line bg-panel font-mono text-[10px] text-accent">
                      {obs.kind === "typography" ? "Aa" : obs.kind === "radius" ? "R" : "↔"}
                    </span>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-mono text-[11px] font-semibold text-ink">
                      {obs.value}
                    </div>
                    <div className="truncate text-[10px] text-muted">
                      {obs.count}× · {obs.roles.join(", ")}
                      {obs.sampleLayers.length > 0 && ` · ${obs.sampleLayers.join(", ")}`}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        ) : filteredTokens.length === 0 ? (
          <div className="py-6 text-center text-muted">
            <Palette className="mx-auto mb-2 size-5 opacity-60" aria-hidden="true" />
            <p>Nenhum token encontrado para o filtro atual.</p>
            {filter === "used" && (
              <button type="button" onClick={() => setFilter("all")} className="mt-2 font-medium text-accent hover:underline">
                Buscar em todos os {allTokens.length}
              </button>
            )}
          </div>
        ) : (
          <div className="figmify-scroll max-h-80 overflow-auto rounded-lg border border-line">
            <table className="w-full border-collapse text-left text-xs">
              <thead className="sticky top-0 bg-surface text-[11px] text-muted">
                <tr>
                  <th className="px-3 py-2 font-medium">Token</th>
                  <th className="px-3 py-2 font-medium">Valor</th>
                  <th className="px-3 py-2 font-medium">Origem</th>
                  <th className="px-3 py-2 font-medium">Vínculo no Design System</th>
                  <th className="px-3 py-2 text-right font-medium">Ações</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {filteredTokens.map((tok) => {
                  const mapping = mappedByFigmaName.get(tok.name.toLowerCase());
                  const mappedToken = mapping?.codeToken ?? tok.mappedCodeToken ?? null;
                  const usageHint = mapping?.usageHint ?? tok.usageHint ?? null;
                  const isEditing = editingRow?.tokenName === tok.name;
                  const shownValue = displayValue(tok);
                  const modeCount = Object.keys(tok.modeValues ?? {}).length;

                  return (
                    <tr key={tok.id} className="hover:bg-workspace/60">
                      <td className="px-3 py-2">
                        <div className="flex items-center gap-2.5">
                          {tok.tokenType === "color" ? (
                            <span
                              className="size-6 shrink-0 rounded-md border border-edge"
                              style={{ backgroundColor: shownValue }}
                            />
                          ) : (
                            <span className="flex size-6 shrink-0 items-center justify-center rounded-md border border-line bg-surface font-mono text-[10px] text-accent">
                              {tok.tokenType === "typography" ? "Aa" : "#"}
                            </span>
                          )}
                          <div className="min-w-0">
                            <div className="truncate font-semibold text-ink">{tok.name}</div>
                            <div className="truncate font-mono text-[10px] text-muted">
                              {tok.cssVar}
                              {tok.aliasOf && ` ↪ ${tok.aliasOf}`}
                            </div>
                          </div>
                        </div>
                      </td>

                      <td className="px-3 py-2 font-mono text-[11px] text-body">
                        {editingValue?.tokenId === tok.id ? (
                          (() => {
                            const valueType = resolveVariableValueType(tok);
                            const modeNames = Object.keys(tok.modeValues ?? {});
                            return (
                              <div className="space-y-1.5 font-sans">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  {modeNames.length > 1 && (
                                    <select
                                      aria-label={`Modo de ${tok.name}`}
                                      value={editingValue.mode}
                                      onChange={(e) => {
                                        const nextMode = e.target.value;
                                        const nextVal = tok.modeValues?.[nextMode] ?? tok.value;
                                        setEditingValue({
                                          ...editingValue,
                                          mode: nextMode,
                                          formula: formulaAt(documents.find((d) => d.id === tok.sourceDocId), tok, nextMode),
                                          draft: nextVal,
                                          boolDraft: nextVal.trim().toLowerCase() === "true",
                                          error: null,
                                        });
                                      }}
                                      className="rounded border border-line bg-workspace px-1.5 py-1 text-[11px] text-ink"
                                    >
                                      {modeNames.map((m) => (
                                        <option key={m} value={m}>
                                          {m}
                                        </option>
                                      ))}
                                    </select>
                                  )}
                                  {valueType === "COLOR" && <FormulaEditor
                                    doc={documents.find((d) => d.id === tok.sourceDocId)}
                                    token={tok} value={editingValue.formula}
                                    onChange={(formula) => setEditingValue({ ...editingValue, formula, error: null })} />}
                                  {editingValue.formula ? null : valueType === "COLOR" ? (
                                    <>
                                      <input
                                        type="color"
                                        aria-label={`Seletor de cor de ${tok.name}`}
                                        value={normalizeHexForColorInput(editingValue.draft)}
                                        onChange={(e) =>
                                          setEditingValue({
                                            ...editingValue,
                                            draft: e.target.value.toUpperCase(),
                                            error: null,
                                          })
                                        }
                                        className="h-7 w-7 cursor-pointer rounded border border-line bg-workspace p-0.5"
                                      />
                                      <input
                                        type="text"
                                        aria-label={`Valor de ${tok.name}`}
                                        value={editingValue.draft}
                                        onChange={(e) =>
                                          setEditingValue({
                                            ...editingValue,
                                            draft: e.target.value,
                                            error: null,
                                          })
                                        }
                                        onKeyDown={(e) => {
                                          if (e.key === "Enter") {
                                            e.preventDefault();
                                            void handleSaveVariableValue(tok);
                                          } else if (e.key === "Escape") {
                                            setEditingValue(null);
                                          }
                                        }}
                                        placeholder="#4F46E5"
                                        className="w-24 rounded border border-accent bg-workspace px-2 py-1 font-mono text-[11px] text-ink"
                                      />
                                    </>
                                  ) : valueType === "BOOLEAN" ? (
                                    <button
                                      type="button"
                                      role="switch"
                                      aria-checked={editingValue.boolDraft}
                                      aria-label={`Valor de ${tok.name}`}
                                      onClick={() =>
                                        setEditingValue({
                                          ...editingValue,
                                          boolDraft: !editingValue.boolDraft,
                                          error: null,
                                        })
                                      }
                                      className={`rounded border px-2.5 py-1 font-mono text-[11px] font-medium ${
                                        editingValue.boolDraft
                                          ? "border-accent bg-selected text-accent"
                                          : "border-line bg-workspace text-muted"
                                      }`}
                                    >
                                      {editingValue.boolDraft ? "true" : "false"}
                                    </button>
                                  ) : (
                                    <input
                                      type="text"
                                      inputMode={valueType === "FLOAT" ? "decimal" : undefined}
                                      aria-label={`Valor de ${tok.name}`}
                                      value={editingValue.draft}
                                      onChange={(e) =>
                                        setEditingValue({
                                          ...editingValue,
                                          draft: e.target.value,
                                          error: null,
                                        })
                                      }
                                      onKeyDown={(e) => {
                                        if (e.key === "Enter") {
                                          e.preventDefault();
                                          void handleSaveVariableValue(tok);
                                        } else if (e.key === "Escape") {
                                          setEditingValue(null);
                                        }
                                      }}
                                      placeholder={valueType === "FLOAT" ? "8px" : "Texto"}
                                      className="w-28 rounded border border-accent bg-workspace px-2 py-1 font-mono text-[11px] text-ink"
                                    />
                                  )}
                                  <button
                                    type="button"
                                    disabled={savingVariable}
                                    onClick={() => void handleSaveVariableValue(tok)}
                                    className="rounded bg-action px-2 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
                                  >
                                    {savingVariable ? "…" : "Aplicar"}
                                  </button>
                                  <button
                                    type="button"
                                    disabled={savingVariable}
                                    onClick={() => setEditingValue(null)}
                                    className="rounded border border-line px-2 py-1 text-[11px] text-muted hover:text-ink"
                                  >
                                    Cancelar
                                  </button>
                                </div>
                                {tok.aliasOf && !editingValue.formula && (
                                  <p className="text-[10px] text-warning">
                                    Alias de <code className="font-mono">{tok.aliasOf}</code> — salvar converte em valor direto.
                                  </p>
                                )}
                                {editingValue.error && (
                                  <p role="alert" className="text-[10px] text-danger">
                                    {editingValue.error}
                                  </p>
                                )}
                              </div>
                            );
                          })()
                        ) : (
                          <div className="flex items-start gap-1.5">
                            <div>
                              <div>{shownValue}</div>
                              {modeCount > 1 && (
                                <div className="text-[10px] text-muted">{modeCount} modos</div>
                              )}
                            </div>
                            {isEditableFigmaVariable(tok) && onUpdateVariable && (
                              <button
                                type="button"
                                onClick={() => startEditingVariable(tok)}
                                aria-label={`Editar valor de ${tok.name}`}
                                title="Editar valor da variável no .fig"
                                className="rounded p-1 text-muted hover:bg-hover hover:text-ink"
                              >
                                <Pencil className="size-3" aria-hidden="true" />
                              </button>
                            )}
                          </div>
                        )}
                      </td>

                      <td className="px-3 py-2">
                        <span className="inline-flex rounded bg-surface px-1.5 py-0.5 text-[10px] font-medium text-body">
                          {sourceLabel(tok.sourceKind)}
                        </span>
                        <div className="mt-0.5 max-w-32 truncate text-[10px] text-muted" title={tok.sourceDoc}>
                          {tok.collection || tok.sourceDoc}
                        </div>
                      </td>

                      <td className="px-3 py-2">
                        {isEditing ? (
                          <div className="flex flex-wrap items-center gap-1.5">
                            <input
                              aria-label={`Token no DS para ${tok.name}`}
                              value={editingRow.codeToken}
                              onChange={(e) =>
                                setEditingRow({ ...editingRow, codeToken: e.target.value })
                              }
                              placeholder="--primary ou theme.palette.primary.main"
                              className="w-40 rounded border border-accent bg-workspace px-2 py-1 font-mono text-[11px] text-ink"
                            />
                            <input
                              aria-label={`Uso sugerido para ${tok.name}`}
                              value={editingRow.usageHint}
                              onChange={(e) =>
                                setEditingRow({ ...editingRow, usageHint: e.target.value })
                              }
                              placeholder="bg-primary"
                              className="w-28 rounded border border-line bg-workspace px-2 py-1 font-mono text-[11px] text-ink"
                            />
                          </div>
                        ) : mappedToken ? (
                          <div>
                            <span className="inline-flex items-center gap-1 font-mono text-[11px] font-medium text-success">
                              <Link2 className="size-3" aria-hidden="true" />
                              {mappedToken}
                            </span>
                            {usageHint && (
                              <span className="ml-1.5 font-mono text-[10px] text-muted">
                                ({usageHint})
                              </span>
                            )}
                          </div>
                        ) : (
                          <span className="text-[11px] text-muted">Sem vínculo no DS</span>
                        )}
                      </td>

                      <td className="px-3 py-2 text-right">
                        {isEditing ? (
                          <div className="inline-flex items-center gap-1">
                            <button
                              type="button"
                              disabled={savingConfig || !editingRow.codeToken.trim()}
                              onClick={() => void handleSaveRowMapping(tok)}
                              className="rounded bg-action px-2 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
                            >
                              Salvar
                            </button>
                            <button
                              type="button"
                              onClick={() => setEditingRow(null)}
                              className="rounded border border-line px-2 py-1 text-[11px] text-muted hover:text-ink"
                            >
                              Cancelar
                            </button>
                          </div>
                        ) : (
                          <div className="inline-flex items-center gap-1">
                            <button
                              type="button"
                              onClick={() =>
                                setEditingRow({
                                  tokenName: tok.name,
                                  codeToken: mappedToken ?? tok.cssVar,
                                  usageHint: usageHint ?? "",
                                })
                              }
                              className="rounded border border-line bg-workspace px-2 py-1 text-[11px] text-body hover:border-edge hover:text-ink"
                            >
                              {mappedToken ? "Editar" : "Vincular"}
                            </button>
                            {mapping && (
                              <button
                                type="button"
                                disabled={savingConfig}
                                onClick={() => void handleDeleteRowMapping(tok.name)}
                                aria-label={`Remover vínculo de ${tok.name}`}
                                className="rounded p-1 text-muted hover:text-danger"
                              >
                                <Trash2 className="size-3.5" />
                              </button>
                            )}
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Pending Code Reflection Banner after live Figma variable edits */}
      {pendingCodeSync && (
        <div
          role="status"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-warning/35 bg-warning/8 px-4 py-2.5 text-xs"
        >
          <div className="flex min-w-0 items-center gap-2 text-body">
            <AlertTriangle className="size-4 shrink-0 text-warning" aria-hidden="true" />
            <span>
              Tokens alterados no Figma — o Canvas e a prévia já refletem a mudança. Exporte ou peça ao agente para atualizar no código.
            </span>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={exporting || loadingExport || allTokens.length === 0}
              onClick={exportFile}
              className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-3 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
            >
              <Download className="size-3" aria-hidden="true" />
              <span>Exportar ({targetFile})</span>
            </button>
            {targetRepoPath && (
              <button
                type="button"
                disabled={agentBusy}
                onClick={() => triggerDevinConfigure()}
                className="flex min-h-7 items-center gap-1.5 rounded-lg border border-line bg-panel px-2.5 py-1 text-[11px] font-medium text-body hover:border-edge hover:text-ink disabled:opacity-50"
              >
                <Sparkles className="size-3 text-accent" aria-hidden="true" />
                <span>Atualizar no código</span>
              </button>
            )}
          </div>
        </div>
      )}

      {/* Drift Audit + Multi-format Exporter */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
        <div className="rounded-xl border border-line bg-panel p-4 lg:col-span-7">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-xs font-semibold text-muted">
              Exportação ({targetFile})
            </h2>
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex rounded-lg bg-surface p-1 text-xs">
                {(
                  [
                    ["shadcn", "shadcn / tweakcn (@theme inline)"],
                    ["tailwind", "Tailwind v4 @theme"],
                    ["css", "CSS :root"],
                    ["dtcg", "W3C DTCG JSON"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    aria-pressed={exportFormat === id}
                    onClick={() => setExportFormat(id)}
                    className={`rounded-md px-2.5 py-1 text-[11px] font-medium ${
                      exportFormat === id
                        ? "bg-panel text-ink shadow-control"
                        : "text-muted hover:text-body"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <button
                type="button"
                disabled={loadingExport || allTokens.length === 0}
                onClick={copyCode}
                className="flex min-h-7 items-center gap-1.5 rounded-lg border border-line bg-surface px-2.5 py-1 text-[11px] text-body hover:border-edge disabled:opacity-40"
              >
                <Copy className="size-3" aria-hidden="true" />
                <span>Copiar</span>
              </button>
              <button
                type="button"
                onClick={exportFile}
                disabled={exporting || loadingExport || allTokens.length === 0}
                title={targetFile}
                className="flex min-h-7 items-center gap-1.5 rounded-lg bg-action px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-action-hover disabled:opacity-40"
              >
                <Download className="size-3" aria-hidden="true" />
                <span>{exporting ? "Exportando…" : "Exportar"}</span>
              </button>
            </div>
          </div>

          {usedCount > 0 && (
            <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px]">
              <label className="flex min-h-7 cursor-pointer items-center gap-2 text-body">
                <input
                  type="checkbox"
                  checked={exportEverything}
                  onChange={(event) => setExportEverything(event.target.checked)}
                  className="size-3.5"
                />
                Incluir os tokens que nenhuma tela usa
              </label>
              <span className="text-muted" role="status">
                {loadingExport ? "Gerando…" : exportEverything
                  ? `Todos os ${allTokens.length} tokens`
                  : "Só os em uso, os vinculados e os do Design System"}
              </span>
            </div>
          )}

          {allTokens.length === 0 ? (
            <p className="mt-3 rounded-xl border border-line bg-workspace p-4 text-xs text-muted">
              Nenhum token estruturado para exportar ainda. Use <strong>Configurar com agente</strong> para mapear e gerar os tokens do projeto automaticamente.
            </p>
          ) : (
            <pre className="figmify-scroll mt-3 max-h-72 overflow-auto rounded-xl border border-line bg-workspace p-3 font-mono text-xs text-body">
              {codeContent}
            </pre>
          )}
        </div>

        <div className="rounded-xl border border-line bg-panel p-4 lg:col-span-5">
          <div className="flex items-center justify-between gap-2">
            <h2 className="flex items-center gap-1.5 text-xs font-semibold text-body">
              {drifts.length > 0 && <AlertTriangle className="size-3.5 text-warning" aria-hidden="true" />}
              Valores sem token {frameIr && `(${drifts.length})`}
            </h2>
            <button
              type="button"
              disabled={!frameIr}
              className="rounded-lg bg-selected px-2.5 py-1 text-[11px] font-medium text-accent disabled:opacity-50"
              onClick={onUseInAgent}
            >
              Revisar frame em Code
            </button>
          </div>
          {!frameIr ? (
            <p className="mt-2 text-xs text-muted">
              Selecione um frame no Canvas para conferir os valores.
            </p>
          ) : drifts.length === 0 ? (
            <p className="mt-4 rounded-lg bg-success/8 p-3 text-xs text-success">
              Nenhum valor sem token encontrado em {frameIr.frameName}.
            </p>
          ) : (
            <ul className="figmify-scroll mt-3 max-h-72 space-y-2 overflow-y-auto">
              <li className="text-[11px] text-muted">{frameIr.frameName}</li>
              {drifts.map((d, idx) => (
                <li
                  key={`${d.nodeId}-${idx}`}
                  className="rounded-lg border border-warning/25 bg-workspace p-2.5 text-xs"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-semibold text-ink">{d.nodeName}</span>
                    <span className="rounded bg-warning/15 px-1.5 py-0.5 font-mono text-[10px] text-warning">
                      {d.property}
                    </span>
                  </div>
                  <div className="mt-1.5 flex items-center gap-2 font-mono text-[11px]">
                    <span
                      className="h-3.5 w-3.5 rounded border border-edge"
                      style={{ backgroundColor: d.rawValue }}
                    />
                    <span className="text-danger">{d.rawValue}</span>
                    {d.suggestedToken && (
                      <>
                        <span className="text-muted">→</span>
                        <span className="text-success">{d.suggestedToken}</span>
                      </>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </section>
  );
}
