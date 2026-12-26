//! The builder uses a separate ACP session, workspace and event stream. Only
//! an explicitly saved preview becomes available in the personal library.
use crate::acp::client::{AcpClientManager, EventEmitter, SessionServers};
use crate::acp::config_store::AdapterTrustStore;
use crate::acp::protocol::{AcpHarnessConfig, AcpUiEvent};
use crate::design_systems::DesignSystemProfile;
use crate::error::{AppError, AppResult};
use crate::figma::{parser::DocumentRole, roundtrip::serialize_document_to_fig_bytes};
use crate::workspace::library::{self, Draft, Library, Origin, Preview, Summary};
use crate::workspace::{project, WorkspaceState};
use crate::acp::turn as agent_turn;
use crate::{editor, start_guarded_mcp_bridge, CanvasAccess, ManagedAppState};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{ipc::Channel, State};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Studio {
    pub client: AcpClientManager,
    cancel: tokio::sync::Notify,
    draft: Arc<Mutex<Option<Draft>>>,
}

#[derive(Deserialize)]
#[serde(tag = "origin", rename_all = "snake_case")]
pub(crate) enum Input {
    Agent { prompt: String },
    Figma { path: PathBuf },
}

#[derive(Serialize)]
pub(crate) struct DraftPreview {
    id: String,
    preview: Preview,
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.into())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileChoice {
    id: String,
    template_id: Option<String>,
}

impl ProfileChoice {
    fn resolve(&self, state: &ManagedAppState) -> AppResult<DesignSystemProfile> {
        match &self.template_id {
            Some(id) => Library::local()?.profile(id, &self.id),
            None => project::profile(&state.workspace.lock().design_systems, &self.id),
        }
    }
}

impl Studio {
    pub fn cancel(&self) {
        self.cancel.notify_waiters();
    }

    pub async fn generate(
        &self,
        config: AcpHarnessConfig,
        ds: &DesignSystemProfile,
        prompt: &str,
        emit: EventEmitter,
    ) -> AppResult<Vec<u8>> {
        let result = tokio::select! {
            _ = self.cancel.notified() => Err(invalid("Geração interrompida.")),
            output = generate(&self.client, config, ds, prompt, emit) => output,
        };
        self.client.disconnect().await;
        result
    }
}

async fn generate(
    client: &AcpClientManager,
    config: AcpHarnessConfig,
    ds: &DesignSystemProfile,
    prompt: &str,
    emit: EventEmitter,
) -> AppResult<Vec<u8>> {
    if prompt.trim().is_empty() {
        return Err(invalid("Descreva o que o agente deve criar."));
    }
    if !config.attach_mcp_server {
        return Err(invalid(
            "Ative o MCP nas configurações do agente para gerar o template.",
        ));
    }
    let dir = tempfile::tempdir()?;
    let mut ws = WorkspaceState::empty();
    ws.design_systems.active_id = ds.id.clone();
    ws.design_systems.profiles = vec![ds.clone()];
    let mut doc = editor::create_blank_document("Telas.fig".into(), DocumentRole::Screen, None);
    doc.pages[0].children.clear();
    doc.node_count = 1;
    ws.documents.push(doc);
    let workspace = Arc::new(Mutex::new(ws));
    let gate = Arc::new(AtomicBool::new(false));
    let bridge = start_guarded_mcp_bridge(workspace.clone(), |_| {}, gate.clone()).await?;
    let trust = AdapterTrustStore::default_store()?;
    let servers = SessionServers {
        bridge: Some((bridge.addr.clone(), bridge.token.clone())),
        ..Default::default()
    };
    let session = client
        .connect_for_area(
            config,
            agent_turn::Mode::Design,
            dir.path().into(),
            servers,
            &trust,
            emit.clone(),
        )
        .await?;
    if !session.mcp_live {
        return Err(invalid(
            "O agente não conseguiu se conectar ao Canvas do template.",
        ));
    }
    let request = agent_turn::prompt(
        agent_turn::Mode::Design,
        &format!("{}\n\nCrie o template no documento Telas.fig existente. Use apenas esse documento e o Design System selecionado.", prompt.trim()),
        &ds.build_acp_context_block(), None, &session.details.mcp_tools, "",
    );
    gate.store(true, Ordering::Release);
    let access = CanvasAccess(&gate);
    let result = client.send_prompt(request, emit).await;
    drop(access);
    let result = result?;
    if result["stopReason"] != "end_turn"
        || result["figmify"]["failedTools"].as_u64().unwrap_or(0) > 0
    {
        return Err(invalid(
            "O agente não concluiu a geração. Revise o pedido e tente novamente.",
        ));
    }
    let mut ws = workspace.lock();
    if ws.documents.len() != 1 {
        return Err(invalid(
            "Peça ao agente para criar todas as telas em Telas.fig.",
        ));
    }
    let doc = ws.documents.pop().unwrap();
    if doc.pages.iter().all(|page| page.children.is_empty()) {
        return Err(invalid(
            "O agente não criou nenhuma tela. Confira as permissões e tente de novo.",
        ));
    }
    serialize_document_to_fig_bytes(&doc, None, &Default::default(), &Default::default())
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|e| invalid(&e.to_string()))?
}

#[tauri::command]
pub(crate) async fn list_templates() -> AppResult<Vec<Summary>> {
    blocking(|| Library::local()?.list()).await
}

#[tauri::command]
pub(crate) async fn prepare_template(
    choice: ProfileChoice,
    input: Input,
    on_event: Channel<AcpUiEvent>,
    state: State<'_, ManagedAppState>,
    studio: State<'_, Studio>,
) -> AppResult<DraftPreview> {
    let _turn = state
        .turn
        .try_lock()
        .map_err(|_| invalid("Aguarde o agente concluir a execução atual."))?;
    let profile = choice.resolve(&state)?;
    let (origin, bytes) = match input {
        Input::Figma { path } => (
            Origin::Figma,
            blocking(move || project::read_fig(&path)).await?,
        ),
        Input::Agent { prompt } => {
            let mut config = state.workspace.lock().acp_config.clone();
            // The template has its own temporary workspace outside the project.
            config.reset_bypass();
            let emit: EventEmitter = Arc::new(move |event| {
                if matches!(
                    &event,
                    AcpUiEvent::PermissionRequest { .. }
                        | AcpUiEvent::Connected { .. }
                        | AcpUiEvent::SessionUpdate {
                            tool_title: Some(_),
                            ..
                        }
                ) {
                    let _ = on_event.send(event);
                }
            });
            (
                Origin::Agent,
                studio.generate(config, &profile, &prompt, emit).await?,
            )
        }
    };
    let slot = studio.draft.clone();
    blocking(move || {
        let preview = library::preview(&bytes)?;
        let id = Uuid::new_v4().to_string();
        *slot.lock() = Some(Draft {
            id: id.clone(),
            profile,
            origin,
            bytes,
        });
        Ok(DraftPreview { id, preview })
    })
    .await
}

#[tauri::command]
pub(crate) async fn respond_template_permission(
    request_id: String,
    option_id: Option<String>,
    studio: State<'_, Studio>,
) -> AppResult<()> {
    studio
        .client
        .respond_permission(&request_id, option_id)
        .await
}

#[tauri::command]
pub(crate) fn cancel_template_generation(studio: State<'_, Studio>) {
    studio.cancel();
}

#[tauri::command]
pub(crate) fn discard_template(draft_id: String, studio: State<'_, Studio>) {
    studio.draft.lock().take_if(|d| d.id == draft_id);
}

#[tauri::command]
pub(crate) async fn save_template(
    draft_id: String,
    choice: ProfileChoice,
    name: String,
    studio: State<'_, Studio>,
    state: State<'_, ManagedAppState>,
) -> AppResult<Summary> {
    let profile = choice.resolve(&state)?;
    let slot = studio.draft.clone();
    blocking(move || {
        let mut slot = slot.lock();
        let draft = slot
            .as_mut()
            .filter(|d| d.id == draft_id)
            .ok_or_else(|| invalid("Gere uma nova prévia antes de salvar."))?;
        draft.bind(profile)?;
        let result = Library::local()?.save(draft, &name)?;
        slot.take();
        Ok(result)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_template(id: String) -> AppResult<()> {
    blocking(move || Library::local()?.remove(&id)).await
}
