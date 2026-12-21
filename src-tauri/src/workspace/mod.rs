//! Workspace state managing loaded `.fig` documents (DS + Screens + Clipboard),
//! target React/TypeScript repository path, Multi-Design-System profiles (`shadcn/ui`,
//! `Banco Laranja DS`, custom DSs), Hybrid Storybook catalog, and ACP harness config.

use crate::acp::protocol::AcpHarnessConfig;
use crate::code_connect::CodeConnectRegistry;
use crate::design_systems::registry::{detect_shadcn_components_json, DetectedShadcnConfig};
use crate::design_systems::{DesignSystemProfile, DesignSystemStore};
use crate::editor::components::{list_component_sets, ComponentSetInfo};
use crate::editor::history::{EditorHistoryStore, HistoryStatus};
use crate::editor::modes::builtin_theme_modes;
use crate::error::AppResult;
use crate::figma::parser::{
    parse_fig_bytes_with_archive, resolve_cross_file_references, DocumentRole, ParsedFigDocument,
    RawFigArchive, VariableMode,
};
use crate::figma::sample::{generate_sample_design_system_fig, generate_sample_screen_fig};
use crate::figma::showcase::{generate_showcase_app_fig, generate_showcase_ds_fig};
use crate::mcp_server::persist_read_only_snapshot;
use crate::storybook::{
    match_story, scan_repository_components, ScannedComponent, StorybookCatalog,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub documents: Vec<ParsedFigDocument>,
    pub history: HashMap<String, HistoryStatus>,
    pub component_sets: Vec<ComponentSetInfo>,
    pub available_modes: Vec<VariableMode>,
    pub target_repo_path: Option<String>,
    pub active_design_system_id: String,
    pub design_systems: Vec<DesignSystemProfile>,
    pub detected_shadcn: Option<DetectedShadcnConfig>,
    pub code_connect: CodeConnectRegistry,
    pub storybook: StorybookCatalog,
    pub acp_config: AcpHarnessConfig,
    pub devin_detected: bool,
    pub devin_path: Option<String>,
}

pub struct WorkspaceState {
    /// True for the desktop fallback copy. Edits require the authenticated live bridge.
    pub(crate) mcp_read_only: bool,
    pub documents: Vec<ParsedFigDocument>,
    /// Preserved original `.fig` Kiwi archives kept purely in Rust memory for lossless round-trip saves.
    pub raw_archives: HashMap<String, RawFigArchive>,
    /// Per-document Undo/Redo stack + dirty tracking + AI batch highlights.
    pub history: EditorHistoryStore,
    pub target_repo_path: Option<PathBuf>,
    pub design_systems: DesignSystemStore,
    pub detected_shadcn: Option<DetectedShadcnConfig>,
    pub repo_scanned_components: Vec<ScannedComponent>,
    pub storybook_mode: String,
    pub storybook_url: Option<String>,
    pub external_stories: Vec<crate::storybook::StorybookStoryEntry>,
    pub acp_config: AcpHarnessConfig,
    pub devin_detected: bool,
    pub devin_path: Option<String>,
}

/// Read everything before disconnecting the agent or changing the workspace.
/// A repository without a saved profile must never inherit another project's edits.
pub(crate) struct Repository {
    path: PathBuf,
    components: Vec<ScannedComponent>,
    shadcn: Option<DetectedShadcnConfig>,
    profiles: Option<DesignSystemStore>,
    mappings: Option<CodeConnectRegistry>,
}

impl Repository {
    pub fn load(path: PathBuf) -> AppResult<Self> {
        Ok(Self {
            components: scan_repository_components(&path)?,
            shadcn: detect_shadcn_components_json(&path),
            profiles: DesignSystemStore::load_from_path(&path)?,
            mappings: CodeConnectRegistry::load_from_repo(&path)?,
            path,
        })
    }

    pub fn apply(self, ws: &mut WorkspaceState) {
        if ws.target_repo_path.as_ref() != Some(&self.path) {
            let mut fresh = DesignSystemStore::with_builtin_presets();
            // Preserve the chosen built-in preset, never its project-specific contents.
            let _ = fresh.set_active(&ws.active_ds().id);
            ws.design_systems = fresh;
            ws.clear_storybook();
        }
        ws.target_repo_path = Some(self.path);
        ws.detected_shadcn = self.shadcn;
        ws.repo_scanned_components = self.components;
        if let Some(store) = self.profiles {
            ws.design_systems = store;
        }
        if let Some(mappings) = self.mappings {
            ws.active_ds_mut().code_connect = mappings;
        }
    }
}

impl WorkspaceState {
    pub fn initialize_with_sample() -> Self {
        Self::initialize_with_showcase("laranjapay")
    }

    /// Initialize workspace with a built-in `.fig` Showcase preset:
    /// - `"laranjapay"` (default): Rich multi-page `LaranjaPayDS.fig` + `LaranjaPayApp.fig` (4 screens,
    ///   Component Sets, 3 native `.fig` Variable Modes, binary vectors, gradients, blend modes, embedded image)
    ///   paired with `Banco Laranja DS`.
    /// - `"acme"`: Minimal `AcmeDesignSystem.fig` + `CheckoutDashboard.fig` paired with `Acme Design System`.
    pub fn initialize_with_showcase(preset: &str) -> Self {
        let (devin_detected, devin_path) = detect_devin_binary();
        let mut docs = Vec::new();
        let mut raw_archives = HashMap::new();
        let is_acme = preset.eq_ignore_ascii_case("acme");

        if is_acme {
            if let Ok(ds_bytes) = generate_sample_design_system_fig() {
                if let Ok((ds_doc, archive)) = parse_fig_bytes_with_archive(
                    &ds_bytes,
                    None,
                    "AcmeDesignSystem.fig".into(),
                    DocumentRole::DesignSystem,
                ) {
                    raw_archives.insert(ds_doc.id.clone(), archive);
                    docs.push(ds_doc);
                }
            }
            if let Ok(screen_bytes) = generate_sample_screen_fig() {
                if let Ok((screen_doc, archive)) = parse_fig_bytes_with_archive(
                    &screen_bytes,
                    None,
                    "CheckoutDashboard.fig".into(),
                    DocumentRole::Screen,
                ) {
                    raw_archives.insert(screen_doc.id.clone(), archive);
                    docs.push(screen_doc);
                }
            }
        } else {
            if let Ok(ds_bytes) = generate_showcase_ds_fig() {
                if let Ok((ds_doc, archive)) = parse_fig_bytes_with_archive(
                    &ds_bytes,
                    None,
                    "LaranjaPayDS.fig".into(),
                    DocumentRole::DesignSystem,
                ) {
                    raw_archives.insert(ds_doc.id.clone(), archive);
                    docs.push(ds_doc);
                }
            }
            if let Ok(app_bytes) = generate_showcase_app_fig() {
                if let Ok((app_doc, archive)) = parse_fig_bytes_with_archive(
                    &app_bytes,
                    None,
                    "LaranjaPayApp.fig".into(),
                    DocumentRole::Screen,
                ) {
                    raw_archives.insert(app_doc.id.clone(), archive);
                    docs.push(app_doc);
                }
            }
        }
        resolve_cross_file_references(&mut docs);

        let mut acp_config = AcpHarnessConfig::default();
        if let Some(ref p) = devin_path {
            acp_config.binary = p.clone();
        } else {
            acp_config.use_mock_agent = true;
        }

        // Finder can launch a bundle with the filesystem root as its cwd.
        let cwd = std::env::current_dir()
            .ok()
            .filter(|path| path.parent().is_some());
        let detected_shadcn = cwd.as_deref().and_then(detect_shadcn_components_json);
        let mut design_systems = cwd
            .as_deref()
            .and_then(|d| DesignSystemStore::load_from_path(d).ok().flatten())
            .unwrap_or_else(|| {
                let mut presets = DesignSystemStore::with_builtin_presets();
                let _ = presets.set_active(if is_acme { "acme-ds" } else { "banco-laranja" });
                presets
            });
        if let Some(repo) = cwd.as_deref() {
            if let Ok(Some(mappings)) = CodeConnectRegistry::load_from_repo(repo) {
                design_systems.active_mut().code_connect = mappings;
            }
        }

        Self {
            mcp_read_only: false,
            documents: docs,
            raw_archives,
            history: EditorHistoryStore::default(),
            target_repo_path: cwd,
            design_systems,
            detected_shadcn,
            repo_scanned_components: vec![],
            storybook_mode: "workbench".into(),
            storybook_url: None,
            external_stories: vec![],
            acp_config,
            devin_detected,
            devin_path,
        }
    }

    pub(crate) fn clear_storybook(&mut self) {
        self.storybook_mode = "workbench".into();
        self.storybook_url = None;
        self.external_stories.clear();
    }

    pub fn active_ds(&self) -> &DesignSystemProfile {
        self.design_systems.active()
    }

    pub fn active_ds_mut(&mut self) -> &mut DesignSystemProfile {
        self.design_systems.active_mut()
    }

    /// Merge the active Design System profile's component catalog with any components scanned
    /// from the user's local repository (preferring repo-scanned definitions on name collision).
    pub fn merged_storybook_catalog(&self) -> StorybookCatalog {
        let mut merged: Vec<ScannedComponent> = self.repo_scanned_components.clone();
        for profile_comp in &self.active_ds().catalog_components {
            if !merged
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(&profile_comp.name))
            {
                merged.push(profile_comp.clone());
            }
        }
        if !self.external_stories.is_empty() {
            for component in &mut merged {
                if let Some(story) = match_story(component, &self.external_stories) {
                    component.storybook_id = Some(story.id.clone());
                }
            }
        }
        StorybookCatalog {
            mode: self.storybook_mode.clone(),
            connected_url: self.storybook_url.clone(),
            external_stories: self.external_stories.clone(),
            local_components: merged,
        }
    }

    pub fn to_snapshot(&self) -> WorkspaceSnapshot {
        let active = self.active_ds();
        let mut modes = builtin_theme_modes();
        for doc in &self.documents {
            for col in &doc.variable_collections {
                for m in &col.modes {
                    let norm = m.name.trim().to_lowercase().replace(' ', "-");
                    if !modes.iter().any(|x| {
                        x.mode_id == m.mode_id
                            || x.name.trim().to_lowercase().replace(' ', "-") == norm
                    }) {
                        modes.push(m.clone());
                    }
                }
            }
        }
        WorkspaceSnapshot {
            documents: self.documents.clone(),
            history: self.history.status_map(),
            component_sets: list_component_sets(&self.documents),
            available_modes: modes,
            target_repo_path: self
                .target_repo_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            active_design_system_id: active.id.clone(),
            design_systems: self.design_systems.profiles.clone(),
            detected_shadcn: self.detected_shadcn.clone(),
            code_connect: active.code_connect.clone(),
            storybook: self.merged_storybook_catalog(),
            acp_config: self.acp_config.clone(),
            devin_detected: self.devin_detected,
            devin_path: self.devin_path.clone(),
        }
    }

    /// Persist a lightweight JSON snapshot for the embedded MCP stdio server spawned by `devin acp`.
    pub fn write_mcp_snapshot_file(&self) -> AppResult<PathBuf> {
        let path = mcp_snapshot_path();
        persist_read_only_snapshot(self, &path)?;
        Ok(path)
    }
}

pub(crate) fn mcp_snapshot_path() -> PathBuf {
    static SNAPSHOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    SNAPSHOT
        .get_or_init(|| {
            std::env::temp_dir().join(format!(
                "figforge-mcp-{}-{}.json",
                std::process::id(),
                uuid::Uuid::new_v4()
            ))
        })
        .clone()
}

fn detect_devin_binary() -> (bool, Option<String>) {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join("devin"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        candidates.push(h.join(".local/bin/devin"));
        candidates.push(h.join(".devin/bin/devin"));
        candidates.push(PathBuf::from("/opt/homebrew/bin/devin"));
        candidates.push(PathBuf::from("/usr/local/bin/devin"));
    }

    for cand in candidates {
        if cand.is_file() {
            return (true, Some(cand.to_string_lossy().into_owned()));
        }
    }
    (false, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_repositories_isolates_profiles_mappings_and_storybook() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        Repository::load(first.path().into())
            .unwrap()
            .apply(&mut ws);
        ws.active_ds_mut().name = "First project".into();
        ws.active_ds_mut().code_connect.version = "first-only".into();
        ws.design_systems.save_to_path(first.path()).unwrap();
        ws.storybook_url = Some("http://localhost:6006".into());
        ws.storybook_mode = "hybrid".into();
        ws.external_stories = crate::storybook::parse_storybook_index_json(
            &serde_json::json!({"entries":{"first":{}}}),
            "http://localhost:6006",
        )
        .unwrap();

        Repository::load(second.path().into())
            .unwrap()
            .apply(&mut ws);
        assert_ne!(ws.active_ds().name, "First project");
        assert_ne!(ws.active_ds().code_connect.version, "first-only");
        assert!(ws.storybook_url.is_none() && ws.external_stories.is_empty());
        assert_eq!(ws.storybook_mode, "workbench");

        Repository::load(first.path().into())
            .unwrap()
            .apply(&mut ws);
        assert_eq!(ws.active_ds().name, "First project");
        assert_eq!(ws.active_ds().code_connect.version, "first-only");
    }
}
