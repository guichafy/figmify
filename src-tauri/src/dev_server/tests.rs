use super::detect::{inspect_with_store, FrameworkKind, PackageManager};
use super::runner::{extract_local_url, redact_secrets, sanitize_log_line, DetectedUrl};
use super::trust::TrustStore;
use serde_json::json;
use std::fs;
use tempfile::TempDir;

fn repo_with(manifest: serde_json::Value) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
    dir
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
        extract_local_url("\x1b[32m  ➜  Local:   \x1b[36mhttp://localhost:5173/\x1b[0m"),
        Some(DetectedUrl::Ready {
            url: "http://localhost:5173/".into(),
            port: 5173,
        })
    );
    assert_eq!(
        extract_local_url("▲ Next.js 15.0.0 — Local: http://0.0.0.0:3000"),
        Some(DetectedUrl::Ready {
            url: "http://localhost:3000/".into(),
            port: 3000,
        })
    );
    assert_eq!(
        extract_local_url("Listening on http://[::]:4321/app"),
        Some(DetectedUrl::Ready {
            url: "http://localhost:4321/app".into(),
            port: 4321,
        })
    );
    assert_eq!(
        extract_local_url("  ➜  Local:   http://localhost:1420/"),
        Some(DetectedUrl::BlockedPort(1420))
    );
    assert_eq!(
        extract_local_url("  ➜  Network: http://192.168.1.40:5173/"),
        None
    );
    assert_eq!(
        extract_local_url("Docs: https://vite.dev/guide/"),
        None
    );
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

    manager.stop_for_repo_change(Some(second.path()), None).await;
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
