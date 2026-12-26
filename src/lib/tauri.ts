import type { TextBox, Typography } from "./textLayout";
import type { BrowserAction, BrowserFrame, InspectedElement, OpenBrowser } from "../agent/browser";
import type { ConflictAction, DevServerSnapshot, EnvironmentReport } from "../agent/devServer";
import type { VisualCapture, VisualReference } from "../agent/visualReview";
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { CreationStep, FigPreview, PersonalTemplate, ProfileOption, ProjectRequest, ProjectTemplate, TemplateDraft, TemplateInput, TemplatePreview } from "./projects";
import { confirm, open, save } from "@tauri-apps/plugin-dialog";
import { applyUpdate, type Received, type WorkspaceUpdate } from "./workspaceSync";
import { openUrl } from "@tauri-apps/plugin-opener";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AcpConfigOptionUpdate,
  AcpConfigUpdate,
  AcpHarnessConfig,
  AgentDiagnosticReport,
  AgentInventory,
  AgentMode,
  AgentResult,
  ExperimentStatus,
  AgentTaskKind,
  ChatSummary,
  ChatThread,
  ProjectSkill,
  VisualIssue,
  AcpSessionInfo,
  AcpUiEvent,
  CodeConnectEntry,
  ComponentStyleChange,
  ComponentStylePlan,
  CreateDesignSystemInput,
  DesignToolkit,
  DetectedShadcnConfig,
  OwnRegistry,
  ShadcnAddOutcome,
  ShadcnAddPlan,
  ShadcnItemDetail,
  ShadcnProject,
  ShadcnRegistry,
  ShadcnSearchPage,
  DesignIRDocument,
  DesignGuide,
  DesignDiff,
  DesignGrounding,
  LintPreset,
  LintReport,
  McpSessionActivity,
  DesignPlan,
  DesignScreen,
  DesignStarted,
  DocumentRole,
  EditorDispatchResult,
  FigNode,
  ExportAssetResult,
  FigmaClipboardExport,
  ImportRegistryResponse,
  RepoTokensScan,
  SaveFigResponse,
  ScannedComponent,
  ApplyShadcnThemeResult,
  SavedThemeCatalog,
  SavedThemeOperation,
  ThemeContext,
  ShadcnThemeInput,
  ShadcnThemePreview,
  ThemeImportKind,
  ThemeImportResult,
  TokenExportBundle,
  TokenMappingEntry,
  TransactionRequest,
  UpdateDesignSystemInput,
  UpdateDsTokenConfigInput,
  WorkbenchPreviewSnapshot,
  WorkspaceSnapshot,
} from "../types";

type CatalogUpdate = Pick<WorkspaceSnapshot,
  "targetRepoPath" | "activeDesignSystemId" | "componentCatalog" | "detectedShadcn"
>;

let received: Received | null = null;

/** The images of a file have an address each. The window asks only for the ones it draws. */
const figImageUrl = (docId: string, hash: string) => convertFileSrc(`${docId}/${hash}`, "figmify-image");

/** The whole project after an answer that carries only what changed. */
async function receive(answer: WorkspaceSnapshot | WorkspaceUpdate): Promise<WorkspaceSnapshot> {
  if (!("revision" in answer)) return answer;
  const next = applyUpdate(received, answer, figImageUrl);
  // An answer was lost, so what the window has is no longer the start of this one.
  if (!next) return receive(await invoke<WorkspaceUpdate>("get_workspace_state"));
  received = next;
  return next.workspace;
}

const invokeWorkspace = (command: string, args?: Record<string, unknown>) =>
  invoke<WorkspaceSnapshot | WorkspaceUpdate>(command, args).then(receive);

/** For the commands that return something else along with the project. */
const invokeWithWorkspace = async <T extends { workspace: WorkspaceSnapshot }>(command: string, args?: Record<string, unknown>) => {
  const answer = await invoke<T>(command, args);
  return { ...answer, workspace: await receive(answer.workspace) };
};

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  await openUrl(url);
}

export async function pickFigFileDialog(title = "Abrir arquivo .fig"): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await open({
    title,
    multiple: false,
    filters: [{ name: "Figma Archive", extensions: ["fig"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSaveFigDialog(defaultName = "Untitled.fig"): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await save({
    title: "Salvar arquivo .fig",
    defaultPath: defaultName.endsWith(".fig") ? defaultName : `${defaultName}.fig`,
    filters: [{ name: "Figma Archive", extensions: ["fig"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickExportAssetDialog(
  defaultName: string,
  format: "png" | "svg" | "pdf"
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const ext = format.toLowerCase();
  const clean = defaultName.replace(/[^a-zA-Z0-9_-]/g, "_") || "export";
  const selected = await save({
    title: `Exportar ${ext.toUpperCase()}`,
    defaultPath: `${clean}.${ext}`,
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickDirectoryDialog(title = "Selecionar repositório alvo"): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await open({
    title,
    directory: true,
    multiple: false,
  });
  return typeof selected === "string" ? selected : null;
}

export interface RepositoryDirectory {
  entries: { name: string; directory: boolean }[];
  truncated: boolean;
}

export interface ResolvedComponentSource {
  displayPath: string;
  sourceKind: "repository" | "dependency" | "profile";
  content: string | null;
}

export interface FastRefreshPlan {
  configFile: string;
  createConfig: boolean;
  plugin: string;
  command: string | null;
  lockFile: string | null;
  revision: string;
}

export const api = {
  getWorkspaceState: () => invokeWorkspace("get_workspace_state"),
  startProject: (request: ProjectRequest, receive: (step: CreationStep) => void) => {
    const onStep = new Channel<CreationStep>();
    onStep.onmessage = receive;
    return invokeWorkspace("start_project", { request, onStep });
  },
  previewFigFile: (path: string) => invoke<FigPreview>("preview_fig_file", { path }),
  planDesignStart: (mappings: TokenMappingEntry[]) => invoke<DesignPlan | null>("plan_design_start", { mappings }),
  /** `mappings` is null when the colors of the profile stay. */
  applyDesignStart: (screens: DesignScreen[], mappings: TokenMappingEntry[] | null) =>
    invokeWithWorkspace<DesignStarted>("apply_design_start", {
      screens: screens.map(({ docId, nodeId }) => ({ docId, nodeId })), mappings,
    }),
  previewTemplate: (profileId: string, template: ProjectTemplate) =>
    invoke<TemplatePreview>("preview_template", { profileId, template }),
  listTemplates: () => invoke<PersonalTemplate[]>("list_templates"),
  prepareTemplate: ({ id, templateId }: ProfileOption, input: TemplateInput, receive: (event: AcpUiEvent) => void) => {
    const onEvent = new Channel<AcpUiEvent>();
    onEvent.onmessage = receive;
    return invoke<TemplateDraft>("prepare_template", { choice: { id, templateId }, input, onEvent });
  },
  respondTemplatePermission: (requestId: string, optionId: string | null) =>
    invoke<void>("respond_template_permission", { requestId, optionId }),
  cancelTemplateGeneration: () => invoke<void>("cancel_template_generation"),
  discardTemplate: (draftId: string) => invoke<void>("discard_template", { draftId }),
  saveTemplate: (draftId: string, { id, templateId }: ProfileOption, name: string) =>
    invoke<PersonalTemplate>("save_template", { draftId, choice: { id, templateId }, name }),
  removeTemplate: (id: string) => invoke<void>("remove_template", { id }),
  openFigFile: (path: string, role: DocumentRole) =>
    invokeWorkspace("open_fig_file", { path, role }),
  /** Components of the hidden libraries that an instance can swap to, without layers. */
  listSwapOptions: (preferred: string[]) => invoke<FigNode[]>("list_swap_options", { preferred }),
  readFigmaSelection: () => invoke<string | null>("read_figma_selection"),
  recoverFigImages: (docId: string, path: string) =>
    invokeWorkspace("recover_fig_images", { docId, path }),
  importImageFiles: (docId: string, nodeId: string | null, files: string[]) =>
    invokeWorkspace("import_image_files", { docId, nodeId, files }),
  importFigmaClipboard: (payload: string, name?: string, sourcePath: string | null = null) =>
    invokeWithWorkspace<{ workspace: WorkspaceSnapshot; sourceImages: number }>(
      "import_figma_clipboard", { payload, name: name ?? null, sourcePath }
    ),
  removeFigDocument: (docId: string) =>
    invokeWorkspace("remove_fig_document", { docId }),
  createNewDocument: (name: string, role: DocumentRole = "screen", preset = "desktop") =>
    invokeWorkspace("create_new_document", { name, role, preset }),
  dispatchEditorOps: (req: TransactionRequest) =>
    invokeWithWorkspace<EditorDispatchResult>("dispatch_editor_ops", { req }),
  instantiateComponent: (
    targetDocId: string,
    parentId: string,
    symbolDocId: string,
    symbolNodeId: string,
    x: number,
    y: number
  ) =>
    invokeWorkspace("instantiate_component", {
      targetDocId,
      parentId,
      symbolDocId,
      symbolNodeId,
      x,
      y,
    }),
  switchVariant: (docId: string, nodeId: string, variantProps: Record<string, string>) =>
    invokeWorkspace("switch_variant", { docId, nodeId, variantProps }),
  setInstanceProperty: (docId: string, nodeId: string, propName: string, value: unknown) =>
    invokeWorkspace("set_instance_property", { docId, nodeId, propName, value }),
  attachShadcnLibrary: () => invokeWorkspace("attach_shadcn_library"),
  // Official gallery samples and pasted codes share the same normalized import fields.
  listSavedShadcnThemes: () => invoke<SavedThemeCatalog>("list_saved_shadcn_themes"),
  updateSavedShadcnThemes: (input: { revision: string; operation: SavedThemeOperation }) =>
    invoke<SavedThemeCatalog>("update_saved_shadcn_themes", input),
  getShadcnThemeContext: (docId?: string, frameId?: string) =>
    invoke<ThemeContext>("get_shadcn_theme_context", { docId, frameId }),
  parseShadcnThemeImport: (input: { kind: ThemeImportKind; text: string }) =>
    invoke<ThemeImportResult>("parse_shadcn_theme_import", input),
  // Both calls return contrastPairs for the staged Canvas colors, including formula results.
  previewShadcnTheme: (input: ShadcnThemeInput) =>
    invoke<ShadcnThemePreview>("preview_shadcn_theme", { input }),
  applyShadcnTheme: (input: ShadcnThemeInput, reviewId: string) =>
    invokeWithWorkspace<ApplyShadcnThemeResult>("apply_shadcn_theme", { input, reviewId }),
  applyVariableMode: (docId: string, nodeId: string, modeId: string) =>
    invokeWorkspace("apply_variable_mode", { docId, nodeId, modeId }),
  applyCollectionMode: (docId: string, nodeId: string, collectionId: string, modeId: string) =>
    invokeWorkspace("apply_collection_mode", { docId, nodeId, collectionId, modeId }),
  exportAssetFile: (params: {
    path: string;
    format: "png" | "svg" | "pdf";
    payload: string;
    widthPt: number;
    heightPt: number;
    pixelWidth: number;
    pixelHeight: number;
  }) => invoke<ExportAssetResult>("export_asset_file", params),
  undoDocumentEdit: (docId: string) =>
    invokeWorkspace("undo_document_edit", { docId }),
  redoDocumentEdit: (docId: string) =>
    invokeWorkspace("redo_document_edit", { docId }),
  saveFigFile: (docId: string, path?: string | null, thumbnailPngBase64?: string | null) =>
    invokeWithWorkspace<SaveFigResponse>("save_fig_file", {
      docId,
      path: path ?? null,
      thumbnailPngBase64: thumbnailPngBase64 ?? null,
    }),
  exportFigmaClipboard: (docId: string, nodeIds: string[]) =>
    invoke<FigmaClipboardExport>("export_figma_clipboard", { docId, nodeIds }),
  mcpActivity: () => invoke<McpSessionActivity>("mcp_activity"),
  setExternalMcp: (enabled: boolean) => invoke<boolean>("set_external_mcp", { enabled }),
  designGuide: () => invoke<DesignGuide | null>("design_guide"),
  lintFrame: (docId: string, nodeId: string, preset: LintPreset) => invoke<LintReport>("lint_frame", { docId, nodeId, preset }),
  getFrameIr: (docId: string, nodeId: string) =>
    invoke<DesignIRDocument>("get_frame_ir", { docId, nodeId }),
  layoutCanvasText: (boxes: TextBox[]) => invoke<Typography>("layout_canvas_text", { boxes }),
  setMissingFonts: (families: string[]) => invoke<void>("set_missing_fonts", { families }),
  /** The list is always complete. `everything` also writes in the formats what no screen uses. */
  getDesignTokens: (everything = false) => invoke<TokenExportBundle>("get_design_tokens", { everything }),
  planLinkedStyles: (componentIds: string[]) => invoke<Record<string, ComponentStylePlan>>("plan_linked_styles", { componentIds }),
  applyLinkedStyles: (inputs: ComponentStyleChange[]) => invoke<string>("apply_linked_styles", { inputs }),
  planComponentStyles: (componentId: string) => invoke<ComponentStylePlan>("plan_component_styles", { componentId }),
  applyComponentStyle: (input: ComponentStyleChange) => invoke<string>("apply_component_style", { input }),
  undoComponentStyle: (id: string) => invoke<void>("undo_component_style", { id }),
  scanRepoTokens: () => invoke<RepoTokensScan>("scan_repo_tokens"),
  updateDsTokenConfig: (input: UpdateDsTokenConfigInput) =>
    invokeWorkspace("update_ds_token_config", { input }),
  syncFigmaTokensToDs: () => invokeWorkspace("sync_figma_tokens_to_ds"),
  setActiveDesignSystem: (profileId: string) =>
    invokeWorkspace("set_active_design_system", { profileId }),
  /** Imports that a project created by Figmify lacks. Empty for any other project. */
  unresolvedProfileImports: (profileId: string) =>
    invoke<string[]>("unresolved_profile_imports", { profileId }),
  createDesignSystem: (input: CreateDesignSystemInput) =>
    invokeWorkspace("create_design_system", { input }),
  updateDesignSystem: (input: UpdateDesignSystemInput) =>
    invokeWorkspace("update_design_system", { input }),
  deleteDesignSystem: (profileId: string) =>
    invokeWorkspace("delete_design_system", { profileId }),
  addDsComponent: (component: ScannedComponent) =>
    invokeWorkspace("add_ds_component", { component }),
  listShadcnRegistries: () => invoke<ShadcnRegistry[]>("list_shadcn_registries"),
  addShadcnRegistry: (name: string, template: string) =>
    invoke<DetectedShadcnConfig>("add_shadcn_registry", { name, template }),
  /** Takes the address from the public directory. */
  useShadcnRegistry: (name: string) => invoke<DetectedShadcnConfig>("use_shadcn_registry", { name }),
  removeShadcnRegistry: (name: string) => invoke<DetectedShadcnConfig>("remove_shadcn_registry", { name }),
  inspectShadcnProject: () => invoke<ShadcnProject>("inspect_shadcn_project"),
  /** Without a source, looks in every registry of the project. */
  searchShadcnItems: (source: string | null, query: string, kind: string | null, offset: number) =>
    invoke<ShadcnSearchPage>("search_shadcn_items", { source, query, kind, offset }),
  viewShadcnItem: (id: string) => invoke<ShadcnItemDetail>("view_shadcn_item", { id }),
  planShadcnAdd: (items: string[]) => invoke<ShadcnAddPlan>("plan_shadcn_add", { items }),
  addShadcnItems: (items: string[], overwrite: boolean, revision: string, confirmedInstall?: string) =>
    invokeWithWorkspace<ShadcnAddOutcome>("add_shadcn_items", { items, overwrite, revision, confirmedInstall }),
  initShadcnProject: (confirmedInstall?: string) =>
    invokeWorkspace("init_shadcn_project", { confirmedInstall }),
  buildShadcnRegistry: () => invoke<OwnRegistry>("build_shadcn_registry"),
  getDesignToolkit: () => invoke<DesignToolkit>("get_design_toolkit"),
  setDesignToolkit: (choice: { skills: string[]; servers: string[] } | null) =>
    invoke<DesignToolkit>("set_design_toolkit", { choice }),
  installDesignSkill: (id: string) => invoke<DesignToolkit>("install_design_skill", { id }),
  importShadcnRegistry: (source: string) =>
    invokeWithWorkspace<ImportRegistryResponse>("import_shadcn_registry", { source }),
  saveDesignSystemsToRepo: () => invoke<string>("save_design_systems_to_repo"),
  confirmCodeChange: (title: string, description: string, okLabel: string) =>
    confirm(description, { title, kind: "warning", okLabel, cancelLabel: "Cancelar" }),
  restoreCodeCheckpoint: (id: string) => invoke<void>("restore_code_checkpoint", { id, confirmed: true }),
  codeExperimentStatus: (review: boolean) => invoke<ExperimentStatus>("code_experiment_status", { review }),
  switchCodeExperiment: (action: "start" | "apply" | "discard" | "discardWithoutReview", revision: string | null, fromOrigin: boolean) =>
    invokeWithWorkspace<{ workspace: WorkspaceSnapshot; warning: string | null }>("switch_code_experiment", { action, revision, fromOrigin, confirmed: true }),
  setTargetRepository: (repoPath: string) =>
    invokeWorkspace("set_target_repository", { repoPath }),
  inspectFastRefresh: () => invoke<FastRefreshPlan | null>("inspect_fast_refresh"),
  configureFastRefresh: (revision: string) => invoke<void>("configure_fast_refresh", { revision }),
  devServerState: (targetId: string | null) => invoke<DevServerSnapshot>("dev_server_state", { targetId }),
  // Only for addresses that come from the backend, never from a repository.
  openExternalPage: (url: string) => openUrl(url),
  projectEnvironment: (targetId: string) =>
    invoke<EnvironmentReport>("project_environment", { targetId }),
  startDevServer: (targetId: string, revision: string, trust: boolean) =>
    invoke<DevServerSnapshot>("start_dev_server", { targetId, revision, trust }),
  // Installs what is missing and then starts the server. The answer comes right after the install
  // starts; the rest arrives through `listenDevServerUpdates`.
  runProject: (
    targetId: string,
    revision: string,
    installRevision: string,
    approve: boolean,
    forceInstall: boolean,
  ) =>
    invoke<DevServerSnapshot>("run_project", {
      targetId, revision, installRevision, approve, forceInstall,
    }),
  // Only for an install that is already approved. Never starts the server.
  installDependencies: (targetId: string) =>
    invoke<DevServerSnapshot>("install_dependencies", { targetId }),
  resolveDevServerConflict: (conflictId: string, action: ConflictAction) =>
    invoke<DevServerSnapshot>("resolve_dev_server_conflict", { conflictId, action }),
  stopDevServer: () => invoke<DevServerSnapshot>("stop_dev_server"),
  restartDevServer: () => invoke<DevServerSnapshot>("restart_dev_server"),
  clearDevServerLogs: () => invoke<DevServerSnapshot>("clear_dev_server_logs"),
  listRepositoryDirectory: (relativePath: string) =>
    invoke<RepositoryDirectory>("list_repository_directory", { relativePath }),
  readRepositoryFile: (relativePath: string) =>
    invoke<string>("read_repository_file", { relativePath }),
  resolveComponentSource: (componentName: string, filePath: string, importPath: string) =>
    invoke<ResolvedComponentSource>("resolve_component_source", {
      componentName,
      filePath,
      importPath,
    }),
  upsertCodeConnect: (entry: CodeConnectEntry) =>
    invoke<[WorkspaceSnapshot, CodeConnectEntry]>("upsert_code_connect", { entry }).then(
      async ([snapshot, saved]): Promise<[WorkspaceSnapshot, CodeConnectEntry]> => [await receive(snapshot), saved]),
  deleteCodeConnect: (entryId: string) =>
    invokeWorkspace("delete_code_connect", { entryId }),
  saveCodeConnectToRepo: () => invoke<string>("save_code_connect_to_repo"),
  saveDesignBaseline: (docId: string, nodeId: string) =>
    invoke<void>("save_design_baseline", { docId, nodeId }),
  compareDesignBaseline: (docId: string, nodeId: string) =>
    invoke<DesignDiff | null>("compare_design_baseline", { docId, nodeId }),
  designGrounding: () => invoke<DesignGrounding>("design_grounding"),
  autoDiscoverCodeConnect: () => invoke<CodeConnectEntry[]>("auto_discover_code_connect"),
  workbenchPreviewState: () => invoke<WorkbenchPreviewSnapshot>("workbench_preview_state"),
  startWorkbenchPreview: (revision: string, trust: boolean) =>
    invoke<WorkbenchPreviewSnapshot>("start_workbench_preview", { revision, trust }),
  stopWorkbenchPreview: () => invoke<WorkbenchPreviewSnapshot>("stop_workbench_preview"),
  diagnoseAgent: (config: AcpHarnessConfig) =>
    invoke<AgentDiagnosticReport>("diagnose_agent", { config }),
  updateAcpConfig: (config: AcpHarnessConfig) =>
    invoke<AcpConfigUpdate>("update_acp_config", { config }),
  listSkills: () => invoke<ProjectSkill[]>("list_skills"),
  setSkillEnabled: (id: string, enabled: boolean) =>
    invoke<ProjectSkill[]>("set_skill_enabled", { id, enabled }),
  removeSkill: (id: string) => invoke<ProjectSkill[]>("remove_skill", { id }),
  reportVisualIssue: (issue: VisualIssue) =>
    invoke<ProjectSkill[]>("report_visual_issue", { issue }),
  openCodeBrowser: (url: string, width: number, height: number, share: boolean) =>
    invoke<OpenBrowser>("open_code_browser", { url, width, height, share }),
  shareCodeBrowser: (id: string) => invoke<OpenBrowser>("share_code_browser", { id }),
  codeBrowserAction: (id: string, action: BrowserAction) =>
    invoke<BrowserFrame>("code_browser_action", { id, action }),
  codeBrowserViewports: (id: string, sizes: { width: number; height: number }[]) =>
    invoke<BrowserFrame[]>("code_browser_viewports", { id, sizes }),
  captureBrowserToCanvas: (id: string) =>
    invokeWithWorkspace<{ workspace: WorkspaceSnapshot; docId: string; frameId: string; truncated: boolean }>("capture_browser_to_canvas", { id }),
  inspectCodeBrowserElement: (id: string, x: number, y: number, ancestorDepth = 0) =>
    invoke<InspectedElement | null>("inspect_code_browser_element", {
      id,
      x,
      y,
      ancestorDepth,
    }),
  compareCodeBrowser: (id: string, reference: VisualReference) =>
    invoke<VisualCapture>("compare_code_browser", { id, reference }),
  closeCodeBrowser: (id: string) => invoke<void>("close_code_browser", { id }),
  acpStatus: (mode: AgentMode) => invoke<AcpSessionInfo>("acp_status", { mode }),
  acpInventory: (sessionId: string) => invoke<AgentInventory>("acp_inventory", { sessionId }),
  acpSetConfigOption: (mode: AgentMode, configId: string, value: string | boolean) =>
    invoke<AcpConfigOptionUpdate>("acp_set_config_option", { mode, configId, value }),
  acpConnect: (mode: AgentMode, approveMcps?: string[]) =>
    invoke<AcpSessionInfo>("acp_connect", { mode, approveMcps }),
  acpDisconnect: (mode: AgentMode) => invoke<void>("acp_disconnect", { mode }),
  acpSendPrompt: (
    mode: AgentMode,
    prompt: string,
    attachFrameDocId?: string | null,
    attachFrameNodeId?: string | null,
    visualReference?: VisualReference,
    taskKind?: AgentTaskKind,
    historyContext?: string | null,
  ) =>
    invoke<AgentResult>("acp_send_prompt", {
      mode,
      prompt,
      attachFrameDocId: attachFrameDocId ?? null,
      attachFrameNodeId: attachFrameNodeId ?? null,
      visualReference: visualReference ?? null,
      taskKind: taskKind ?? null,
      historyContext: historyContext ?? null,
    }),
  acpCancelTurn: (mode: AgentMode) => invoke<void>("acp_cancel_turn", { mode }),
  acpRespondPermission: (mode: AgentMode, requestId: string, optionId: string | null) =>
    invoke<void>("acp_respond_permission", { mode, requestId, optionId }),
  listChatHistory: (mode: AgentMode) => invoke<ChatSummary[]>("list_chat_history", { mode }),
  loadChatThread: (mode: AgentMode, chatId: string) =>
    invoke<ChatThread>("load_chat_thread", { mode, chatId }),
  saveChatThread: (thread: ChatThread) => invoke<ChatSummary>("save_chat_thread", { thread }),
  renameChatThread: (mode: AgentMode, chatId: string, title: string) =>
    invoke<ChatSummary>("rename_chat_thread", { mode, chatId, title }),
  deleteChatThread: (mode: AgentMode, chatId: string) =>
    invoke<void>("delete_chat_thread", { mode, chatId }),
  writeGeneratedFile: (relativePath: string, content: string) =>
    invoke<string>("write_generated_file", { relativePath, content }),
  listenAcpEvents: async (mode: AgentMode, cb: (evt: AcpUiEvent) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<AcpUiEvent>(`acp:${mode}`, (event) => cb(event.payload));
  },
  /** Ask before throwing away the unsaved changes of these files. */
  confirmDiscard: (names: string[], title: string, okLabel: string, theme = false) => confirm(
    [
      theme && "Se fechar, os ajustes do tema shadcn que você ainda não aplicou serão perdidos.",
      names.length > 0 && `Há arquivos sem salvar. Se continuar, as alterações serão perdidas.\n\n${names.join("\n")}`,
    ].filter(Boolean).join("\n\n"),
    { title, kind: "warning", okLabel, cancelLabel: "Cancelar" },
  ),
  /** The window only closes when `canClose` resolves to true. */
  listenCloseRequested: async (canClose: () => Promise<boolean>): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return getCurrentWindow().onCloseRequested(async (event) => {
      if (!await canClose()) event.preventDefault();
    });
  },
  listenWorkspaceUpdates: async (
    cb: (snap: WorkspaceSnapshot) => void
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<WorkspaceSnapshot>("workspace:updated", (event) => void receive(event.payload).then(cb));
  },
  listenCatalogUpdates: async (cb: (update: CatalogUpdate) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return listen<CatalogUpdate>("catalog:updated", (event) => cb(event.payload));
  },
  listenDevServerUpdates: async (
    cb: (snap: DevServerSnapshot) => void
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<DevServerSnapshot>("dev-server:updated", (event) => cb(event.payload));
  },
  listenWorkbenchPreviewUpdates: async (
    cb: (snap: WorkbenchPreviewSnapshot) => void
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<WorkbenchPreviewSnapshot>("workbench-preview:updated", (event) =>
      cb(event.payload)
    );
  },
};
