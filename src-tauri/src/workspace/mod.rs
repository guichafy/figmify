//! Workspace state managing loaded `.fig` documents (DS + Screens + Clipboard),
//! target React/TypeScript repository path, Design System profiles, components
//! catalog, and ACP harness config.

pub(crate) mod baseline;
pub(crate) mod design_start;
pub(crate) mod iteration;
pub(crate) mod fig_preview;
pub(crate) mod library;
mod origin;
pub(crate) mod project;
pub(crate) mod repository_files;
pub(crate) mod sync;
#[cfg(all(test, feature = "integration-inputs"))]
mod template_audit;
pub(crate) mod template_studio;
pub(crate) mod web_app;

use crate::acp::config_store::{AdapterTrustStore, ConfigStore};
use crate::acp::protocol::{AcpHarnessConfig, AgentProvider};
use crate::acp::providers::{self, DetectedAgent};
use crate::code_connect::CodeConnectRegistry;
use crate::design_systems::registry::{detect_shadcn_components_json, DetectedShadcnConfig};
use crate::design_systems::{DesignSystemProfile, DesignSystemStore};
use crate::editor::components::{list_component_sets, ComponentSetInfo};
use crate::editor::history::{EditorHistoryStore, HistoryStatus};
use crate::editor::modes::builtin_theme_modes;
use crate::error::AppResult;
use crate::figma::parser::{ParsedFigDocument, RawFigArchive, VariableMode};
#[cfg(test)]
use crate::figma::parser::{parse_fig_bytes_with_archive, resolve_cross_file_references, DocumentRole};
use crate::figma::screens::tokens_in_use;
use crate::figma::tokens::{extract_design_tokens_with_config, DesignToken, TokenExportBundle, EXPORT_HEADER};
use crate::mcp_server::persist_read_only_snapshot;
use crate::storybook::{
    scan_repository_catalog, ComponentCatalog, ComponentLibraries, ScannedComponent,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceVariableCollection {
    pub doc_id: String,
    pub doc_name: String,
    pub id: String,
    pub name: String,
    pub default_mode_id: String,
    pub modes: Vec<VariableMode>,
    pub variable_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub documents: Vec<ParsedFigDocument>,
    pub history: HashMap<String, HistoryStatus>,
    pub component_sets: Vec<ComponentSetInfo>,
    pub available_modes: Vec<VariableMode>,
    #[serde(default)]
    pub variable_collections: Vec<WorkspaceVariableCollection>,
    pub target_repo_path: Option<String>,
    #[serde(default)]
    pub is_figmify_app: bool,
    pub active_design_system_id: String,
    pub design_systems: Vec<DesignSystemProfile>,
    pub detected_shadcn: Option<DetectedShadcnConfig>,
    pub code_connect: CodeConnectRegistry,
    pub component_catalog: ComponentCatalog,
    pub acp_config: AcpHarnessConfig,
    pub detected_agents: Vec<DetectedAgent>,
}

pub struct WorkspaceState {
    pub(crate) mcp: crate::mcp_server::activity::Session,
    /// True for the desktop fallback copy. Edits require the authenticated live bridge.
    pub(crate) mcp_read_only: bool,
    /// Where the desktop left the images of the read-only copy. Only the MCP process has it.
    pub(crate) image_files: Option<PathBuf>,
    pub documents: Vec<ParsedFigDocument>,
    /// Preserved original `.fig` Kiwi archives kept purely in Rust memory for lossless round-trip saves.
    pub raw_archives: HashMap<String, RawFigArchive>,
    /// Open documents survive repository switches. Pending snapshots stay in their own projects.
    pub(crate) pending_baseline_roots: HashMap<String, std::collections::BTreeSet<PathBuf>>,
    /// Per-document Undo/Redo stack + dirty tracking + AI batch highlights.
    pub history: EditorHistoryStore,
    pub target_repo_path: Option<PathBuf>,
    pub design_systems: DesignSystemStore,
    /// Theme reference edits live in this workspace until their profile has been saved.
    pub(crate) pending_theme_references: crate::design_systems::shadcn_theme::PendingThemeReferences,
    pub(crate) session_themes: crate::design_systems::shadcn_theme::saved::SessionThemes,
    pub detected_shadcn: Option<DetectedShadcnConfig>,
    pub repo_scanned_components: Vec<ScannedComponent>,
    pub component_libraries: ComponentLibraries,
    pub acp_config: AcpHarnessConfig,
    pub detected_agents: Vec<DetectedAgent>,
    /// Fonts of the open files that the interface did not find on this computer.
    pub missing_fonts: std::collections::BTreeSet<String>,
    sent: parking_lot::Mutex<sync::Sent>,
}

/// Read everything before disconnecting the agent or changing the workspace.
/// A repository without a saved profile must never inherit another project's edits.
pub(crate) struct Repository {
    path: PathBuf,
    catalog: ComponentCatalog,
    shadcn: Option<DetectedShadcnConfig>,
    profiles: Option<DesignSystemStore>,
    mappings: Option<CodeConnectRegistry>,
}

impl Repository {
    pub fn load(path: PathBuf) -> AppResult<Self> {
        let profiles = DesignSystemStore::load_from_path(&path)?;
        // The legacy export has no profile ID. Even a stale or invalid export
        // must not override or prevent opening a project's scoped mappings.
        let mappings = if profiles.is_none() {
            CodeConnectRegistry::load_from_repo(&path)?.and_then(|mut registry| {
                let before = registry.entries.len();
                registry.entries.retain(|e| {
                    e.import_path != "@banco-laranja/ui"
                        && !e.import_path.starts_with("@banco-laranja/ui/")
                });
                (before == 0 || !registry.entries.is_empty()).then_some(registry)
            })
        } else {
            None
        };
        Ok(Self {
            catalog: scan_repository_catalog(&path)?,
            shadcn: detect_shadcn_components_json(&path),
            profiles,
            mappings,
            path,
        })
    }

    pub fn apply(self, ws: &mut WorkspaceState) {
        if ws.target_repo_path.as_ref() != Some(&self.path) {
            ws.mcp = Default::default();
            if ws.target_repo_path.is_some() {
                ws.acp_config.reset_bypass();
            }
            let mut fresh = DesignSystemStore::with_builtin_presets();
            // Only infer a starting profile for a new repository. Saved links and tokens win.
            let base = self.shadcn.as_ref().and_then(|config| config.base.as_deref())
                .or_else(|| self.catalog.libraries.single_base());
            if base == Some("base") {
                fresh.set_active("shadcn-base-ui").expect("built-in profile");
            }
            ws.pending_theme_references.clear();
            ws.session_themes = Default::default();
            ws.design_systems = fresh;
        }
        ws.target_repo_path = Some(self.path);
        ws.detected_shadcn = self.shadcn;
        ws.set_repository_catalog(self.catalog);
        if let Some(store) = self.profiles {
            ws.pending_theme_references.clear();
            ws.design_systems = store;
        } else if let Some(mappings) = self.mappings {
            ws.active_ds_mut().code_connect = mappings;
        }
    }
}

impl WorkspaceState {
    /// A screen and its library, with the components of the library connected to code.
    #[cfg(test)]
    pub(crate) fn initialize_with_sample() -> Self {
        use crate::figma::sample::{generate_sample_design_system_fig, generate_sample_screen_fig};
        let mut ws = Self::sample_documents(
            ("AcmeDesignSystem.fig", generate_sample_design_system_fig()),
            ("CheckoutDashboard.fig", generate_sample_screen_fig()),
        );
        ws.active_ds_mut().code_connect = CodeConnectRegistry::sample_acme_registry();
        ws
    }

    /// Exercise the original multi-page archive without exposing its former
    /// profile or template as a product option.
    #[cfg(test)]
    pub(crate) fn legacy_fixture() -> Self {
        use crate::figma::showcase::{generate_showcase_app_fig, generate_showcase_ds_fig};
        Self::sample_documents(
            ("Library.ds.fig", generate_showcase_ds_fig()),
            ("Screens.fig", generate_showcase_app_fig()),
        )
    }

    #[cfg(test)]
    fn sample_documents(
        library: (&str, AppResult<Vec<u8>>),
        screen: (&str, AppResult<Vec<u8>>),
    ) -> Self {
        let mut ws = Self::empty();
        for ((name, bytes), role) in [
            (library, DocumentRole::DesignSystem),
            (screen, DocumentRole::Screen),
        ] {
            if let Ok((doc, archive)) =
                bytes.and_then(|data| parse_fig_bytes_with_archive(&data, None, name.into(), role))
            {
                ws.raw_archives.insert(doc.id.clone(), archive);
                ws.documents.push(doc);
            }
        }
        resolve_cross_file_references(&mut ws.documents);
        ws
    }

    /// Deterministic startup state for tests and temporary workspaces without reading persisted ACP config.
    pub fn empty() -> Self {
        let trust_store = AdapterTrustStore::default_store().ok();
        Self::empty_with(None, trust_store.as_ref())
    }

    /// Desktop startup loads persisted non-sensitive ACP config and adapter trust state.
    pub fn for_desktop() -> Self {
        let config_store = ConfigStore::default_store().ok();
        let trust_store = AdapterTrustStore::default_store().ok();
        Self::empty_with(config_store.as_ref(), trust_store.as_ref())
    }

    pub(crate) fn empty_with(
        config_store: Option<&ConfigStore>,
        trust_store: Option<&AdapterTrustStore>,
    ) -> Self {
        let detected_agents = trust_store
            .map(providers::detect_agents)
            .unwrap_or_default();
        let acp_config = select_initial_acp_config(config_store, &detected_agents);

        Self {
            mcp: Default::default(),
            mcp_read_only: false,
            image_files: None,
            documents: Vec::new(),
            raw_archives: HashMap::new(),
            pending_baseline_roots: HashMap::new(),
            history: EditorHistoryStore::default(),
            target_repo_path: None,
            design_systems: DesignSystemStore::with_builtin_presets(),
            pending_theme_references: Default::default(),
            session_themes: Default::default(),
            detected_shadcn: None,
            repo_scanned_components: vec![],
            component_libraries: ComponentLibraries::default(),
            acp_config,
            detected_agents,
            missing_fonts: Default::default(),
            sent: Default::default(),
        }
    }

    pub(crate) fn mark_document_saved(&mut self, index: usize, path: String) -> Option<&'static str> {
        let doc = &mut self.documents[index];
        doc.file_path = Some(path.clone());
        self.history.get_or_create(&doc.id).mark_saved();
        // The .fig is already on disk. A failure in the separate baseline store is a warning.
        let roots = self.pending_baseline_roots.remove(&doc.id)?;
        let mut warning = None;
        for root in roots {
            if baseline::migrate(&root, self.target_repo_path.as_deref(), &doc.id, &path).is_err() {
                warning = Some("Não foi possível transferir todos os baselines. Confira os marcos do arquivo salvo.");
            }
        }
        warning
    }

    pub fn active_ds(&self) -> &DesignSystemProfile {
        self.design_systems.active()
    }

    fn extracted_tokens(&self) -> TokenExportBundle {
        let ds = self.active_ds();
        extract_design_tokens_with_config(
            &self.documents,
            &ds.reference_tokens,
            Some(&ds.token_config),
        )
    }

    /// The tokens and the ones among them that an export has by default.
    fn tokens_to_export(&self) -> (TokenExportBundle, Vec<DesignToken>) {
        let mut bundle = self.extracted_tokens();
        let exported =
            bundle.mark_in_use(&tokens_in_use(&self.documents), &self.active_ds().reference_tokens);
        (bundle, exported)
    }

    /// The tokens as they are exported to the repository. **Tokens** and MCP show the same.
    pub fn design_tokens(&self) -> TokenExportBundle {
        self.design_tokens_with(false)
    }

    /// `everything` also exports what no screen uses. The list of tokens is always complete.
    pub fn design_tokens_with(&self, everything: bool) -> TokenExportBundle {
        let (mut bundle, exported) = self.tokens_to_export();
        if !everything {
            bundle.export_only(&exported, Some(&self.active_ds().token_config));
        }
        if let Some(repo) = &self.target_repo_path {
            for css in [&mut bundle.css_variables, &mut bundle.tailwind_theme] {
                *css = web_app::complete_export(repo, css, &exported);
            }
        }
        bundle
    }

    /// `content` as it is written in the repository. An export of tokens is completed again, because
    /// the brand may have changed in the files since the interface received it.
    pub fn complete_export(&self, content: String) -> String {
        match &self.target_repo_path {
            // Any other file is not worth reading the tokens of every document.
            Some(repo) if content.starts_with(EXPORT_HEADER) => {
                web_app::complete_export(repo, &content, &self.tokens_to_export().1)
            }
            _ => content,
        }
    }

    pub fn active_ds_mut(&mut self) -> &mut DesignSystemProfile {
        self.design_systems.active_mut()
    }

    pub(crate) fn set_repository_catalog(&mut self, catalog: ComponentCatalog) {
        self.repo_scanned_components = catalog.local_components;
        self.component_libraries = catalog.libraries;
    }

    /// Prefer a scanned definition only when it is the same export of the same module.
    pub fn component_catalog(&self) -> ComponentCatalog {
        let mut merged: Vec<ScannedComponent> = self.repo_scanned_components.clone();
        for profile_comp in &self.active_ds().catalog_components {
            if !merged.iter().any(|c| {
                c.name == profile_comp.name
                    && c.import_path == profile_comp.import_path
                    && c.export_type == profile_comp.export_type
            }) {
                merged.push(profile_comp.clone());
            }
        }
        ComponentCatalog {
            local_components: merged,
            libraries: self.component_libraries.clone(),
        }
    }

    fn to_snapshot_of(&self, documents: Vec<ParsedFigDocument>) -> WorkspaceSnapshot {
        let active = self.active_ds();
        let mut modes = builtin_theme_modes();
        let mut variable_collections = Vec::new();
        for doc in &self.documents {
            for col in &doc.variable_collections {
                let variable_count = doc
                    .variables
                    .iter()
                    .filter(|v| {
                        (!v.collection_id.is_empty() && v.collection_id == col.id)
                            || v.collection_name.eq_ignore_ascii_case(&col.name)
                    })
                    .count();
                variable_collections.push(WorkspaceVariableCollection {
                    doc_id: doc.id.clone(),
                    doc_name: doc.name.clone(),
                    id: col.id.clone(),
                    name: col.name.clone(),
                    default_mode_id: col.default_mode_id.clone(),
                    modes: col.modes.clone(),
                    variable_count,
                });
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
            documents,
            history: self.history.status_map(),
            component_sets: list_component_sets(&self.documents),
            available_modes: modes,
            variable_collections,
            target_repo_path: self
                .target_repo_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            is_figmify_app: self
                .target_repo_path
                .as_deref()
                .is_some_and(web_app::is_figmify_app),
            active_design_system_id: active.id.clone(),
            design_systems: self.design_systems.profiles.clone(),
            detected_shadcn: self.detected_shadcn.clone(),
            code_connect: active.code_connect.clone(),
            component_catalog: self.component_catalog(),
            acp_config: self.acp_config.clone(),
            detected_agents: self.detected_agents.clone(),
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
                "figmify-mcp-{}-{}.json",
                std::process::id(),
                uuid::Uuid::new_v4()
            ))
        })
        .clone()
}

fn select_initial_acp_config(
    config_store: Option<&ConfigStore>,
    detected_agents: &[DetectedAgent],
) -> AcpHarnessConfig {
    if let Some(saved) = config_store.and_then(ConfigStore::load) {
        return saved;
    }
    // Never auto-select an npx fallback on startup; require an installed native adapter or fall back to the simulator.
    if let Some((provider, path)) = detected_agents.iter().find_map(|agent| {
        if agent.uses_npx_fallback {
            return None;
        }
        agent
            .adapter_path
            .as_deref()
            .map(|path| (agent.provider, path))
    }) {
        let args = if provider == AgentProvider::Devin {
            vec!["acp".into()]
        } else {
            Vec::new()
        };
        return AcpHarnessConfig {
            provider: Some(provider),
            binary: path.to_owned(),
            args,
            ..Default::default()
        };
    }
    AcpHarnessConfig {
        use_mock_agent: true,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_registry_takes_precedence_over_stale_or_invalid_legacy_exports() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        let mut profiles = DesignSystemStore::default();
        profiles.active_mut().code_connect.entries.clear();
        profiles.save_to_path(repo.path()).unwrap();
        let path = CodeConnectRegistry::sample_acme_registry()
            .save_to_repo(repo.path())
            .unwrap();
        Repository::load(repo.path().into()).unwrap().apply(&mut ws);
        assert!(ws.active_ds().code_connect.entries.is_empty());
        std::fs::write(&path, "not json").unwrap();
        Repository::load(repo.path().into()).unwrap().apply(&mut ws);
        assert!(ws.active_ds().code_connect.entries.is_empty());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "not json");
    }

    #[test]
    fn standalone_exports_still_load_without_reintroducing_the_retired_catalog() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        let original = ws.active_ds().code_connect.entries.len();
        let mut exported = CodeConnectRegistry::sample_acme_registry();
        exported.entries.truncate(1);
        exported.entries[0].import_path = "@banco-laranja/ui/Button".into();
        exported.save_to_repo(repo.path()).unwrap();
        Repository::load(repo.path().into()).unwrap().apply(&mut ws);
        assert_eq!(ws.active_ds().code_connect.entries.len(), original);
        let mut local = exported.entries[0].clone();
        local.id = "project-button".into();
        local.import_path = "@project/ui/Button".into();
        exported.entries.push(local);
        exported.save_to_repo(repo.path()).unwrap();
        Repository::load(repo.path().into()).unwrap().apply(&mut ws);
        let entries = &ws.active_ds().code_connect.entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "project-button");
        assert_eq!(
            CodeConnectRegistry::load_from_repo(repo.path())
                .unwrap()
                .unwrap()
                .entries
                .len(),
            2
        );
    }

    #[test]
    fn merged_catalog_prefers_the_repository_only_for_the_same_export() {
        let mut ws = WorkspaceState::empty();
        let mut button = ws.active_ds().catalog_components[0].clone();
        let mut package = button.clone();
        package.id = "package".into();
        package.import_path = "@project/ui/Button".into();
        let mut default = button.clone();
        default.id = "default".into();
        default.export_type = "default".into();
        ws.active_ds_mut().catalog_components = vec![button.clone(), package, default];
        button.id = "local".into();
        ws.repo_scanned_components.push(button);
        let catalog = ws.component_catalog();
        let ids: Vec<_> = catalog
            .local_components
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(ids, ["local", "package", "default"]);
    }

    #[test]
    fn library_detection_separates_declared_packages_from_source_imports_and_saved_profiles() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        let read = |ws: &mut WorkspaceState| Repository::load(repo.path().into()).unwrap().apply(ws);
        std::fs::write(repo.path().join("package.json"), r#"{
            "dependencies":{"@base-ui/react":"1","radix-ui":"2"},
            "devDependencies":{"react-aria-components":"3"},
            "scripts":{"test":"echo ignored"}
        }"#).unwrap();
        std::fs::write(repo.path().join("Menu.tsx"), r#"
            // import { Btn } from 'radix-ui'
            const example = "from 'react-aria'";
            import {
                Menu as Root
            } from "@base-ui/react/menu";
            export const Menu = () => <Root />;
        "#).unwrap();
        std::fs::write(repo.path().join("Ignored.test.tsx"), "import 'react-aria';").unwrap();
        read(&mut ws);
        assert_eq!(ws.active_ds().id, "shadcn-base-ui");
        assert_eq!(ws.component_libraries.declared, ["radix", "base", "aria"]);
        assert_eq!(ws.component_libraries.single_base(), Some("base"));
        assert_eq!(ws.component_libraries.by_file["Menu.tsx"], ["base"]);
        ws.design_systems.save_to_path(repo.path()).unwrap();
        std::fs::write(repo.path().join("Button.jsx"), "export { Slot } from '@radix-ui/react-slot';").unwrap();
        std::fs::write(repo.path().join("components.json"), r#"{"aliases":{},"style":"radix-nova"}"#).unwrap();
        read(&mut ws);
        assert_eq!(ws.component_libraries.single_base(), None);
        assert_eq!(ws.to_snapshot().component_catalog.libraries.by_file["Button.jsx"], ["radix"]);
        assert_eq!(ws.active_ds().id, "shadcn-base-ui");
        let empty = tempfile::tempdir().unwrap();
        Repository::load(empty.path().into()).unwrap().apply(&mut ws);
        assert!(ws.component_libraries.by_file.is_empty());
        assert!(ws.component_libraries.declared.is_empty());
        assert_eq!(ws.active_ds().id, "shadcn-ui");
    }

    #[test]
    fn library_detection_respects_config_and_ignores_unrelated_packages() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        std::fs::write(repo.path().join("components.json"), r#"{"aliases":{},"style":"base-vega"}"#).unwrap();
        std::fs::write(repo.path().join("package.json"),
            r#"{"dependencies":{"radix-ui":"2","fake-react-aria":"3","radix-ui-other":"4"}}"#).unwrap();
        Repository::load(repo.path().into()).unwrap().apply(&mut ws);
        assert_eq!(ws.active_ds().id, "shadcn-base-ui");
        assert_eq!(ws.component_libraries.declared, ["radix"]);
    }

    #[test]
    fn switching_repositories_isolates_profiles_mappings() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        Repository::load(first.path().into())
            .unwrap()
            .apply(&mut ws);
        ws.active_ds_mut().name = "First project".into();
        ws.active_ds_mut().code_connect.version = "first-only".into();
        ws.design_systems.save_to_path(first.path()).unwrap();

        Repository::load(second.path().into())
            .unwrap()
            .apply(&mut ws);
        assert_ne!(ws.active_ds().name, "First project");
        assert_ne!(ws.active_ds().code_connect.version, "first-only");

        Repository::load(first.path().into())
            .unwrap()
            .apply(&mut ws);
        assert_eq!(ws.active_ds().name, "First project");
        assert_eq!(ws.active_ds().code_connect.version, "first-only");
    }

    #[test]
    fn empty_with_loads_saved_config_downgrading_bypass_and_dropping_env() {
        use crate::acp::protocol::{AgentProvider, PermissionMode};

        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("acp-config-v1.json");
        std::fs::write(
            &config_path,
            r#"{"provider":"claude_code","binary":"","args":[],"permissionMode":"bypass","model":"sonnet","env":{"ANTHROPIC_API_KEY":"SECRET"},"approveNpxFallback":true}"#,
        )
        .unwrap();
        let config_store = ConfigStore::with_path(config_path);
        let trust_store = AdapterTrustStore::with_path(dir.path().join("trust.json"));

        let ws = WorkspaceState::empty_with(Some(&config_store), Some(&trust_store));
        assert_eq!(ws.acp_config.provider, Some(AgentProvider::ClaudeCode));
        assert_eq!(ws.acp_config.permission_mode, Some(PermissionMode::Manual));
        assert_eq!(ws.acp_config.model.as_deref(), Some("sonnet"));
        assert!(ws.acp_config.env.is_empty());
        assert!(!ws.acp_config.approve_npx_fallback);
    }

    #[test]
    fn empty_with_without_saved_config_prefers_native_or_simulator_without_npx() {
        use crate::acp::protocol::AgentProvider;

        let dir = tempfile::tempdir().unwrap();
        let trust_store = AdapterTrustStore::with_path(dir.path().join("trust.json"));
        let ws = WorkspaceState::empty_with(None, Some(&trust_store));
        let expected_native = ws
            .detected_agents
            .iter()
            .find(|agent| agent.adapter_path.is_some() && !agent.uses_npx_fallback);
        if let Some(native) = expected_native {
            assert!(!ws.acp_config.use_mock_agent);
            assert_eq!(ws.acp_config.effective_provider(), native.provider);
            assert_eq!(
                ws.acp_config.binary,
                native.adapter_path.as_deref().unwrap()
            );
        } else {
            assert!(ws.acp_config.use_mock_agent);
        }

        let detected = |provider, adapter_path: Option<&str>, uses_npx_fallback, npx_trusted| {
            DetectedAgent {
                provider,
                ready: adapter_path.is_some() || uses_npx_fallback,
                adapter_path: adapter_path.map(str::to_owned),
                cli_path: None,
                uses_npx_fallback,
                npx_package: uses_npx_fallback.then(|| "pkg".into()),
                npx_trusted,
            }
        };

        let all_native = vec![
            detected(AgentProvider::Devin, Some("/bin/devin"), false, false),
            detected(AgentProvider::ClaudeCode, Some("/bin/claude-agent-acp"), false, false),
            detected(AgentProvider::Codex, Some("/bin/codex-acp"), false, false),
        ];
        let cfg = select_initial_acp_config(None, &all_native);
        assert!(!cfg.use_mock_agent);
        assert_eq!(cfg.provider, Some(AgentProvider::Devin));
        assert_eq!(cfg.binary, "/bin/devin");
        assert_eq!(cfg.args, vec!["acp"]);

        let claude_native = vec![
            detected(AgentProvider::Devin, None, false, false),
            detected(AgentProvider::ClaudeCode, Some("/bin/claude-agent-acp"), false, false),
            detected(AgentProvider::Codex, None, true, true),
        ];
        let cfg = select_initial_acp_config(None, &claude_native);
        assert!(!cfg.use_mock_agent);
        assert_eq!(cfg.provider, Some(AgentProvider::ClaudeCode));
        assert_eq!(cfg.binary, "/bin/claude-agent-acp");
        assert!(cfg.args.is_empty());

        let codex_native = vec![
            detected(AgentProvider::Devin, None, false, false),
            detected(AgentProvider::ClaudeCode, None, true, true),
            detected(AgentProvider::Codex, Some("/bin/codex-acp"), false, false),
        ];
        let cfg = select_initial_acp_config(None, &codex_native);
        assert!(!cfg.use_mock_agent);
        assert_eq!(cfg.provider, Some(AgentProvider::Codex));
        assert_eq!(cfg.binary, "/bin/codex-acp");
        assert!(cfg.args.is_empty());

        let npx_only = vec![
            detected(AgentProvider::Devin, None, false, false),
            detected(AgentProvider::ClaudeCode, None, true, true),
            detected(AgentProvider::Codex, None, true, true),
        ];
        let cfg = select_initial_acp_config(None, &npx_only);
        assert!(cfg.use_mock_agent);

        assert!(select_initial_acp_config(None, &[]).use_mock_agent);
    }
}
