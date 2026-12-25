//! Local development server detection and lifecycle management for the Code tab.
//! Tied to the active target repository path (never torn down by Design System or ACP config switches).

mod conflict;
mod dependencies;
mod detect;
mod environment;
mod install;
mod revision;
mod run;
pub(crate) mod runner;
mod trust;

use crate::design_systems::DesignSystemProfile;
use crate::error::{AppError, AppResult};
use crate::storybook::preview::approve_root_preview;
use crate::workspace::web_app::unresolved_imports;
use crate::ManagedAppState;
use dependencies::DependencyState;
use detect::{DevServerPlan, DevServerTarget};
pub(crate) use detect::{read_limited, read_up_to, safe_file, PackageManager, VITE_CONFIG_FILES};
pub(crate) use revision::{chooses_packages, files_digest, readable_files_digest};
pub(crate) use trust::{data_dir, lock_ledgers, write_ledger};
pub(crate) use install::InstallStore;
pub use install::PendingInstall;
use runner::{
    detect_server_signal, sanitize_log_line, signal_process_group, spawn_resolved, terminate_child,
    ServerSignal,
};
use serde::Serialize;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Child;
use tokio::sync::{oneshot, Mutex, MutexGuard, OwnedMutexGuard};
use tokio::task::JoinHandle;
use trust::TrustStore;

/// Script that every generated app starts with.
const CREATED_TARGET: &str = "root:dev";

/// Approves what Figmify itself just wrote: the `dev` script, the install and the preview in
/// Componentes. Only for a folder created in this same request.
pub(crate) fn trust_created_project(root: &Path) -> AppResult<()> {
    trust_created_project_in(root, &data_dir()?)
}

fn trust_created_project_in(root: &Path, data_dir: &Path) -> AppResult<()> {
    let root = root.canonicalize()?;
    let target = detect::inspect_with_stores(&root, None, None)
        .map_err(AppError::InvalidInput)?
        .and_then(|plan| plan.targets.into_iter().find(|t| t.id == CREATED_TARGET))
        .ok_or_else(|| AppError::InvalidInput("O projeto criado não tem o script dev.".into()))?;
    TrustStore::at(data_dir.join(trust::LEDGER_FILE)).record_trust(
        &root,
        &target.id,
        &target.trust_fingerprint,
    )?;
    InstallStore::at(data_dir.join(install::LEDGER_FILE))
        .approve_created(&root, &target.install.revision)?;
    approve_root_preview(&root, data_dir)
}

/// Imports of `profile` that a project created by Figmify lacks. Empty for any other project,
/// whose components are not known.
pub(crate) fn created_project_lacks(
    profile: &DesignSystemProfile,
    root: &Path,
) -> AppResult<Vec<String>> {
    created_project_lacks_in(profile, root, &data_dir()?)
}

fn created_project_lacks_in(
    profile: &DesignSystemProfile,
    root: &Path,
    data_dir: &Path,
) -> AppResult<Vec<String>> {
    if !InstallStore::at(data_dir.join(install::LEDGER_FILE)).is_created(root)? {
        return Ok(Vec::new());
    }
    Ok(unresolved_imports(profile, root))
}

const MAX_LOG_LINES: usize = 300;
const DEV_SERVER_EVENT: &str = "dev-server:updated";
const INSTALL_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Sends a snapshot to the interface.
type Emit = Arc<dyn Fn(DevServerSnapshot) + Send + Sync>;

fn emitter(app: AppHandle) -> Emit {
    Arc::new(move |snapshot| {
        let _ = app.emit(DEV_SERVER_EVENT, snapshot);
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DevServerStatus {
    Stopped,
    Available,
    Installing,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevServerLogLine {
    pub id: u64,
    pub stream: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevServerSnapshot {
    pub repo_path: Option<String>,
    pub status: DevServerStatus,
    pub external: bool,
    pub active_target_id: Option<String>,
    pub url: Option<String>,
    pub port: Option<u16>,
    pub error: Option<String>,
    /// The start failed in a way that installing the dependencies may solve.
    pub suggest_install: bool,
    /// In `Stopped`: an install that nothing followed ended well. False when someone stopped the
    /// server or cancelled an install, which the plan cannot tell apart from a finished one.
    pub install_finished: bool,
    candidates: Vec<conflict::Conflict>,
    pub plan: Option<DevServerPlan>,
    pub logs: Vec<DevServerLogLine>,
}

#[derive(Debug, Clone)]
pub struct ActiveServerContext {
    pub url: String,
    pub framework_label: String,
    pub script_name: String,
}

struct RunningProcess {
    pid: Option<u32>,
    stop_tx: Option<oneshot::Sender<()>>,
    reader_tasks: Vec<JoinHandle<()>>,
    waiter_task: Option<JoinHandle<()>>,
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        for task in &self.reader_tasks {
            task.abort();
        }
        if let Some(waiter) = &self.waiter_task {
            waiter.abort();
        }
        if let Some(pid) = self.pid {
            signal_process_group(pid, true);
        }
    }
}

struct InnerState {
    run_seq: u64,
    log_seq: u64,
    /// `log_seq` when the current process started. Earlier lines belong to the previous step.
    log_start: u64,
    repo_path: Option<PathBuf>,
    status: DevServerStatus,
    external: bool,
    active_target_id: Option<String>,
    active_framework_label: Option<String>,
    active_script_name: Option<String>,
    url: Option<String>,
    port: Option<u16>,
    error: Option<String>,
    hint: Option<conflict::Hint>,
    candidates: Vec<conflict::Conflict>,
    plan: Option<DevServerPlan>,
    logs: VecDeque<DevServerLogLine>,
    suggest_install: bool,
    install_finished: bool,
    process: Option<RunningProcess>,
    /// Lock on `node_modules`, between the end of an install process and the next step. While the
    /// process runs, the task that waits for it holds the lock.
    node_modules: Option<OwnedMutexGuard<()>>,
}

impl Default for InnerState {
    fn default() -> Self {
        Self {
            run_seq: 0,
            log_seq: 0,
            log_start: 0,
            repo_path: None,
            status: DevServerStatus::Stopped,
            external: false,
            active_target_id: None,
            active_framework_label: None,
            active_script_name: None,
            url: None,
            port: None,
            error: None,
            hint: None,
            candidates: Vec::new(),
            plan: None,
            logs: VecDeque::new(),
            suggest_install: false,
            install_finished: false,
            process: None,
            node_modules: None,
        }
    }
}

impl InnerState {
    fn push_log(&mut self, stream: &'static str, text: String) {
        if text.is_empty() {
            return;
        }
        self.log_seq += 1;
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(DevServerLogLine {
            id: self.log_seq,
            stream,
            text,
        });
    }

    /// Lines of the current process, oldest first.
    fn current_logs(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.logs
            .iter()
            .filter(|line| line.id > self.log_start)
            .map(|line| line.text.as_str())
    }

    fn snapshot(&self) -> DevServerSnapshot {
        DevServerSnapshot {
            repo_path: self
                .repo_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            status: self.status,
            external: self.external,
            active_target_id: self.active_target_id.clone(),
            url: self.url.clone(),
            port: self.port,
            error: self.error.clone(),
            suggest_install: self.suggest_install,
            install_finished: self.install_finished,
            candidates: self.candidates.clone(),
            plan: self.plan.clone(),
            logs: self.logs.iter().cloned().collect(),
        }
    }

    fn begin_target(
        &mut self,
        repo: PathBuf,
        plan: DevServerPlan,
        target: &DevServerTarget,
        keep_logs: bool,
    ) {
        self.run_seq += 1;
        self.reset_runtime(!keep_logs);
        self.log_start = self.log_seq;
        self.repo_path = Some(repo);
        self.plan = Some(plan);
        self.active_target_id = Some(target.id.clone());
        self.active_framework_label = Some(target.framework_label.to_owned());
        self.active_script_name = Some(target.script_name.clone());
    }

    fn offer_vite(&mut self, mut tickets: Vec<conflict::Conflict>) {
        // Keep the selection and confirmation stable only for unchanged processes.
        for ticket in &mut tickets {
            if let Some(previous) = self.candidates.iter().find(|old| old.same_instance(ticket)) {
                ticket.id.clone_from(&previous.id);
            }
        }
        self.status = DevServerStatus::Available;
        self.error = None;
        self.install_finished = false;
        self.candidates = tickets;
    }

    fn take_candidate(&mut self, id: &str) -> AppResult<(String, conflict::Conflict)> {
        let stale = || AppError::InvalidInput(conflict::STALE.into());
        if !matches!(self.status, DevServerStatus::Error | DevServerStatus::Available) {
            return Err(stale());
        }
        let target = self.active_target_id.clone().ok_or_else(stale)?;
        let index = self.candidates.iter().position(|c| c.id == id).ok_or_else(stale)?;
        let ticket = self.candidates.swap_remove(index);
        self.candidates.clear();
        Ok((target, ticket))
    }

    fn attach_vite(&mut self, url: String, port: u16) {
        self.status = DevServerStatus::Running;
        self.external = true;
        self.port = Some(port);
        self.push_log("system", format!("Conectado a {url} · O terminal de origem mantém o controle do Vite."));
        self.url = Some(url);
    }

    fn reset_runtime(&mut self, clear_logs: bool) {
        self.status = DevServerStatus::Stopped;
        self.external = false;
        self.active_target_id = None;
        self.active_framework_label = None;
        self.active_script_name = None;
        self.url = None;
        self.port = None;
        self.error = None;
        self.candidates.clear();
        self.hint = None;
        self.suggest_install = false;
        self.install_finished = false;
        self.node_modules = None;
        if clear_logs {
            self.logs.clear();
        }
    }
}

/// Where approvals are kept, where programs are searched and how long an install may take.
/// Only tests replace the defaults.
#[derive(Clone)]
struct Host {
    data_dir: Option<PathBuf>,
    bin_dirs: Option<Vec<PathBuf>>,
    install_limit: Duration,
    /// Runs when the step after an install begins.
    #[cfg(test)]
    on_next_step: Option<fn()>,
    /// Runs when the sequence ends, between reading the plan and changing the state.
    #[cfg(test)]
    on_settle: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            data_dir: None,
            bin_dirs: None,
            install_limit: INSTALL_LIMIT,
            #[cfg(test)]
            on_next_step: None,
            #[cfg(test)]
            on_settle: None,
        }
    }
}

impl Host {
    fn ledger(&self, file: &str) -> AppResult<PathBuf> {
        let dir = self.data_dir.clone().map_or_else(data_dir, Ok)?;
        Ok(dir.join(file))
    }

    fn trust(&self) -> AppResult<TrustStore> {
        Ok(TrustStore::at(self.ledger(trust::LEDGER_FILE)?))
    }

    fn installs(&self) -> AppResult<InstallStore> {
        Ok(InstallStore::at(self.ledger(install::LEDGER_FILE)?))
    }

    fn inspect(&self, root: &Path) -> Result<Option<DevServerPlan>, String> {
        let (trust, installs) = (self.trust().ok(), self.installs().ok());
        detect::inspect_with_stores(root, trust.as_ref(), installs.as_ref())
    }

    fn find_target(
        &self,
        root: &Path,
        target_id: &str,
    ) -> Result<(DevServerPlan, DevServerTarget), String> {
        let plan = self.inspect(root)?.ok_or(
            "Nenhum servidor de desenvolvimento identificado neste repositório.",
        )?;
        let target = plan.targets.iter().find(|t| t.id == target_id).cloned();
        let target = target.ok_or("O script selecionado mudou. Atualize e tente novamente.")?;
        Ok((plan, target))
    }

    fn resolve_manager(
        &self,
        manager: PackageManager,
        root: &Path,
    ) -> Result<(PathBuf, OsString), String> {
        match &self.bin_dirs {
            Some(dirs) => runner::resolve_manager_in(dirs, manager, root),
            None => runner::resolve_manager_in(&runner::candidate_bin_dirs(), manager, root),
        }
    }
}

#[derive(Clone, Default)]
pub struct DevServerManager {
    inner: Arc<Mutex<InnerState>>,
    op_lock: Arc<Mutex<()>>,
    /// Counts requests to stop before they wait for `op_lock`, so that the step after an install
    /// gives up even when it gets the lock first.
    stop_requests: Arc<AtomicU64>,
    host: Host,
}

impl DevServerManager {
    pub async fn active_server_context(&self, repo: &Path) -> Option<ActiveServerContext> {
        let canonical = repo.canonicalize().ok()?;
        let state = self.inner.lock().await;
        if state.status != DevServerStatus::Running {
            return None;
        }
        if state.repo_path.as_ref() != Some(&canonical) {
            return None;
        }
        Some(ActiveServerContext {
            url: state.url.clone()?,
            framework_label: state
                .active_framework_label
                .clone()
                .unwrap_or_else(|| "Servidor local".into()),
            script_name: state
                .active_script_name
                .clone()
                .unwrap_or_else(|| "dev".into()),
        })
    }

    pub async fn stop_if_running(&self, emit_to: Option<&AppHandle>) {
        self.stop(emit_to.cloned().map(emitter).as_ref()).await;
    }

    /// Waits for the turn of an operation that starts something. A stop that arrives after this
    /// call, even while it waits, must win: the operation gives the returned count to
    /// `refuse_if_stopped` right before each process that it starts.
    async fn enter(&self) -> (MutexGuard<'_, ()>, u64) {
        let stops = self.stop_requests.load(Ordering::Acquire);
        (self.op_lock.lock().await, stops)
    }

    /// The stop may still be waiting for `op_lock`, held by the operation that asks.
    fn stopped_since(&self, stops: u64) -> bool {
        self.stop_requests.load(Ordering::Acquire) != stops
    }

    fn refuse_if_stopped(&self, stops: u64) -> AppResult<()> {
        if self.stopped_since(stops) {
            return Err(AppError::InvalidInput("O início foi cancelado.".into()));
        }
        Ok(())
    }

    async fn stop(&self, emit_to: Option<&Emit>) -> DevServerSnapshot {
        self.stop_requests.fetch_add(1, Ordering::AcqRel);
        let _op = self.op_lock.lock().await;
        self.stop_locked(emit_to).await
    }

    /// Keep the guard until the workspace has changed: every other operation reads the open project
    /// after it gets `op_lock`, and would still find the previous one.
    #[must_use]
    pub async fn stop_for_repo_change(
        &self,
        next_repo: Option<&Path>,
        emit_to: Option<&AppHandle>,
    ) -> MutexGuard<'_, ()> {
        let emit_to = emit_to.cloned().map(emitter);
        let next_canonical = next_repo.and_then(|p| p.canonicalize().ok());
        let same_repo = || async {
            let state = self.inner.lock().await;
            state.repo_path.is_some() && state.repo_path == next_canonical
        };
        if !same_repo().await {
            self.stop_requests.fetch_add(1, Ordering::AcqRel);
        }
        let op = self.op_lock.lock().await;
        if !same_repo().await {
            self.stop_locked(emit_to.as_ref()).await;
            let mut state = self.inner.lock().await;
            state.repo_path = next_canonical;
            state.plan = None;
            state.logs.clear();
            let snap = state.snapshot();
            drop(state);
            if let Some(emit) = emit_to {
                emit(snap);
            }
        }
        op
    }

    async fn stop_locked(&self, emit_to: Option<&Emit>) -> DevServerSnapshot {
        let (taken, installing) = {
            let mut state = self.inner.lock().await;
            let installing = state.status == DevServerStatus::Installing;
            let process = state.process.take();
            // Also invalidate a waiter that has already taken the child to diagnose its exit.
            state.run_seq += 1;
            if process.is_some() {
                state.status = DevServerStatus::Stopping;
                let snap = state.snapshot();
                if let Some(emit) = emit_to {
                    emit(snap);
                }
            }
            (process, installing)
        };

        let mut stopped_active = false;
        if let Some(mut running) = taken {
            stopped_active = true;
            for task in running.reader_tasks.drain(..) {
                task.abort();
            }
            if let Some(stop_tx) = running.stop_tx.take() {
                let _ = stop_tx.send(());
            }
            let limit = Duration::from_secs(6);
            let collected = match running.waiter_task.take() {
                Some(waiter) => matches!(tokio::time::timeout(limit, waiter).await, Ok(Ok(()))),
                None => false,
            };
            // Cleared so that Drop does not signal the group of a collected process, whose id may
            // already belong to another one.
            let pid = running.pid.take();
            if let Some(pid) = pid.filter(|_| !collected) {
                signal_process_group(pid, true);
            }
        }

        let snap = {
            let mut state = self.inner.lock().await;
            let detached = state.external;
            state.reset_runtime(false);
            if detached {
                state.push_log("system", "Desconectado. O Vite continua no terminal de origem.".into());
            } else if installing {
                state.push_log("system", "Instalação cancelada.".into());
            } else if stopped_active {
                state.push_log("system", "Servidor local encerrado.".into());
            }
            state.snapshot()
        };
        if let Some(emit) = emit_to {
            emit(snap.clone());
        }
        snap
    }

    async fn refresh_plan(
        &self,
        repo: Option<PathBuf>,
        preferred: Option<String>,
    ) -> AppResult<DevServerSnapshot> {
        let Some(repo) = repo else {
            let mut state = self.inner.lock().await;
            state.repo_path = None;
            state.plan = None;
            state.reset_runtime(true);
            return Ok(state.snapshot());
        };

        let repo_for_detect = repo.clone();
        let host = self.host.clone();
        let inspected = tokio::task::spawn_blocking(move || {
            let canonical = repo_for_detect
                .canonicalize()
                .map_err(|_| "Não foi possível acessar a pasta do repositório.".to_owned())?;
            let plan = host.inspect(&canonical)?;
            Ok::<_, String>((canonical, plan))
        })
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao inspecionar o servidor local.".into()))?;

        let (canonical, plan, inspect_warning) = match inspected {
            Ok((canonical, plan)) => (canonical, plan, None),
            Err(err) => (repo.canonicalize().unwrap_or(repo), None, Some(err)),
        };

        let mut state = self.inner.lock().await;
        if state.repo_path.as_ref() != Some(&canonical) && state.process.is_none() {
            state.repo_path = Some(canonical);
            state.reset_runtime(true);
        } else if state.repo_path.is_none() {
            state.repo_path = Some(canonical);
        }
        if matches!(state.status, DevServerStatus::Stopped | DevServerStatus::Available) {
            let target = plan.as_ref().and_then(|p| {
                [preferred.as_ref(), state.active_target_id.as_ref(), p.recommended_id.as_ref()]
                    .into_iter()
                    .flatten()
                    .find_map(|id| p.targets.iter().find(|t| t.id == *id))
                    .filter(|t| t.trusted)
            });
            // The operation lock serializes project changes while the OS is queried.
            drop(state);
            let instances = match target {
                Some(t) => conflict::discover(t).await,
                None => Vec::new(),
            };
            state = self.inner.lock().await;
            if let Some(target) = target.filter(|_| !instances.is_empty()) {
                state.active_target_id = Some(target.id.clone());
                state.offer_vite(instances);
            } else if state.status == DevServerStatus::Available {
                state.reset_runtime(false);
                state.push_log("system", "Nenhuma instância do Vite disponível para este projeto.".into());
            }
        } else if let Some(ticket) = state.candidates.first() {
            if !plan.as_ref().is_some_and(|p| {
                p.targets.iter().any(|t| t.revision == ticket.revision && t.trusted)
            }) {
                state.candidates.clear();
                state.error = Some(conflict::STALE.to_owned());
            }
        }
        state.plan = plan;
        if let Some(warn) = inspect_warning {
            if state.status == DevServerStatus::Stopped && state.error.is_none() {
                state.error = Some(warn);
            }
        }
        Ok(state.snapshot())
    }

    async fn check_external(
        &self,
        run: u64,
        ticket: &conflict::Conflict,
        target: &DevServerTarget,
        emit_to: Option<&Emit>,
    ) -> bool {
        {
            let state = self.inner.lock().await;
            if state.run_seq != run || !state.external {
                return false;
            }
        }
        if conflict::still_listening(ticket, target).await {
            return true;
        }
        // The user may have disconnected or started a different server during inspection.
        let mut state = self.inner.lock().await;
        if state.run_seq == run && state.external {
            state.reset_runtime(false);
            let message = "A conexão com o Vite externo foi perdida. Confira o terminal de origem.";
            state.error = Some(message.into());
            state.push_log("system", message.into());
            if let Some(emit) = emit_to {
                emit(state.snapshot());
            }
        }
        false
    }

    fn watch_external(
        &self,
        run: u64,
        ticket: conflict::Conflict,
        target: DevServerTarget,
        emit: Emit,
    ) {
        let manager = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                if !manager.check_external(run, &ticket, &target, Some(&emit)).await {
                    return;
                }
            }
        });
    }

    /// Connects to the server that was found or replaces it. The caller holds `op_lock`.
    async fn resolve_conflict_locked(
        &self,
        repo: PathBuf,
        conflict_id: &str,
        action: ConflictAction,
        stops: u64,
        emit: Emit,
    ) -> AppResult<DevServerSnapshot> {
        let (target_id, ticket) = self.inner.lock().await.take_candidate(conflict_id)?;
        let revision = Some(ticket.revision.clone());
        let resolution = Some((action, ticket));
        let result = self
            .start_target_locked(repo, target_id, revision, false, resolution, false, stops, emit.clone())
            .await;
        // The stop shows the final state. It is no failure to report.
        if let Some(err) = result.as_ref().err().filter(|_| !self.stopped_since(stops)) {
            let mut inner = self.inner.lock().await;
            let message = match err {
                AppError::InvalidInput(text) => text.clone(),
                _ => "Não foi possível reiniciar o servidor.".to_owned(),
            };
            // A Vite instance may exit between discovery and attachment. Keep
            // discovery available without retrying a failed start or restart.
            if action == ConflictAction::Connect {
                inner.reset_runtime(false);
            } else {
                inner.status = DevServerStatus::Error;
            }
            inner.error = Some(message.clone());
            inner.push_log("system", message);
            emit(inner.snapshot());
        }
        result
    }

    /// `keep_logs` when it follows an install of the same request. `stops` comes from `enter`.
    #[allow(clippy::too_many_arguments)]
    async fn start_target_locked(
        &self,
        repo: PathBuf,
        target_id: String,
        revision: Option<String>,
        trust: bool,
        resolution: Option<(ConflictAction, conflict::Conflict)>,
        keep_logs: bool,
        stops: u64,
        emit: Emit,
    ) -> AppResult<DevServerSnapshot> {
        if self.inner.lock().await.external {
            return Err(AppError::InvalidInput("Desconecte o Vite externo antes de iniciar outro servidor.".into()));
        }
        let host = self.host.clone();
        let (canonical, plan, target) = tokio::task::spawn_blocking(move || {
            let canonical = repo
                .canonicalize()
                .map_err(|_| "Não foi possível acessar a pasta do repositório.".to_owned())?;
            let (plan, target) = host.find_target(&canonical, &target_id)?;
            Ok::<_, String>((canonical, plan, target))
        })
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao inspecionar o servidor local.".into()))?
        .map_err(AppError::InvalidInput)?;
        self.refuse_if_closed(&canonical).await?;

        if let Some(expected_rev) = revision {
            if target.revision != expected_rev {
                return Err(AppError::InvalidInput(
                    "A configuração do projeto mudou. Revise o comando novamente antes de iniciar."
                        .into(),
                ));
            }
        }

        if !target.trusted {
            if !trust {
                // The script was approved when the install started.
                let message = if keep_logs {
                    "A instalação alterou o comando do projeto. Revise e confirme antes de iniciar."
                } else {
                    "Confirme o comando do projeto antes de iniciar o servidor pela primeira vez."
                };
                return Err(AppError::InvalidInput(message.into()));
            }
            let repo_for_trust = canonical.clone();
            let id_for_trust = target.id.clone();
            let fp_for_trust = target.trust_fingerprint.clone();
            let host = self.host.clone();
            tokio::task::spawn_blocking(move || {
                host.trust()?.record_trust(&repo_for_trust, &id_for_trust, &fp_for_trust)
            })
            .await
            .map_err(|_| AppError::InvalidInput("Falha ao registrar confiança do projeto.".into()))??;
        }

        let mut updated_plan = plan;
        for item in &mut updated_plan.targets {
            if item.id == target.id {
                item.trusted = true;
            }
        }

        let had_process = self.inner.lock().await.process.is_some();
        if resolution.is_none() && !had_process {
            let instances = conflict::discover(&target).await;
            if !instances.is_empty() {
                let mut state = self.inner.lock().await;
                state.begin_target(canonical, updated_plan, &target, keep_logs);
                state.offer_vite(instances);
                let snap = state.snapshot();
                emit(snap.clone());
                return Ok(snap);
            }
        }

        if let Some((action, ticket)) = resolution {
            if action == ConflictAction::Connect {
                let url = conflict::connect(&ticket, &target).await
                    .map_err(|message| AppError::InvalidInput(message.into()))?;
                let mut state = self.inner.lock().await;
                state.begin_target(canonical, updated_plan, &target, keep_logs);
                state.attach_vite(url, ticket.port);
                let snap = state.snapshot();
                emit(snap.clone());
                self.watch_external(state.run_seq, ticket, target, emit);
                return Ok(snap);
            }
            let checked = target.clone();
            let root = canonical.clone();
            let this = self.clone();
            tokio::task::spawn_blocking(move || {
                // This ends a process that the person started outside Figmify.
                this.refuse_if_stopped(stops)?;
                conflict::release(ticket, &checked).map_err(|stale| AppError::InvalidInput(stale.into()))?;
                // Shutdown can take several seconds. Do not run a script edited during that wait.
                let current = this.host.inspect(&root).map_err(AppError::InvalidInput)?;
                if !current.is_some_and(|plan| {
                    plan.targets.iter().any(|item| {
                        item.id == checked.id && item.revision == checked.revision && item.trusted
                    })
                }) {
                    return Err(AppError::InvalidInput(
                        "O comando mudou. Revise o projeto antes de iniciar.".into(),
                    ));
                }
                Ok(())
            })
            .await
            .map_err(|_| AppError::InvalidInput("Falha ao verificar a porta.".into()))??;
        }

        // Stop any existing server cleanly (and wait for its port to close) before starting.
        if had_process {
            self.stop_locked(Some(&emit)).await;
        }

        let manager = target.package_manager;
        let resolved = self
            .host
            .resolve_manager(manager, &canonical)
            .map_err(AppError::InvalidInput)?;
        // Everything above took a while. Nothing may come between this and the process.
        self.refuse_if_stopped(stops)?;
        let (mut child, pid) =
            spawn_resolved(resolved, manager, &target.script_name, &target.working_dir)
                .map_err(AppError::InvalidInput)?;

        // Spawn readers/waiter and register `state.process` under a single lock so
        // an immediate child exit cannot race ahead of storing the process handle.
        let snap = {
            let mut state = self.inner.lock().await;
            state.begin_target(canonical, updated_plan, &target, keep_logs);
            let run_id = state.run_seq;
            state.status = DevServerStatus::Starting;
            state.push_log(
                "system",
                format!(
                    "Iniciando {} com `{}`…",
                    target.framework_label, target.display_command
                ),
            );
            if !target.dependencies_installed {
                state.push_log(
                    "system",
                    "Aviso: pasta node_modules não encontrada. Instale as dependências se a inicialização falhar."
                        .into(),
                );
            }
            if target.port_blocked {
                state.push_log(
                    "system",
                    "Aviso: a porta 1420 é reservada ao Figmify e não pode ser aberta no Navegador."
                        .into(),
                );
            }

            let reader_tasks = self.read_output(&mut child, run_id, &emit);
            let (stop_tx, stop_rx) = oneshot::channel::<()>();
            let inner_for_wait = self.inner.clone();
            let emit_for_wait = emit.clone();
            let deps_installed = target.dependencies_installed;
            let unverified = target.install.state == DependencyState::Unknown;
            let waiter_task = tokio::spawn(async move {
                tokio::select! {
                    biased;
                    _ = stop_rx => {
                        terminate_child(child, pid).await;
                    }
                    status = child.wait() => {
                        // Detach reader handles first so they can drain final stderr lines
                        // before diagnosing the failure, without being aborted by Drop.
                        let readers = {
                            let mut state = inner_for_wait.lock().await;
                            if state.run_seq != run_id {
                                None
                            } else if let Some(mut proc) = state.process.take() {
                                proc.pid = None;
                                proc.waiter_task = None;
                                Some(std::mem::take(&mut proc.reader_tasks))
                            } else {
                                Some(Vec::new())
                            }
                        };
                        let Some(readers) = readers else {
                            return;
                        };
                        let drain = async {
                            for handle in readers {
                                let _ = handle.await;
                            }
                        };
                        let _ = tokio::time::timeout(std::time::Duration::from_millis(300), drain).await;

                        let hint = inner_for_wait.lock().await.hint;
                        let conflict = if let Some(hint) = hint {
                            conflict::from_hint(&target, hint).await
                        } else {
                            None
                        };
                        let snap_to_emit = {
                            let mut state = inner_for_wait.lock().await;
                            if state.run_seq != run_id {
                                None
                            } else if let Some(ticket @ conflict::Conflict { url: Some(_), .. }) = conflict {
                                state.offer_vite(vec![ticket]);
                                Some(state.snapshot())
                            } else {
                                let code_label = match status {
                                    Ok(exit) => exit
                                        .code()
                                        .map(|c| format!("código {c}"))
                                        .unwrap_or_else(|| "sinal do sistema".into()),
                                    Err(_) => "erro de processo".into(),
                                };
                                let failure = match hint {
                                    Some(_) => Some(Failure::PortInUse),
                                    None => diagnose_failure(state.current_logs(), deps_installed),
                                };
                                let diagnosis = hint.map(|hint| hint.message(conflict.is_some()))
                                    .or_else(|| failure.map(|failure| failure.message().into()));
                                let never_ran = state.status == DevServerStatus::Starting;
                                state.suggest_install = match failure {
                                    Some(Failure::MissingDependencies) => true,
                                    Some(Failure::PortInUse) => false,
                                    None => unverified && never_ran,
                                };
                                state.candidates = conflict.into_iter().collect();
                                let message = diagnosis.unwrap_or_else(|| {
                                    format!("O servidor encerrou inesperadamente ({code_label}). Confira a saída.")
                                });
                                state.status = DevServerStatus::Error;
                                state.url = None;
                                state.port = None;
                                state.error = Some(message.clone());
                                state.push_log("system", message);
                                Some(state.snapshot())
                            }
                        };
                        if let Some(snap) = snap_to_emit {
                            emit_for_wait(snap);
                        }
                    }
                }
            });

            state.process = Some(RunningProcess {
                pid,
                stop_tx: Some(stop_tx),
                reader_tasks,
                waiter_task: Some(waiter_task),
            });
            state.snapshot()
        };

        emit(snap.clone());
        Ok(snap)
    }

    /// Copies the output of `child` to the logs for as long as `run` is the current one.
    fn read_output(&self, child: &mut Child, run: u64, emit: &Emit) -> Vec<JoinHandle<()>> {
        let mut tasks = Vec::new();
        if let Some(stream) = child.stdout.take() {
            let inner = self.inner.clone();
            tasks.push(spawn_log_reader(stream, "stdout", run, inner, emit.clone()));
        }
        if let Some(stream) = child.stderr.take() {
            let inner = self.inner.clone();
            tasks.push(spawn_log_reader(stream, "stderr", run, inner, emit.clone()));
        }
        tasks
    }
}

fn spawn_log_reader<R>(
    stream: R,
    label: &'static str,
    run_id: u64,
    inner: Arc<Mutex<InnerState>>,
    emit: Emit,
) -> JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let read = match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            if read > 32 * 1024 {
                buf.truncate(32 * 1024);
            }
            let raw = String::from_utf8_lossy(&buf);
            let detected = detect_server_signal(&raw);
            let sanitized = sanitize_log_line(&raw);
            let snap_to_emit = {
                let mut state = inner.lock().await;
                if state.run_seq != run_id {
                    break;
                }
                let mut changed = false;
                if !sanitized.is_empty() {
                    state.push_log(label, sanitized);
                    changed = true;
                }
                if state.status == DevServerStatus::Starting {
                    if let Some(found) = detected {
                        match found {
                            ServerSignal::Conflict(hint) => {
                                if state.hint.is_none() || hint.has_port() {
                                    state.hint = Some(hint);
                                }
                            }
                            ServerSignal::Ready { url, port } => {
                                state.status = DevServerStatus::Running;
                                state.hint = None;
                                state.url = Some(url);
                                state.port = Some(port);
                                state.error = None;
                                changed = true;
                            }
                            ServerSignal::BlockedPort(port) => {
                                let msg = format!(
                                    "O servidor iniciou na porta {port}, reservada ao Figmify. Configure outra porta para abrir no Navegador."
                                );
                                state.hint = None;
                                state.status = DevServerStatus::Running;
                                state.port = Some(port);
                                state.url = None;
                                state.error = Some(msg);
                                changed = true;
                            }
                        }
                    }
                }
                changed.then(|| state.snapshot())
            };
            if let Some(snap) = snap_to_emit {
                emit(snap);
            }
        }
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    PortInUse,
    MissingDependencies,
}

impl Failure {
    fn message(self) -> &'static str {
        match self {
            Self::PortInUse => "A porta configurada já está em uso por outro processo.",
            Self::MissingDependencies => "Dependências ausentes ou comando não encontrado. Instale os pacotes do projeto (node_modules) antes de iniciar.",
        }
    }
}

fn diagnose_failure<'a>(
    logs: impl DoubleEndedIterator<Item = &'a str>,
    deps_installed: bool,
) -> Option<Failure> {
    let joined = logs
        .rev()
        .take(30)
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    if joined.contains("eaddrinuse") || joined.contains("address already in use") {
        return Some(Failure::PortInUse);
    }
    let missing = [
        "cannot find module",
        // How Node.js reports an absent package that an ES module imports.
        "cannot find package",
        "command not found",
        "is not recognized as an internal or external command",
        "err_pnpm_recursive_exec_first_fail",
    ];
    (!deps_installed || missing.iter().any(|text| joined.contains(text)))
        .then_some(Failure::MissingDependencies)
}

fn current_repo(state: &ManagedAppState) -> Option<PathBuf> {
    state.workspace.lock().target_repo_path.clone()
}

#[tauri::command]
pub(crate) async fn dev_server_state(
    target_id: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let _op = state.dev_server.op_lock.lock().await;
    let repo = current_repo(&state);
    state.dev_server.refresh_plan(repo, target_id).await
}

/// Read-only, so it does not wait for `op_lock` and never delays stopping a server.
#[tauri::command]
pub(crate) async fn project_environment(
    target_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<environment::EnvironmentReport> {
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    environment::inspect(repo, target_id).await
}

#[tauri::command]
pub(crate) async fn start_dev_server(
    target_id: String,
    revision: String,
    trust: bool,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let (_op, stops) = state.dev_server.enter().await;
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    state
        .dev_server
        .start_target_locked(repo, target_id, Some(revision), trust, None, false, stops, emitter(app))
        .await
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ConflictAction {
    Connect,
    Restart,
}

#[tauri::command]
pub(crate) async fn resolve_dev_server_conflict(
    conflict_id: String,
    action: ConflictAction,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let (_op, stops) = state.dev_server.enter().await;
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    state
        .dev_server
        .resolve_conflict_locked(repo, &conflict_id, action, stops, emitter(app))
        .await
}

#[tauri::command]
pub(crate) async fn stop_dev_server(
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    Ok(state.dev_server.stop(Some(&emitter(app))).await)
}

#[tauri::command]
pub(crate) async fn restart_dev_server(
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let (_op, stops) = state.dev_server.enter().await;
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    let active_target = {
        let inner = state.dev_server.inner.lock().await;
        inner.active_target_id.clone().or_else(|| {
            inner
                .plan
                .as_ref()
                .and_then(|p| p.recommended_id.clone())
        })
    }
    .ok_or_else(|| {
        AppError::InvalidInput("Nenhum servidor identificado para reiniciar.".into())
    })?;
    // Restart re-checks trust on disk without bypassing confirmation if the script changed.
    state
        .dev_server
        .start_target_locked(repo, active_target, None, false, None, false, stops, emitter(app))
        .await
}

#[tauri::command]
pub(crate) async fn clear_dev_server_logs(
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let snap = {
        let mut inner = state.dev_server.inner.lock().await;
        inner.logs.clear();
        inner.snapshot()
    };
    let _ = app.emit(DEV_SERVER_EVENT, snap.clone());
    Ok(snap)
}

/// Installs the dependencies if necessary and then starts the script. Returns as soon as the first
/// process is running: the rest continues on its own and arrives as events.
#[tauri::command]
pub(crate) async fn run_project(
    target_id: String,
    revision: String,
    install_revision: String,
    approve: bool,
    force_install: bool,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let (_op, stops) = state.dev_server.enter().await;
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    let request = run::RunRequest {
        target_id,
        revision,
        install_revision,
        approve,
        force_install,
    };
    let node_modules = state.node_modules.clone();
    state
        .dev_server
        .run_locked(repo, request, node_modules, stops, emitter(app))
        .await
}

/// Installs with an approval that is already recorded. Never asks for one and never starts the
/// server.
#[tauri::command]
pub(crate) async fn install_dependencies(
    target_id: String,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<DevServerSnapshot> {
    let (_op, stops) = state.dev_server.enter().await;
    let repo = current_repo(&state)
        .ok_or_else(|| AppError::InvalidInput("Selecione a pasta do projeto.".into()))?;
    let node_modules = state.node_modules.clone();
    state
        .dev_server
        .install_only_locked(repo, target_id, node_modules, stops, emitter(app))
        .await
}

#[cfg(all(test, unix))]
mod run_tests;
#[cfg(test)]
mod tests;
