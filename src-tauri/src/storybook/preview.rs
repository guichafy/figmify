//! Opt-in local Vite Component Preview runtime for the component catalog.
//!
//! - Detection is 100% static (reads `package.json`, `vite.config.*`, `index.html` and entry files
//!   exclusively through `crate::acp::files::scoped_entry`, never executing repository code).
//! - Execution requires explicit user approval once per `(repo, project_root, config fingerprint)`,
//!   persisted as SHA-256 hashes only under `dev.figmify.app/workbench-preview-trust-v1.json`.
//! - Never writes or modifies any file inside the target repository: the runner script and
//!   component allowlist manifest live in an isolated temporary directory and mount a virtual Vite
//!   preview route over `127.0.0.1` on an ephemeral port protected by a per-session token.

use crate::acp::files::scoped_entry;
use crate::dev_server::runner::{
    resolve_binary_outside_repo, sanitize_log_line, signal_process_group, terminate_child,
};
use crate::dev_server::{
    data_dir, files_digest, lock_ledgers, readable_files_digest, write_ledger, VITE_CONFIG_FILES,
};
use crate::error::{AppError, AppResult};
use crate::fs_atomic::write_atomic;
use crate::storybook::{ComponentPropSpec, ScannedComponent};
use crate::ManagedAppState;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{ErrorKind, Read};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{oneshot, Mutex, MutexGuard};
use tokio::task::JoinHandle;
use uuid::Uuid;

const WORKBENCH_PREVIEW_EVENT: &str = "workbench-preview:updated";
const READY_MARKER: &str = "FIGMIFY_WORKBENCH_READY ";
const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const MAX_LOG_LINES: usize = 200;
const MAX_WORKSPACE_PACKAGES: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkbenchPreviewStatus {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchPreviewLogLine {
    pub id: u64,
    pub stream: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchPreviewPlan {
    pub repo_path: String,
    pub project_root_relative: String,
    pub framework_label: String,
    pub vite_config_file: Option<String>,
    pub entry_html_file: String,
    pub display_command: String,
    pub dependencies_installed: bool,
    pub revision: String,
    pub trusted: bool,
    /// False when the Vite configuration cannot be checked, so every start asks again.
    pub approval_lasts: bool,
    pub warnings: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) project_root: PathBuf,
    /// `None` when the Vite configuration cannot be checked, which is never trusted.
    #[serde(skip_serializing)]
    pub(crate) trust_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchPreviewSnapshot {
    pub repo_path: Option<String>,
    pub status: WorkbenchPreviewStatus,
    pub base_url: Option<String>,
    pub port: Option<u16>,
    pub token: Option<String>,
    pub error: Option<String>,
    pub unsupported_reason: Option<String>,
    pub plan: Option<WorkbenchPreviewPlan>,
    pub logs: Vec<WorkbenchPreviewLogLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrustedEntry {
    fingerprint: String,
    approved_at: DateTime<Utc>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct TrustLedger {
    version: u32,
    entries: BTreeMap<String, TrustedEntry>,
}

const LEDGER_FILE: &str = "workbench-preview-trust-v1.json";

struct WorkbenchTrustStore {
    path: PathBuf,
}

impl WorkbenchTrustStore {
    fn local() -> AppResult<Self> {
        Ok(Self::at(data_dir()?.join(LEDGER_FILE)))
    }

    fn at(path: PathBuf) -> Self {
        Self { path }
    }

    fn key(repo_root: &Path, project_root_relative: &str) -> String {
        let mut hash = Sha256::new();
        let root_bytes = repo_root.as_os_str().as_encoded_bytes();
        hash.update((root_bytes.len() as u64).to_le_bytes());
        hash.update(root_bytes);
        hash.update((project_root_relative.len() as u64).to_le_bytes());
        hash.update(project_root_relative.as_bytes());
        URL_SAFE_NO_PAD.encode(hash.finalize())
    }

    fn load(&self) -> TrustLedger {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(err) if err.kind() == ErrorKind::NotFound => TrustLedger::default(),
            Err(_) => TrustLedger::default(),
        }
    }

    fn is_trusted(&self, repo_root: &Path, project_root_relative: &str, fingerprint: &str) -> bool {
        let key = Self::key(repo_root, project_root_relative);
        self.load()
            .entries
            .get(&key)
            .is_some_and(|entry| entry.fingerprint == fingerprint)
    }

    fn record_trust(
        &self,
        repo_root: &Path,
        project_root_relative: &str,
        fingerprint: &str,
    ) -> AppResult<()> {
        let _ledgers = lock_ledgers();
        let mut ledger = self.load();
        ledger.version = 1;
        ledger.entries.insert(
            Self::key(repo_root, project_root_relative),
            TrustedEntry {
                fingerprint: fingerprint.to_owned(),
                approved_at: Utc::now(),
            },
        );
        const MAX_ENTRIES: usize = 256;
        while ledger.entries.len() > MAX_ENTRIES {
            let oldest = ledger
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.approved_at)
                .map(|(k, _)| k.clone());
            let Some(oldest) = oldest else { break };
            ledger.entries.remove(&oldest);
        }
        write_ledger(&self.path, &ledger)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewManifestComponent {
    id: String,
    name: String,
    file_path: String,
    module_path: String,
    export_type: String,
    props: Vec<ComponentPropSpec>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewManifest {
    repo_root: String,
    project_root: String,
    token: String,
    components: Vec<PreviewManifestComponent>,
}

struct RunningPreview {
    pid: Option<u32>,
    stop_tx: Option<oneshot::Sender<()>>,
    reader_tasks: Vec<JoinHandle<()>>,
    waiter_task: Option<JoinHandle<()>>,
    manifest_path: PathBuf,
    /// Never written to. The runner ends when it closes, which the system does even when Figmify
    /// crashes and nothing here runs.
    _stdin: Option<ChildStdin>,
    _temp_dir: TempDir,
}

impl Drop for RunningPreview {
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
    repo_path: Option<PathBuf>,
    status: WorkbenchPreviewStatus,
    base_url: Option<String>,
    port: Option<u16>,
    token: Option<String>,
    error: Option<String>,
    unsupported_reason: Option<String>,
    plan: Option<WorkbenchPreviewPlan>,
    logs: VecDeque<WorkbenchPreviewLogLine>,
    process: Option<RunningPreview>,
}

impl Default for InnerState {
    fn default() -> Self {
        Self {
            run_seq: 0,
            log_seq: 0,
            repo_path: None,
            status: WorkbenchPreviewStatus::Stopped,
            base_url: None,
            port: None,
            token: None,
            error: None,
            unsupported_reason: None,
            plan: None,
            logs: VecDeque::new(),
            process: None,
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
        self.logs.push_back(WorkbenchPreviewLogLine {
            id: self.log_seq,
            stream,
            text,
        });
    }

    fn snapshot(&self) -> WorkbenchPreviewSnapshot {
        WorkbenchPreviewSnapshot {
            repo_path: self
                .repo_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            status: self.status,
            base_url: self.base_url.clone(),
            port: self.port,
            token: if self.status == WorkbenchPreviewStatus::Running {
                self.token.clone()
            } else {
                None
            },
            error: self.error.clone(),
            unsupported_reason: self.unsupported_reason.clone(),
            plan: self.plan.clone(),
            logs: self.logs.iter().cloned().collect(),
        }
    }

    fn reset_runtime(&mut self, clear_logs: bool) {
        self.status = WorkbenchPreviewStatus::Stopped;
        self.base_url = None;
        self.port = None;
        self.token = None;
        self.error = None;
        if clear_logs {
            self.logs.clear();
        }
    }
}

#[derive(Clone, Default)]
pub struct WorkbenchPreviewManager {
    inner: Arc<Mutex<InnerState>>,
    op_lock: Arc<Mutex<()>>,
}

impl WorkbenchPreviewManager {
    pub async fn stop_if_running(&self, emit_to: Option<&AppHandle>) {
        let _op = self.op_lock.lock().await;
        self.stop_locked(emit_to, true).await;
    }

    /// Keep the guard until the workspace has changed, as in `DevServerManager`.
    #[must_use]
    pub async fn stop_for_repo_change(
        &self,
        next_repo: Option<&Path>,
        emit_to: Option<&AppHandle>,
    ) -> MutexGuard<'_, ()> {
        let op = self.op_lock.lock().await;
        let next_canonical = next_repo.and_then(|p| p.canonicalize().ok());
        let same_repo = {
            let state = self.inner.lock().await;
            state.repo_path.is_some() && state.repo_path == next_canonical
        };
        if !same_repo {
            self.stop_locked(emit_to, true).await;
            let mut state = self.inner.lock().await;
            state.repo_path = next_canonical;
            state.plan = None;
            state.unsupported_reason = None;
            state.logs.clear();
            let snap = state.snapshot();
            drop(state);
            if let Some(app) = emit_to {
                let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap);
            }
        }
        op
    }

    async fn stop_locked(
        &self,
        emit_to: Option<&AppHandle>,
        clear_error: bool,
    ) -> WorkbenchPreviewSnapshot {
        let taken = {
            let mut state = self.inner.lock().await;
            let process = state.process.take();
            if process.is_some() {
                state.run_seq += 1;
                state.status = WorkbenchPreviewStatus::Stopping;
                let snap = state.snapshot();
                if let Some(app) = emit_to {
                    let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap);
                }
            }
            process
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
            if let Some(waiter) = running.waiter_task.take() {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(6), waiter).await;
            } else if let Some(pid) = running.pid {
                signal_process_group(pid, true);
            }
            running.pid = None;
            // Dropping `running` removes the temporary runner/manifest directory.
            drop(running);
        }

        let snap = {
            let mut state = self.inner.lock().await;
            if clear_error {
                state.reset_runtime(false);
            } else {
                state.status = WorkbenchPreviewStatus::Stopped;
                state.base_url = None;
                state.port = None;
                state.token = None;
            }
            if stopped_active {
                state.push_log("system", "Prévia real encerrada.".into());
            }
            state.snapshot()
        };
        if let Some(app) = emit_to {
            let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap.clone());
        }
        snap
    }

    async fn refresh_plan(
        &self,
        repo: Option<PathBuf>,
        components: Vec<ScannedComponent>,
    ) -> AppResult<WorkbenchPreviewSnapshot> {
        let Some(repo) = repo else {
            let mut state = self.inner.lock().await;
            state.repo_path = None;
            state.plan = None;
            state.unsupported_reason = Some(
                "Selecione um repositório React com Vite para habilitar a prévia real.".into(),
            );
            state.reset_runtime(true);
            return Ok(state.snapshot());
        };

        let repo_for_inspect = repo.clone();
        let inspected = tokio::task::spawn_blocking(move || {
            let canonical = repo_for_inspect
                .canonicalize()
                .map_err(|_| "Não foi possível acessar a pasta do repositório.".to_owned())?;
            let result = inspect_workbench_preview(&canonical);
            Ok::<_, String>((canonical, result))
        })
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao inspecionar a prévia real.".into()))?;

        let (canonical, plan, unsupported_reason) = match inspected {
            Ok((canonical, Ok(plan))) => (canonical, Some(plan), None),
            Ok((canonical, Err(reason))) => (canonical, None, Some(reason)),
            Err(reason) => (repo.canonicalize().unwrap_or(repo), None, Some(reason)),
        };

        let mut manifest_sync: Option<(PathBuf, PreviewManifest)> = None;
        let snap = {
            let mut state = self.inner.lock().await;
            if state.repo_path.as_ref() != Some(&canonical) && state.process.is_none() {
                state.repo_path = Some(canonical.clone());
                state.reset_runtime(true);
            } else if state.repo_path.is_none() {
                state.repo_path = Some(canonical.clone());
            }
            state.plan = plan.clone();
            state.unsupported_reason = unsupported_reason;

            if let (Some(running), Some(active_plan), Some(token)) =
                (&state.process, &plan, &state.token)
            {
                let manifest = build_manifest(&canonical, active_plan, token, &components);
                manifest_sync = Some((running.manifest_path.clone(), manifest));
            }
            state.snapshot()
        };

        if let Some((manifest_path, manifest)) = manifest_sync {
            let _ = tokio::task::spawn_blocking(move || write_manifest(&manifest_path, &manifest))
                .await;
        }

        Ok(snap)
    }

    /// The caller holds `op_lock`.
    async fn start_locked(
        &self,
        repo: PathBuf,
        components: Vec<ScannedComponent>,
        revision: String,
        trust: bool,
        app: AppHandle,
    ) -> AppResult<WorkbenchPreviewSnapshot> {
        let (canonical, mut plan) = tokio::task::spawn_blocking(move || {
            let canonical = repo
                .canonicalize()
                .map_err(|_| "Não foi possível acessar a pasta do repositório.".to_owned())?;
            let plan = inspect_seen(&canonical, &revision)?;
            Ok::<_, String>((canonical, plan))
        })
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao inspecionar a prévia real.".into()))?
        .map_err(AppError::InvalidInput)?;

        if !plan.trusted {
            if !trust {
                return Err(AppError::InvalidInput(
                    "Confirme a execução local antes de iniciar a prévia real pela primeira vez."
                        .into(),
                ));
            }
            // Without a fingerprint, the confirmation is worth only this once.
            if let Some(fp_for_trust) = plan.trust_fingerprint.clone() {
                let repo_for_trust = canonical.clone();
                let rel_for_trust = plan.project_root_relative.clone();
                tokio::task::spawn_blocking(move || {
                    WorkbenchTrustStore::local()?.record_trust(
                        &repo_for_trust,
                        &rel_for_trust,
                        &fp_for_trust,
                    )
                })
                .await
                .map_err(|_| AppError::InvalidInput("Falha ao registrar confiança do projeto.".into()))??;
                plan.trusted = true;
            }
        }

        if self.inner.lock().await.process.is_some() {
            self.stop_locked(Some(&app), true).await;
        }

        let token = Uuid::new_v4().simple().to_string();
        let manifest = build_manifest(&canonical, &plan, &token, &components);
        let (temp_dir, runner_path, manifest_path) =
            tokio::task::spawn_blocking(move || prepare_temp_runtime(&manifest))
                .await
                .map_err(|_| {
                    AppError::InvalidInput("Falha ao preparar ambiente temporário da prévia.".into())
                })??;

        let (node_bin, path_env) =
            resolve_binary_outside_repo("node", &canonical).map_err(AppError::InvalidInput)?;

        // Stopping the previous preview may take seconds. Do not run what changed meanwhile.
        let (root, seen) = (canonical.clone(), plan.revision.clone());
        tokio::task::spawn_blocking(move || inspect_seen(&root, &seen))
            .await
            .map_err(|_| AppError::InvalidInput("Falha ao inspecionar a prévia real.".into()))?
            .map_err(AppError::InvalidInput)?;

        let mut cmd = runner_command(&node_bin, path_env, &runner_path, &manifest_path);
        let mut child = cmd.current_dir(&plan.project_root).spawn().map_err(|err| {
            AppError::InvalidInput(format!(
                "Não foi possível iniciar o Node.js para a prévia real ({err})."
            ))
        })?;
        let pid = child.id();
        // Taken before the task that waits: `Child::wait` closes the input that it still has.
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let snap = {
            let mut state = self.inner.lock().await;
            state.run_seq += 1;
            let run_id = state.run_seq;
            state.repo_path = Some(canonical);
            state.plan = Some(plan.clone());
            state.unsupported_reason = None;
            state.status = WorkbenchPreviewStatus::Starting;
            state.base_url = None;
            state.port = None;
            state.token = Some(token);
            state.error = None;
            state.logs.clear();
            state.push_log(
                "system",
                format!(
                    "Iniciando prévia real ({}) sem alterar arquivos do repositório…",
                    plan.display_command
                ),
            );
            if !plan.dependencies_installed {
                state.push_log(
                    "system",
                    "Aviso: node_modules/vite não encontrado. Instale as dependências do projeto se a inicialização falhar."
                        .into(),
                );
            }

            let mut reader_tasks = Vec::new();
            if let Some(stream) = stdout {
                reader_tasks.push(spawn_log_reader(
                    stream,
                    "stdout",
                    run_id,
                    self.inner.clone(),
                    app.clone(),
                ));
            }
            if let Some(stream) = stderr {
                reader_tasks.push(spawn_log_reader(
                    stream,
                    "stderr",
                    run_id,
                    self.inner.clone(),
                    app.clone(),
                ));
            }

            let (stop_tx, stop_rx) = oneshot::channel::<()>();
            let inner_for_wait = self.inner.clone();
            let app_for_wait = app.clone();
            let deps_installed = plan.dependencies_installed;
            let waiter_task = tokio::spawn(async move {
                tokio::select! {
                    _ = stop_rx => {
                        terminate_child(child, pid).await;
                    }
                    exit_result = child.wait() => {
                        let snap = {
                            let mut st = inner_for_wait.lock().await;
                            if st.run_seq != run_id {
                                return;
                            }
                            if let Some(mut proc_handle) = st.process.take() {
                                proc_handle.pid = None;
                                for task in proc_handle.reader_tasks.drain(..) {
                                    task.abort();
                                }
                            }
                            let recent: Vec<String> = st
                                .logs
                                .iter()
                                .rev()
                                .take(25)
                                .map(|l| l.text.clone())
                                .collect();
                            let exit_code = exit_result.ok().and_then(|s| s.code());
                            let message = diagnose_preview_exit(exit_code, deps_installed, &recent);
                            st.status = WorkbenchPreviewStatus::Error;
                            st.base_url = None;
                            st.port = None;
                            st.token = None;
                            st.error = Some(message.clone());
                            st.push_log("system", message);
                            st.snapshot()
                        };
                        let _ = app_for_wait.emit(WORKBENCH_PREVIEW_EVENT, snap);
                    }
                }
            });

            state.process = Some(RunningPreview {
                pid,
                stop_tx: Some(stop_tx),
                reader_tasks,
                waiter_task: Some(waiter_task),
                manifest_path,
                _stdin: stdin,
                _temp_dir: temp_dir,
            });
            state.snapshot()
        };

        let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap.clone());
        Ok(snap)
    }
}

/// The caller keeps the input of the process open for as long as the preview is needed.
fn runner_command(node: &Path, path_env: OsString, runner: &Path, manifest: &Path) -> Command {
    let mut cmd = Command::new(node);
    cmd.arg(runner)
        .arg(manifest)
        .env("PATH", path_env)
        .env("BROWSER", "none")
        .env("FORCE_COLOR", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    cmd.process_group(0);
    cmd
}

fn spawn_log_reader<R>(
    stream: R,
    stream_name: &'static str,
    run_id: u64,
    inner: Arc<Mutex<InnerState>>,
    app: AppHandle,
) -> JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(raw_line)) = lines.next_line().await {
            if let Some(ready) = parse_ready_marker(&raw_line) {
                let snap = {
                    let mut st = inner.lock().await;
                    if st.run_seq != run_id {
                        return;
                    }
                    if ready.port == 1420 || ready.port == 0 {
                        st.status = WorkbenchPreviewStatus::Error;
                        st.error = Some(
                            "A prévia real tentou usar uma porta inválida ou reservada ao Figmify."
                                .into(),
                        );
                    } else {
                        let base_suffix = normalize_base_suffix(&ready.base);
                        let base_url = format!("http://127.0.0.1:{}{}", ready.port, base_suffix);
                        st.status = WorkbenchPreviewStatus::Running;
                        st.port = Some(ready.port);
                        st.base_url = Some(base_url.clone());
                        st.error = None;
                        st.push_log(
                            "system",
                            format!("Prévia real pronta em 127.0.0.1:{}", ready.port),
                        );
                    }
                    st.snapshot()
                };
                let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap);
                continue;
            }

            let cleaned = sanitize_log_line(&raw_line);
            if cleaned.is_empty() {
                continue;
            }
            let snap = {
                let mut st = inner.lock().await;
                if st.run_seq != run_id {
                    return;
                }
                st.push_log(stream_name, cleaned);
                st.snapshot()
            };
            let _ = app.emit(WORKBENCH_PREVIEW_EVENT, snap);
        }
    })
}

#[derive(Debug, Deserialize)]
struct ReadyPayload {
    port: u16,
    #[serde(default)]
    base: String,
}

fn parse_ready_marker(line: &str) -> Option<ReadyPayload> {
    let json = line.trim().strip_prefix(READY_MARKER)?;
    serde_json::from_str::<ReadyPayload>(json).ok()
}

fn normalize_base_suffix(base: &str) -> String {
    let trimmed = base.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return String::new();
    }
    let stripped = trimmed.trim_matches('/');
    if stripped.is_empty() {
        String::new()
    } else {
        format!("/{stripped}")
    }
}

fn diagnose_preview_exit(
    exit_code: Option<i32>,
    deps_installed: bool,
    recent_lines: &[String],
) -> String {
    let combined = recent_lines.join("\n").to_lowercase();
    if combined.contains("cannot find module 'vite'")
        || combined.contains("cannot find package 'vite'")
        || combined.contains("err_module_not_found")
        || !deps_installed
    {
        return "Não foi possível carregar o Vite deste repositório. Instale as dependências do projeto (ex.: pnpm install ou npm install) e tente novamente.".into();
    }
    if combined.contains("cannot find package 'react'") || combined.contains("cannot find module 'react'")
    {
        return "O pacote React não foi encontrado em node_modules. Instale as dependências do projeto e tente novamente.".into();
    }
    match exit_code {
        Some(code) => format!(
            "A prévia real foi encerrada inesperadamente (código {code}). Confira os detalhes na saída."
        ),
        None => "A prévia real foi encerrada inesperadamente. Confira os detalhes na saída.".into(),
    }
}

fn read_scoped_text(repo_root: &Path, relative: &str, max_bytes: u64) -> Option<String> {
    let path = scoped_entry(repo_root, relative).ok()?;
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    let file = fs::File::open(&path).ok()?;
    let mut text = String::new();
    file.take(max_bytes + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > max_bytes {
        return None;
    }
    Some(text)
}

fn join_rel(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    }
}

fn has_dep(manifest: &Value, name: &str) -> bool {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .any(|section| manifest.get(*section).and_then(|v| v.get(name)).is_some())
}

fn candidate_workspace_dirs(repo_root: &Path, root_manifest: &Value) -> Vec<String> {
    let mut dirs = BTreeSet::new();
    let patterns: Vec<String> = match root_manifest.get("workspaces") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(Value::Object(obj)) => obj
            .get("packages")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        _ => vec![],
    };

    for pattern in patterns {
        let cleaned = pattern.trim().trim_start_matches("./").trim_end_matches('/');
        if cleaned.is_empty() || cleaned.starts_with('!') || cleaned.contains("..") {
            continue;
        }
        if let Some(base) = cleaned.strip_suffix("/*") {
            let Ok(base_dir) = scoped_entry(repo_root, base) else {
                continue;
            };
            let Ok(entries) = fs::read_dir(base_dir) else {
                continue;
            };
            for entry in entries.flatten().take(MAX_WORKSPACE_PACKAGES) {
                if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') {
                    dirs.insert(format!("{base}/{name}"));
                }
            }
        } else if !cleaned.contains('*') {
            dirs.insert(cleaned.to_owned());
        }
        if dirs.len() >= MAX_WORKSPACE_PACKAGES {
            break;
        }
    }
    dirs.into_iter().take(MAX_WORKSPACE_PACKAGES).collect()
}

fn has_vite_installed(repo_root: &Path, project_rel: &str) -> bool {
    let local = join_rel(project_rel, "node_modules/vite/package.json");
    if repo_root.join(&local).is_file() {
        return true;
    }
    if !project_rel.is_empty() && repo_root.join("node_modules/vite/package.json").is_file() {
        return true;
    }
    false
}

fn inspect_workbench_preview_with_store(
    repo_root: &Path,
    trust_store: Option<&WorkbenchTrustStore>,
) -> Result<WorkbenchPreviewPlan, String> {
    let root_pkg_text = read_scoped_text(repo_root, "package.json", MAX_MANIFEST_BYTES)
        .ok_or_else(|| {
            "Nenhum package.json encontrado na raiz deste repositório para iniciar a prévia real."
                .to_owned()
        })?;
    let root_pkg: Value = serde_json::from_str(&root_pkg_text).map_err(|_| {
        "Não foi possível ler o package.json deste repositório.".to_owned()
    })?;

    let mut candidates = vec![String::new()];
    candidates.extend(candidate_workspace_dirs(repo_root, &root_pkg));

    let mut saw_react = false;
    let mut saw_vite = false;
    let mut saw_vite_without_html = false;

    for project_rel in candidates {
        let pkg_rel = join_rel(&project_rel, "package.json");
        let Some(pkg_text) = read_scoped_text(repo_root, &pkg_rel, MAX_MANIFEST_BYTES) else {
            continue;
        };
        let Ok(pkg_json) = serde_json::from_str::<Value>(&pkg_text) else {
            continue;
        };

        let vite_config_file = VITE_CONFIG_FILES.iter().find_map(|cfg| {
            let rel = join_rel(&project_rel, cfg);
            // A link is refused here, but Vite follows it.
            scoped_entry(repo_root, &rel)
                .map_or(true, |p| p.is_file())
                .then(|| (*cfg).to_owned())
        });

        let has_vite = has_dep(&pkg_json, "vite")
            || vite_config_file.is_some()
            || (!project_rel.is_empty() && has_dep(&root_pkg, "vite"));
        let has_react = has_dep(&pkg_json, "react")
            || (!project_rel.is_empty() && has_dep(&root_pkg, "react"));

        saw_react |= has_react;
        saw_vite |= has_vite;

        if !has_vite || !has_react {
            continue;
        }

        let entry_html_rel = join_rel(&project_rel, "index.html");
        if !scoped_entry(repo_root, &entry_html_rel)
            .ok()
            .is_some_and(|p| p.is_file())
        {
            saw_vite_without_html = true;
            continue;
        }

        let project_root = if project_rel.is_empty() {
            repo_root.to_path_buf()
        } else {
            scoped_entry(repo_root, &project_rel)
                .map_err(|_| "Pasta do projeto Vite inválida.".to_owned())?
        };

        let dependencies_installed = has_vite_installed(repo_root, &project_rel);

        // Every name counts, present or not, because Vite loads only the first one of its order.
        let configs: Vec<String> =
            VITE_CONFIG_FILES.iter().map(|cfg| join_rel(&project_rel, cfg)).collect();
        let configs: Vec<&str> = configs.iter().map(String::as_str).collect();
        let verified = files_digest(repo_root, &configs);

        let mut hash = Sha256::new();
        hash.update(b"figmify-workbench-preview-v3:");
        hash.update(project_rel.as_bytes());
        hash.update(b"\0");
        hash.update(pkg_text.as_bytes());
        hash.update(b"\0");
        match &verified {
            Some(digest) => hash.update(digest),
            None => {
                hash.update("unverified:");
                hash.update(readable_files_digest(repo_root, &configs));
            }
        }
        let fingerprint = URL_SAFE_NO_PAD.encode(hash.finalize());
        let revision = fingerprint.chars().take(24).collect();
        let trust_fingerprint = verified.map(|_| fingerprint);

        let trusted = trust_store
            .zip(trust_fingerprint.as_ref())
            .is_some_and(|(store, print)| store.is_trusted(repo_root, &project_rel, print));

        let mut warnings = Vec::new();
        if trust_fingerprint.is_none() {
            warnings.push(
                "Não foi possível conferir toda a configuração do Vite. O Figmify pedirá esta confirmação sempre que a prévia iniciar."
                    .into(),
            );
        }
        if !dependencies_installed {
            warnings.push(
                "Dependências não encontradas em node_modules/vite. Instale os pacotes antes de iniciar."
                    .into(),
            );
        }

        let display_command = if project_rel.is_empty() {
            "node + Vite local (app real + inspetor React)".into()
        } else {
            format!("node + Vite local em {project_rel} (app real + inspetor React)")
        };

        return Ok(WorkbenchPreviewPlan {
            repo_path: repo_root.to_string_lossy().into_owned(),
            project_root_relative: project_rel,
            framework_label: "Vite".into(),
            vite_config_file,
            entry_html_file: entry_html_rel,
            display_command,
            dependencies_installed,
            revision,
            trusted,
            approval_lasts: trust_fingerprint.is_some(),
            warnings,
            project_root,
            trust_fingerprint,
        });
    }

    if saw_vite_without_html {
        return Err(
            "Nenhum index.html encontrado neste projeto Vite para executar o app na prévia real."
                .into(),
        );
    }
    if saw_react && !saw_vite {
        return Err(
            "A prévia real integrada suporta projetos React com Vite."
                .into(),
        );
    }
    Err(
        "Nenhum projeto React com Vite foi detectado neste repositório."
            .into(),
    )
}

pub(crate) fn inspect_workbench_preview(repo_root: &Path) -> Result<WorkbenchPreviewPlan, String> {
    let store = WorkbenchTrustStore::local().ok();
    inspect_workbench_preview_with_store(repo_root, store.as_ref())
}

/// The current plan, when it is still the one that the person saw.
fn inspect_seen(repo_root: &Path, revision: &str) -> Result<WorkbenchPreviewPlan, String> {
    let plan = inspect_workbench_preview(repo_root)?;
    if plan.revision != revision {
        return Err(
            "A configuração do projeto mudou. Revise e confirme novamente antes de iniciar.".into(),
        );
    }
    Ok(plan)
}

/// Approves the preview of the app at the repository root as it is now. `data_dir` holds the
/// approval ledgers. The caller must know that the Vite configuration is the one Figmify wrote.
pub(crate) fn approve_root_preview(repo_root: &Path, data_dir: &Path) -> AppResult<()> {
    let plan =
        inspect_workbench_preview_with_store(repo_root, None).map_err(AppError::InvalidInput)?;
    // Detection falls back to workspace packages, whose configuration nobody has checked.
    if !plan.project_root_relative.is_empty() {
        return Err(AppError::InvalidInput(
            "O app da raiz do projeto não foi encontrado.".into(),
        ));
    }
    let fingerprint = plan.trust_fingerprint.ok_or_else(|| {
        AppError::InvalidInput("Não foi possível conferir a configuração do Vite.".into())
    })?;
    WorkbenchTrustStore::at(data_dir.join(LEDGER_FILE)).record_trust(repo_root, "", &fingerprint)
}

#[cfg(test)]
pub(crate) fn root_preview_trusted(repo_root: &Path, data_dir: &Path) -> bool {
    let store = WorkbenchTrustStore::at(data_dir.join(LEDGER_FILE));
    inspect_workbench_preview_with_store(repo_root, Some(&store)).unwrap().trusted
}

fn build_manifest(
    repo_root: &Path,
    plan: &WorkbenchPreviewPlan,
    token: &str,
    components: &[ScannedComponent],
) -> PreviewManifest {
    let mut entries = Vec::new();
    for comp in components {
        if !comp.id.starts_with("repo-") {
            continue;
        }
        let Ok(abs_path) = scoped_entry(repo_root, &comp.file_path) else {
            continue;
        };
        if !abs_path.is_file() {
            continue;
        }
        let module_path = if let Ok(rel_to_project) = abs_path.strip_prefix(&plan.project_root) {
            format!(
                "/{}",
                rel_to_project.to_string_lossy().replace('\\', "/")
            )
        } else {
            let abs_posix = abs_path.to_string_lossy().replace('\\', "/");
            if abs_posix.starts_with('/') {
                format!("/@fs{abs_posix}")
            } else {
                format!("/@fs/{abs_posix}")
            }
        };
        entries.push(PreviewManifestComponent {
            id: comp.id.clone(),
            name: comp.name.clone(),
            file_path: comp.file_path.clone(),
            module_path,
            export_type: comp.export_type.clone(),
            props: comp.props.clone(),
        });
    }

    PreviewManifest {
        repo_root: repo_root.to_string_lossy().into_owned(),
        project_root: plan.project_root.to_string_lossy().into_owned(),
        token: token.to_owned(),
        components: entries,
    }
}

fn write_manifest(manifest_path: &Path, manifest: &PreviewManifest) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    write_atomic(manifest_path, &bytes)?;
    Ok(())
}

fn prepare_temp_runtime(manifest: &PreviewManifest) -> AppResult<(TempDir, PathBuf, PathBuf)> {
    let temp_dir = tempfile::Builder::new()
        .prefix("figmify-workbench-")
        .tempdir()
        .map_err(|e| AppError::InvalidInput(format!("Não foi possível criar pasta temporária: {e}")))?;
    let runner_path = temp_dir.path().join("runner.mjs");
    let manifest_path = temp_dir.path().join("manifest.json");
    write_atomic(&runner_path, RUNNER_MJS.as_bytes())?;
    write_manifest(&manifest_path, manifest)?;
    Ok((temp_dir, runner_path, manifest_path))
}

#[tauri::command]
pub async fn workbench_preview_state(
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkbenchPreviewSnapshot> {
    let _op = state.workbench_preview.op_lock.lock().await;
    let (repo, components) = {
        let ws = state.workspace.lock();
        (
            ws.target_repo_path.clone(),
            ws.repo_scanned_components.clone(),
        )
    };
    state
        .workbench_preview
        .refresh_plan(repo, components)
        .await
}

#[tauri::command]
pub async fn start_workbench_preview(
    revision: String,
    trust: bool,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkbenchPreviewSnapshot> {
    let _op = state.workbench_preview.op_lock.lock().await;
    let (repo, components) = {
        let ws = state.workspace.lock();
        (
            ws.target_repo_path.clone(),
            ws.repo_scanned_components.clone(),
        )
    };
    let repo = repo.ok_or_else(|| {
        AppError::InvalidInput(
            "Selecione um repositório alvo antes de iniciar a prévia real.".into(),
        )
    })?;
    state
        .workbench_preview
        .start_locked(repo, components, revision, trust, app)
        .await
}

#[tauri::command]
pub async fn stop_workbench_preview(
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkbenchPreviewSnapshot> {
    let _op = state.workbench_preview.op_lock.lock().await;
    Ok(state
        .workbench_preview
        .stop_locked(Some(&app), true)
        .await)
}

const RUNNER_MJS: &str = include_str!("workbench_runner.mjs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_vite_react_app_plan_and_invalidates_trust_on_config_change() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join("node_modules/vite")).unwrap();
        fs::write(
            repo.join("package.json"),
            r#"{"name":"demo","dependencies":{"react":"^19.0.0"},"devDependencies":{"vite":"^6.0.0"}}"#,
        )
        .unwrap();
        fs::write(repo.join("node_modules/vite/package.json"), r#"{"name":"vite"}"#).unwrap();
        fs::write(repo.join("vite.config.ts"), "export default {};").unwrap();
        fs::write(
            repo.join("index.html"),
            r#"<!doctype html><html><body><div id="root"></div></body></html>"#,
        )
        .unwrap();

        let store = WorkbenchTrustStore::at(dir.path().join("trust.json"));
        let plan = inspect_workbench_preview_with_store(repo, Some(&store)).unwrap();
        assert_eq!(plan.framework_label, "Vite");
        assert_eq!(plan.project_root_relative, "");
        assert_eq!(plan.vite_config_file.as_deref(), Some("vite.config.ts"));
        assert_eq!(plan.entry_html_file, "index.html");
        assert!(plan.dependencies_installed);
        assert!(!plan.trusted);

        store
            .record_trust(repo, &plan.project_root_relative, plan.trust_fingerprint.as_ref().unwrap())
            .unwrap();
        let trusted_plan = inspect_workbench_preview_with_store(repo, Some(&store)).unwrap();
        assert!(trusted_plan.trusted);

        // Trust ledger must never persist plaintext repository paths.
        let ledger_text = fs::read_to_string(dir.path().join("trust.json")).unwrap();
        assert!(!ledger_text.contains(&repo.to_string_lossy().to_string()));

        // Mutating vite.config.ts invalidates revision & trust.
        fs::write(repo.join("vite.config.ts"), "export default { base: '/x/' };").unwrap();
        let mutated = inspect_workbench_preview_with_store(repo, Some(&store)).unwrap();
        assert_ne!(mutated.revision, plan.revision);
        assert!(!mutated.trusted);
    }

    /// A React app in `project_rel` of `repo`, whose Vite configuration the caller writes.
    fn write_vite_app(repo: &Path, project_rel: &str) -> PathBuf {
        let app = repo.join(project_rel);
        fs::create_dir_all(&app).unwrap();
        fs::write(repo.join("package.json"), r#"{"name":"demo","workspaces":["apps/*"]}"#).unwrap();
        fs::write(
            app.join("package.json"),
            r#"{"name":"app","dependencies":{"react":"^19.0.0","vite":"^6.0.0"}}"#,
        )
        .unwrap();
        fs::write(app.join("index.html"), "<!doctype html>").unwrap();
        app
    }

    /// Vite takes the first name of its own order, so any of them can replace the approved code.
    #[test]
    fn a_configuration_added_beside_the_approved_one_needs_another_approval() {
        for project_rel in ["", "apps/web"] {
            for name in VITE_CONFIG_FILES.iter().filter(|name| **name != "vite.config.ts") {
                let (repo, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
                let app = write_vite_app(repo.path(), project_rel);
                fs::write(app.join("vite.config.ts"), "export default {};").unwrap();
                let store = WorkbenchTrustStore::at(data.path().join(LEDGER_FILE));
                let inspect = || inspect_workbench_preview_with_store(repo.path(), Some(&store)).unwrap();
                let approved = inspect();
                assert_eq!(approved.project_root_relative, project_rel);
                let fingerprint = approved.trust_fingerprint.unwrap();
                store.record_trust(repo.path(), project_rel, &fingerprint).unwrap();
                assert!(inspect().trusted);

                fs::write(app.join(name), "export default {};").unwrap();
                let changed = inspect();
                assert!(!changed.trusted, "{name} in {project_rel:?}");
                assert_ne!(changed.revision, approved.revision);
                fs::remove_file(app.join(name)).unwrap();
                assert!(inspect().trusted);
            }
        }
    }

    #[test]
    fn a_large_configuration_is_checked_whole() {
        let (repo, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let app = write_vite_app(repo.path(), "");
        let config = |end: &str| {
            let text = format!("//{}\nexport default {{ base: '{end}' }};", "x".repeat(300 * 1024));
            fs::write(app.join("vite.config.ts"), text).unwrap();
        };
        let store = WorkbenchTrustStore::at(data.path().join(LEDGER_FILE));
        let inspect = || inspect_workbench_preview_with_store(repo.path(), Some(&store)).unwrap();
        config("/a/");
        store.record_trust(repo.path(), "", &inspect().trust_fingerprint.unwrap()).unwrap();
        assert!(inspect().trusted);
        config("/b/");
        assert!(!inspect().trusted);
    }

    /// Vite follows links and reads what Figmify could not, so nothing says what would run.
    #[cfg(unix)]
    #[test]
    fn a_configuration_that_cannot_be_checked_is_never_trusted() {
        let (repo, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let app = write_vite_app(repo.path(), "");
        fs::write(app.join("vite.config.ts"), "export default {};").unwrap();
        fs::write(repo.path().join("other.js"), "export default {};").unwrap();
        let store = WorkbenchTrustStore::at(data.path().join(LEDGER_FILE));
        let inspect = || inspect_workbench_preview_with_store(repo.path(), Some(&store)).unwrap();
        approve_root_preview(repo.path(), data.path()).unwrap();
        assert!(inspect().trusted);

        let link = app.join("vite.config.js");
        std::os::unix::fs::symlink("other.js", &link).unwrap();
        let linked = inspect();
        assert!(!linked.trusted);
        // There is nothing to approve, so not even a confirmation makes it trusted.
        assert_eq!(linked.trust_fingerprint, None);
        assert_eq!(linked.vite_config_file.as_deref(), Some("vite.config.js"));
        assert!(approve_root_preview(repo.path(), data.path()).is_err());
        fs::remove_file(&link).unwrap();

        fs::create_dir(&link).unwrap();
        assert!(approve_root_preview(repo.path(), data.path()).is_err());
        assert!(!inspect().trusted);
    }

    /// The confirmation is worth only this once, but still only for what the person saw.
    #[cfg(unix)]
    #[test]
    fn a_configuration_changed_beside_one_that_cannot_be_checked_is_noticed() {
        let repo = tempfile::tempdir().unwrap();
        let app = write_vite_app(repo.path(), "");
        fs::write(app.join("vite.config.ts"), "export default {};").unwrap();
        fs::write(repo.path().join("other.js"), "export default {};").unwrap();
        std::os::unix::fs::symlink("other.js", app.join("vite.config.js")).unwrap();
        let inspect = || inspect_workbench_preview_with_store(repo.path(), None).unwrap();
        let seen = inspect();
        assert!(!seen.approval_lasts);
        assert_eq!(inspect().revision, seen.revision);
        assert!(inspect_seen(repo.path(), &seen.revision).is_ok());

        fs::write(app.join("vite.config.ts"), "export default { base: '/x/' };").unwrap();
        assert_ne!(inspect().revision, seen.revision);
        assert!(inspect_seen(repo.path(), &seen.revision).unwrap_err().contains("mudou"));
    }

    /// Vite loads the first one, and the dialog names it.
    #[test]
    fn the_plan_names_the_configuration_that_vite_loads() {
        let repo = tempfile::tempdir().unwrap();
        let app = write_vite_app(repo.path(), "");
        for name in ["vite.config.cts", "vite.config.mts", "vite.config.cjs", "vite.config.ts", "vite.config.mjs", "vite.config.js"] {
            fs::write(app.join(name), "").unwrap();
            let plan = inspect_workbench_preview_with_store(repo.path(), None).unwrap();
            assert_eq!(plan.vite_config_file.as_deref(), Some(name));
        }
    }

    /// A start that waited for the switch must read the project that is open after it.
    #[tokio::test]
    async fn a_project_switch_keeps_requests_waiting_until_its_guard_is_dropped() {
        let next = tempfile::tempdir().unwrap();
        let manager = WorkbenchPreviewManager::default();
        for _ in 0..2 {
            let switching = manager.stop_for_repo_change(Some(next.path()), None).await;
            assert!(manager.op_lock.try_lock().is_err());
            drop(switching);
            assert!(manager.op_lock.try_lock().is_ok());
        }
    }

    /// The first approval on a computer may be the one of the preview, and creating a project may
    /// record another at the same time.
    #[test]
    fn simultaneous_approvals_in_a_new_folder_are_all_kept() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join("dev.figmify.app").join(LEDGER_FILE);
        let repos: Vec<_> = (0..16).map(|index| PathBuf::from(format!("/repo-{index}"))).collect();
        let start = std::sync::Barrier::new(repos.len());
        let approved = std::thread::scope(|scope| {
            let approvals: Vec<_> = repos
                .iter()
                .map(|repo| {
                    scope.spawn(|| {
                        start.wait();
                        WorkbenchTrustStore::at(path.clone()).record_trust(repo, "", "print")
                    })
                })
                .collect();
            approvals.into_iter().map(|approval| approval.join().unwrap()).collect::<Vec<_>>()
        });
        for result in approved {
            result.unwrap();
        }
        let store = WorkbenchTrustStore::at(path);
        assert!(repos.iter().all(|repo| store.is_trusted(repo, "", "print")));
    }

    #[test]
    fn reports_clear_reason_when_vite_project_has_no_index_html() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"name":"ui-lib","dependencies":{"react":"^19.0.0"},"devDependencies":{"vite":"^6.0.0"}}"#,
        )
        .unwrap();
        let err = inspect_workbench_preview_with_store(dir.path(), None).unwrap_err();
        assert!(err.contains("index.html"));
    }

    #[test]
    fn reports_clear_reason_for_non_vite_react_repo() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"name":"next-app","dependencies":{"react":"^19.0.0","next":"^15.0.0"}}"#,
        )
        .unwrap();
        let err = inspect_workbench_preview_with_store(dir.path(), None).unwrap_err();
        assert!(err.contains("Vite"));
    }

    #[test]
    fn parses_ready_marker_and_normalizes_base_path() {
        let ready =
            parse_ready_marker(r#"FIGMIFY_WORKBENCH_READY {"port":54321,"base":"/app/"}"#).unwrap();
        assert_eq!(ready.port, 54321);
        assert_eq!(normalize_base_suffix(&ready.base), "/app");
        assert_eq!(normalize_base_suffix("/"), "");
    }

    #[tokio::test]
    #[ignore = "spawns local node + Vite on loopback"]
    async fn real_vite_runner_serves_authenticated_workbench_and_component() {
        // Uses this repository's own Vite + React installation without touching any repo file.
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap();
        if !workspace_root.join("node_modules/vite/package.json").is_file() {
            return;
        }
        let Ok((node_bin, path_env)) = resolve_binary_outside_repo("node", &workspace_root) else {
            return;
        };

        let plan = inspect_workbench_preview_with_store(&workspace_root, None).unwrap();
        let components = crate::storybook::scan_repository_components(&workspace_root).unwrap();
        let target = components
            .iter()
            .find(|c| c.id.starts_with("repo-"))
            .expect("workspace should have scanned repo components");
        let token = "testtoken1234567890abcdef12345678";
        let manifest = build_manifest(&workspace_root, &plan, token, &components);
        let (_temp, runner_path, manifest_path) = prepare_temp_runtime(&manifest).unwrap();

        let mut cmd = runner_command(&node_bin, path_env, &runner_path, &manifest_path);
        let mut child = cmd.current_dir(&plan.project_root).spawn().unwrap();
        let pid = child.id();
        let stdin = child.stdin.take();
        // Read as in the app: Node stops at a full pipe, and then it cannot even end. Closing
        // Vite during its first scan prints a long error.
        let mut errors = child.stderr.take().unwrap();
        let errors = tokio::spawn(async move {
            let mut text = String::new();
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut errors, &mut text).await;
            text
        });
        let stdout = child.stdout.take().unwrap();
        let mut lines = BufReader::new(stdout).lines();
        let ready = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(payload) = parse_ready_marker(&line) {
                    return Some(payload);
                }
            }
            None
        })
        .await
        .ok()
        .flatten();

        let Some(ready) = ready else {
            terminate_child(child, pid).await;
            panic!("Vite workbench runner did not emit ready marker in time: {}", errors.await.unwrap());
        };
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });

        let client = reqwest::Client::new();
        let base = format!(
            "http://127.0.0.1:{}{}",
            ready.port,
            normalize_base_suffix(&ready.base)
        );

        // Reject missing/invalid token on manifest route.
        let unauth = client
            .get(format!("{base}/__figmify_workbench/manifest.json"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), reqwest::StatusCode::FORBIDDEN);

        // Serve the real index.html with the non-invasive React inspector injected.
        let html_resp = client.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(html_resp.status(), reqwest::StatusCode::OK);
        let html = html_resp.text().await.unwrap();
        assert!(html.contains("/@figmify-workbench/inspector.js"));

        let manifest_resp = client
            .get(format!(
                "{base}/__figmify_workbench/manifest.json?token={token}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(manifest_resp.status(), reqwest::StatusCode::OK);
        let manifest_json: Value = manifest_resp.json().await.unwrap();
        assert!(manifest_json["components"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"].as_str() == Some(target.id.as_str())));

        // Verify virtual inspector module compiles cleanly through Vite.
        let inspector_resp = client
            .get(format!("{base}/@figmify-workbench/inspector.js"))
            .send()
            .await
            .unwrap();
        assert_eq!(inspector_resp.status(), reqwest::StatusCode::OK);
        let inspector_js = inspector_resp.text().await.unwrap();
        assert!(inspector_js.contains("scanMountedComponents"));

        // It serves for as long as Figmify lives, and not longer, even when nobody can stop it.
        let wait = |seconds| std::time::Duration::from_secs(seconds);
        assert!(tokio::time::timeout(wait(2), child.wait()).await.is_err());
        drop(stdin);
        let ended = tokio::time::timeout(wait(10), child.wait()).await;
        if ended.is_err() {
            terminate_child(child, pid).await;
            panic!("the runner outlived Figmify: {}", errors.await.unwrap());
        }
    }
}
