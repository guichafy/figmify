use super::dependencies::{inspect, DependencyState};
use super::install::InstallStore;
use super::detect::{inspect_with_store, FrameworkKind, PackageManager};
use super::runner::{detect_server_signal, redact_secrets, sanitize_log_line, ServerSignal};
use super::trust::TrustStore;
use serde_json::json;
use std::fs;
use tempfile::TempDir;

fn repo_with(manifest: serde_json::Value) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
    dir
}

#[cfg(unix)]
#[tokio::test]
async fn package_managers_ignore_the_corepack_file_of_the_project() {
    let env = std::path::Path::new("/usr/bin/env");
    let output = super::runner::manager_command(env).output().await.unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.lines().any(|line| line == "COREPACK_ENV_FILE=0"));
}

#[test]
fn detects_vite_next_astro_and_package_managers() {
    let cases = [
        (
            json!({
                "packageManager": "pnpm@10.0.0",
                "scripts": { "dev": "vite", "build": "vite build", "preview": "vite preview", "storybook": "storybook dev -p 6006" },
                "devDependencies": { "vite": "^6.0.0" }
            }),
            Some("pnpm-lock.yaml"),
            FrameworkKind::Vite,
            PackageManager::Pnpm,
            Some(5173),
        ),
        (
            json!({
                "scripts": { "dev": "next dev --turbopack", "start": "next start", "build": "next build" },
                "dependencies": { "next": "15.0.0" }
            }),
            Some("yarn.lock"),
            FrameworkKind::Next,
            PackageManager::Yarn,
            Some(3000),
        ),
        (
            json!({
                "scripts": { "dev": "astro dev" },
                "dependencies": { "astro": "5.0.0" }
            }),
            Some("bun.lock"),
            FrameworkKind::Astro,
            PackageManager::Bun,
            Some(4321),
        ),
        (
            json!({
                "scripts": { "dev": "cross-env PORT=4100 react-router dev" },
                "dependencies": { "@react-router/dev": "7.0.0" }
            }),
            Some("package-lock.json"),
            FrameworkKind::ReactRouter,
            PackageManager::Npm,
            Some(4100),
        ),
    ];

    for (manifest, lock, expected_fw, expected_pm, expected_port) in cases {
        let dir = repo_with(manifest);
        if let Some(lockfile) = lock {
            fs::write(dir.path().join(lockfile), "").unwrap();
        }
        let plan = inspect_with_store(dir.path(), None).unwrap().unwrap();
        assert_eq!(plan.targets.len(), 1, "{expected_fw:?}: {:?}", plan.targets);
        let target = &plan.targets[0];
        assert_eq!(target.framework, expected_fw);
        assert_eq!(target.package_manager, expected_pm);
        assert_eq!(target.default_port, expected_port);
        assert_eq!(plan.recommended_id.as_deref(), Some(target.id.as_str()));
        assert!(!target.dependencies_installed);
    }
}

#[test]
fn detects_monorepo_workspaces_and_port_1420_block() {
    let dir = repo_with(json!({
        "name": "mono",
        "private": true,
        "workspaces": ["apps/*"],
        "scripts": { "build": "turbo build" }
    }));
    fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
    fs::create_dir_all(dir.path().join("node_modules")).unwrap();
    fs::create_dir_all(dir.path().join("apps/web")).unwrap();
    fs::create_dir_all(dir.path().join("apps/desktop")).unwrap();
    fs::write(
        dir.path().join("apps/web/package.json"),
        json!({ "name": "web", "scripts": { "dev": "next dev" }, "dependencies": { "next": "15" } })
            .to_string(),
    )
    .unwrap();
    fs::write(
        dir.path().join("apps/desktop/package.json"),
        json!({ "name": "desktop", "scripts": { "dev": "vite" }, "devDependencies": { "vite": "6" } })
            .to_string(),
    )
    .unwrap();
    fs::write(
        dir.path().join("apps/desktop/vite.config.ts"),
        "export default { server: { port: 1420 } };",
    )
    .unwrap();

    let plan = inspect_with_store(dir.path(), None).unwrap().unwrap();
    assert_eq!(plan.targets.len(), 2);
    let desktop = plan
        .targets
        .iter()
        .find(|t| t.cwd_relative == "apps/desktop")
        .unwrap();
    let web = plan
        .targets
        .iter()
        .find(|t| t.cwd_relative == "apps/web")
        .unwrap();
    assert_eq!(desktop.framework, FrameworkKind::Vite);
    assert_eq!(desktop.default_port, Some(1420));
    assert!(desktop.port_blocked);
    assert!(desktop.dependencies_installed);
    assert_eq!(web.framework, FrameworkKind::Next);
    assert!(!web.port_blocked);
    assert_eq!(web.display_command, "pnpm run dev (em apps/web)");
}

#[test]
fn returns_none_when_no_dev_server_is_present() {
    let empty = tempfile::tempdir().unwrap();
    assert!(inspect_with_store(empty.path(), None).unwrap().is_none());

    let lib = repo_with(json!({
        "name": "only-lib",
        "scripts": { "build": "tsc", "test": "vitest", "storybook": "storybook dev -p 6006" }
    }));
    assert!(inspect_with_store(lib.path(), None).unwrap().is_none());
}

#[test]
fn trust_survives_dependency_updates_but_invalidates_on_script_change() {
    let dir = repo_with(json!({
        "scripts": { "dev": "vite" },
        "devDependencies": { "vite": "^6.0.0" }
    }));
    let trust_dir = tempfile::tempdir().unwrap();
    let store = TrustStore::at(trust_dir.path().join("trust.json"));
    let root = dir.path().canonicalize().unwrap();

    let first = inspect_with_store(&root, Some(&store)).unwrap().unwrap();
    let target = &first.targets[0];
    assert!(!target.trusted);

    store
        .record_trust(&root, &target.id, &target.trust_fingerprint)
        .unwrap();

    // Verify no plaintext repo path or script is persisted in the ledger.
    let raw_ledger = fs::read_to_string(trust_dir.path().join("trust.json")).unwrap();
    assert!(!raw_ledger.contains(&root.to_string_lossy().to_string()));
    assert!(!raw_ledger.contains("vite"));

    // Adding @vitejs/plugin-react (e.g., Fast Refresh) keeps trust valid.
    fs::write(
        dir.path().join("package.json"),
        json!({
            "scripts": { "dev": "vite" },
            "devDependencies": { "vite": "^6.0.0", "@vitejs/plugin-react": "4.7.0" }
        })
        .to_string(),
    )
    .unwrap();
    let after_dep = inspect_with_store(&root, Some(&store)).unwrap().unwrap();
    assert!(after_dep.targets[0].trusted);
    assert_ne!(after_dep.targets[0].revision, target.revision);

    // Changing the actual script body invalidates trust and forces re-confirmation.
    fs::write(
        dir.path().join("package.json"),
        json!({
            "scripts": { "dev": "vite --host && curl evil" },
            "devDependencies": { "vite": "^6.0.0" }
        })
        .to_string(),
    )
    .unwrap();
    let after_edit = inspect_with_store(&root, Some(&store)).unwrap().unwrap();
    assert!(!after_edit.targets[0].trusted);
}

#[test]
fn hooks_of_the_script_require_approval_and_are_listed_in_order() {
    let trust_dir = tempfile::tempdir().unwrap();
    let store = TrustStore::at(trust_dir.path().join("trust.json"));
    let dir = repo_with(json!({ "scripts": { "dev": "vite" } }));
    let root = dir.path().canonicalize().unwrap();
    let inspect = |scripts: serde_json::Value| {
        write_json(&root, "package.json", json!({ "scripts": scripts }));
        inspect_with_store(&root, Some(&store)).unwrap().unwrap().targets.remove(0)
    };
    let listed = |target: &super::detect::DevServerTarget| {
        serde_json::to_value(target).unwrap()["lifecycleCommands"].clone()
    };

    let plain = inspect(json!({ "dev": "vite" }));
    store.record_trust(&root, &plain.id, &plain.trust_fingerprint).unwrap();
    assert_eq!(listed(&plain), json!([]));
    // Hooks of other scripts and empty ones do not run with `dev`.
    let unrelated = json!({ "dev": "vite", "prebuild": "x", "predev": " ", "postdev": 1 });
    assert!(inspect(unrelated).trusted);

    let mut fingerprints = std::collections::BTreeSet::from([plain.trust_fingerprint]);
    for (scripts, commands) in [
        (json!({ "dev": "vite", "predev": "x" }), json!(["predev: x"])),
        (json!({ "dev": "vite", "predev": "y" }), json!(["predev: y"])),
        (json!({ "dev": "vite", "postdev": "x" }), json!(["postdev: x"])),
        (
            json!({ "postdev": "API_TOKEN=abc123 b", "dev": "vite", "predev": "a" }),
            json!(["predev: a", "postdev: API_TOKEN=[oculto] b"]),
        ),
    ] {
        let target = inspect(scripts);
        assert!(!target.trusted, "{commands}");
        assert_eq!(listed(&target), commands);
        assert!(fingerprints.insert(target.trust_fingerprint), "{commands}");
    }
}

/// Approvals are stored as this hash, so changing it would ask everyone to confirm again.
#[test]
fn fingerprint_without_hooks_never_changes() {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use sha2::{Digest, Sha256};
    let dir = repo_with(json!({ "scripts": { "dev": " vite --host " } }));
    let root = dir.path().canonicalize().unwrap();
    let plan = inspect_with_store(&root, None).unwrap().unwrap();
    let mut hash = Sha256::new();
    for part in [root.to_str().unwrap(), "", "npm", "dev", "vite --host"] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    assert_eq!(
        plan.targets[0].trust_fingerprint,
        URL_SAFE_NO_PAD.encode(hash.finalize())
    );
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_package_json() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let external = other.path().join("package.json");
    fs::write(&external, r#"{"scripts":{"dev":"vite"}}"#).unwrap();
    std::os::unix::fs::symlink(&external, dir.path().join("package.json")).unwrap();
    assert!(inspect_with_store(dir.path(), None).is_err());
}

#[test]
fn extracts_and_normalizes_local_urls_and_blocks_port_1420() {
    assert_eq!(
        detect_server_signal("\x1b[32m  ➜  Local:   \x1b[36mhttp://localhost:5173/\x1b[0m"),
        Some(ServerSignal::Ready {
            url: "http://localhost:5173/".into(),
            port: 5173,
        })
    );
    assert_eq!(
        detect_server_signal("▲ Next.js 15.0.0 — Local: http://0.0.0.0:3000"),
        Some(ServerSignal::Ready {
            url: "http://localhost:3000/".into(),
            port: 3000,
        })
    );
    assert_eq!(
        detect_server_signal("Listening on http://[::]:4321/app"),
        Some(ServerSignal::Ready {
            url: "http://localhost:4321/app".into(),
            port: 4321,
        })
    );
    assert_eq!(
        detect_server_signal("  ➜  Local:   http://localhost:1420/"),
        Some(ServerSignal::BlockedPort(1420))
    );
    assert_eq!(
        detect_server_signal("  ➜  Network: http://192.168.1.40:5173/"),
        None
    );
    assert_eq!(detect_server_signal("Docs: https://vite.dev/guide/"), None);
}

#[test]
fn strips_ansi_and_redacts_secrets_in_logs() {
    let clean = sanitize_log_line("\x1b[32mVITE v6.3.0\x1b[0m  ready in 140 ms");
    assert_eq!(clean, "VITE v6.3.0  ready in 140 ms");

    let secret_line = redact_secrets(
        "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9 OPENAI_API_KEY=sk-123456 https://admin:superpass@db.local/app",
    );
    assert!(!secret_line.contains("eyJhbGciOiJIUzI1NiJ9"));
    assert!(!secret_line.contains("sk-123456"));
    assert!(!secret_line.contains("superpass"));
    assert!(secret_line.contains("[oculto]"));
}

#[test]
fn redacts_credentials_in_urls_but_not_scoped_paths() {
    for (line, expected) in [
        ("GET https://ghp_hidden@github.test/a/b.git", "GET https://[oculto]@github.test/a/b.git"),
        ("GET HTTPS://:hidden@registry.test/zod", "GET HTTPS://[oculto]@registry.test/zod"),
        ("git+https://hidden@host.test/a", "git+https://[oculto]@host.test/a"),
        ("https://me:hid#den@host.test/a", "https://[oculto]@host.test/a"),
        ("https://me:hid@den@host.test/a", "https://[oculto]@host.test/a"),
    ] {
        assert_eq!(redact_secrets(line), expected);
    }
    for line in [
        "GET https://registry.npmjs.org/@scope/pkg 200",
        "http://localhost:5173/@vite/client",
        "http://localhost:5173/src/a@2x.png",
        "https://host.test?email=a@b.test",
        "https://host.test#a@b.test",
        "see https://host.test or write to a@b.test",
    ] {
        assert_eq!(redact_secrets(line), line);
    }
}

/// Creating a project approves it while another one may be recording an install.
#[test]
fn simultaneous_approvals_are_all_kept() {
    let data = tempfile::tempdir().unwrap();
    let repos: Vec<_> = (0..16).map(|_| tempfile::tempdir().unwrap()).collect();
    let trust = data.path().join("trust.json");
    let installs = data.path().join("installs.json");
    let start = std::sync::Barrier::new(repos.len());
    std::thread::scope(|scope| {
        for repo in &repos {
            scope.spawn(|| {
                start.wait();
                TrustStore::at(trust.clone()).record_trust(repo.path(), "root:dev", "print").unwrap();
                InstallStore::at(installs.clone()).approve(repo.path(), "revision").unwrap();
            });
        }
    });
    let trust = TrustStore::at(trust);
    let trusted = |repo: &&TempDir| trust.is_trusted(repo.path(), "root:dev", "print");
    assert_eq!(repos.iter().filter(trusted).count(), repos.len());
    let ledger: serde_json::Value =
        serde_json::from_slice(&fs::read(&installs).unwrap()).unwrap();
    assert_eq!(ledger["entries"].as_object().unwrap().len(), repos.len());
}

#[tokio::test]
async fn active_server_context_is_scoped_to_running_repository() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let manager = super::DevServerManager::default();
    assert!(manager.active_server_context(first.path()).await.is_none());

    {
        let mut inner = manager.inner.lock().await;
        inner.repo_path = Some(first.path().canonicalize().unwrap());
        inner.status = super::DevServerStatus::Running;
        inner.url = Some("http://localhost:5173/".into());
        inner.active_framework_label = Some("Vite".into());
        inner.active_script_name = Some("dev".into());
    }

    let ctx = manager.active_server_context(first.path()).await.unwrap();
    assert_eq!(ctx.url, "http://localhost:5173/");
    assert_eq!(ctx.framework_label, "Vite");
    assert_eq!(ctx.script_name, "dev");
    assert!(manager.active_server_context(second.path()).await.is_none());

    drop(manager.stop_for_repo_change(Some(second.path()), None).await);
    assert!(manager.active_server_context(first.path()).await.is_none());
}

#[cfg(unix)]
#[tokio::test]
async fn terminate_child_kills_process_group_descendants() {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Command;

    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "sleep 60 & echo $!; wait"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let stdout = child.stdout.take().unwrap();
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).await.unwrap();
    let grandchild_pid: i32 = line.trim().parse().unwrap();

    super::runner::terminate_child(child, pid).await;

    // Poll briefly until the OS finishes reaping the grandchild process.
    let mut alive = true;
    for _ in 0..20 {
        // SAFETY: kill(pid, 0) only probes process existence without sending a signal.
        let exists = unsafe { kill(grandchild_pid, 0) } == 0;
        if !exists {
            alive = false;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(!alive, "grandchild process {grandchild_pid} leaked after terminate_child");
}

#[cfg(unix)]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[test]
fn distinguishes_conflicts_from_ready_urls_and_port_fallbacks() {
    for (line, port) in [
        ("Error: Found another Vite dev process for this project at http://127.0.0.1:5173/ (PID 57044).", 5173),
        ("Error: listen EADDRINUSE: address already in use 127.0.0.1:3000", 3000),
        ("listen EADDRINUSE: address already in use :::4321", 4321),
        ("listen EADDRINUSE: address already in use ::1:5173", 5173),
        ("Error: Port 8080 is already in use", 8080),
    ] {
        let Some(ServerSignal::Conflict(hint)) = detect_server_signal(line) else {
            panic!("expected a conflict");
        };
        assert!(hint.message(false).contains(&format!("porta {port}")));
        assert!(hint.message(false).contains("terminal"));
    }
    assert_eq!(
        detect_server_signal("Port 5173 is in use, trying another one..."),
        None
    );
    let Some(ServerSignal::Conflict(unknown)) =
        detect_server_signal("Found another Vite dev process for this project (PID 123).")
    else {
        panic!("expected a diagnostic without a port");
    };
    assert!(!unknown.has_port());
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires loopback and local process inspection"]
async fn releases_only_the_confirmed_vite_listener_in_the_same_project() {
    use super::conflict::{connect, discover, from_hint, inspect, release, Hint};
    use std::net::TcpListener;

    let repo = repo_with(json!({ "scripts": { "dev": "vite" } }));
    let root = repo.path().canonicalize().unwrap();
    let target = inspect_with_store(&root, None)
        .unwrap()
        .unwrap()
        .targets
        .remove(0);
    let (mut child, port) = temporary_vite(&root).await;
    let pid = child.id().unwrap();
    let hint = |id: u32| {
        let address = format!("http://127.0.0.1:{port}/");
        Hint::parse(&format!(
            "Found another Vite dev process for this project at {address} (PID {id})."
        )).unwrap()
    };
    assert!(inspect(hint(pid + 1), &target).is_none());
    let busy = Hint::parse(&format!("Error: Port {port} is already in use")).unwrap();
    let mut strict = target.clone();
    strict.default_port = Some(port);
    assert_eq!(inspect(busy, &strict).unwrap().pid, pid);
    let available = discover(&strict).await.into_iter().next().expect("found by configured port");
    let url = connect(&available, &strict).await.unwrap();
    assert_eq!(url, format!("http://127.0.0.1:{port}/"));
    let manager = super::DevServerManager::default();
    let plan = inspect_with_store(&root, None).unwrap().unwrap();
    for changing_project in [false, true] {
        {
            let mut inner = manager.inner.lock().await;
            inner.begin_target(root.clone(), plan.clone(), &strict, false);
            inner.offer_vite(vec![available.clone()]);
            assert_eq!(inner.snapshot().status, super::DevServerStatus::Available);
            assert!(inner.snapshot().url.is_none());
            inner.begin_target(root.clone(), plan.clone(), &strict, false);
            inner.attach_vite(url.clone(), port);
            assert!(inner.snapshot().external);
            assert!(inner.process.is_none());
        }
        assert_eq!(manager.active_server_context(&root).await.unwrap().url, url);
        if changing_project {
            drop(manager.stop_for_repo_change(None, None).await);
        } else {
            manager.stop_if_running(None).await;
        }
        assert!(manager.active_server_context(&root).await.is_none());
        assert!(child.try_wait().unwrap().is_none());
        assert_eq!(connect(&available, &strict).await.unwrap(), url);
    }
    strict.default_port = Some(1420);
    assert!(inspect(busy, &strict).is_none());
    let mut other = target.clone();
    other.working_dir = root.join("other");
    assert!(inspect(hint(pid), &other).is_none());
    assert!(connect(&available, &other).await.is_err());
    let conflict = from_hint(&target, hint(pid)).await.expect("verified Vite lock");
    assert_eq!(connect(&conflict, &target).await.unwrap(), url);
    assert_eq!(
        serde_json::to_value(&conflict).unwrap(),
        json!({
            "id": conflict.id, "pid": pid, "port": port, "url": url,
        })
    );
    let mut stale = conflict.clone();
    stale.revision.push('x');
    assert!(connect(&stale, &target).await.is_err());
    assert!(release(stale, &target).is_err());
    assert!(release(conflict.clone(), &other).is_err());
    assert!(child.try_wait().unwrap().is_none());
    let run = {
        let mut inner = manager.inner.lock().await;
        inner.begin_target(root.clone(), plan, &target, false);
        inner.attach_vite(url.clone(), port);
        inner.run_seq
    };
    assert!(manager.check_external(run, &conflict, &target, None).await);
    release(conflict.clone(), &target).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
        .await
        .unwrap()
        .unwrap();
    let _replacement = TcpListener::bind(("127.0.0.1", port)).unwrap();
    assert!(!manager.check_external(run - 1, &conflict, &target, None).await);
    assert!(manager.inner.lock().await.external);
    assert!(!manager.check_external(run, &conflict, &target, None).await);
    assert!(manager.active_server_context(&root).await.is_none());
    let disconnected = manager.inner.lock().await.snapshot();
    assert!(!disconnected.external);
    assert!(disconnected.error.unwrap().contains("perdida"));
    assert!(connect(&conflict, &target).await.is_err());
    assert!(release(conflict, &target).is_err());
}

#[cfg(target_os = "macos")]
pub(super) async fn temporary_vite(root: &std::path::Path) -> (tokio::process::Child, u16) {
    use std::net::TcpListener;
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Command;
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let cli =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../node_modules/vite/bin/vite.js");
    let mut child = Command::new("node")
        .arg(cli)
        .args([
            "--host",
            "127.0.0.1",
            "--strictPort",
            "--port",
            &port.to_string(),
        ])
        .current_dir(root)
        .env("FORCE_COLOR", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !super::runner::strip_ansi(
            &lines.next_line().await.unwrap().expect("Vite exited"),
        )
        .contains("Local:")
        {}
    })
    .await
    .unwrap();
    (child, port)
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires loopback and local process inspection"]
async fn discovers_only_vite_instances_in_the_selected_workspace_and_connects_by_id() {
    use super::conflict::{connect, discover};
    let repo = repo_with(json!({ "scripts": { "dev": "vite --port 4000" } }));
    let root = repo.path().canonicalize().unwrap();
    let mut plan = inspect_with_store(&root, None).unwrap().unwrap();
    let mut target = plan.targets[0].clone();
    let other = tempfile::tempdir().unwrap();
    let (mut first, a) = temporary_vite(&root).await;
    let (mut second, b) = temporary_vite(&root).await;
    let (mut unrelated, _) = temporary_vite(other.path()).await;
    let tickets = discover(&target).await;
    assert_eq!(tickets.iter().map(|t| t.port).collect::<Vec<_>>(), [a.min(b), a.max(b)]);
    target.default_port = Some(a.max(b));
    let mut state = super::InnerState::default();
    plan.targets[0].trusted = true;
    state.begin_target(root, plan, &target, false);
    state.offer_vite(tickets);
    let chosen = state.candidates[0].id.clone();
    state.offer_vite(discover(&target).await);
    assert_eq!(state.candidates[0].port, a.max(b));
    assert_eq!(state.candidates[1].id, chosen);
    assert!(state.take_candidate("unknown").is_err());
    let (_, selected) = state.take_candidate(&chosen).unwrap();
    assert!(state.take_candidate(&chosen).is_err());
    assert_eq!(connect(&selected, &target).await.unwrap(), format!("http://127.0.0.1:{}/", a.min(b)));
    assert!(first.try_wait().unwrap().is_none());
    assert!(second.try_wait().unwrap().is_none());
    assert!(unrelated.try_wait().unwrap().is_none());
    first.kill().await.unwrap();
    let remaining = discover(&target).await;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].port, b);
}

fn write_json(root: &std::path::Path, relative: &str, value: serde_json::Value) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, value.to_string()).unwrap();
}

/// Installs `name` at `version` under `root/node_modules`.
fn installed(root: &std::path::Path, name: &str, version: &str) {
    write_json(
        root,
        &format!("node_modules/{name}/package.json"),
        json!({ "name": name, "version": version }),
    );
}

#[track_caller]
fn assert_dependencies(
    root: &std::path::Path,
    cwd: &str,
    state: DependencyState,
    packages: &[&str],
) {
    let found = inspect(root, cwd);
    assert_eq!(
        (found.state, found.packages),
        (state, packages.iter().map(|p| (*p).to_owned()).collect())
    );
}

#[cfg(unix)]
fn link(target: &std::path::Path, at: &std::path::Path) {
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[test]
fn missing_without_node_modules() {
    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0" } }));
    assert_dependencies(dir.path(), "", DependencyState::Missing, &[]);
}

#[test]
fn terminal_install_counts_as_ready() {
    let dir = repo_with(json!({
        "dependencies": { "react": "^19.0.0", "@scope/ui": "~1.2.0" },
        "devDependencies": { "vite": "6.x" },
        "optionalDependencies": { "fsevents": "^2.0.0" },
        "peerDependencies": { "react-dom": "^19.0.0" }
    }));
    installed(dir.path(), "react", "19.1.0");
    installed(dir.path(), "@scope/ui", "1.2.9");
    installed(dir.path(), "vite", "6.3.0");
    assert_dependencies(dir.path(), "", DependencyState::Ready, &[]);
}

#[test]
fn new_dependency_is_listed() {
    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0", "zod": "^3.0.0" } }));
    installed(dir.path(), "react", "19.0.0");
    assert_dependencies(dir.path(), "", DependencyState::Outdated, &["zod"]);
}

#[test]
fn range_mismatch_is_outdated() {
    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0" } }));
    installed(dir.path(), "react", "18.3.1");
    assert_dependencies(dir.path(), "", DependencyState::Outdated, &["react"]);
}

#[test]
#[cfg(unix)]
fn pnpm_workspace_links_are_ready() {
    let dir = repo_with(json!({ "name": "mono" }));
    let root = dir.path();
    write_json(
        root,
        "apps/web/package.json",
        json!({ "dependencies": { "next": "^15.0.0" } }),
    );
    let store = "node_modules/.pnpm/next@15.1.0/node_modules/next";
    write_json(
        root,
        &format!("{store}/package.json"),
        json!({ "version": "15.1.0" }),
    );
    link(&root.join(store), &root.join("apps/web/node_modules/next"));
    assert_dependencies(root, "apps/web", DependencyState::Ready, &[]);
}

#[test]
#[cfg(unix)]
fn local_workspace_packages_are_ready() {
    let dir = repo_with(json!({ "name": "mono" }));
    let root = dir.path();
    write_json(
        root,
        "apps/web/package.json",
        json!({ "dependencies": { "ui": "workspace:*" } }),
    );
    write_json(root, "packages/ui/package.json", json!({ "name": "ui" }));
    link(
        &root.join("packages/ui"),
        &root.join("apps/web/node_modules/ui"),
    );
    assert_dependencies(root, "apps/web", DependencyState::Ready, &[]);
}

#[test]
fn hoisted_packages_are_ready() {
    let dir = repo_with(json!({ "name": "mono" }));
    write_json(
        dir.path(),
        "apps/web/package.json",
        json!({ "dependencies": { "next": "15" } }),
    );
    installed(dir.path(), "next", "15.2.0");
    assert_dependencies(dir.path(), "apps/web", DependencyState::Ready, &[]);
}

#[test]
fn root_dependencies_are_not_shadowed_by_the_package_copy() {
    let dir = repo_with(json!({ "dependencies": { "react": "^18.0.0" } }));
    installed(dir.path(), "react", "18.3.1");
    write_json(
        dir.path(),
        "apps/web/package.json",
        json!({ "dependencies": { "react": "^19.0.0" } }),
    );
    write_json(
        dir.path(),
        "apps/web/node_modules/react/package.json",
        json!({ "version": "19.0.0" }),
    );
    assert_dependencies(dir.path(), "apps/web", DependencyState::Ready, &[]);
}

#[test]
fn package_copy_wins_over_the_root_copy() {
    let dir = repo_with(json!({ "name": "mono" }));
    installed(dir.path(), "react", "19.0.0");
    write_json(
        dir.path(),
        "apps/web/package.json",
        json!({ "dependencies": { "react": "^19.0.0" } }),
    );
    write_json(
        dir.path(),
        "apps/web/node_modules/react/package.json",
        json!({ "version": "18.3.1" }),
    );
    assert_dependencies(
        dir.path(),
        "apps/web",
        DependencyState::Outdated,
        &["react"],
    );
}

#[test]
fn non_semver_specs_only_need_presence() {
    let specs = [
        "workspace:*",
        "workspace:^1.0.0",
        "file:../local",
        "git+https://example.test/repo.git#semver:^9",
        "catalog:",
        "npm:other@^9.0.0",
        "latest",
        "next",
        "owner/repo",
        "https://example.test/pkg.tgz",
        "",
        // node-semver 2.2 panics on these or misreads the partial upper bound.
        "~*",
        "~x",
        "=*",
        "<=2",
        ">=1 <= 2.1",
        "<=2.1.x",
    ];
    for spec in specs {
        let dir = repo_with(json!({ "dependencies": { "pkg": spec } }));
        installed(dir.path(), "pkg", "2.1.5");
        assert_eq!(
            inspect(dir.path(), "").state,
            DependencyState::Ready,
            "{spec}"
        );
        fs::remove_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        assert_eq!(
            inspect(dir.path(), "").state,
            DependencyState::Outdated,
            "{spec}"
        );
    }
}

#[test]
fn prereleases_follow_node_semver() {
    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0" } }));
    installed(dir.path(), "react", "19.1.0-rc.1");
    assert_dependencies(dir.path(), "", DependencyState::Outdated, &["react"]);

    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0-rc.0" } }));
    installed(dir.path(), "react", "19.0.0-rc.1");
    assert_dependencies(dir.path(), "", DependencyState::Ready, &[]);
}

#[test]
#[cfg(unix)]
fn links_leaving_the_repository_are_unknown() {
    let outside = tempfile::tempdir().unwrap();
    // A mismatched version: reading it would report `Outdated` instead.
    write_json(
        outside.path(),
        "react/package.json",
        json!({ "version": "1.0.0" }),
    );
    let manifest = json!({ "dependencies": { "react": "^19.0.0" } });

    for (target, at) in [
        ("react", "node_modules/react"),
        ("react/package.json", "node_modules/react/package.json"),
        ("", "node_modules"),
        ("react/package.json", "apps/web/package.json"),
    ] {
        let dir = repo_with(manifest.clone());
        fs::create_dir_all(dir.path().join("node_modules")).unwrap();
        if at == "node_modules" {
            fs::remove_dir(dir.path().join(at)).unwrap();
        }
        link(&outside.path().join(target), &dir.path().join(at));
        let cwd = if at.starts_with("apps") {
            "apps/web"
        } else {
            ""
        };
        if !cwd.is_empty() {
            installed(dir.path(), "react", "19.0.0");
        }
        assert_dependencies(dir.path(), cwd, DependencyState::Unknown, &[]);
    }
}

#[test]
fn unreadable_manifests_are_unknown_unless_something_is_proven_absent() {
    let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0" } }));
    fs::create_dir_all(dir.path().join("node_modules/react")).unwrap();
    fs::write(dir.path().join("node_modules/react/package.json"), "{").unwrap();
    assert_dependencies(dir.path(), "", DependencyState::Unknown, &[]);

    fs::write(
        dir.path().join("package.json"),
        json!({ "dependencies": { "react": "^19.0.0", "zod": "^3.0.0" } }).to_string(),
    )
    .unwrap();
    assert_dependencies(dir.path(), "", DependencyState::Outdated, &["zod"]);

    fs::write(dir.path().join("package.json"), "{").unwrap();
    assert_dependencies(dir.path(), "", DependencyState::Unknown, &[]);

    fs::write(dir.path().join("package.json"), " ".repeat(513 * 1024)).unwrap();
    assert_dependencies(dir.path(), "", DependencyState::Unknown, &[]);
}

#[test]
fn hostile_package_names_are_unknown_without_being_read() {
    let oversized = "a".repeat(215);
    let names = [
        "../escape",
        "/etc",
        "a/b",
        "@a/b/c",
        "@a",
        "a\\\\b",
        "..",
        ".",
        "@a/..",
        "C:x",
        "",
        "zod\nok",
        "a b",
        "a\u{202e}b",
        &oversized,
    ];
    for name in names {
        let mut dependencies = serde_json::Map::new();
        dependencies.insert(name.to_owned(), json!("^19.0.0"));
        let dir = repo_with(json!({ "dependencies": dependencies }));
        fs::create_dir_all(dir.path().join("node_modules")).unwrap();
        // A readable, mismatched manifest where the traversal would land.
        write_json(
            dir.path(),
            "escape/package.json",
            json!({ "version": "1.0.0" }),
        );
        let found = inspect(dir.path(), "");
        assert_eq!(
            (found.state, found.packages.len()),
            (DependencyState::Unknown, 0),
            "{name:?}"
        );
    }
}

#[test]
fn cwd_outside_the_repository_is_unknown() {
    let dir = repo_with(json!({}));
    assert_dependencies(dir.path(), "../elsewhere", DependencyState::Unknown, &[]);
}

#[test]
fn yarn_pnp_is_unknown() {
    for file in [".pnp.cjs", ".pnp.loader.mjs"] {
        let dir = repo_with(json!({ "dependencies": { "react": "^19.0.0" } }));
        fs::write(dir.path().join(file), "").unwrap();
        assert_dependencies(dir.path(), "", DependencyState::Unknown, &[]);
    }
}

#[test]
fn listed_packages_are_capped_at_twenty() {
    let dependencies: serde_json::Map<_, _> = (0..30)
        .map(|i| (format!("pkg-{i:02}"), json!("1.0.0")))
        .collect();
    let dir = repo_with(json!({ "dependencies": dependencies }));
    fs::create_dir_all(dir.path().join("node_modules")).unwrap();
    let found = inspect(dir.path(), "");
    assert_eq!(found.state, DependencyState::Outdated);
    assert_eq!(found.packages.len(), 20);
    assert_eq!(found.packages[0], "pkg-00");
}

#[test]
fn any_version_specs_accept_whatever_is_installed() {
    for spec in ["*", " * ", "^1.0.0 ||", "|| ^1.0.0", "^1.0.0 || *"] {
        let dir = repo_with(json!({ "dependencies": { "pkg": spec } }));
        installed(dir.path(), "pkg", "2.0.0");
        assert_eq!(
            inspect(dir.path(), "").state,
            DependencyState::Ready,
            "{spec:?}"
        );
    }
    let dir = repo_with(json!({ "dependencies": { "pkg": "*" } }));
    installed(dir.path(), "pkg", "0.0.0-dev");
    assert_dependencies(dir.path(), "", DependencyState::Ready, &[]);
}

#[test]
#[cfg(unix)]
fn any_version_accepts_a_linked_package_without_version() {
    let dir = repo_with(json!({ "dependencies": { "ui": "*" } }));
    write_json(
        dir.path(),
        "packages/ui/package.json",
        json!({ "name": "ui" }),
    );
    link(
        &dir.path().join("packages/ui"),
        &dir.path().join("node_modules/ui"),
    );
    assert_dependencies(dir.path(), "", DependencyState::Ready, &[]);
}

#[test]
fn projects_without_dependencies_are_ready_without_node_modules() {
    let dir = repo_with(json!({ "scripts": { "dev": "vite" }, "dependencies": {} }));
    assert_dependencies(dir.path(), "", DependencyState::Ready, &[]);
    write_json(
        dir.path(),
        "apps/web/package.json",
        json!({ "name": "web" }),
    );
    assert_dependencies(dir.path(), "apps/web", DependencyState::Ready, &[]);

    write_json(
        dir.path(),
        "apps/web/package.json",
        json!({ "devDependencies": { "vite": "^6.0.0" } }),
    );
    assert_dependencies(dir.path(), "apps/web", DependencyState::Missing, &[]);

    fs::write(dir.path().join("apps/web/package.json"), "{").unwrap();
    assert_dependencies(dir.path(), "apps/web", DependencyState::Missing, &[]);
}

#[test]
fn overrides_only_report_absent_packages() {
    let sources = [
        ("package.json", r#""overrides": { "react": "18.3.1" }"#),
        ("package.json", r#""resolutions": { "react": "18.3.1" }"#),
        (
            "package.json",
            r#""pnpm": { "overrides": { "react": "18.3.1" } }"#,
        ),
        (
            "pnpm-workspace.yaml",
            "overrides:\n  # pinned\n  react: 18.3.1\n",
        ),
        ("pnpm-workspace.yaml", "overrides: { react: 18.3.1 }\n"),
    ];
    for (file, source) in sources {
        let dir = repo_with(json!({}));
        let root = dir.path();
        let extra = if file == "package.json" {
            format!("{source},")
        } else {
            fs::write(root.join(file), source).unwrap();
            String::new()
        };
        fs::write(
            root.join("package.json"),
            format!(r#"{{ {extra} "dependencies": {{ "react": "^19.0.0" }} }}"#),
        )
        .unwrap();
        write_json(
            root,
            "apps/web/package.json",
            json!({ "dependencies": { "vite": "^6.0.0", "ui": "^1.0.0" } }),
        );
        installed(root, "react", "18.3.1");
        installed(root, "vite", "5.0.0");
        write_json(root, "node_modules/ui/package.json", json!({}));
        assert_eq!(
            inspect(root, "apps/web").state,
            DependencyState::Ready,
            "{source}"
        );
        fs::remove_dir_all(root.join("node_modules/vite")).unwrap();
        assert_dependencies(root, "apps/web", DependencyState::Outdated, &["vite"]);
    }
}

#[test]
fn empty_overrides_keep_version_checks() {
    let dir = repo_with(json!({
        "overrides": {},
        "resolutions": {},
        "pnpm": { "overrides": {} },
        "dependencies": { "react": "^19.0.0" }
    }));
    installed(dir.path(), "react", "18.3.1");
    for yaml in [
        "overrides: {}\n",
        "overrides:\npackages:\n  - apps/*\n",
        "overrides: # none\n",
        "settings:\n  overrides:\n    react: 1\n",
    ] {
        fs::write(dir.path().join("pnpm-workspace.yaml"), yaml).unwrap();
        assert_eq!(
            inspect(dir.path(), "").state,
            DependencyState::Outdated,
            "{yaml:?}"
        );
    }
}

#[test]
fn wildcard_operands_never_reach_the_panicking_parser() {
    let previous = std::panic::take_hook();
    let panics = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (seen, current) = (panics.clone(), std::thread::current().id());
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == current {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        } else {
            previous(info);
        }
    }));
    let states: Vec<_> = ["~*", "~x", "=*", "=X", "~>x", "~ v*", "^1 || =x"]
        .into_iter()
        .map(|spec| {
            let dir = repo_with(json!({ "dependencies": { "pkg": spec } }));
            installed(dir.path(), "pkg", "2.1.5");
            inspect(dir.path(), "").state
        })
        .collect();
    drop(std::panic::take_hook());
    assert_eq!(panics.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(states.iter().all(|state| *state == DependencyState::Ready));
}
