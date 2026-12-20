pub mod acp;
pub mod code_connect;
pub mod design_systems;
pub mod editor;
pub mod error;
pub mod figma;
pub mod mcp_server;
pub mod storybook;
pub mod workspace;

use crate::acp::client::{AcpClientManager, EventEmitter};
use crate::acp::protocol::{AcpHarnessConfig, AcpSessionInfo, AcpUiEvent};
use crate::code_connect::{CodeConnectEntry, CodeConnectRegistry};
use crate::design_systems::registry::{
    detect_shadcn_components_json, load_shadcn_registry_source,
};
use crate::design_systems::{CreateDesignSystemInput, DesignSystemStore, UpdateDesignSystemInput};
use crate::editor::components::{
    instantiate_symbol_in_doc, reconcile_instances_for_mutated_symbols, switch_instance_variant,
};
use crate::editor::modes::{
    apply_variable_mode_to_node, refresh_active_modes_for_design_system,
};
use crate::editor::{
    create_blank_document, execute_transaction, redo_document, undo_document, TransactionRequest,
    TransactionResponse,
};
use crate::error::{AppError, AppResult};
use crate::figma::exporter::{save_exported_asset, ExportAssetResult};
use crate::figma::ir::{build_design_ir, DesignIRDocument};
use crate::figma::parser::{
    find_node, parse_fig_file_with_archive, parse_figma_clipboard_with_archive,
    resolve_cross_file_references, DocumentRole,
};
use crate::figma::roundtrip::{
    export_nodes_to_figma_clipboard, save_document_to_fig_file_with_thumbnail,
    FigmaClipboardExport, SaveFigResult,
};
use crate::figma::tokens::{extract_design_tokens_with_profile, TokenExportBundle};
use crate::mcp_server::{start_live_mcp_bridge, LiveBridgeEndpoint};
use crate::storybook::{
    fetch_storybook_index, scan_repository_components, ScannedComponent, StorybookCatalog,
};
use crate::workspace::{WorkspaceSnapshot, WorkspaceState};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorDispatchResult {
    pub workspace: WorkspaceSnapshot,
    pub transaction: TransactionResponse,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFigResponse {
    pub result: SaveFigResult,
    pub workspace: WorkspaceSnapshot,
}

pub struct ManagedAppState {
    pub workspace: Arc<Mutex<WorkspaceState>>,
    pub acp: Arc<AcpClientManager>,
    pub mcp_bridge: Arc<Mutex<Option<LiveBridgeEndpoint>>>,
}

#[tauri::command]
fn get_workspace_state(state: State<'_, ManagedAppState>) -> AppResult<WorkspaceSnapshot> {
    Ok(state.workspace.lock().to_snapshot())
}

#[tauri::command]
fn load_sample_workspace(
    preset: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let kind = preset.as_deref().unwrap_or("laranjapay");
    let fresh = WorkspaceState::initialize_with_showcase(kind);
    let snap = fresh.to_snapshot();
    *state.workspace.lock() = fresh;
    Ok(snap)
}

#[tauri::command]
fn open_fig_file(
    path: String,
    role: DocumentRole,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let (parsed, archive) = parse_fig_file_with_archive(&PathBuf::from(&path), role)?;
    let mut ws = state.workspace.lock();
    ws.raw_archives.insert(parsed.id.clone(), archive);
    if let Some(pos) = ws
        .documents
        .iter()
        .position(|d| d.file_path.as_deref() == Some(path.as_str()))
    {
        let old_id = ws.documents[pos].id.clone();
        ws.raw_archives.remove(&old_id);
        ws.history.by_doc.remove(&old_id);
        ws.documents[pos] = parsed;
    } else {
        ws.documents.push(parsed);
    }
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn import_figma_clipboard(
    payload: String,
    name: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let (parsed, archive) = parse_figma_clipboard_with_archive(&payload, name)?;
    let mut ws = state.workspace.lock();
    ws.raw_archives.insert(parsed.id.clone(), archive);
    ws.documents.push(parsed);
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn remove_fig_document(
    doc_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.documents.retain(|d| d.id != doc_id);
    ws.raw_archives.remove(&doc_id);
    ws.history.by_doc.remove(&doc_id);
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn create_new_document(
    name: String,
    role: DocumentRole,
    preset: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let doc = create_blank_document(name, role, preset.as_deref());
    let mut ws = state.workspace.lock();
    ws.documents.push(doc);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn dispatch_editor_ops(
    req: TransactionRequest,
    state: State<'_, ManagedAppState>,
) -> AppResult<EditorDispatchResult> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == req.doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", req.doc_id)))?;
    let WorkspaceState {
        documents, history, ..
    } = &mut *ws;
    let tx = execute_transaction(&mut documents[doc_idx], history, &req)?;
    reconcile_instances_for_mutated_symbols(&mut ws.documents, &tx.outcome.mutated_node_ids);
    resolve_cross_file_references(&mut ws.documents);
    let snapshot = ws.to_snapshot();
    Ok(EditorDispatchResult {
        workspace: snapshot,
        transaction: tx,
    })
}

#[tauri::command]
fn instantiate_component(
    target_doc_id: String,
    parent_id: String,
    symbol_doc_id: String,
    symbol_node_id: String,
    x: f64,
    y: f64,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    let symbol = ws
        .documents
        .iter()
        .find(|d| d.id == symbol_doc_id)
        .and_then(|d| find_node(d, &symbol_node_id))
        .cloned()
        .ok_or_else(|| AppError::NotFound("Master component not found".into()))?;

    let target_idx = ws
        .documents
        .iter()
        .position(|d| d.id == target_doc_id)
        .ok_or_else(|| AppError::NotFound("Target document not found".into()))?;
    let before = ws.documents[target_idx].pages.clone();
    let inst_id = instantiate_symbol_in_doc(
        &mut ws.documents[target_idx],
        &parent_id,
        &symbol,
        &symbol_doc_id,
        x,
        y,
    )?;
    crate::editor::layout::recompute_document_layouts(&mut ws.documents[target_idx]);
    let after = ws.documents[target_idx].pages.clone();
    ws.history.get_or_create(&target_doc_id).record(
        format!("Instanciar {}", symbol.name),
        "user".into(),
        None,
        before,
        after,
        &[inst_id],
        &[],
    );
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn switch_variant(
    doc_id: String,
    node_id: String,
    variant_props: std::collections::HashMap<String, String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let before = ws.documents[doc_idx].pages.clone();
    switch_instance_variant(&mut ws.documents, doc_idx, &node_id, &variant_props)?;
    crate::editor::layout::recompute_document_layouts(&mut ws.documents[doc_idx]);
    let after = ws.documents[doc_idx].pages.clone();
    ws.history.get_or_create(&doc_id).record(
        "Trocar variante".into(),
        "user".into(),
        None,
        before,
        after,
        &[node_id],
        &[],
    );
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn apply_variable_mode(
    doc_id: String,
    node_id: String,
    mode_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let before = ws.documents[doc_idx].pages.clone();
    let docs_ro = ws.documents.clone();
    let active_ds = ws.active_ds().clone();
    let mutated = apply_variable_mode_to_node(
        &docs_ro,
        &mut ws.documents[doc_idx],
        &node_id,
        &mode_id,
        Some(&active_ds),
    )?;
    let after = ws.documents[doc_idx].pages.clone();
    ws.history.get_or_create(&doc_id).record(
        format!("Modo: {}", mode_id),
        "user".into(),
        None,
        before,
        after,
        &mutated,
        &[],
    );
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn export_asset_file(
    path: String,
    format: String,
    payload: String,
    width_pt: f64,
    height_pt: f64,
    pixel_width: u32,
    pixel_height: u32,
) -> AppResult<ExportAssetResult> {
    save_exported_asset(
        &PathBuf::from(&path),
        &format,
        &payload,
        width_pt,
        height_pt,
        pixel_width,
        pixel_height,
    )
}

#[tauri::command]
fn undo_document_edit(
    doc_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let WorkspaceState {
        documents, history, ..
    } = &mut *ws;
    undo_document(&mut documents[doc_idx], history)?;
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn redo_document_edit(
    doc_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let WorkspaceState {
        documents, history, ..
    } = &mut *ws;
    redo_document(&mut documents[doc_idx], history)?;
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn save_fig_file(
    doc_id: String,
    path: Option<String>,
    thumbnail_png_base64: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<SaveFigResponse> {
    let mut ws = state.workspace.lock();
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;

    let target_path = path
        .or_else(|| ws.documents[doc_idx].file_path.clone())
        .ok_or_else(|| {
            AppError::InvalidInput("Choose a destination .fig file path to save".into())
        })?;

    let archive = ws.raw_archives.get(&doc_id).cloned();
    let (mutated, deleted) = ws
        .history
        .by_doc
        .get(&doc_id)
        .map(|st| (st.mutated_node_ids.clone(), st.deleted_node_ids.clone()))
        .unwrap_or_else(|| (HashSet::new(), HashSet::new()));

    let res = save_document_to_fig_file_with_thumbnail(
        &ws.documents[doc_idx],
        &PathBuf::from(&target_path),
        archive.as_ref(),
        &mutated,
        &deleted,
        thumbnail_png_base64.as_deref(),
    )?;

    if let Some(ref b64) = thumbnail_png_base64 {
        if !b64.trim().is_empty() {
            ws.documents[doc_idx].thumbnail_data_uri =
                Some(format!("data:image/png;base64,{}", b64.trim()));
        }
    }

    ws.documents[doc_idx].file_path = Some(target_path.clone());
    if let Some(stem) = PathBuf::from(&target_path)
        .file_name()
        .and_then(|s| s.to_str())
    {
        ws.documents[doc_idx].name = stem.to_string();
    }
    ws.history.get_or_create(&doc_id).mark_saved();

    Ok(SaveFigResponse {
        result: res,
        workspace: ws.to_snapshot(),
    })
}

#[tauri::command]
fn export_figma_clipboard(
    doc_id: String,
    node_ids: Vec<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<FigmaClipboardExport> {
    let ws = state.workspace.lock();
    let doc = ws
        .documents
        .iter()
        .find(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let archive = ws.raw_archives.get(&doc_id);
    export_nodes_to_figma_clipboard(doc, &node_ids, archive)
}

#[tauri::command]
fn get_frame_ir(
    doc_id: String,
    node_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<DesignIRDocument> {
    let ws = state.workspace.lock();
    let doc = ws
        .documents
        .iter()
        .find(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{}' not found", doc_id)))?;
    let node = find_node(doc, &node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;
    let active_ds = ws.active_ds();
    let tokens = extract_design_tokens_with_profile(&ws.documents, &active_ds.reference_tokens);
    Ok(build_design_ir(node, &active_ds.code_connect, &tokens.tokens))
}

#[tauri::command]
fn get_design_tokens(state: State<'_, ManagedAppState>) -> AppResult<TokenExportBundle> {
    let ws = state.workspace.lock();
    let active_ds = ws.active_ds();
    Ok(extract_design_tokens_with_profile(
        &ws.documents,
        &active_ds.reference_tokens,
    ))
}

#[tauri::command]
fn set_active_design_system(
    profile_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.design_systems.set_active(&profile_id)?;
    let active = ws.active_ds().clone();
    refresh_active_modes_for_design_system(&mut ws.documents, &active);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn create_design_system(
    input: CreateDesignSystemInput,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.design_systems.create_profile(input)?;
    if let Some(ref repo) = ws.target_repo_path {
        let _ = ws.design_systems.save_to_path(repo);
    }
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn update_design_system(
    input: UpdateDesignSystemInput,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.design_systems.update_profile(input)?;
    if let Some(ref repo) = ws.target_repo_path {
        let _ = ws.design_systems.save_to_path(repo);
    }
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn delete_design_system(
    profile_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.design_systems.delete_profile(&profile_id)?;
    if let Some(ref repo) = ws.target_repo_path {
        let _ = ws.design_systems.save_to_path(repo);
    }
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn add_ds_component(
    component: ScannedComponent,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.design_systems.add_component_to_active(component)?;
    if let Some(ref repo) = ws.target_repo_path {
        let _ = ws.design_systems.save_to_path(repo);
    }
    Ok(ws.to_snapshot())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportRegistryResponse {
    workspace: WorkspaceSnapshot,
    imported_count: usize,
    detected_primitives: Option<String>,
}

#[tauri::command]
async fn import_shadcn_registry(
    source: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<ImportRegistryResponse> {
    let (profile_id, scope) = {
        let ws = state.workspace.lock();
        let ds = ws.active_ds();
        (ds.id.clone(), ds.package_scope.clone())
    };

    let result = load_shadcn_registry_source(&source, &profile_id, &scope).await?;
    let is_url = source.trim().starts_with("http://") || source.trim().starts_with("https://");

    let mut ws = state.workspace.lock();
    let added = ws.design_systems.merge_registry_components_into_active(
        result.components,
        result.detected_primitives.clone(),
        if is_url { Some(source.trim().to_string()) } else { None },
    );
    if let Some(ref repo) = ws.target_repo_path {
        let _ = ws.design_systems.save_to_path(repo);
    }

    Ok(ImportRegistryResponse {
        workspace: ws.to_snapshot(),
        imported_count: added.max(result.imported_count),
        detected_primitives: result.detected_primitives,
    })
}

#[tauri::command]
fn save_design_systems_to_repo(state: State<'_, ManagedAppState>) -> AppResult<String> {
    let ws = state.workspace.lock();
    let repo = ws.target_repo_path.as_ref().ok_or_else(|| {
        AppError::InvalidInput("Selecione um repositório alvo antes de salvar perfis de Design System".into())
    })?;
    let path = ws.design_systems.save_to_path(repo)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn set_target_repository(
    repo_path: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let dir = PathBuf::from(&repo_path);
    if !dir.exists() || !dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "Target directory does not exist: {}",
            repo_path
        )));
    }

    let scanned = scan_repository_components(&dir)?;
    let detected_shadcn = detect_shadcn_components_json(&dir);
    let loaded_profiles = DesignSystemStore::load_from_path(&dir)?;
    let loaded_cc = CodeConnectRegistry::load_from_repo(&dir)?;

    let mut ws = state.workspace.lock();
    ws.target_repo_path = Some(dir);
    ws.detected_shadcn = detected_shadcn;
    ws.repo_scanned_components = scanned;
    if let Some(store) = loaded_profiles {
        ws.design_systems = store;
    }
    if let Some(cc) = loaded_cc {
        ws.active_ds_mut().code_connect = cc;
    }
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn upsert_code_connect(
    entry: CodeConnectEntry,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.active_ds_mut().code_connect.upsert_entry(entry);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn delete_code_connect(
    entry_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let mut ws = state.workspace.lock();
    ws.active_ds_mut().code_connect.remove_entry(&entry_id);
    Ok(ws.to_snapshot())
}

#[tauri::command]
fn save_code_connect_to_repo(state: State<'_, ManagedAppState>) -> AppResult<String> {
    let ws = state.workspace.lock();
    let repo = ws.target_repo_path.as_ref().ok_or_else(|| {
        AppError::InvalidInput(
            "Select a target repository before saving figforge.connect.json".into(),
        )
    })?;
    let _ = ws.design_systems.save_to_path(repo);
    ws.active_ds().code_connect.save_to_repo(repo)
}

#[tauri::command]
fn auto_discover_code_connect(
    state: State<'_, ManagedAppState>,
) -> AppResult<Vec<CodeConnectEntry>> {
    let ws = state.workspace.lock();
    let all_fig_components: Vec<_> = ws
        .documents
        .iter()
        .flat_map(|d| d.components.clone())
        .collect();
    let catalog = ws.merged_storybook_catalog();
    Ok(ws
        .active_ds()
        .code_connect
        .auto_discover(&all_fig_components, &catalog.local_components))
}

#[tauri::command]
async fn connect_storybook(
    url: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<StorybookCatalog> {
    let stories = fetch_storybook_index(&url).await?;
    let mut ws = state.workspace.lock();
    ws.storybook_mode = "hybrid".into();
    ws.storybook_url = Some(url);
    ws.external_stories = stories;
    Ok(ws.merged_storybook_catalog())
}

#[tauri::command]
fn disconnect_storybook(state: State<'_, ManagedAppState>) -> AppResult<StorybookCatalog> {
    let mut ws = state.workspace.lock();
    ws.storybook_mode = "workbench".into();
    ws.storybook_url = None;
    ws.external_stories.clear();
    Ok(ws.merged_storybook_catalog())
}

#[tauri::command]
fn update_acp_config(
    config: AcpHarnessConfig,
    state: State<'_, ManagedAppState>,
) -> AppResult<AcpHarnessConfig> {
    let mut ws = state.workspace.lock();
    ws.acp_config = config.clone();
    Ok(config)
}

#[tauri::command]
async fn acp_status(state: State<'_, ManagedAppState>) -> AppResult<AcpSessionInfo> {
    Ok(state.acp.status().await)
}

#[tauri::command]
async fn acp_connect(
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<AcpSessionInfo> {
    let (config, cwd, snapshot_path) = {
        let ws = state.workspace.lock();
        let cwd = ws
            .target_repo_path
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let snap = ws.write_mcp_snapshot_file().ok();
        (ws.acp_config.clone(), cwd, snap)
    };

    let bridge_tuple = state
        .mcp_bridge
        .lock()
        .as_ref()
        .map(|b| (b.addr.clone(), b.token.clone()));

    let emitter: EventEmitter = Arc::new(move |evt: AcpUiEvent| {
        let _ = app.emit("acp:event", evt);
    });

    state
        .acp
        .connect(config, cwd, snapshot_path, bridge_tuple, emitter)
        .await
}

#[tauri::command]
async fn acp_disconnect(state: State<'_, ManagedAppState>) -> AppResult<()> {
    state.acp.disconnect().await;
    Ok(())
}

#[tauri::command]
async fn acp_send_prompt(
    prompt: String,
    attach_frame_doc_id: Option<String>,
    attach_frame_node_id: Option<String>,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<Value> {
    let enriched_prompt = {
        let ws = state.workspace.lock();
        let _ = ws.write_mcp_snapshot_file();
        let ds = ws.active_ds();
        let ds_header = ds.build_acp_context_block();

        if let (Some(did), Some(nid)) = (attach_frame_doc_id, attach_frame_node_id) {
            if let Some(doc) = ws.documents.iter().find(|d| d.id == did) {
                if let Some(node) = find_node(doc, &nid) {
                    let tokens =
                        extract_design_tokens_with_profile(&ws.documents, &ds.reference_tokens);
                    let ir = build_design_ir(node, &ds.code_connect, &tokens.tokens);
                    format!("{}\n\n---\n{}\n\n---\n{}", prompt, ds_header, ir.llm_markdown)
                } else {
                    format!("{}\n\n---\n{}", prompt, ds_header)
                }
            } else {
                format!("{}\n\n---\n{}", prompt, ds_header)
            }
        } else {
            format!("{}\n\n---\n{}", prompt, ds_header)
        }
    };

    let emitter: EventEmitter = Arc::new(move |evt: AcpUiEvent| {
        let _ = app.emit("acp:event", evt);
    });

    state.acp.send_prompt(enriched_prompt, emitter).await
}

#[tauri::command]
async fn acp_cancel_turn(state: State<'_, ManagedAppState>) -> AppResult<()> {
    state.acp.cancel_turn().await
}

#[tauri::command]
async fn acp_respond_permission(
    request_id: String,
    option_id: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<()> {
    state.acp.respond_permission(&request_id, option_id).await
}

#[tauri::command]
fn write_generated_file(
    relative_path: String,
    content: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<String> {
    let ws = state.workspace.lock();
    let repo = ws
        .target_repo_path
        .as_ref()
        .ok_or_else(|| AppError::InvalidInput("Select a target repository first".into()))?;
    let root = repo.canonicalize()?;
    let target = root.join(&relative_path);
    let mut normalized = PathBuf::new();
    for comp in target.components() {
        match comp {
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::CurDir => {}
            other => normalized.push(other),
        }
    }
    if !normalized.starts_with(&root) {
        return Err(AppError::InvalidInput(
            "Output path must stay inside the target repository".into(),
        ));
    }
    if let Some(parent) = normalized.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&normalized, content)?;
    Ok(normalized.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let workspace = Arc::new(Mutex::new(WorkspaceState::initialize_with_sample()));
    let mcp_bridge: Arc<Mutex<Option<LiveBridgeEndpoint>>> = Arc::new(Mutex::new(None));

    let managed = ManagedAppState {
        workspace: workspace.clone(),
        acp: Arc::new(AcpClientManager::default()),
        mcp_bridge: mcp_bridge.clone(),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let ws_clone = workspace.clone();
            let bridge_slot = mcp_bridge.clone();
            tauri::async_runtime::spawn(async move {
                let handle_emit = handle.clone();
                if let Ok(endpoint) = start_live_mcp_bridge(ws_clone, move |ws| {
                    let _ = handle_emit.emit("workspace:updated", ws.to_snapshot());
                })
                .await
                {
                    *bridge_slot.lock() = Some(endpoint);
                }
            });
            Ok(())
        })
        .manage(managed)
        .invoke_handler(tauri::generate_handler![
            get_workspace_state,
            load_sample_workspace,
            open_fig_file,
            import_figma_clipboard,
            remove_fig_document,
            create_new_document,
            dispatch_editor_ops,
            instantiate_component,
            switch_variant,
            apply_variable_mode,
            export_asset_file,
            undo_document_edit,
            redo_document_edit,
            save_fig_file,
            export_figma_clipboard,
            get_frame_ir,
            get_design_tokens,
            set_active_design_system,
            create_design_system,
            update_design_system,
            delete_design_system,
            add_ds_component,
            import_shadcn_registry,
            save_design_systems_to_repo,
            set_target_repository,
            upsert_code_connect,
            delete_code_connect,
            save_code_connect_to_repo,
            auto_discover_code_connect,
            connect_storybook,
            disconnect_storybook,
            update_acp_config,
            acp_status,
            acp_connect,
            acp_disconnect,
            acp_send_prompt,
            acp_cancel_turn,
            acp_respond_permission,
            write_generated_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FigForge Studio");
}
