//! Installs the dependencies and then starts the server, as one sequence that stopping ends.
//!
//! Three tasks take part. The command starts the install and returns. The waiter only collects the
//! process, because `Drop` aborts it and `stop_locked` waits for it while holding `op_lock`. The
//! next step runs in a task that nobody stores: it takes `op_lock` like any other operation and
//! gives up if the install is no longer the current run.

use super::install::{diagnose, needs_approval, plan, will_install, InstallPlan};
use super::runner::spawn_manager;
use super::*;

const BUSY: &str =
    "O agente está alterando o projeto. A instalação começa quando ele terminar.";
const CHANGED: &str = "A configuração do projeto mudou. Revise os comandos novamente antes de rodar.";
const UNAPPROVED: &str = "Confirme a instalação das dependências antes de continuar.";

/// What the person saw and decided. The interface never sends commands or paths.
pub(super) struct RunRequest {
    pub target_id: String,
    pub revision: String,
    pub install_revision: String,
    pub approve: bool,
    pub force_install: bool,
}

enum InstallEnd {
    Finished,
    Failed,
    TimedOut,
}

/// What follows an install process, and what it needs to know that it is still wanted.
struct NextStep {
    run: u64,
    stops: u64,
    root: PathBuf,
    target: DevServerTarget,
    before: InstallPlan,
    then_start: bool,
    emit: Emit,
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao preparar o projeto.".into()))?
}

fn refuse<T>(message: &str) -> AppResult<T> {
    Err(AppError::InvalidInput(message.into()))
}

impl DevServerManager {
    /// The caller holds `op_lock`.
    pub(super) async fn run_locked(
        &self,
        repo: PathBuf,
        request: RunRequest,
        node_modules: Arc<Mutex<()>>,
        stops: u64,
        emit: Emit,
    ) -> AppResult<DevServerSnapshot> {
        let root = canonical(repo)?;
        if let Some(current) = self.already_preparing(&root, &request.target_id).await? {
            return Ok(current);
        }
        let RunRequest { target_id, revision, install_revision, approve, force_install } = request;
        let (host, project) = (self.host.clone(), root.clone());
        let target = blocking(move || {
            let (_, target) = host
                .find_target(&project, &target_id)
                .map_err(AppError::InvalidInput)?;
            if target.revision != revision || target.install.revision != install_revision {
                return refuse(CHANGED);
            }
            if approve {
                host.trust()?
                    .record_trust(&project, &target.id, &target.trust_fingerprint)?;
                host.installs()?.approve(&project, &target.install.revision)?;
            } else if needs_approval(&target, force_install) {
                return refuse("Confirme a execução do projeto antes de continuar.");
            }
            Ok(target)
        })
        .await?;

        if will_install(&target, force_install) {
            return self
                .install_locked(root, target, approve, true, node_modules, stops, emit)
                .await;
        }
        let revision = Some(target.revision);
        self.start_target_locked(root, target.id, revision, false, None, false, stops, emit)
            .await
    }

    /// The caller holds `op_lock`.
    pub(super) async fn install_only_locked(
        &self,
        repo: PathBuf,
        target_id: String,
        node_modules: Arc<Mutex<()>>,
        stops: u64,
        emit: Emit,
    ) -> AppResult<DevServerSnapshot> {
        let root = canonical(repo)?;
        if let Some(current) = self.already_preparing(&root, &target_id).await? {
            return Ok(current);
        }
        let (host, project) = (self.host.clone(), root.clone());
        let target = blocking(move || {
            let found = host.find_target(&project, &target_id);
            Ok(found.map_err(AppError::InvalidInput)?.1)
        })
        .await?;
        if !target.install.trusted {
            return refuse(UNAPPROVED);
        }
        if !will_install(&target, false) {
            return Ok(self.inner.lock().await.snapshot());
        }
        self.install_locked(root, target, false, false, node_modules, stops, emit)
            .await
    }

    /// Opening another project stops everything before the workspace changes, so for a moment a
    /// request can still name the previous folder. The caller holds `op_lock`.
    pub(super) async fn refuse_if_closed(&self, root: &Path) -> AppResult<()> {
        let state = self.inner.lock().await;
        if state.repo_path.as_deref().is_some_and(|open| open != root) {
            return refuse("O projeto aberto mudou. Tente novamente.");
        }
        Ok(())
    }

    /// The current state when the same request is already being served.
    async fn already_preparing(
        &self,
        root: &Path,
        target_id: &str,
    ) -> AppResult<Option<DevServerSnapshot>> {
        self.refuse_if_closed(root).await?;
        let state = self.inner.lock().await;
        if state.external {
            return refuse("Desconecte o Vite externo antes de iniciar outro servidor.");
        }
        let preparing = matches!(
            state.status,
            DevServerStatus::Installing | DevServerStatus::Starting
        );
        let same = state.active_target_id.as_deref() == Some(target_id);
        Ok((preparing && same).then(|| state.snapshot()))
    }

    /// Starts the install that `target` describes. `confirmed` when the person approved it in this
    /// request.
    async fn install_locked(
        &self,
        root: PathBuf,
        target: DevServerTarget,
        confirmed: bool,
        then_start: bool,
        node_modules: Arc<Mutex<()>>,
        stops: u64,
        emit: Emit,
    ) -> AppResult<DevServerSnapshot> {
        // Whatever can fail comes before stopping a server and before marking the install as begun.
        let (host, project, manager) = (self.host.clone(), root.clone(), target.package_manager);
        let program = blocking(move || {
            host.resolve_manager(manager, &project)
                .map_err(AppError::InvalidInput)
        })
        .await?;
        let lock = || {
            let lock = node_modules.clone().try_lock_owned();
            lock.map_err(|_| AppError::InvalidInput(BUSY.into()))
        };
        let (installing, running) = {
            let state = self.inner.lock().await;
            (state.status == DevServerStatus::Installing, state.process.is_some())
        };
        // Another install holds the lock itself until it is stopped.
        let early = if installing { None } else { Some(lock()?) };
        if installing || running {
            self.stop_locked(Some(&emit)).await;
        }
        let guard = early.map_or_else(lock, Ok)?;

        let (this, project, seen) = (self.clone(), root.clone(), target.clone());
        let (before, shown, (mut child, pid)) = blocking(move || {
            let shown = this.host.inspect(&project).map_err(AppError::InvalidInput)?;
            let Some(shown) = shown else {
                return refuse(CHANGED);
            };
            // Nothing may come between reading this plan, marking the install and starting it.
            let store = this.host.installs()?;
            let before = plan(&project, &seen.cwd_relative, seen.package_manager, Some(&store));
            if before.revision != seen.install.revision {
                return refuse(CHANGED);
            }
            // An install that is marked but never runs would make a healthy project look broken.
            this.refuse_if_stopped(stops)?;
            let earlier = store.begin(&project, &before, confirmed)?;
            match spawn_manager(program, before.manager, &before.args, &project) {
                Ok(process) => Ok((before, shown, process)),
                Err(message) => {
                    // The person needs the reason why it did not start, even if this fails too.
                    let _ = store.undo_begin(&project, &before, earlier);
                    refuse(&message)
                }
            }
        })
        .await?;

        let mut state = self.inner.lock().await;
        state.begin_target(root.clone(), shown, &target, false);
        state.status = DevServerStatus::Installing;
        let run = state.run_seq;
        state.push_log(
            "system",
            format!("Instalando dependências com `{}`…", before.display_command),
        );

        let reader_tasks = self.read_output(&mut child, run, &emit);
        let (stop_tx, stop_rx) = oneshot::channel();
        let (end_tx, end_rx) = oneshot::channel();
        let waiter_task = tokio::spawn(wait_for_install(
            child,
            pid,
            self.host.install_limit,
            stop_rx,
            end_tx,
            run,
            self.inner.clone(),
            guard,
        ));
        state.process = Some(RunningProcess {
            pid,
            stop_tx: Some(stop_tx),
            reader_tasks,
            waiter_task: Some(waiter_task),
        });
        let next = NextStep {
            run,
            stops,
            root,
            target,
            before,
            then_start,
            emit: emit.clone(),
        };
        // Not stored in `RunningProcess`: stopping would then wait for a task that waits for it.
        tokio::spawn(self.clone().supervise(Arc::new(next), end_rx));
        let snapshot = state.snapshot();
        drop(state);
        emit(snapshot.clone());
        Ok(snapshot)
    }

    /// Nobody waits for the next step. If it panicked, the project would stay in `Installing`, with
    /// `node_modules` locked.
    async fn supervise(self, next: Arc<NextStep>, end: oneshot::Receiver<InstallEnd>) {
        let step = tokio::spawn(self.clone().after_install(next.clone(), end));
        if step.await.is_ok() {
            return;
        }
        let _op = self.op_lock.lock().await;
        {
            let mut state = self.inner.lock().await;
            if state.run_seq != next.run || state.status != DevServerStatus::Installing {
                return;
            }
            state.process = None;
            state.node_modules = None;
        }
        let message = "Não foi possível continuar depois da instalação. Tente novamente.";
        self.end_with_error(&next, message.into()).await;
    }

    async fn after_install(self, next: Arc<NextStep>, end: oneshot::Receiver<InstallEnd>) {
        // Without an answer the install was stopped, which the checks below notice, or its waiter
        // was lost, which counts as a failure.
        let end = end.await.unwrap_or(InstallEnd::Failed);
        // Held until the server has started, so that nothing can get in between.
        let _op = self.op_lock.lock().await;
        {
            let mut state = self.inner.lock().await;
            if state.run_seq != next.run || state.status != DevServerStatus::Installing {
                return;
            }
            // Only still here if the waiter was lost. Dropping it kills the process.
            state.process = None;
        }
        #[cfg(test)]
        if let Some(hook) = self.host.on_next_step {
            hook();
        }
        if self.stopped_since(next.stops) {
            self.stop_locked(Some(&next.emit)).await;
            return;
        }

        let message = match end {
            InstallEnd::Finished => None,
            InstallEnd::Failed => Some(diagnose(self.inner.lock().await.current_logs())),
            InstallEnd::TimedOut => Some(
                "A instalação passou do limite de 10 minutos e foi encerrada. Veja os detalhes e tente novamente."
                    .into(),
            ),
        };
        if let Some(message) = message {
            return self.end_with_error(&next, message).await;
        }

        let (host, project) = (self.host.clone(), next.root.clone());
        let (cwd, before) = (next.target.cwd_relative.clone(), next.before.clone());
        let recorded = blocking(move || {
            let store = host.installs()?;
            let after = plan(&project, &cwd, before.manager, Some(&store));
            store.finish(&project, &before, &after)
        })
        .await;
        {
            let mut state = self.inner.lock().await;
            state.node_modules = None;
            if recorded.is_err() {
                let text = "Não foi possível registrar a instalação. Ela poderá ser pedida de novo.";
                state.push_log("system", text.into());
            }
        }
        if self.stopped_since(next.stops) {
            self.stop_locked(Some(&next.emit)).await;
            return;
        }
        if !next.then_start {
            return self
                .settle(&next, |state| {
                    state.reset_runtime(false);
                    // The plan was read again just before this, which takes a while.
                    state.install_finished = !self.stopped_since(next.stops);
                    state.push_log("system", "Dependências instaladas.".into());
                })
                .await;
        }

        // Like a restart: a package manager may edit `package.json`, so its revision is not
        // compared, but a script that is no longer the approved one does not start.
        let (root, id, emit) = (next.root.clone(), next.target.id.clone(), next.emit.clone());
        let started = self.start_target_locked(root, id, None, false, None, true, next.stops, emit);
        // Nobody waits for this answer, so a refusal has to become the state.
        if let Err(error) = started.await {
            if self.stopped_since(next.stops) {
                self.stop_locked(Some(&next.emit)).await;
                return;
            }
            let message = match error {
                AppError::InvalidInput(text) => text,
                _ => "Não foi possível iniciar o servidor.".to_owned(),
            };
            self.end_with_error(&next, message).await;
        }
    }

    async fn end_with_error(&self, next: &NextStep, message: String) {
        self.settle(next, |state| {
            state.node_modules = None;
            state.status = DevServerStatus::Error;
            state.error = Some(message.clone());
            state.push_log("system", message);
        })
        .await;
    }

    /// Ends the sequence. The plan is read again because the next request sends its revisions.
    async fn settle(&self, next: &NextStep, change: impl FnOnce(&mut InnerState)) {
        let (host, project) = (self.host.clone(), next.root.clone());
        let plan = blocking(move || host.inspect(&project).map_err(AppError::InvalidInput)).await;
        #[cfg(test)]
        if let Some(hook) = &self.host.on_settle {
            hook();
        }
        let mut state = self.inner.lock().await;
        if let Ok(plan) = plan {
            state.plan = plan;
        }
        change(&mut state);
        let snapshot = state.snapshot();
        drop(state);
        (next.emit)(snapshot);
    }
}

fn canonical(repo: PathBuf) -> AppResult<PathBuf> {
    repo.canonicalize().map_err(|_| {
        AppError::InvalidInput("Não foi possível acessar a pasta do repositório.".into())
    })
}

/// Collects the process and takes it out of the state. Owns the lock on `node_modules` while the
/// install runs, so losing this task for any reason also releases it.
#[allow(clippy::too_many_arguments)]
async fn wait_for_install(
    mut child: Child,
    pid: Option<u32>,
    limit: Duration,
    stop: oneshot::Receiver<()>,
    ended: oneshot::Sender<InstallEnd>,
    run: u64,
    inner: Arc<Mutex<InnerState>>,
    guard: OwnedMutexGuard<()>,
) {
    let end = tokio::select! {
        biased;
        _ = stop => None,
        status = child.wait() => Some(match status {
            Ok(status) if status.success() => InstallEnd::Finished,
            _ => InstallEnd::Failed,
        }),
        _ = tokio::time::sleep(limit) => Some(InstallEnd::TimedOut),
    };
    if matches!(end, None | Some(InstallEnd::TimedOut)) {
        terminate_child(child, pid).await;
    }
    // Scripts of the packages may ignore the first signal or stay behind after the manager ends.
    #[cfg(unix)]
    if let Some(pid) = pid {
        signal_process_group(pid, true);
    }
    let Some(end) = end else { return };

    let readers = {
        let mut state = inner.lock().await;
        if state.run_seq != run {
            return;
        }
        let Some(mut process) = state.process.take() else {
            return;
        };
        // `Drop` would signal the finished group and abort this very task.
        process.pid = None;
        process.waiter_task = None;
        state.node_modules = Some(guard);
        std::mem::take(&mut process.reader_tasks)
    };
    // The last lines usually say why it failed.
    let drain = async {
        for reader in readers {
            let _ = reader.await;
        }
    };
    let _ = tokio::time::timeout(Duration::from_millis(300), drain).await;
    let _ = ended.send(end);
}
