import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AcpHarnessConfig,
  AcpSessionInfo,
  AcpUiEvent,
  CodeConnectEntry,
  CreateDesignSystemInput,
  DesignIRDocument,
  DocumentRole,
  ImportRegistryResponse,
  ScannedComponent,
  StorybookCatalog,
  TokenExportBundle,
  UpdateDesignSystemInput,
  WorkspaceSnapshot,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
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

export const api = {
  getWorkspaceState: () => invoke<WorkspaceSnapshot>("get_workspace_state"),
  loadSampleWorkspace: () => invoke<WorkspaceSnapshot>("load_sample_workspace"),
  openFigFile: (path: string, role: DocumentRole) =>
    invoke<WorkspaceSnapshot>("open_fig_file", { path, role }),
  importFigmaClipboard: (payload: string, name?: string) =>
    invoke<WorkspaceSnapshot>("import_figma_clipboard", { payload, name: name ?? null }),
  removeFigDocument: (docId: string) =>
    invoke<WorkspaceSnapshot>("remove_fig_document", { docId }),
  getFrameIr: (docId: string, nodeId: string) =>
    invoke<DesignIRDocument>("get_frame_ir", { docId, nodeId }),
  getDesignTokens: () => invoke<TokenExportBundle>("get_design_tokens"),
  setActiveDesignSystem: (profileId: string) =>
    invoke<WorkspaceSnapshot>("set_active_design_system", { profileId }),
  createDesignSystem: (input: CreateDesignSystemInput) =>
    invoke<WorkspaceSnapshot>("create_design_system", { input }),
  updateDesignSystem: (input: UpdateDesignSystemInput) =>
    invoke<WorkspaceSnapshot>("update_design_system", { input }),
  deleteDesignSystem: (profileId: string) =>
    invoke<WorkspaceSnapshot>("delete_design_system", { profileId }),
  addDsComponent: (component: ScannedComponent) =>
    invoke<WorkspaceSnapshot>("add_ds_component", { component }),
  importShadcnRegistry: (source: string) =>
    invoke<ImportRegistryResponse>("import_shadcn_registry", { source }),
  saveDesignSystemsToRepo: () => invoke<string>("save_design_systems_to_repo"),
  setTargetRepository: (repoPath: string) =>
    invoke<WorkspaceSnapshot>("set_target_repository", { repoPath }),
  upsertCodeConnect: (entry: CodeConnectEntry) =>
    invoke<WorkspaceSnapshot>("upsert_code_connect", { entry }),
  deleteCodeConnect: (entryId: string) =>
    invoke<WorkspaceSnapshot>("delete_code_connect", { entryId }),
  saveCodeConnectToRepo: () => invoke<string>("save_code_connect_to_repo"),
  autoDiscoverCodeConnect: () => invoke<CodeConnectEntry[]>("auto_discover_code_connect"),
  connectStorybook: (url: string) => invoke<StorybookCatalog>("connect_storybook", { url }),
  disconnectStorybook: () => invoke<StorybookCatalog>("disconnect_storybook"),
  updateAcpConfig: (config: AcpHarnessConfig) =>
    invoke<AcpHarnessConfig>("update_acp_config", { config }),
  acpStatus: () => invoke<AcpSessionInfo>("acp_status"),
  acpConnect: () => invoke<AcpSessionInfo>("acp_connect"),
  acpDisconnect: () => invoke<void>("acp_disconnect"),
  acpSendPrompt: (
    prompt: string,
    attachFrameDocId?: string | null,
    attachFrameNodeId?: string | null
  ) =>
    invoke<unknown>("acp_send_prompt", {
      prompt,
      attachFrameDocId: attachFrameDocId ?? null,
      attachFrameNodeId: attachFrameNodeId ?? null,
    }),
  acpCancelTurn: () => invoke<void>("acp_cancel_turn"),
  acpRespondPermission: (requestId: string, optionId: string | null) =>
    invoke<void>("acp_respond_permission", { requestId, optionId }),
  writeGeneratedFile: (relativePath: string, content: string) =>
    invoke<string>("write_generated_file", { relativePath, content }),
  listenAcpEvents: async (cb: (evt: AcpUiEvent) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      return () => {};
    }
    return listen<AcpUiEvent>("acp:event", (event) => cb(event.payload));
  },
};
