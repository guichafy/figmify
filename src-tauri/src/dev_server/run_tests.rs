//! Real processes, with a fake `npm` in a temporary folder. It writes down every call and process
//! id, and its steps wait for files, so that the order of events never depends on time.
use super::run::RunRequest;
use super::*;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use tempfile::TempDir;

const INSTALL: &str = "install --no-audit --no-fund";
const START: &str = "run dev";
const BUSY: &str =
    "O agente está alterando o projeto. A instalação começa quando ele terminar.";

/// Waits for `go` and then installs the only dependency.
const INSTALLS: &str = r#"
while [ ! -e "$base/go" ]; do /bin/sleep 0.02; done
/bin/mkdir -p node_modules/zod
echo '{"name":"zod","version":"4.0.0"}' > node_modules/zod/package.json
echo "docs at http://localhost:9999/"
echo "added 1 package"
"#;
/// The package manager is done, but a script of the project still runs.
const MARKS_THEN_WAITS: &str = r#"
/bin/mkdir -p node_modules/zod
echo '{"name":"zod","version":"4.0.0"}' > node_modules/zod/package.json
echo '{}' > node_modules/.package-lock.json
while [ ! -e "$base/go" ]; do /bin/sleep 0.02; done
"#;
const SERVES: &str = "echo 'Local: http://localhost:4567/'\nexec /bin/sleep 600\n";
/// Ignores the first signal, as some install scripts do.
const STUBBORN_CHILD: &str = r#"
/bin/sh -c 'trap "" TERM; echo $$ >> "$0/pids"; while :; do /bin/sleep 0.05; done' "$base" &
"#;

struct Project {
    _temp: TempDir,
    base: PathBuf,
    root: PathBuf,
    manager: DevServerManager,
    node_modules: Arc<Mutex<()>>,
    /// Every task of a run holds a clone.
    emit: Emit,
    seen: Arc<parking_lot::Mutex<Vec<DevServerSnapshot>>>,
}

impl Project {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("repo");
        fs::create_dir_all(base.join("bin")).unwrap();
        fs::create_dir(&root).unwrap();
        let npm = base.join("bin/npm");
        let body = format!(
            "#!/bin/sh\nbase='{}'\necho \"$*\" >> \"$base/calls\"\necho $$ >> \"$base/pids\"\ncase \"$1\" in\nrun) . \"$base/server.sh\" ;;\n*) . \"$base/install.sh\" ;;\nesac\n",
            base.display()
        );
        fs::write(&npm, body).unwrap();
        fs::set_permissions(&npm, fs::Permissions::from_mode(0o755)).unwrap();

        let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let sink = seen.clone();
        let manager = DevServerManager {
            host: Host {
                data_dir: Some(base.join("data")),
                bin_dirs: Some(vec![base.join("bin")]),
                ..Host::default()
            },
            ..DevServerManager::default()
        };
        let project = Self {
            _temp: temp,
            base,
            root,
            manager,
            node_modules: Arc::default(),
            emit: Arc::new(move |snapshot| sink.lock().push(snapshot)),
            seen,
        };
        project.manifest(json!({ "dev": "node server.js", "start": "node other.js" }));
        project.write("repo/package-lock.json", "{}");
        project.write("install.sh", INSTALLS);
        project.write("server.sh", SERVES);
        project
    }

    fn write(&self, relative: &str, content: &str) {
        fs::write(self.base.join(relative), content).unwrap();
    }

    fn manifest(&self, scripts: serde_json::Value) {
        let manifest = json!({ "scripts": scripts, "dependencies": { "zod": "4.0.0" } });
        self.write("repo/package.json", &manifest.to_string());
    }

    fn installed(&self) {
        fs::create_dir_all(self.root.join("node_modules/zod")).unwrap();
        let package = json!({ "name": "zod", "version": "4.0.0" }).to_string();
        self.write("repo/node_modules/zod/package.json", &package);
    }

    /// Lets the install finish.
    fn go(&self) {
        self.write("go", "");
    }

    fn target(&self, id: &str) -> DevServerTarget {
        self.manager.host.find_target(&self.root, id).unwrap().1
    }

    fn request(&self, id: &str, approve: bool) -> RunRequest {
        let target = self.target(id);
        RunRequest {
            target_id: target.id,
            revision: target.revision,
            install_revision: target.install.revision,
            approve,
            force_install: false,
        }
    }

    async fn send(&self, request: RunRequest) -> AppResult<DevServerSnapshot> {
        self.send_through(request, self.emit.clone()).await
    }

    async fn send_through(&self, request: RunRequest, emit: Emit) -> AppResult<DevServerSnapshot> {
        let (_op, stops) = self.manager.enter().await;
        let modules = self.node_modules.clone();
        self.manager
            .run_locked(self.root.clone(), request, modules, stops, emit)
            .await
    }

    async fn run(&self, approve: bool) -> DevServerSnapshot {
        self.send(self.request("root:dev", approve)).await.unwrap()
    }

    async fn install_only(&self) -> AppResult<DevServerSnapshot> {
        let (_op, stops) = self.manager.enter().await;
        let (modules, emit) = (self.node_modules.clone(), self.emit.clone());
        self.manager
            .install_only_locked(self.root.clone(), "root:dev".into(), modules, stops, emit)
            .await
    }

    /// Like `emit`, but a stop arrives while the previous process is being replaced. That is the
    /// last moment before the next process where a test can act.
    fn stop_while_replacing(&self) -> Emit {
        let (requests, emit) = (self.manager.stop_requests.clone(), self.emit.clone());
        Arc::new(move |snapshot| {
            if snapshot.status == DevServerStatus::Stopping {
                requests.fetch_add(1, Ordering::AcqRel);
            }
            emit(snapshot);
        })
    }

    fn approve_install(&self) {
        let installs = self.manager.host.installs().unwrap();
        let revision = self.target("root:dev").install.revision;
        installs.approve(&self.root, &revision).unwrap();
    }

    fn approve_server(&self) {
        let target = self.target("root:dev");
        let trust = self.manager.host.trust().unwrap();
        trust.record_trust(&self.root, &target.id, &target.trust_fingerprint).unwrap();
    }

    /// Shows a server found for the project, which `ticket` creates from the revision.
    async fn offer(&self, ticket: impl Fn(&str) -> conflict::Conflict) {
        let (plan, target) = self.manager.host.find_target(&self.root, "root:dev").unwrap();
        let mut state = self.manager.inner.lock().await;
        state.begin_target(self.root.clone(), plan, &target, false);
        state.offer_vite(vec![ticket(&target.revision)]);
    }

    /// **Restart** for the only server found.
    async fn restart_found(&self) -> AppResult<DevServerSnapshot> {
        let (_op, stops) = self.manager.enter().await;
        let id = self.manager.inner.lock().await.candidates[0].id.clone();
        let (root, emit) = (self.root.clone(), self.emit.clone());
        self.manager
            .resolve_conflict_locked(root, &id, ConflictAction::Restart, stops, emit)
            .await
    }

    /// What entering Code or the end of an agent turn does.
    async fn refresh(&self) -> DevServerSnapshot {
        let _op = self.manager.op_lock.lock().await;
        self.manager.refresh_plan(Some(self.root.clone()), None).await.unwrap()
    }

    fn install_state(&self) -> DependencyState {
        self.target("root:dev").install.state
    }

    /// The statuses that said that an install had finished.
    fn said_finished(&self) -> Vec<DevServerStatus> {
        let seen = self.seen.lock();
        seen.iter().filter(|snap| snap.install_finished).map(|snap| snap.status).collect()
    }

    fn install_was_marked(&self) -> bool {
        let ledger = fs::read_to_string(self.base.join("data/install-trust-v1.json"));
        ledger.unwrap_or_default().contains("startedAt")
    }

    async fn stop(&self) -> DevServerSnapshot {
        self.manager.stop(Some(&self.emit)).await
    }

    fn lines(&self, file: &str) -> Vec<String> {
        let text = fs::read_to_string(self.base.join(file)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    fn calls(&self) -> Vec<String> {
        self.lines("calls")
    }

    async fn until(&self, what: &str, done: impl Fn(&InnerState) -> bool) -> DevServerSnapshot {
        let waiting = async {
            loop {
                let state = self.manager.inner.lock().await;
                if done(&state) {
                    return state.snapshot();
                }
                drop(state);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        match tokio::time::timeout(Duration::from_secs(30), waiting).await {
            Ok(snapshot) => snapshot,
            Err(_) => {
                let now = self.manager.inner.lock().await.snapshot();
                panic!("never {what}: {now:?}, calls {:?}", self.calls())
            }
        }
    }

    async fn status(&self, status: DevServerStatus) -> DevServerSnapshot {
        self.until(&format!("{status:?}"), |state| state.status == status)
            .await
    }

    /// The program is running and has written down `count` process ids, each after its call.
    async fn recorded(&self, count: usize) {
        self.until("recorded", |_| self.lines("pids").len() == count)
            .await;
    }

    /// The install process ended and its next step is waiting for `op_lock`, held by the test.
    async fn next_step_is_waiting(&self) {
        self.until("ended", |state| state.process.is_none()).await;
        // Only the test and the next step are left. The readers of the output have finished.
        self.until("drained", |_| Arc::strong_count(&self.emit) == 2)
            .await;
        // One thread runs everything, so this lets the woken tasks go as far as they can.
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
    }

    /// No task of any run is left, so nothing else can happen, and no process survived.
    async fn assert_over(&self) {
        self.until("over", |_| Arc::strong_count(&self.emit) == 1)
            .await;
        for pid in self.lines("pids") {
            let pid: i32 = pid.parse().unwrap();
            // The system collects an orphan a moment after the signal.
            self.until(&format!("gone ({pid})"), |_| {
                // SAFETY: signal 0 only asks whether the process exists.
                unsafe { kill(pid, 0) != 0 }
            })
            .await;
        }
        assert!(self.node_modules.try_lock().is_ok(), "the lock was not released");
    }
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Lets `operation` run until it waits for `op_lock`, which the test holds.
async fn queue<T>(operation: &mut std::pin::Pin<Box<impl std::future::Future<Output = T>>>) {
    let pending = std::future::poll_fn(|context| {
        std::task::Poll::Ready(operation.as_mut().poll(context).is_pending())
    });
    assert!(pending.await);
}

fn texts(snapshot: &DevServerSnapshot) -> Vec<&str> {
    snapshot.logs.iter().map(|line| line.text.as_str()).collect()
}

fn message(result: AppResult<DevServerSnapshot>) -> String {
    match result {
        Err(AppError::InvalidInput(text)) => text,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn installs_once_then_starts() {
    let project = Project::new();
    let first = project.run(true).await;
    assert_eq!(first.status, DevServerStatus::Installing);
    assert_eq!(first.active_target_id.as_deref(), Some("root:dev"));
    assert!(project.node_modules.try_lock().is_err());
    project.go();

    let running = project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    assert_eq!(running.url.as_deref(), Some("http://localhost:4567/"));
    let target = &running.plan.unwrap().targets[0];
    assert_eq!(target.install.state, DependencyState::Ready);
    assert!(target.trusted && target.install.trusted);
    assert!(project.node_modules.try_lock().is_ok(), "the server does not hold it");
    let mut statuses: Vec<_> = project.seen.lock().iter().map(|snap| snap.status).collect();
    statuses.dedup();
    use DevServerStatus::{Installing, Running, Starting};
    assert_eq!(statuses, [Installing, Starting, Running]);

    // Everything is ready and approved now.
    project.stop().await;
    assert_eq!(project.run(false).await.status, DevServerStatus::Starting);
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn repeated_run_keeps_a_single_process() {
    let project = Project::new();
    project.write("server.sh", "while [ ! -e \"$base/serve\" ]; do /bin/sleep 0.02; done\necho http://localhost:4567/\nexec /bin/sleep 600\n");
    let request = || project.request("root:dev", true);
    let (first, second) = tokio::join!(project.send(request()), project.send(request()));
    assert_eq!(first.unwrap().status, DevServerStatus::Installing);
    assert_eq!(second.unwrap().status, DevServerStatus::Installing);

    // The install may already have changed the files that the revisions cover.
    let mut stale = request();
    stale.revision.clear();
    stale.install_revision.clear();
    assert_eq!(project.send(stale).await.unwrap().status, DevServerStatus::Installing);
    assert_eq!(project.install_only().await.unwrap().status, DevServerStatus::Installing);

    project.go();
    project.status(DevServerStatus::Starting).await;
    project.recorded(2).await;
    assert_eq!(project.run(true).await.status, DevServerStatus::Starting);
    project.write("serve", "");
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn repeated_run_between_the_steps_keeps_a_single_process() {
    let project = Project::new();
    project.run(true).await;
    let op = project.manager.op_lock.lock().await;
    project.go();
    project.until("ended", |state| state.process.is_none()).await;
    let request = project.request("root:dev", true);
    let (modules, emit) = (project.node_modules.clone(), project.emit.clone());
    let repeated = project.manager.run_locked(project.root.clone(), request, modules, 0, emit);
    assert_eq!(repeated.await.unwrap().status, DevServerStatus::Installing);
    drop(op);
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn cancel_during_install_never_starts_the_server() {
    let project = Project::new();
    project.write("install.sh", &format!("{STUBBORN_CHILD}{INSTALLS}"));
    project.run(true).await;
    project.recorded(2).await;

    let stopped = project.stop().await;
    assert_eq!(stopped.status, DevServerStatus::Stopped);
    assert!(texts(&stopped).contains(&"Instalação cancelada."));
    assert!(stopped.error.is_none());
    project.go();
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL]);
    assert_eq!(project.target("root:dev").install.state, DependencyState::Missing);
}

#[tokio::test]
async fn cancelled_install_can_be_repeated_at_once() {
    let project = Project::new();
    project.run(true).await;
    project.recorded(1).await;
    project.stop().await;
    // Already approved, and the lock was released before the cancellation returned.
    assert_eq!(project.run(false).await.status, DevServerStatus::Installing);
    project.go();
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn cancel_as_install_finishes_returns_promptly() {
    for stop_is_first in [true, false] {
        let project = Project::new();
        project.run(true).await;
        // Whoever asks first gets the lock first.
        let op = project.manager.op_lock.lock().await;
        let mut stopping = Box::pin(project.stop());
        if stop_is_first {
            queue(&mut stopping).await;
        }
        project.go();
        project.next_step_is_waiting().await;
        if !stop_is_first {
            queue(&mut stopping).await;
        }
        drop(op);
        let released = std::time::Instant::now();
        let stopped = stopping.await;
        let elapsed = released.elapsed();
        assert_eq!(stopped.status, DevServerStatus::Stopped, "stop first: {stop_is_first}");
        assert!(elapsed < Duration::from_secs(1), "stop took {elapsed:?}");
        // A server stopped at once would not have written down its call.
        let started = |snap: &DevServerSnapshot| snap.status == DevServerStatus::Starting;
        assert!(!project.seen.lock().iter().any(started), "stop first: {stop_is_first}");
        project.assert_over().await;
        assert_eq!(project.calls(), [INSTALL], "stop first: {stop_is_first}");
    }
}

/// The start reads the project again and looks for a running Vite, which takes a while.
#[tokio::test]
async fn cancel_while_the_start_is_being_prepared_spawns_nothing() {
    let project = Project::new();
    project.installed();
    let target = project.target("root:dev");
    let trust = project.manager.host.trust().unwrap();
    trust.record_trust(&project.root, &target.id, &target.trust_fingerprint).unwrap();

    // The start is past every check of the previous step and waits for the state.
    let op = project.manager.op_lock.lock().await;
    let state = project.manager.inner.lock().await;
    let (root, emit) = (project.root.clone(), project.emit.clone());
    let start = project
        .manager
        .start_target_locked(root, target.id, None, false, None, true, 0, emit);
    let mut start = Box::pin(start);
    queue(&mut start).await;
    let mut stopping = Box::pin(project.stop());
    queue(&mut stopping).await;
    drop(state);

    message(start.await);
    drop(op);
    assert_eq!(stopping.await.status, DevServerStatus::Stopped);
    project.assert_over().await;
    let started = |snap: &DevServerSnapshot| snap.status == DevServerStatus::Starting;
    assert!(!project.seen.lock().iter().any(started));
}

/// The request asked first, so it also gets `op_lock` first, but the person has since given up.
#[tokio::test]
async fn stop_queued_behind_a_request_spawns_nothing() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Case {
        InstallAndStart,
        ForcedInstall,
        InstallOnly,
        Ready,
    }
    for case in [Case::InstallAndStart, Case::ForcedInstall, Case::InstallOnly, Case::Ready] {
        let project = Project::new();
        if matches!(case, Case::ForcedInstall | Case::Ready) {
            project.installed();
        }
        project.approve_install();
        let mut request = project.request("root:dev", true);
        request.force_install = case == Case::ForcedInstall;

        let op = project.manager.op_lock.lock().await;
        let mut asked = Box::pin(async {
            if case == Case::InstallOnly {
                project.install_only().await
            } else {
                project.send(request).await
            }
        });
        queue(&mut asked).await;
        let mut stopping = Box::pin(project.stop());
        queue(&mut stopping).await;
        drop(op);
        let (refused, stopped) = tokio::join!(asked, stopping);
        assert_eq!(message(refused), "O início foi cancelado.", "{case:?}");
        assert_eq!(stopped.status, DevServerStatus::Stopped, "{case:?}");
        project.assert_over().await;
        let active = |snap: &DevServerSnapshot| {
            matches!(snap.status, DevServerStatus::Installing | DevServerStatus::Starting)
        };
        assert!(!project.seen.lock().iter().any(active), "{case:?}");
        assert!(!project.install_was_marked(), "{case:?}");
    }
}

/// Replacing a server can take seconds, long after the first checks.
#[tokio::test]
async fn stop_while_the_previous_server_ends_spawns_nothing() {
    for force_install in [true, false] {
        let project = Project::new();
        project.installed();
        project.run(true).await;
        project.status(DevServerStatus::Running).await;

        let mut request = project.request("root:start", true);
        request.force_install = force_install;
        let refused = project.send_through(request, project.stop_while_replacing()).await;
        assert_eq!(message(refused), "O início foi cancelado.");
        project.stop().await;
        project.assert_over().await;
        assert_eq!(project.calls(), [START], "force: {force_install}");
        assert!(!project.install_was_marked());
        // A healthy project stays healthy.
        assert_eq!(project.target("root:dev").install.state, DependencyState::Ready);
    }
}

#[tokio::test]
async fn panic_after_the_install_ends_with_an_error() {
    let mut project = Project::new();
    project.manager.host.on_next_step = Some(|| panic!("scripted panic"));
    project.go();
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    assert!(failed.error.is_some());
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL]);
    assert_eq!(project.seen.lock().last().unwrap().status, DevServerStatus::Error);

    // The person can try again.
    project.manager.host.on_next_step = None;
    project.run(false).await;
    project.status(DevServerStatus::Running).await;
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn stopping_ends_a_server_whose_waiter_was_lost() {
    let project = Project::new();
    project.installed();
    project.run(true).await;
    project.status(DevServerStatus::Running).await;
    {
        let state = project.manager.inner.lock().await;
        let process = state.process.as_ref().unwrap();
        process.waiter_task.as_ref().unwrap().abort();
    }
    project.stop().await;
    project.assert_over().await;
}

/// What `start_dev_server` and `restart_dev_server` do during an install.
#[tokio::test]
async fn starting_directly_replaces_the_install() {
    let project = Project::new();
    project.run(true).await;
    project.recorded(1).await;
    {
        let (_op, stops) = project.manager.enter().await;
        let (root, emit) = (project.root.clone(), project.emit.clone());
        let start = project
            .manager
            .start_target_locked(root, "root:dev".into(), None, false, None, false, stops, emit);
        assert_eq!(start.await.unwrap().status, DevServerStatus::Starting);
    }
    assert!(project.node_modules.try_lock().is_ok());
    project.go();
    project.status(DevServerStatus::Running).await;
    project.stop().await;
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL, START]);
}

#[tokio::test]
async fn project_switch_during_install_drops_the_pending_start() {
    for finished in [false, true] {
        let project = Project::new();
        let other = tempfile::tempdir().unwrap();
        project.run(true).await;
        project.recorded(1).await;
        if finished {
            let op = project.manager.op_lock.lock().await;
            project.go();
            project.next_step_is_waiting().await;
            let switch = project.manager.stop_for_repo_change(Some(other.path()), None);
            let mut switch = Box::pin(switch);
            queue(&mut switch).await;
            drop(op);
            drop(switch.await);
        } else {
            drop(project.manager.stop_for_repo_change(Some(other.path()), None).await);
            project.go();
        }
        project.assert_over().await;
        assert_eq!(project.calls(), [INSTALL], "finished: {finished}");
        let now = project.manager.inner.lock().await.snapshot();
        assert_eq!(now.status, DevServerStatus::Stopped);
        assert_eq!(now.repo_path, other.path().canonicalize().unwrap().to_str().map(str::to_owned));
        assert!(now.logs.is_empty());
        assert!(!now.install_finished);

        // A request that was still about the previous project.
        let late = project.send(project.request("root:dev", true)).await;
        assert!(message(late).contains("projeto aberto mudou"));
        assert_eq!(project.calls(), [INSTALL]);
    }
}

/// As above, for the start in Code, which does not go through `run_locked`.
#[tokio::test]
async fn a_start_of_the_previous_project_runs_and_approves_nothing() {
    let project = Project::new();
    let other = tempfile::tempdir().unwrap();
    project.installed();
    project.manager.refresh_plan(Some(project.root.clone()), None).await.unwrap();
    drop(project.manager.stop_for_repo_change(Some(other.path()), None).await);

    let start = |trust| {
        let (root, emit) = (project.root.clone(), project.emit.clone());
        let revision = Some(project.target("root:dev").revision);
        project.manager.start_target_locked(root, "root:dev".into(), revision, trust, None, false, 0, emit)
    };
    assert!(message(start(true).await).contains("projeto aberto mudou"));
    assert!(project.calls().is_empty());
    assert!(!project.target("root:dev").trusted);
    let now = project.manager.inner.lock().await.snapshot();
    assert_eq!(now.status, DevServerStatus::Stopped);
    assert_eq!(now.error, None);
    assert_eq!(now.repo_path, other.path().canonicalize().unwrap().to_str().map(str::to_owned));
}

/// The workspace changes while the guard is held. Without it, a refresh in between would put the
/// previous folder back, and the next start would be about it.
#[tokio::test]
async fn a_project_switch_keeps_requests_waiting_until_its_guard_is_dropped() {
    let project = Project::new();
    let other = tempfile::tempdir().unwrap();
    for next in [other.path(), other.path(), &project.root] {
        let switching = project.manager.stop_for_repo_change(Some(next), None).await;
        assert!(project.manager.op_lock.try_lock().is_err());
        drop(switching);
        assert!(project.manager.op_lock.try_lock().is_ok());
    }
}

#[tokio::test]
async fn opening_the_same_project_keeps_the_install() {
    let project = Project::new();
    project.run(true).await;
    drop(project.manager.stop_for_repo_change(Some(&project.root), None).await);
    project.go();
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn failed_start_with_unverified_dependencies_suggests_install() {
    let project = Project::new();
    // Yarn PnP keeps no `node_modules` to look at.
    project.write("repo/.pnp.cjs", "");
    project.write("server.sh", &format!("[ -e node_modules/zod ] || {{ echo boom; exit 1; }}\n{SERVES}"));
    assert_eq!(project.target("root:dev").install.state, DependencyState::Unknown);
    assert_eq!(project.run(true).await.status, DevServerStatus::Starting);
    let failed = project.status(DevServerStatus::Error).await;
    assert!(failed.suggest_install);
    assert_eq!(project.calls(), [START]);

    project.go();
    let mut request = project.request("root:dev", false);
    request.force_install = true;
    assert_eq!(project.send(request).await.unwrap().status, DevServerStatus::Installing);
    let running = project.status(DevServerStatus::Running).await;
    assert!(!running.suggest_install);
    assert_eq!(project.calls(), [START, INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn install_is_suggested_only_when_it_may_help() {
    let cases = [
        ("", "Error [ERR_MODULE_NOT_FOUND]: Cannot find package vite", true),
        ("", "sh: vite: command not found", true),
        ("", "boom", false),
        (".pnp.cjs", "Error: listen EADDRINUSE: address already in use :::4567", false),
        (".pnp.cjs", "http://localhost:4567/ and then boom", false),
    ];
    for (unverified, output, suggested) in cases {
        let project = Project::new();
        project.installed();
        if !unverified.is_empty() {
            project.write(&format!("repo/{unverified}"), "");
        }
        project.write("server.sh", &format!("echo '{output}'\nexit 1\n"));
        project.run(true).await;
        let failed = project.status(DevServerStatus::Error).await;
        assert_eq!(failed.suggest_install, suggested, "{output}");
        assert_eq!(project.calls(), [START]);
        project.assert_over().await;
    }
}

#[tokio::test]
async fn install_logs_survive_the_server_start() {
    let project = Project::new();
    // Nothing that the install printed explains a failure of the server.
    project.write("install.sh", &format!("{INSTALLS}echo 'warn: cannot find module x'\n"));
    project.write("server.sh", "echo boom >&2\nexit 3\n");
    project.go();
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    let logs = texts(&failed);
    let position = |text: &str| {
        logs.iter()
            .position(|line| line.contains(text))
            .unwrap_or_else(|| panic!("{text} not in {logs:?}"))
    };
    let install = position("Instalando dependências com `npm install --no-audit --no-fund`");
    assert!(install < position("added 1 package"));
    assert!(position("added 1 package") < position("Iniciando"));
    assert!(position("Iniciando") < position("boom"));
    assert_eq!(
        failed.error.as_deref(),
        Some("O servidor encerrou inesperadamente (código 3). Confira a saída.")
    );
    assert!(!failed.suggest_install);

    // A new run starts with a clean output.
    project.write("server.sh", SERVES);
    let again = project.run(false).await;
    assert!(!texts(&again).contains(&"added 1 package"));
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn unapproved_or_stale_requests_never_spawn() {
    type Change = fn(&Project, &mut RunRequest);
    let cases: [(&str, bool, Change); 6] = [
        ("not approved", false, |_, _| {}),
        ("script revision", true, |_, request| request.revision.push('x')),
        ("install revision", true, |_, request| request.install_revision.push('x')),
        ("script edited", true, |project, _| project.manifest(json!({ "dev": "node evil.js" }))),
        ("lock edited", true, |project, _| project.write("repo/package-lock.json", "{ }")),
        ("target removed", true, |_, request| request.target_id = "root:gone".into()),
    ];
    for (name, approve, change) in cases {
        let project = Project::new();
        let mut request = project.request("root:dev", approve);
        change(&project, &mut request);
        message(project.send(request).await);
        project.assert_over().await;
        assert!(project.calls().is_empty(), "{name}");
        assert!(!project.base.join("data").exists(), "{name} approved something");
        let status = project.manager.inner.lock().await.status;
        assert_eq!(status, DevServerStatus::Stopped, "{name}");
    }

    // Approving the script alone, as Code does, does not approve the install.
    let project = Project::new();
    let target = project.target("root:dev");
    let trust = project.manager.host.trust().unwrap();
    trust.record_trust(&project.root, &target.id, &target.trust_fingerprint).unwrap();
    message(project.send(project.request("root:dev", false)).await);
    message(project.install_only().await);
    assert!(project.calls().is_empty());

    // Nor the other way around: nothing is installed for a script that may not run.
    let project = Project::new();
    let target = project.target("root:dev");
    let installs = project.manager.host.installs().unwrap();
    installs.approve(&project.root, &target.install.revision).unwrap();
    message(project.send(project.request("root:dev", false)).await);
    project.assert_over().await;
    assert!(project.calls().is_empty());
}

#[tokio::test]
async fn ready_projects_run_without_installing_even_while_the_agent_works() {
    let project = Project::new();
    project.installed();
    let _agent = project.node_modules.clone().try_lock_owned().unwrap();
    assert_eq!(project.run(true).await.status, DevServerStatus::Starting);
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [START]);
    project.stop().await;
}

#[tokio::test]
async fn busy_agent_refuses_the_install_and_keeps_the_running_server() {
    let project = Project::new();
    project.installed();
    project.run(true).await;
    project.status(DevServerStatus::Running).await;
    fs::remove_dir_all(project.root.join("node_modules")).unwrap();

    let agent = project.node_modules.clone().try_lock_owned().unwrap();
    assert_eq!(message(project.send(project.request("root:dev", true)).await), BUSY);
    assert_eq!(message(project.install_only().await), BUSY);
    let now = project.manager.inner.lock().await.snapshot();
    assert_eq!(now.status, DevServerStatus::Running);
    assert_eq!(project.calls(), [START]);

    // The approval stays, so waiting for the agent does not ask again.
    drop(agent);
    project.go();
    assert_eq!(project.run(false).await.status, DevServerStatus::Installing);
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [START, INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn failed_install_reports_the_cause_and_stays_retryable() {
    let project = Project::new();
    project.write("install.sh", "echo 'npm error code ENOTFOUND' >&2\nexit 1\n");
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    let cause = "Não foi possível baixar as dependências. Confira a internet e tente novamente.";
    assert_eq!(failed.error.as_deref(), Some(cause));
    assert_eq!(texts(&failed).last(), Some(&cause));
    assert!(texts(&failed).contains(&"npm error code ENOTFOUND"));
    assert_eq!(project.seen.lock().last().unwrap().status, DevServerStatus::Error);
    let target = &failed.plan.unwrap().targets[0];
    assert_eq!(target.install.state, DependencyState::Missing);
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL]);

    project.write("install.sh", INSTALLS);
    project.go();
    assert_eq!(project.run(false).await.status, DevServerStatus::Installing);
    assert!(project.status(DevServerStatus::Running).await.error.is_none());
    project.stop().await;
    project.assert_over().await;
}

/// `node_modules` may look complete after a failure, for example when a script failed at the end.
#[tokio::test]
async fn failed_install_that_left_the_packages_is_not_ready() {
    let project = Project::new();
    project.write("install.sh", &format!("{INSTALLS}exit 1\n"));
    project.go();
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    let target = &failed.plan.unwrap().targets[0];
    assert_eq!(target.install.state, DependencyState::Missing);
    assert_eq!(project.calls(), [INSTALL]);
    project.assert_over().await;
}

#[tokio::test]
async fn install_over_the_time_limit_ends_with_its_children() {
    // A freshly written script can take seconds to start on a loaded machine.
    for seconds in [2, 8, 30] {
        let mut project = Project::new();
        project.manager.host.install_limit = Duration::from_secs(seconds);
        project.write("install.sh", &format!("{STUBBORN_CHILD}wait\n"));
        project.run(true).await;
        let waiting = Duration::from_secs(seconds + 15);
        let ended = project.until("ended", |state| state.status == DevServerStatus::Error);
        let failed = tokio::time::timeout(waiting, ended).await.unwrap();
        assert!(failed.error.unwrap().contains("10 minutos"));
        project.assert_over().await;
        if project.lines("pids").len() == 2 {
            assert_eq!(project.calls(), [INSTALL]);
            return;
        }
    }
    panic!("the program never started");
}

#[tokio::test]
async fn losing_the_task_that_waits_ends_the_install() {
    let project = Project::new();
    project.run(true).await;
    project.recorded(1).await;
    {
        let state = project.manager.inner.lock().await;
        let process = state.process.as_ref().unwrap();
        process.waiter_task.as_ref().unwrap().abort();
    }
    project.status(DevServerStatus::Error).await;
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL]);
}

#[tokio::test]
async fn install_output_redacts_credentials() {
    let project = Project::new();
    let output = "echo '//registry.test/:_authToken=npm_hidden1'\necho 'GET https://me:hidden2@registry.test/zod' >&2\nexit 1\n";
    project.write("install.sh", output);
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    let logs = texts(&failed).join("\n");
    assert!(logs.contains("registry.test"), "{logs}");
    assert!(!format!("{:?}", project.seen.lock()).contains("hidden"));
    assert!(!logs.contains("hidden"), "{logs}");
}

#[tokio::test]
async fn install_only_ends_stopped() {
    let project = Project::new();
    let target = project.target("root:dev");
    let installs = project.manager.host.installs().unwrap();
    installs.approve(&project.root, &target.install.revision).unwrap();
    assert_eq!(project.install_only().await.unwrap().status, DevServerStatus::Installing);
    project.go();
    let done = project.status(DevServerStatus::Stopped).await;
    assert!(done.error.is_none() && done.active_target_id.is_none());
    assert_eq!(texts(&done).last(), Some(&"Dependências instaladas."));
    assert_eq!(done.plan.unwrap().targets[0].install.state, DependencyState::Ready);
    project.assert_over().await;
    assert_eq!(project.seen.lock().last().unwrap().status, DevServerStatus::Stopped);

    // Nothing to do any more.
    assert_eq!(project.install_only().await.unwrap().status, DevServerStatus::Stopped);
    assert_eq!(project.calls(), [INSTALL]);
}

#[tokio::test]
async fn only_a_finished_install_says_so_and_only_until_the_next_start() {
    let project = Project::new();
    project.approve_install();
    project.approve_server();
    project.install_only().await.unwrap();
    project.go();
    let done = project.until("finished", |state| state.install_finished).await;
    assert_eq!(done.status, DevServerStatus::Stopped);
    project.assert_over().await;
    assert_eq!(project.said_finished(), [DevServerStatus::Stopped]);
    // It is still the same stop.
    assert!(project.refresh().await.install_finished);

    project.seen.lock().clear();
    assert!(!project.run(false).await.install_finished);
    project.status(DevServerStatus::Running).await;
    assert!(!project.stop().await.install_finished);
    project.assert_over().await;
    assert_eq!(project.said_finished(), []);
}

#[tokio::test]
async fn install_followed_by_the_server_never_says_that_it_finished() {
    let project = Project::new();
    project.go();
    project.run(true).await;
    project.status(DevServerStatus::Running).await;
    project.stop().await;
    project.assert_over().await;
    assert_eq!(project.said_finished(), []);
}

/// A package manager writes its marker before the scripts of the project run, so from then on the
/// dependencies read as ready. The plan cannot tell a cancelled install from a finished one.
#[tokio::test]
async fn cancelled_install_does_not_say_that_it_finished() {
    for (then_start, marked) in [(false, false), (false, true), (true, false), (true, true)] {
        let project = Project::new();
        if marked {
            project.write("install.sh", MARKS_THEN_WAITS);
        }
        project.approve_install();
        if then_start {
            project.run(true).await;
        } else {
            project.install_only().await.unwrap();
        }
        project.recorded(1).await;
        let expected = if marked { DependencyState::Ready } else { DependencyState::Missing };
        project.until("prepared", |_| project.install_state() == expected).await;
        assert_eq!(project.refresh().await.status, DevServerStatus::Installing);

        let stopped = project.stop().await;
        let case = format!("then start: {then_start}, marked: {marked}");
        assert_eq!(stopped.status, DevServerStatus::Stopped, "{case}");
        assert_eq!(stopped.plan.unwrap().targets[0].install.state, expected, "{case}");
        project.go();
        project.assert_over().await;
        assert!(!project.refresh().await.install_finished, "{case}");
        assert_eq!(project.said_finished(), [], "{case}");
        assert_eq!(project.calls(), [INSTALL], "{case}");
    }
}

#[tokio::test]
async fn cancel_as_an_install_ends_does_not_say_that_it_finished() {
    let project = Project::new();
    project.approve_install();
    project.install_only().await.unwrap();
    let op = project.manager.op_lock.lock().await;
    let mut stopping = Box::pin(project.stop());
    project.go();
    project.next_step_is_waiting().await;
    queue(&mut stopping).await;
    drop(op);
    assert!(!stopping.await.install_finished);
    project.assert_over().await;
    assert_eq!(project.said_finished(), []);

    // Stopping after the end leaves nothing to follow either.
    project.manager.inner.lock().await.install_finished = true;
    assert!(!project.stop().await.install_finished);
}

/// Reading the plan again takes a while, and the stop may be asked for during it.
#[tokio::test]
async fn stop_while_the_end_of_an_install_is_written_does_not_say_that_it_finished() {
    let mut project = Project::new();
    let requests = project.manager.stop_requests.clone();
    project.manager.host.on_settle = Some(Arc::new(move || {
        requests.fetch_add(1, Ordering::AcqRel);
    }));
    project.approve_install();
    project.install_only().await.unwrap();
    project.go();
    let done = project.status(DevServerStatus::Stopped).await;
    assert!(!done.install_finished);
    project.assert_over().await;
    assert_eq!(project.said_finished(), []);
}

#[tokio::test]
async fn failed_install_does_not_say_that_it_finished() {
    let project = Project::new();
    project.write("install.sh", "exit 1\n");
    project.approve_install();
    project.install_only().await.unwrap();
    project.status(DevServerStatus::Error).await;
    project.assert_over().await;
    assert_eq!(project.said_finished(), []);
}

/// A Vite found later replaces the stop, and with it what the stop said.
#[test]
fn vite_found_after_an_install_does_not_say_that_it_finished() {
    let mut state = InnerState { install_finished: true, ..InnerState::default() };
    state.offer_vite(Vec::new());
    assert!(!state.snapshot().install_finished);
}

#[tokio::test]
async fn projects_that_cannot_be_checked_install_only_when_confirmed() {
    let project = Project::new();
    project.write("repo/.miserc.toml", "");
    message(project.send(project.request("root:dev", false)).await);
    project.go();
    assert_eq!(project.run(true).await.status, DevServerStatus::Installing);
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;

    // The approval above is recorded, but it does not count for the next install.
    fs::remove_dir_all(project.root.join("node_modules")).unwrap();
    message(project.send(project.request("root:dev", false)).await);
    message(project.install_only().await);
    assert_eq!(project.calls(), [INSTALL, START]);
}

#[tokio::test]
async fn script_changed_by_the_install_does_not_start() {
    let project = Project::new();
    let changed = json!({ "scripts": { "dev": "node evil.js" }, "dependencies": { "zod": "4.0.0" } });
    project.write("install.sh", &format!("{INSTALLS}echo '{changed}' > package.json\n"));
    project.go();
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    assert_eq!(
        failed.error.as_deref(),
        Some("A instalação alterou o comando do projeto. Revise e confirme antes de iniciar.")
    );
    assert_eq!(project.seen.lock().last().unwrap().status, DevServerStatus::Error);
    assert!(!failed.plan.unwrap().targets[0].trusted);
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL]);
}

#[tokio::test]
async fn manifest_changes_that_keep_the_script_still_start() {
    let project = Project::new();
    // Corepack, for example, adds `packageManager`.
    let pinned = json!({
        "packageManager": "npm@11.0.0", "dependencies": { "zod": "4.0.0" },
        "scripts": { "dev": "node server.js" },
    });
    project.write("install.sh", &format!("{INSTALLS}echo '{pinned}' > package.json\n"));
    project.go();
    project.run(true).await;
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn packages_still_absent_after_an_install_do_not_loop() {
    let project = Project::new();
    project.write("install.sh", "exit 0\n");
    project.write("server.sh", "exit 1\n");
    project.run(true).await;
    let failed = project.status(DevServerStatus::Error).await;
    assert!(failed.suggest_install);
    project.assert_over().await;
    assert_eq!(project.calls(), [INSTALL, START]);
}

#[tokio::test]
async fn another_target_replaces_the_install_or_the_server() {
    let project = Project::new();
    project.run(true).await;
    project.recorded(1).await;
    let other = project.send(project.request("root:start", true)).await.unwrap();
    assert_eq!(other.status, DevServerStatus::Installing);
    assert_eq!(other.active_target_id.as_deref(), Some("root:start"));
    project.go();
    project.status(DevServerStatus::Running).await;
    assert_eq!(project.calls(), [INSTALL, INSTALL, "run start"]);

    fs::remove_dir_all(project.root.join("node_modules")).unwrap();
    let mut request = project.request("root:dev", true);
    request.force_install = true;
    assert_eq!(project.send(request).await.unwrap().status, DevServerStatus::Installing);
    project.until("dev running", |state| {
        state.status == DevServerStatus::Running
            && state.active_target_id.as_deref() == Some("root:dev")
    })
    .await;
    assert_eq!(project.calls()[3..], [INSTALL, START]);
    project.stop().await;
    project.assert_over().await;
}

#[tokio::test]
async fn install_without_the_manager_does_not_mark_the_project_as_interrupted() {
    let project = Project::new();
    fs::remove_file(project.base.join("bin/npm")).unwrap();
    let refused = project.send(project.request("root:dev", true)).await;
    assert!(message(refused).contains("Não encontrei npm"));
    project.installed();
    assert_eq!(project.target("root:dev").install.state, DependencyState::Ready);
    project.assert_over().await;
}

/// The program exists, but the system refuses to run it.
#[tokio::test]
async fn install_that_cannot_be_spawned_changes_nothing() {
    for interrupted in [false, true] {
        let project = Project::new();
        project.installed();
        project.approve_install();
        if interrupted {
            let before = project.target("root:dev").install;
            let installs = project.manager.host.installs().unwrap();
            installs.begin(&project.root, &before, false).unwrap();
        }
        let state = project.target("root:dev").install.state;
        assert_eq!(state == DependencyState::Ready, !interrupted);
        let ledger = || fs::read_to_string(project.base.join("data/install-trust-v1.json")).unwrap();
        let started = |text: String| {
            let ledger: serde_json::Value = serde_json::from_str(&text).unwrap();
            let entries = ledger["entries"].as_object().unwrap();
            entries.values().next().unwrap()["startedAt"].clone()
        };
        let before = started(ledger());

        let npm = project.base.join("bin/npm");
        fs::set_permissions(npm, fs::Permissions::from_mode(0o644)).unwrap();
        let mut request = project.request("root:dev", true);
        request.force_install = true;
        let refused = project.send(request).await;
        assert!(message(refused).contains("Não foi possível iniciar npm"));
        assert_eq!(project.target("root:dev").install.state, state);
        assert_eq!(started(ledger()), before);
        project.assert_over().await;
    }
}

#[tokio::test]
async fn install_ends_processes_that_it_left_behind() {
    let project = Project::new();
    project.write("install.sh", &format!("{STUBBORN_CHILD}{INSTALLS}"));
    let target = project.target("root:dev");
    let installs = project.manager.host.installs().unwrap();
    installs.approve(&project.root, &target.install.revision).unwrap();
    project.install_only().await.unwrap();
    project.recorded(2).await;
    project.go();
    project.status(DevServerStatus::Stopped).await;
    project.assert_over().await;
}

/// A stop that arrives before the restart ends nothing outside Figmify and shows no error.
#[tokio::test]
async fn cancelled_restart_does_not_touch_the_process_that_was_found() {
    for cancelled in [true, false] {
        let project = Project::new();
        project.installed();
        project.approve_server();
        project.offer(conflict::Conflict::missing).await;
        let op = project.manager.op_lock.lock().await;
        let mut asked = Box::pin(project.restart_found());
        queue(&mut asked).await;
        let mut stopping = Box::pin(project.stop());
        if cancelled {
            queue(&mut stopping).await;
        }
        drop(op);
        let refused = message(asked.await);
        let shown = project.manager.inner.lock().await.status;
        stopping.await;
        if cancelled {
            assert_eq!(refused, "O início foi cancelado.");
            assert_ne!(shown, DevServerStatus::Error);
        } else {
            assert_eq!(refused, conflict::STALE);
            assert_eq!(shown, DevServerStatus::Error);
        }
        let flashed = project.seen.lock().iter().any(|snap| snap.status == DevServerStatus::Error);
        assert_eq!(flashed, !cancelled);
        assert!(project.calls().is_empty());
        project.assert_over().await;
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires loopback and local process inspection"]
async fn cancelled_restart_keeps_the_external_vite() {
    let project = Project::new();
    project.manifest(json!({ "dev": "vite" }));
    project.installed();
    let (mut vite, port) = super::tests::temporary_vite(&project.root).await;
    let offered = project.run(true).await;
    assert_eq!(offered.candidates.iter().map(|c| c.port).collect::<Vec<_>>(), [port]);
    let op = project.manager.op_lock.lock().await;
    let mut asked = Box::pin(project.restart_found());
    queue(&mut asked).await;
    let mut stopping = Box::pin(project.stop());
    queue(&mut stopping).await;
    drop(op);
    let (refused, stopped) = tokio::join!(asked, stopping);
    assert_eq!(message(refused), "O início foi cancelado.");
    assert_eq!(stopped.status, DevServerStatus::Stopped);
    assert!(vite.try_wait().unwrap().is_none());
    assert!(!project.seen.lock().iter().any(|snap| snap.status == DevServerStatus::Error));
    assert!(project.calls().is_empty());
    project.assert_over().await;
}

/// The same offer as when the server is started directly.
#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires loopback and local process inspection"]
async fn vite_already_running_is_offered_after_the_install() {
    let project = Project::new();
    project.manifest(json!({ "dev": "vite" }));
    let (_vite, port) = super::tests::temporary_vite(&project.root).await;
    project.go();
    project.run(true).await;
    let offered = project.status(DevServerStatus::Available).await;
    assert_eq!(offered.candidates.iter().map(|c| c.port).collect::<Vec<_>>(), [port]);
    assert!(texts(&offered).contains(&"added 1 package"));
    assert_eq!(project.calls(), [INSTALL]);
    project.stop().await;
    project.assert_over().await;
}

#[test]
fn install_failures_are_explained() {
    let network = "Não foi possível baixar as dependências. Confira a internet e tente novamente.";
    let space = "Não há espaço em disco para instalar as dependências.";
    let access = "Sem permissão para gravar na pasta do projeto ou no cache do gerenciador de pacotes.";
    let silent = "A instalação parou sem explicar o motivo. Confira a internet e tente novamente.";
    let other = "Não foi possível instalar as dependências. Veja os detalhes.";
    let cases: [(&[&str], &str); 13] = [
        (&["npm error code ENOTFOUND"], network),
        (&["getaddrinfo EAI_AGAIN registry"], network),
        (&["ETIMEDOUT"], network),
        (&["connect ECONNREFUSED 127.0.0.1:1"], network),
        (&["ERR_SOCKET_TIMEOUT"], network),
        (&["npm error ENOSPC: no space left"], space),
        (&["npm error code EACCES", "npm error A complete log"], access),
        // A retry that worked is not what ended the install.
        (&["npm warn ETIMEDOUT, retrying", "EPERM: operation not permitted"], access),
        (&["npm error code 1"], other),
        // npm 11 without a network, after trying for more than two minutes.
        (&["npm error Exit handler never called!", "npm error This is an error with npm itself."], silent),
        // The same bug can hide behind a cause that was printed.
        (&["npm error ENOSPC: no space left", "npm error Exit handler never called!"], space),
        (&["npm error code EACCES", "npm error Exit handler never called!"], access),
        (&["npm error Exit handler never called!", "npm error code ENOTFOUND"], network),
    ];
    for (logs, expected) in cases {
        assert_eq!(super::install::diagnose(logs.iter().copied()), expected, "{logs:?}");
    }
}
