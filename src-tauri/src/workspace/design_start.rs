//! The first steps of the app of an imported design, without an agent: a page for each screen and the
//! colors of the design. Everything here only touches files that are still as the creation wrote them.
use super::project::invalid;
use super::web_app::{is_figmify_app, look, pages_for, render, render_with, with_design_colors, Look, Page};
use super::{sync::WorkspaceUpdate, WorkspaceState};
use crate::acp::files::{scoped_entry, write_scoped_bytes};
use crate::design_systems::{DesignSystemProfile, TokenMappingEntry};
use crate::editor::modes::refresh_active_modes_for_design_system;
use crate::error::AppResult;
use crate::figma::{
    parser::{DocumentRole, FigNode},
    screens::screens,
};
use crate::ManagedAppState;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use tauri::State;

/// The person may add the credit of the template to it.
const README: &str = "README.md";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Screen {
    doc_id: String,
    node_id: String,
    name: String,
    path: String,
    file: String,
}

/// What this step can do in the open project.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    screens: Vec<Screen>,
    look: Option<Look>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScreenRef {
    doc_id: String,
    node_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Started {
    workspace: WorkspaceUpdate,
    screens: Vec<Screen>,
}

/// `None` in a project that this step does not apply to.
#[tauri::command]
pub(crate) async fn plan_design_start(
    mappings: Vec<TokenMappingEntry>,
    state: State<'_, ManagedAppState>,
) -> AppResult<Option<Plan>> {
    let workspace = state.workspace.clone();
    blocking(move || plan(&workspace.lock(), &mappings)).await
}

/// `mappings` is `None` when the person keeps the colors of the profile.
#[tauri::command]
pub(crate) async fn apply_design_start(
    screens: Vec<ScreenRef>,
    mappings: Option<Vec<TokenMappingEntry>>,
    state: State<'_, ManagedAppState>,
) -> AppResult<Started> {
    let _turn = state.reserve_turn()?;
    let workspace = state.workspace.clone();
    blocking(move || {
        let mut ws = workspace.lock();
        let screens = apply(&mut ws, &screens, mappings.as_deref())?;
        Ok(Started { workspace: ws.to_update(), screens })
    })
    .await
}

async fn blocking<T: Send + 'static>(task: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(task).await.map_err(|error| invalid(error.to_string()))?
}

/// Every screen of the open files with its page. A page keeps its address whatever else is chosen.
fn available(ws: &WorkspaceState) -> Vec<(Screen, Page, &FigNode)> {
    let found: Vec<_> = ws
        .documents
        .iter()
        .filter(|doc| doc.role == DocumentRole::Screen)
        .flat_map(|doc| screens(doc).into_iter().map(move |frame| (doc.id.clone(), frame)))
        .collect();
    let pages = pages_for(found.iter().map(|(_, frame)| frame.name.as_str()));
    found
        .into_iter()
        .zip(pages)
        .map(|((doc_id, frame), page)| {
            let screen = Screen {
                doc_id,
                node_id: frame.id.clone(),
                name: page.name.clone(),
                path: page.path.clone(),
                file: page.file(),
            };
            (screen, page, frame)
        })
        .collect()
}

fn design_profile(ws: &WorkspaceState, mappings: &[TokenMappingEntry]) -> Option<DesignSystemProfile> {
    let found = available(ws);
    let frames: Vec<_> = found.iter().map(|(.., frame)| *frame).collect();
    with_design_colors(ws.active_ds(), &ws.design_tokens().tokens, mappings, &frames)
}

fn plan(ws: &WorkspaceState, mappings: &[TokenMappingEntry]) -> AppResult<Option<Plan>> {
    let Some(root) = ws.target_repo_path.as_deref().filter(|root| is_figmify_app(root)) else {
        return Ok(None);
    };
    let ds = ws.active_ds();
    let (found, pages): (Vec<_>, Vec<_>) = available(ws).into_iter().map(|(screen, page, _)| (screen, page)).unzip();
    let screens = if !pages.is_empty() && changes(root, ds, ds, &pages).is_ok() { found } else { Vec::new() };
    let look = design_profile(ws, mappings).filter(|next| changes(root, ds, next, &[]).is_ok()).map(|next| look(&next));
    Ok((!screens.is_empty() || look.is_some()).then_some(Plan { screens, look }))
}

fn apply(
    ws: &mut WorkspaceState,
    chosen: &[ScreenRef],
    mappings: Option<&[TokenMappingEntry]>,
) -> AppResult<Vec<Screen>> {
    let root = ws.target_repo_path.clone().filter(|root| is_figmify_app(root));
    let root = root.ok_or_else(|| invalid("Abra um projeto criado pelo Figmify."))?;
    let (screens, pages): (Vec<_>, Vec<_>) = available(ws)
        .into_iter()
        .filter(|(screen, ..)| chosen.iter().any(|item| item.doc_id == screen.doc_id && item.node_id == screen.node_id))
        .map(|(screen, page, _)| (screen, page))
        .unzip();
    if screens.len() != chosen.len() {
        return Err(invalid("Uma das telas não está mais no design. Escolha as telas de novo."));
    }
    let next = mappings.map(|mappings| {
        design_profile(ws, mappings).ok_or_else(|| invalid("O design não tem cores que este app possa usar."))
    });
    let next = next.transpose()?;
    let changes = changes(&root, ws.active_ds(), next.as_ref().unwrap_or(ws.active_ds()), &pages)?;

    let mut store = ws.design_systems.clone();
    write(&root, &changes, || {
        let Some(next) = next else { return Ok(()) };
        *store.active_mut() = next;
        store.save_to_path(&root)?;
        Ok(())
    })?;
    if mappings.is_some() {
        ws.pending_theme_references.clear();
    }
    ws.design_systems = store;
    let active = ws.active_ds().clone();
    refresh_active_modes_for_design_system(&mut ws.documents, &active);
    Ok(screens)
}

struct Change {
    path: String,
    /// `None` for a new file.
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

/// The files that differ between two versions of the app. Fails when one of them is not as the
/// creation wrote it, because a person or an agent may have started there.
fn changes(root: &Path, from: &DesignSystemProfile, to: &DesignSystemProfile, pages: &[Page]) -> AppResult<Vec<Change>> {
    let name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let created = render(&name, from)?;
    let mut changes = Vec::new();
    for file in render_with(&name, to, pages)? {
        let old = created.iter().find(|old| old.path == file.path);
        if old.is_some_and(|old| old.bytes == file.bytes) {
            continue;
        }
        let path = scoped_entry(root, &file.path).map_err(invalid)?;
        let changed = || invalid(format!("O arquivo {} já foi alterado. Nada mudou no projeto.", file.path));
        let mut after = file.bytes;
        let before = match old {
            Some(old) => {
                let before = fs::read(&path)?;
                let added = before.strip_prefix(old.bytes.as_slice()).ok_or_else(changed)?;
                if !added.is_empty() && file.path != README {
                    return Err(changed());
                }
                after.extend(added);
                Some(before)
            }
            None if path.exists() => return Err(changed()),
            None => None,
        };
        changes.push(Change { path: file.path, before, after });
    }
    // New files first: a server that is already running never sees an import without its file.
    changes.sort_by_key(|change| change.before.is_some());
    Ok(changes)
}

/// All the files and what `finish` does, or nothing.
fn write(root: &Path, changes: &[Change], finish: impl FnOnce() -> AppResult<()>) -> AppResult<()> {
    let mut written = 0;
    let mut result = changes.iter().try_for_each(|change| {
        match change.before {
            Some(_) => drop(write_scoped_bytes(root, &change.path, &change.after).map_err(invalid)?),
            None => create(root, &change.path, &change.after)?,
        }
        written += 1;
        Ok(())
    });
    if result.is_ok() {
        result = finish();
    }
    if result.is_err() {
        for change in &changes[..written] {
            let _ = match &change.before {
                Some(before) => write_scoped_bytes(root, &change.path, before).map(drop),
                None => scoped_entry(root, &change.path).and_then(|path| fs::remove_file(path).map_err(|error| error.to_string())),
            };
        }
    }
    result
}

fn create(root: &Path, relative: &str, bytes: &[u8]) -> AppResult<()> {
    let path = scoped_entry(root, relative).map_err(invalid)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create_new(&path)?;
    let result = file.write_all(bytes);
    if result.is_err() {
        let _ = fs::remove_file(&path);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::DesignSystemStore;
    use crate::figma::parser::{RawFigmaVariable, RgbaColor};
    use crate::figma::sample::generate_sample_screen_fig;
    use crate::workspace::project::ProjectRequest;
    use crate::workspace::web_app::THEME_FILE;
    use serde_json::json;
    use std::collections::{BTreeMap, HashMap};

    /// An imported design with the screens and the variables given.
    fn imported(parent: &Path, profile: &str, page: &str, names: &[&str], variables: &[(&str, &str)]) -> WorkspaceState {
        let fig = parent.join("Kit.fig");
        fs::write(&fig, generate_sample_screen_fig().unwrap()).unwrap();
        let mut store = DesignSystemStore::with_builtin_presets();
        let mut personal = store.profiles[0].clone();
        (personal.id, personal.spec, personal.is_builtin) = ("personal".into(), "local-custom".into(), false);
        store.profiles.push(personal);
        let request: ProjectRequest = serde_json::from_value(json!({
            "kind": "create", "parent": parent, "name": format!("Loja {profile}"), "profileId": profile,
            "source": {"mode": "figma", "path": fig, "origin": {"title": "Kit", "url": "https://www.figma.com/community/file/1"}},
        }))
        .unwrap();
        let mut ws = request.load(&store).unwrap();
        let doc = &mut ws.documents[0];
        let mut frame = doc.pages[0].children[0].clone();
        (frame.width, frame.height) = (1440., 900.);
        let mut paint = frame.fills[0].clone();
        paint.color = Some(color(page));
        (paint.paint_type, paint.opacity, paint.bound_variable) = ("SOLID".into(), 1., None);
        frame.fills = vec![paint];
        doc.pages.truncate(1);
        doc.pages[0].children = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let mut frame = frame.clone();
                (frame.id, frame.name) = (format!("9:{index}"), name.to_string());
                frame
            })
            .collect();
        doc.variables = variables
            .iter()
            .enumerate()
            .map(|(index, (name, value))| RawFigmaVariable {
                id: format!("1:{index}"), doc_id: doc.id.clone(), name: name.to_string(), collection_id: "c".into(),
                collection_name: "Tokens".into(), value_type: "COLOR".into(), value: json!(value),
                mode_values: HashMap::new(), alias_target: None, color_formulas: HashMap::new(),
            })
            .collect();
        ws
    }

    fn color(hex: &str) -> RgbaColor {
        crate::workspace::web_app::color::Color::parse(hex).unwrap().to_rgba()
    }

    fn link(token: &str, variable: &str) -> TokenMappingEntry {
        serde_json::from_value(json!({"id": variable, "figmaTokenName": token, "tokenType": "color", "codeToken": variable})).unwrap()
    }

    fn all(ws: &WorkspaceState) -> Vec<ScreenRef> {
        let found = available(ws).into_iter();
        found.map(|(screen, ..)| ScreenRef { doc_id: screen.doc_id, node_id: screen.node_id }).collect()
    }

    fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn read(root: &Path, dir: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
                if entry.path().is_dir() {
                    read(root, &entry.path(), found);
                } else {
                    let path = entry.path().strip_prefix(root).unwrap().to_string_lossy().into_owned();
                    found.insert(path, fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut found = BTreeMap::new();
        read(root, root, &mut found);
        found
    }

    fn changed(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
        assert!(before.keys().all(|path| after.contains_key(path)));
        after.iter().filter(|(path, bytes)| before.get(*path) != Some(bytes)).map(|(path, _)| path.clone()).collect()
    }

    fn css_value(css: &str, name: &str) -> Option<String> {
        let line = css.lines().find_map(|line| line.trim().strip_prefix(name)?.strip_prefix(": "))?;
        Some(line.trim_end_matches(';').to_lowercase())
    }

    #[test]
    fn each_chosen_screen_becomes_a_page_in_every_app() {
        let parent = tempfile::tempdir().unwrap();
        for profile in ["shadcn-ui", "shadcn-base-ui", "personal"] {
            let mut ws = imported(parent.path(), profile, "#FFFFFF", &["Sign In", "Tables", "Tables"], &[]);
            let root = ws.target_repo_path.clone().unwrap();
            let before = files(&root);
            let plan = plan(&ws, &[]).unwrap().unwrap();
            assert_eq!(plan.look.is_some(), profile != "personal", "{profile}");
            let paths: Vec<_> = plan.screens.iter().map(|screen| screen.path.as_str()).collect();
            assert_eq!(paths, ["/sign-in", "/tables", "/tables-2"]);

            let mut chosen = all(&ws);
            chosen.remove(1);
            let started = apply(&mut ws, &chosen, None).unwrap();
            assert_eq!(started[1].file, "src/pages/Tables2.tsx");
            let after = files(&root);
            assert_eq!(changed(&before, &after), [
                "AGENTS.md", "README.md", "src/App.tsx", "src/components/PendingScreen.tsx", "src/pages/SignIn.tsx",
                "src/pages/Tables2.tsx", "src/routes.ts",
            ], "{profile}");
            let readme = String::from_utf8(after["README.md"].clone()).unwrap();
            assert!(readme.contains("| `src/pages/` |") && readme.contains("## Origem do design"), "{readme}");
            let routes = String::from_utf8(after["src/routes.ts"].clone()).unwrap();
            assert!(routes.contains(r#"{ path: "/tables-2", name: "Tables", Page: Tables2 },"#), "{routes}");
            // The second time there is nothing left as the creation wrote it.
            assert!(super::plan(&ws, &[]).unwrap().is_none_or(|plan| plan.screens.is_empty()));
            assert!(apply(&mut ws, &chosen, None).is_err());
            assert_eq!(files(&root), after);
        }
    }

    #[test]
    fn a_light_design_makes_the_app_light_and_keeps_only_its_colors() {
        let parent = tempfile::tempdir().unwrap();
        let mut ws = imported(parent.path(), "shadcn-ui", "#F0F2F5", &["Home"], &[
            ("Brand/Pink", "#E91E63"), ("Background/White", "#FFFFFF"), ("color/border", "#D1D5DB"),
        ]);
        let root = ws.target_repo_path.clone().unwrap();
        let mappings = [link("Brand/Pink", "--primary"), link("Background/White", "--background"), link("Gone", "--ring")];
        let look = plan(&ws, &mappings).unwrap().unwrap().look.unwrap();
        assert!(look.light && look.css.contains("--brand: #E91E63"), "{}", look.css);
        // The screens are not on the white of the variable.
        for (name, value) in [("--background", "#f0f2f5"), ("--primary", "#e91e63"), ("--border", "#d1d5db"),
            // Not in the design: the light values of the app, never the dark ones of the profile.
            ("--secondary", "#f4f4f5"), ("--muted", "#f4f4f5"), ("--accent", "#f4f4f5"), ("--sidebar", "#fafafa"), ("--foreground", "#09090b")] {
            assert_eq!(look.colors[name].to_lowercase(), value, "{name}");
            assert_eq!(css_value(&look.css, name).as_deref(), Some(value), "{name}: {}", look.css);
        }

        let before = files(&root);
        apply(&mut ws, &[], Some(&mappings)).unwrap();
        let after = files(&root);
        assert_eq!(changed(&before, &after), [".figmify/design-systems.json", "index.html", "src/project.ts", THEME_FILE]);
        assert!(!String::from_utf8_lossy(&after["index.html"]).contains("class=\"dark\""));
        assert_eq!(String::from_utf8_lossy(&after[THEME_FILE]), look.css);
        // The link that the screens contradict would bring white back in the next export.
        let linked = |ws: &WorkspaceState| ws.active_ds().token_config.mappings.iter().map(|entry| entry.code_token.clone()).collect::<Vec<_>>();
        assert_eq!(linked(&ws), ["--primary"]);
        let exported = ws.design_tokens().css_variables;
        for name in ["--background", "--primary", "--secondary", "--border", "--brand"] {
            assert_eq!(css_value(&exported, name), css_value(&look.css, name), "{name}: {exported}");
        }

        let reopened = ProjectRequest::Open { path: root }.load(&DesignSystemStore::default()).unwrap();
        assert_eq!(linked(&reopened), ["--primary"]);
        assert_eq!(reopened.active_ds().brand_color, "#E91E63");
    }

    #[test]
    fn a_dark_design_keeps_the_dark_app() {
        let parent = tempfile::tempdir().unwrap();
        let mut ws = imported(parent.path(), "shadcn-base-ui", "#101828", &["Home"], &[]);
        let root = ws.target_repo_path.clone().unwrap();
        let look = plan(&ws, &[]).unwrap().unwrap().look.unwrap();
        assert!(!look.light);
        let chosen = all(&ws);
        apply(&mut ws, &chosen, Some(&[])).unwrap();
        assert!(fs::read_to_string(root.join("index.html")).unwrap().contains("class=\"dark\""));
        let css = fs::read_to_string(root.join(THEME_FILE)).unwrap();
        assert_eq!(css_value(&css, "--background").as_deref(), Some("#101828"));
        assert!(root.join("src/pages/Home.tsx").is_file());
    }

    #[test]
    fn work_that_already_started_is_never_replaced() {
        let parent = tempfile::tempdir().unwrap();
        let mut ws = imported(parent.path(), "shadcn-ui", "#FFFFFF", &["Home"], &[]);
        let root = ws.target_repo_path.clone().unwrap();
        fs::write(root.join("src/App.tsx"), "export default function App() { return null; }").unwrap();
        let found = plan(&ws, &[]).unwrap().unwrap();
        assert!(found.screens.is_empty() && found.look.is_some());
        let before = files(&root);
        let chosen = all(&ws);
        let error = apply(&mut ws, &chosen, Some(&[])).unwrap_err().to_string();
        assert!(error.contains("src/App.tsx"), "{error}");
        assert_eq!(files(&root), before);
        fs::write(root.join(THEME_FILE), ":root {}").unwrap();
        assert!(plan(&ws, &[]).unwrap().is_none());
        assert!(apply(&mut ws, &[ScreenRef { doc_id: "x".into(), node_id: "y".into() }], None).is_err());
    }

    #[test]
    fn a_failure_puts_every_file_back() {
        let parent = tempfile::tempdir().unwrap();
        let ws = imported(parent.path(), "shadcn-ui", "#FFFFFF", &["Home"], &[]);
        let root = ws.target_repo_path.clone().unwrap();
        let before = files(&root);
        let pages = pages_for(["Home"]);
        let changes = changes(&root, ws.active_ds(), ws.active_ds(), &pages).unwrap();
        assert!(write(&root, &changes, || Err(invalid("cheio"))).is_err());
        assert_eq!(files(&root), before);
    }

    #[test]
    fn other_folders_have_no_first_steps() {
        let mut ws = WorkspaceState::initialize_with_sample();
        assert!(plan(&ws, &[]).unwrap().is_none());
        let dir = tempfile::tempdir().unwrap();
        ws.target_repo_path = Some(dir.path().into());
        assert!(plan(&ws, &[]).unwrap().is_none());
        assert!(apply(&mut ws, &[], None).is_err());
    }
}
