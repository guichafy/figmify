//! Watch only the current repository. Disk reads run off the UI thread and never reload documents.
use super::{ignored_entry, scan_repository_catalog, source_extension, ComponentCatalog};
use crate::design_systems::registry::{detect_shadcn_components_json, DetectedShadcnConfig};
use crate::workspace::WorkspaceState;
use crate::ManagedAppState;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, watch};

const QUIET: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(crate) struct CatalogMonitor(Mutex<Option<oneshot::Sender<()>>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    target_repo_path: PathBuf,
    active_design_system_id: String,
    detected_shadcn: Option<DetectedShadcnConfig>,
    component_catalog: ComponentCatalog,
}

pub(crate) fn replace(app: &AppHandle, root: Option<PathBuf>) {
    let monitor = app.state::<CatalogMonitor>();
    let mut slot = monitor.0.lock();
    // Dropping the sender cancels the previous task, including a pending debounce or scan.
    *slot = None;
    let Some(root) = root else { return };
    let (cancel, cancelled) = oneshot::channel();
    *slot = Some(cancel);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            biased;
            _ = cancelled => {}
            _ = observe(&app, root) => {}
        }
    });
}

fn relevant(root: &Path, event: &Event) -> bool {
    if event.need_rescan() {
        return true;
    }
    if event.kind.is_access() {
        return false;
    }
    event.paths.iter().any(|path| {
        let Ok(rel) = path.strip_prefix(root) else {
            return false;
        };
        if rel.components().count() > 8
            || rel
                .iter()
                .any(|part| ignored_entry(&part.to_string_lossy()))
        {
            return false;
        }
        let name = rel.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == "package.json"
            || rel == Path::new("components.json")
            || source_extension(name).is_some()
        {
            return true;
        }
        // A whole source directory can move without individual file events.
        matches!(
            event.kind,
            EventKind::Create(notify::event::CreateKind::Folder)
                | EventKind::Remove(notify::event::RemoveKind::Folder)
                | EventKind::Modify(notify::event::ModifyKind::Name(_))
                | EventKind::Any
        )
    })
}

fn subscribe(root: &Path, changed: watch::Sender<()>) -> notify::Result<RecommendedWatcher> {
    let base = root.to_owned();
    let mut watcher = RecommendedWatcher::new(
        move |event: notify::Result<Event>| {
            if event.as_ref().map_or(true, |event| relevant(&base, event)) {
                changed.send_replace(());
            }
        },
        Config::default().with_follow_symlinks(false),
    )?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn apply(
    ws: &mut WorkspaceState,
    root: &Path,
    config: Option<DetectedShadcnConfig>,
    catalog: ComponentCatalog,
) -> Option<Update> {
    if ws.target_repo_path.as_deref() != Some(root)
        || (ws.detected_shadcn == config
            && ws.component_libraries == catalog.libraries
            && ws.repo_scanned_components == catalog.local_components)
    {
        return None;
    }
    ws.detected_shadcn = config;
    ws.set_repository_catalog(catalog);
    Some(Update {
        target_repo_path: root.to_owned(),
        active_design_system_id: ws.active_ds().id.clone(),
        detected_shadcn: ws.detected_shadcn.clone(),
        component_catalog: ws.component_catalog(),
    })
}

fn scan(dir: &Path) -> Option<(Option<DetectedShadcnConfig>, ComponentCatalog)> {
    // A symlink must not redirect the monitor if the project directory is replaced.
    if dir.canonicalize().ok().as_deref() != Some(dir) {
        return None;
    }
    let catalog = scan_repository_catalog(dir).ok()?;
    Some((detect_shadcn_components_json(dir), catalog))
}

async fn observe(app: &AppHandle, root: PathBuf) {
    let state = app.state::<ManagedAppState>();
    let (tx, mut changes) = watch::channel(());
    let dir = root.clone();
    let _watcher = tokio::task::spawn_blocking(move || subscribe(&dir, tx)).await;
    // Check once after subscribing to cover writes between opening the project and registration.
    loop {
        while matches!(
            tokio::time::timeout(QUIET, changes.changed()).await,
            Ok(Ok(()))
        ) {}
        // Let a project switch, agent turn or registry installation finish first.
        drop(state.turn.lock().await);
        changes.borrow_and_update();
        let dir = root.clone();
        let result = tokio::task::spawn_blocking(move || scan(&dir)).await;
        if let Ok(Some((config, catalog))) = result {
            drop(state.turn.lock().await);
            if changes.has_changed().unwrap_or(false) {
                continue;
            }
            let update = apply(&mut state.workspace.lock(), &root, config, catalog);
            if let Some(update) = update {
                let _ = app.emit("catalog:updated", update);
            }
        }
        // A platform may refuse notifications, for example when its watch limit is exhausted.
        if changes.changed().await.is_err() {
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{DataChange, ModifyKind};
    use std::fs;

    #[test]
    fn only_catalog_inputs_trigger_rescans() {
        let root = Path::new("project");
        let write = |file: &str| {
            let event = Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Any)))
                .add_path(root.join(file));
            relevant(root, &event)
        };
        for file in [
            "components.json",
            "package.json",
            "pkg/package.json",
            "ui/A.tsx",
            "lib/index.js",
            "src/main.jsx",
            "a.ts",
        ] {
            assert!(write(file), "{file}");
        }
        for file in [
            "node_modules/a.ts",
            ".git/file.ts",
            ".figmify/a.js",
            "dist/a.js",
            "a.test.tsx",
            "a.stories.tsx",
            "a.d.ts",
            "readme.md",
            "a/b/c/d/e/f/g/h/i.ts",
        ] {
            assert!(!write(file), "{file}");
        }
    }

    #[tokio::test]
    async fn native_notifications_track_disk_changes_without_switching_profiles() {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path().canonicalize().unwrap();
        let mut ws = WorkspaceState::empty_with(None, None);
        ws.target_repo_path = Some(root.clone());
        let id = ws.active_ds().id.clone();
        let (tx, mut changes) = watch::channel(());
        let _watcher = subscribe(&root, tx).unwrap();
        let component = root.join("Button.tsx");
        fs::write(&component, "import { Button as B } from '@base-ui/react/button'; export function Button() {return <B/>}").unwrap();
        tokio::time::timeout(Duration::from_secs(8), changes.changed())
            .await
            .unwrap()
            .unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"radix-ui":"1"}}"#,
        )
        .unwrap();
        fs::write(
            root.join("components.json"),
            r#"{"base":"base","registries":{"@studio":"local"}}"#,
        )
        .unwrap();
        let (config, catalog) = scan(&root).unwrap();
        let update = apply(&mut ws, &root, config, catalog).unwrap();
        assert_eq!(update.active_design_system_id, id);
        assert_eq!(update.detected_shadcn.unwrap().registries, ["@studio"]);
        assert_eq!(
            update.component_catalog.libraries.by_file["Button.tsx"],
            ["base"]
        );
        assert_eq!(update.component_catalog.libraries.declared, ["radix"]);
        assert_eq!(ws.repo_scanned_components[0].name, "Button");
        let (config, catalog) = scan(&root).unwrap();
        assert!(apply(&mut ws, &root, config, catalog).is_none());

        fs::remove_file(component).unwrap();
        fs::remove_file(root.join("components.json")).unwrap();
        let (config, catalog) = scan(&root).unwrap();
        assert!(apply(
            &mut ws,
            &root.join("other"),
            config.clone(),
            catalog.clone()
        )
        .is_none());
        assert_eq!(ws.repo_scanned_components.len(), 1);
        let update = apply(&mut ws, &root, config, catalog).unwrap();
        assert!(update.detected_shadcn.is_none());
        assert!(update.component_catalog.libraries.by_file.is_empty());
        assert!(ws.repo_scanned_components.is_empty());
    }
}
