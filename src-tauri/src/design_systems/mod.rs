//! Multi-Design-System Profile engine with clean 3-Layer Modeling:
//!
//! 1. **Design System (Brand / Visual Layer):** `name`, `brand_color`, tokens, component catalog,
//!    Code Connect mappings, and brand accuracy rules for built-in and local profiles.
//! 2. **Architecture / Spec (`spec`):** how components are distributed & structured
//!    (`shadcn-registry`, `npm-package`, `local-custom`) + `registry_url`, `package_scope`, `utils_import`.
//! 3. **Headless Primitives Engine (`primitives`):** behavioral/a11y composition API
//!    (`radix-ui` -> `asChild`, `base-ui` -> `render` prop, `react-aria` -> `onPress`, `native` -> HTML5).

pub(crate) mod guide;
mod npx;
pub(crate) mod own_registry;
pub mod registry;
pub mod shadcn;
pub mod shadcn_cli;
pub mod shadcn_theme;
pub mod token_agent;
pub mod toolkit;
mod token_join;
pub mod tokens_scanner;

use crate::code_connect::{CodeConnectEntry, CodeConnectRegistry, PropMapping};
use crate::error::{AppError, AppResult};
use crate::figma::tokens::DesignToken;
use crate::storybook::{ComponentPropSpec, ScannedComponent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn default_spec() -> String {
    "local-custom".into()
}

fn default_primitives() -> String {
    "radix-ui".into()
}

fn default_token_format() -> String {
    "css-vars".into()
}

fn default_mode_strategy() -> String {
    "none".into()
}

fn default_mapping_source() -> String {
    "manual".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenMappingEntry {
    pub id: String,
    pub figma_token_name: String,
    #[serde(default)]
    pub figma_collection: Option<String>,
    pub token_type: String,
    pub code_token: String,
    #[serde(default)]
    pub usage_hint: Option<String>,
    #[serde(default)]
    pub mode_values: BTreeMap<String, String>,
    #[serde(default = "default_mapping_source")]
    pub source: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystemTokenConfig {
    /// "tailwind-v4" | "shadcn-css-vars" | "css-vars" | "dtcg-json" | "custom"
    #[serde(default = "default_token_format")]
    pub format: String,
    #[serde(default)]
    pub target_files: Vec<String>,
    #[serde(default)]
    pub css_prefix: Option<String>,
    /// "class-dark" | "data-theme" | "media" | "none"
    #[serde(default = "default_mode_strategy")]
    pub mode_strategy: String,
    #[serde(default)]
    pub mappings: Vec<TokenMappingEntry>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Default for DesignSystemTokenConfig {
    fn default() -> Self {
        Self {
            format: default_token_format(),
            target_files: Vec::new(),
            css_prefix: None,
            mode_strategy: default_mode_strategy(),
            mappings: Vec::new(),
            notes: None,
        }
    }
}

impl DesignSystemTokenConfig {
    pub fn default_for_stack(spec: &str, styling: &str) -> Self {
        match (spec, styling) {
            ("shadcn-registry", _) => Self {
                format: "shadcn-css-vars".into(),
                target_files: Vec::new(),
                css_prefix: None,
                mode_strategy: "class-dark".into(),
                mappings: Vec::new(),
                notes: None,
            },
            (_, "tailwind") => Self {
                format: "tailwind-v4".into(),
                target_files: Vec::new(),
                css_prefix: Some("--color-".into()),
                mode_strategy: "class-dark".into(),
                mappings: Vec::new(),
                notes: None,
            },
            _ => Self::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDsTokenConfigInput {
    pub token_config: DesignSystemTokenConfig,
    #[serde(default)]
    pub reference_tokens: Option<Vec<DesignToken>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystemProfile {
    pub id: String,
    /// Layer 1 — Design System / Visual Brand identity
    pub name: String,
    pub description: String,
    pub brand_color: String,
    /// Layer 2 — Architecture / Distribution Spec: "shadcn-registry" | "npm-package" | "local-custom"
    #[serde(default = "default_spec")]
    pub spec: String,
    /// Optional shadcn `registry.json` URL or local path when `spec == "shadcn-registry"`
    #[serde(default)]
    pub registry_url: Option<String>,
    /// Default import prefix (e.g. "@/components/ui" or "@studio/ui")
    pub package_scope: String,
    /// Optional class-merging utility import (e.g. "@/lib/utils" for `cn()` in shadcn spec)
    #[serde(default)]
    pub utils_import: Option<String>,
    /// Layer 3 — Headless Primitives Engine: "radix-ui" | "base-ui" | "react-aria" | "native"
    #[serde(default = "default_primitives")]
    pub primitives: String,
    pub framework: String,
    /// "tailwind" | "css_modules" | "styled_components" | "tokens_css"
    pub styling: String,
    /// Accuracy instructions injected into Devin ACP prompts & MCP context
    pub prompt_guidelines: String,
    pub is_builtin: bool,
    pub code_connect: CodeConnectRegistry,
    pub reference_tokens: Vec<DesignToken>,
    #[serde(default)]
    pub token_config: DesignSystemTokenConfig,
    pub catalog_components: Vec<ScannedComponent>,
    /// Skills and MCP servers for the Code agent. `None` follows the architecture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_toolkit: Option<toolkit::ToolkitChoice>,
}

impl DesignSystemProfile {
    pub(crate) fn is_retired_preset(&self) -> bool {
        self.is_builtin
            && matches!(self.id.as_str(), "banco-laranja" | "acme-ds" | "material-design-3" | "cupertino-ui")
    }

    /// Generate precise technical API rules derived automatically from Layer 2 (`spec`)
    /// and Layer 3 (`primitives`) so Devin CLI never confuses Radix `asChild` vs Base UI `render`.
    pub fn build_acp_context_block(&self) -> String {
        let spec_note = match self.spec.as_str() {
            "shadcn-registry" => format!(
                "Open-code shadcn Registry (`components.json`, local UI primitives under `{}`{})",
                self.package_scope,
                self.utils_import
                    .as_deref()
                    .map(|u| format!(", class helper `cn()` from `{}`", u))
                    .unwrap_or_default()
            ),
            "proprietary-ds" => format!(
                "100% independent proprietary Design System (`{}`) — DO NOT introduce shadcn, Tailwind, Radix, or third-party UI kits unless explicitly listed in Code Connect.",
                self.package_scope
            ),
            "npm-package" => format!(
                "Published NPM package (`{}` — import directly from package entrypoints, never fork internal files)",
                self.package_scope
            ),
            _ => format!(
                "Local workspace component library (`{}`)",
                self.package_scope
            ),
        };

        let primitives_note = match self.primitives.as_str() {
            "proprietary" => "Proprietary Design System primitives: follow strictly the component props documented in Code Connect and the component catalog; do NOT assume Radix `asChild` or Base UI `render`.",
            "base-ui" => "Base UI (`@base-ui/react`): use the `render` prop for polymorphic composition (DO NOT use Radix `asChild`), and style states with `data-open`, `data-checked`, `data-disabled`.",
            "radix-ui" => "Radix UI: use `asChild` for polymorphic composition and `data-[state=...]` attributes for state styling.",
            "react-aria" => "React Aria Components: prefer `onPress` over `onClick`, render props for state, and `data-hovered`/`data-pressed`/`data-focus-visible` selectors.",
            _ => "Native semantic HTML5 / Web Components primitives (`<button>`, `<dialog>`, `<details>`, `popover`) with standard accessibility attributes.",
        };

        let registry_note = if self.spec == "shadcn-registry" {
            " This is the default library. Registry components may use other libraries. Check each local component's imports and props before composing it."
        } else {
            ""
        };

        let token_files = if self.token_config.target_files.is_empty() {
            "not configured yet".to_string()
        } else {
            self.token_config
                .target_files
                .iter()
                .map(|f| format!("`{f}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let token_prefix = self
            .token_config
            .css_prefix
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|p| format!(" · prefix `{p}`"))
            .unwrap_or_default();
        let token_notes = self
            .token_config
            .notes
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|n| format!("\n- **Token Notes:** {n}"))
            .unwrap_or_default();
        let token_block = format!(
            "\n\n#### Token Configuration\n\
- **Format:** `{format}`{prefix} · **Modes:** `{modes}`\n\
- **Target Files:** {files}\n\
- **Configured Mappings:** {count} Figma → DS token binding(s){notes}",
            format = self.token_config.format,
            prefix = token_prefix,
            modes = self.token_config.mode_strategy,
            files = token_files,
            count = self.token_config.mappings.len(),
            notes = token_notes,
        );

        format!(
            "### Active Design System Profile (3-Layer Specification)\n\
- **Layer 1 — Design System / Brand:** `{name}` (accent `{brand}`)\n\
- **Layer 2 — Architecture / Spec:** `{spec}` — {spec_note}\n\
- **Layer 3 — Headless Primitives:** `{primitives}` — {primitives_note}{registry_note}\n\
- **Target Stack:** React 19 + TypeScript (`{styling}`)\n\n\
#### Brand & Accuracy Guidelines\n\
{guidelines}{token_block}",
            name = self.name,
            brand = self.brand_color,
            spec = self.spec,
            spec_note = spec_note,
            primitives = self.primitives,
            primitives_note = primitives_note,
            styling = self.styling,
            guidelines = self.prompt_guidelines,
            token_block = token_block,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDesignSystemInput {
    pub name: String,
    pub description: String,
    pub brand_color: String,
    #[serde(default = "default_spec")]
    pub spec: String,
    pub registry_url: Option<String>,
    pub package_scope: String,
    pub utils_import: Option<String>,
    #[serde(default = "default_primitives")]
    pub primitives: String,
    pub styling: String,
    pub prompt_guidelines: String,
    pub clone_from_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDesignSystemInput {
    pub id: String,
    pub name: String,
    pub description: String,
    pub brand_color: String,
    #[serde(default = "default_spec")]
    pub spec: String,
    pub registry_url: Option<String>,
    pub package_scope: String,
    pub utils_import: Option<String>,
    #[serde(default = "default_primitives")]
    pub primitives: String,
    pub styling: String,
    pub prompt_guidelines: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystemStore {
    pub active_id: String,
    pub profiles: Vec<DesignSystemProfile>,
}

impl Default for DesignSystemStore {
    fn default() -> Self {
        Self::with_builtin_presets()
    }
}

fn same_export(a: &ScannedComponent, b: &ScannedComponent) -> bool {
    a.name == b.name && a.import_path == b.import_path && a.export_type == b.export_type
}

pub(crate) const PROFILES_FILE: &str = ".figmify/design-systems.json";

fn profiles_path(dir: &Path) -> AppResult<PathBuf> {
    crate::acp::files::scoped_entry(dir, PROFILES_FILE)
        .map_err(AppError::InvalidInput)
}

impl DesignSystemStore {
    pub fn with_builtin_presets() -> Self {
        Self {
            active_id: "shadcn-ui".into(),
            profiles: vec![preset_shadcn_ui(), preset_shadcn_base_ui()],
        }
    }

    pub fn active(&self) -> &DesignSystemProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut DesignSystemProfile {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == self.active_id)
            .unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn set_active(&mut self, id: &str) -> AppResult<&DesignSystemProfile> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Err(AppError::NotFound(format!(
                "Design System profile '{}' not found",
                id
            )));
        }
        self.active_id = id.to_string();
        Ok(self.active())
    }

    pub fn create_profile(
        &mut self,
        input: CreateDesignSystemInput,
    ) -> AppResult<DesignSystemProfile> {
        if input.name.trim().is_empty() {
            return Err(AppError::InvalidInput(
                "Nome do Design System não pode ficar vazio".into(),
            ));
        }

        let slug: String = input
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let slug = slug
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let id = format!(
            "{}-{}",
            if slug.is_empty() { "ds" } else { &slug },
            &Uuid::new_v4().to_string()[..6]
        );

        let (mut code_connect, reference_tokens, token_config, catalog_components, agent_toolkit) =
            if let Some(clone_id) = &input.clone_from_id {
                let src = self
                    .profiles
                    .iter()
                    .find(|p| &p.id == clone_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Design System '{clone_id}' not found"))
                    })?;
                let mut cc = src.code_connect.clone();
                let mut components = src.catalog_components.clone();
                let old_scope = src.package_scope.trim_end_matches('/');
                let new_scope = input.package_scope.trim().trim_end_matches('/');
                let rebase = |path: &mut String| {
                    if !old_scope.is_empty() && !new_scope.is_empty() && old_scope != new_scope {
                        if let Some(suffix) = path
                            .strip_prefix(old_scope)
                            .filter(|s| s.is_empty() || s.starts_with('/'))
                        {
                            *path = format!("{new_scope}{suffix}");
                        }
                    }
                };
                for entry in &mut cc.entries {
                    rebase(&mut entry.import_path);
                }
                for (index, comp) in components.iter_mut().enumerate() {
                    comp.id = format!("{id}-component-{index}");
                    rebase(&mut comp.import_path);
                }
                (
                    cc,
                    src.reference_tokens.clone(),
                    src.token_config.clone(),
                    components,
                    src.agent_toolkit.clone(),
                )
            } else {
                // A package name alone does not imply a Button export or its props.
                (
                    CodeConnectRegistry::default(),
                    vec![DesignToken::profile_token(
                        format!("{}-brand-primary", id),
                        "color/brand/primary",
                        "--color-brand-primary",
                        input.name.clone(),
                        "color",
                        input.brand_color.clone(),
                        format!("Profile: {}", input.name),
                    )],
                    DesignSystemTokenConfig::default_for_stack(&input.spec, &input.styling),
                    vec![],
                    None,
                )
            };

        code_connect.styling = input.styling.clone();
        let profile = DesignSystemProfile {
            id: id.clone(),
            name: input.name.trim().to_string(),
            description: input.description.trim().to_string(),
            brand_color: input.brand_color,
            spec: input.spec,
            registry_url: registry::profile_index(input.registry_url)?,
            package_scope: input.package_scope.trim().to_string(),
            utils_import: input.utils_import.filter(|s| !s.trim().is_empty()),
            primitives: input.primitives,
            framework: "react".into(),
            styling: input.styling,
            prompt_guidelines: input.prompt_guidelines,
            is_builtin: false,
            code_connect,
            reference_tokens,
            token_config,
            catalog_components,
            agent_toolkit,
        };

        self.profiles.push(profile.clone());
        self.active_id = id;
        Ok(profile)
    }

    pub fn update_profile(
        &mut self,
        input: UpdateDesignSystemInput,
    ) -> AppResult<DesignSystemProfile> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == input.id)
            .ok_or_else(|| AppError::NotFound(format!("Design System '{}' not found", input.id)))?;

        profile.registry_url = registry::profile_index(input.registry_url)?;
        profile.name = input.name.trim().to_string();
        profile.description = input.description.trim().to_string();
        profile.brand_color = input.brand_color;
        profile.spec = input.spec;
        profile.package_scope = input.package_scope.trim().to_string();
        profile.utils_import = input.utils_import.filter(|s| !s.trim().is_empty());
        profile.primitives = input.primitives;
        profile.styling = input.styling.clone();
        profile.code_connect.styling = input.styling;
        profile.prompt_guidelines = input.prompt_guidelines;
        Ok(profile.clone())
    }

    pub fn delete_profile(&mut self, id: &str) -> AppResult<()> {
        let target = self
            .profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(format!("Design System '{}' not found", id)))?;
        if target.is_builtin {
            return Err(AppError::InvalidInput(
                "Perfis embutidos não podem ser removidos (você pode editá-los ou clonar um novo).".into(),
            ));
        }
        self.profiles.retain(|p| p.id != id);
        if self.active_id == id {
            self.active_id = self
                .profiles
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_else(|| "shadcn-ui".into());
        }
        Ok(())
    }

    pub fn add_component_to_active(
        &mut self,
        mut comp: ScannedComponent,
    ) -> AppResult<DesignSystemProfile> {
        let active = self.active_mut();
        if let Some(existing) = active
            .catalog_components
            .iter_mut()
            .find(|c| (!comp.id.is_empty() && c.id == comp.id) || same_export(c, &comp))
        {
            comp.id = existing.id.clone();
            *existing = comp;
        } else {
            active.catalog_components.push(comp);
        }
        Ok(active.clone())
    }

    pub fn update_active_token_config(
        &mut self,
        mut input: UpdateDsTokenConfigInput,
        repo_dir: Option<&Path>,
    ) -> AppResult<DesignSystemProfile> {
        let mut clean_files = Vec::new();
        for raw in input.token_config.target_files {
            let trimmed = raw.trim().replace('\\', "/");
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('/')
                || trimmed.contains("..")
                || trimmed.chars().nth(1) == Some(':')
            {
                return Err(AppError::InvalidInput(format!(
                    "Caminho de arquivo de tokens inválido: '{trimmed}'. Use caminho relativo ao repositório."
                )));
            }
            if let Some(dir) = repo_dir {
                crate::acp::files::scoped_entry(dir, &trimmed).map_err(AppError::InvalidInput)?;
            }
            if !clean_files.contains(&trimmed) {
                clean_files.push(trimmed);
            }
        }
        input.token_config.target_files = clean_files;
        input.token_config.css_prefix = input
            .token_config
            .css_prefix
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        input.token_config.notes = input
            .token_config
            .notes
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut deduped_mappings = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for mut m in input.token_config.mappings {
            m.figma_token_name = m.figma_token_name.trim().to_string();
            m.code_token = m.code_token.trim().to_string();
            if m.figma_token_name.is_empty() || m.code_token.is_empty() {
                continue;
            }
            if !seen.insert(m.figma_token_name.to_lowercase()) {
                continue;
            }
            if m.id.trim().is_empty() {
                m.id = format!("tok-{}", &Uuid::new_v4().to_string()[..8]);
            }
            m.usage_hint = m
                .usage_hint
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            m.notes = m
                .notes
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            deduped_mappings.push(m);
        }
        input.token_config.mappings = deduped_mappings;

        let active = self.active_mut();
        active.token_config = input.token_config;
        if let Some(ref_tokens) = input.reference_tokens {
            active.reference_tokens = ref_tokens;
        }
        Ok(active.clone())
    }

    pub fn sync_reference_tokens_into_active(&mut self, incoming: Vec<DesignToken>) -> usize {
        let active = self.active_mut();
        let mut count = 0usize;
        for mut tok in incoming {
            tok.source_kind = "profile".into();
            if let Some(existing) = active
                .reference_tokens
                .iter_mut()
                .find(|t| t.css_var == tok.css_var || t.name.eq_ignore_ascii_case(&tok.name))
            {
                tok.id = existing.id.clone();
                *existing = tok;
            } else {
                active.reference_tokens.push(tok);
            }
            count += 1;
        }
        count
    }

    pub fn merge_registry_components_into_active(
        &mut self,
        components: Vec<ScannedComponent>,
        registry_url: Option<String>,
    ) -> usize {
        let active = self.active_mut();
        let mut added = 0usize;
        if let Some(url) = registry_url.filter(|u| !u.trim().is_empty()) {
            active.registry_url = Some(url);
        }
        // Registry items can use a different library from the project's primary one.
        for mut comp in components {
            if !active
                .catalog_components
                .iter()
                .any(|c| same_export(c, &comp))
            {
                if active.catalog_components.iter().any(|c| c.id == comp.id) {
                    comp.id = Uuid::new_v4().to_string();
                }
                active.catalog_components.push(comp);
                added += 1;
            }
        }
        added
    }

    pub fn save_to_path(&self, dir: &Path) -> AppResult<PathBuf> {
        let path = profiles_path(dir)?;
        let target_dir = path.parent().expect("scoped .figmify path");
        std::fs::create_dir_all(target_dir)?;
        let mut next = tempfile::NamedTempFile::new_in(target_dir)?;
        next.write_all(&serde_json::to_vec_pretty(self)?)?;
        if path.try_exists()? {
            Self::backup_retired_profiles(dir, &std::fs::read(&path)?)?;
        }
        next.persist(&path).map_err(|e| e.error)?;
        Ok(path)
    }

    pub(super) fn needs_retired_backup(&self) -> bool {
        self.profiles.iter().any(DesignSystemProfile::is_retired_preset)
    }

    // Built-in profiles could be edited. Preserve the exact prior file on the
    // first save that drops them, including when applying a worktree.
    pub(crate) fn backup_retired_profiles(dir: &Path, raw: &[u8]) -> AppResult<()> {
        let previous: Self = serde_json::from_slice(raw)?;
        if previous.needs_retired_backup() {
            let path = profiles_path(dir)?;
            let mut backup = tempfile::Builder::new()
                .prefix("design-systems-backup-")
                .suffix(".json")
                .tempfile_in(path.parent().expect("scoped .figmify path"))?;
            backup.write_all(raw)?;
            backup.keep().map_err(|e| e.error)?;
        }
        Ok(())
    }

    pub fn load_from_path(dir: &Path) -> AppResult<Option<Self>> {
        let path = profiles_path(dir)?;
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&path)?;
        let mut loaded: Self = serde_json::from_str(&raw)?;
        for profile in &mut loaded.profiles {
            // Keep saved IDs and all user edits, including custom names.
            if profile.is_builtin
                && matches!(
                    (profile.id.as_str(), profile.name.as_str()),
                    ("shadcn-ui", "shadcn/ui (Default)") | ("shadcn-base-ui", "shadcn/ui · Base UI")
                )
            {
                profile.name = "shadcn/ui".into();
            }
            if profile.registry_url.as_deref() == Some("https://ui.shadcn.com/r/registry.json") {
                profile.registry_url = Some(registry::DEFAULT_INDEX.into());
            }
        }
        loaded.profiles.retain(|p| !p.is_retired_preset());
        let defaults = Self::with_builtin_presets();
        for builtin in &defaults.profiles {
            if let Some(existing) = loaded.profiles.iter_mut().find(|p| p.id == builtin.id) {
                add_disabled_links(existing, builtin);
            }
        }
        for builtin in defaults.profiles {
            if let Some(existing) = loaded.profiles.iter_mut().find(|p| p.id == builtin.id) {
                // Upgrade untouched legacy 5-component shadcn-ui profiles to the full 20-component kit.
                if existing.is_builtin
                    && existing.id == "shadcn-ui"
                    && existing.catalog_components.len() <= 5
                    && existing
                        .catalog_components
                        .iter()
                        .all(|c| c.id.starts_with("shadcn-comp-"))
                {
                    existing.catalog_components = builtin.catalog_components;
                    if existing
                        .code_connect
                        .entries
                        .iter()
                        .all(|e| e.id.starts_with("shadcn-"))
                    {
                        existing.code_connect = builtin.code_connect;
                    }
                    if existing.reference_tokens.len() <= 6
                        && existing
                            .reference_tokens
                            .iter()
                            .all(|t| t.source_doc == "Preset: shadcn/ui")
                    {
                        existing.reference_tokens = builtin.reference_tokens;
                    }
                }
            } else {
                loaded.profiles.push(builtin);
            }
        }
        if !loaded.profiles.iter().any(|p| p.id == loaded.active_id) {
            loaded.active_id = defaults.active_id;
        }
        Ok(Some(loaded))
    }
}

/// Input and Textarea were first linked without `disabled`, so the library's disabled state reached
/// React as enabled. Links that the person changed are left alone.
fn add_disabled_links(profile: &mut DesignSystemProfile, builtin: &DesignSystemProfile) {
    for entry in &mut profile.code_connect.entries {
        if !["shadcn-input", "shadcn-textarea"].contains(&entry.id.as_str()) {
            continue;
        }
        let Some(current) = builtin.code_connect.entries.iter().find(|e| e.id == entry.id) else {
            continue;
        };
        let first: Vec<_> = current.prop_mappings.iter().filter(|m| m.code_prop != "disabled").collect();
        if serde_json::to_value(&entry.prop_mappings).ok() == serde_json::to_value(first).ok() {
            entry.prop_mappings = current.prop_mappings.clone();
        }
    }
}

/// `shadcn/ui` — Spec: `shadcn-registry` + Primitives: `radix-ui`
fn preset_shadcn_ui() -> DesignSystemProfile {
    let mapping = |figma_prop: &str,
                   code_prop: &str,
                   prop_type: &str,
                   fixed_value: Option<&str>,
                   default_value: Option<&str>| PropMapping {
        figma_prop: figma_prop.into(),
        code_prop: code_prop.into(),
        prop_type: prop_type.into(),
        fixed_value: fixed_value.map(str::to_owned),
        default_value: default_value.map(str::to_owned),
    };
    let entry = |id: &str,
                 key: &str,
                 pattern: &str,
                 comp: &str,
                 import_path: &str,
                 prop_mappings: Vec<PropMapping>,
                 slots: &[&str],
                 notes: &str| CodeConnectEntry {
        id: id.into(),
        figma_component_key: Some(key.into()),
        figma_name_pattern: pattern.into(),
        component_name: comp.into(),
        import_path: import_path.into(),
        export_type: "named".into(),
        storybook_id: None,
        prop_mappings,
        slots: slots.iter().map(|s| (*s).into()).collect(),
        notes: Some(notes.into()),
        source: "manual".into(),
    };

    let entries = vec![
        entry(
            "shadcn-button",
            "shadcn:button",
            "Button*",
            "Button",
            "@/components/ui/button",
            vec![
                mapping("variant", "variant", "enum", None, Some("default")),
                mapping("size", "size", "enum", None, Some("default")),
                mapping("disabled", "disabled", "boolean", None, Some("false")),
                mapping("label", "children", "string", None, Some("Continuar")),
            ],
            &[],
            "shadcn/ui Button with cva variants",
        ),
        entry(
            "shadcn-badge",
            "shadcn:badge",
            "Badge*",
            "Badge",
            "@/components/ui/badge",
            vec![
                mapping("variant", "variant", "enum", None, Some("secondary")),
                mapping("label", "children", "string", None, Some("Ativo")),
            ],
            &[],
            "shadcn/ui Badge primitive",
        ),
        entry(
            "shadcn-avatar",
            "shadcn:avatar",
            "Avatar*",
            "Avatar",
            "@/components/ui/avatar",
            vec![mapping("size", "size", "enum", None, Some("default"))],
            &["AvatarImage", "AvatarFallback"],
            "Compose with AvatarImage and AvatarFallback",
        ),
        entry(
            "shadcn-input",
            "shadcn:input",
            "Input*",
            "Input",
            "@/components/ui/input",
            vec![
                mapping("placeholder", "placeholder", "string", None, Some("nome@exemplo.com")),
                mapping("disabled", "disabled", "boolean", None, Some("false")),
            ],
            &[],
            "Pair with <Label htmlFor=...> from @/components/ui/label",
        ),
        entry(
            "shadcn-textarea",
            "shadcn:textarea",
            "Textarea*",
            "Textarea",
            "@/components/ui/textarea",
            vec![
                mapping("placeholder", "placeholder", "string", None, Some("Escreva sua mensagem...")),
                mapping("disabled", "disabled", "boolean", None, Some("false")),
            ],
            &[],
            "shadcn/ui multiline Textarea",
        ),
        entry(
            "shadcn-label",
            "shadcn:label",
            "Label*",
            "Label",
            "@/components/ui/label",
            vec![
                mapping("required", "required", "boolean", None, Some("false")),
                mapping("text", "children", "string", None, Some("Rótulo")),
            ],
            &[],
            "Accessible Label for form controls",
        ),
        entry(
            "shadcn-checkbox",
            "shadcn:checkbox",
            "Checkbox*",
            "Checkbox",
            "@/components/ui/checkbox",
            vec![
                mapping("checked", "checked", "boolean", None, Some("false")),
                mapping("disabled", "disabled", "boolean", None, Some("false")),
            ],
            &[],
            "Checkbox primitive; pair with Label",
        ),
        entry(
            "shadcn-switch",
            "shadcn:switch",
            "Switch*",
            "Switch",
            "@/components/ui/switch",
            vec![
                mapping("checked", "checked", "boolean", None, Some("false")),
                mapping("disabled", "disabled", "boolean", None, Some("false")),
            ],
            &[],
            "Switch toggle; pair with Label",
        ),
        entry(
            "shadcn-select",
            "shadcn:select",
            "Select*",
            "Select",
            "@/components/ui/select",
            vec![mapping("disabled", "disabled", "boolean", None, Some("false"))],
            &["SelectTrigger", "SelectValue", "SelectContent", "SelectItem"],
            "Compose with SelectTrigger, SelectValue, SelectContent, SelectItem",
        ),
        entry(
            "shadcn-card",
            "shadcn:card",
            "Card*",
            "Card",
            "@/components/ui/card",
            vec![
                mapping("title", "label", "string", None, Some("Receita mensal")),
                mapping("value", "value", "string", None, Some("R$ 24.890,50")),
            ],
            &[
                "CardHeader",
                "CardTitle",
                "CardDescription",
                "CardContent",
                "CardFooter",
            ],
            "Compose with CardHeader, CardTitle, CardDescription, CardContent, CardFooter",
        ),
        entry(
            "shadcn-tabs",
            "shadcn:tabs",
            "Tabs*",
            "Tabs",
            "@/components/ui/tabs",
            vec![mapping("activeTab", "defaultValue", "string", None, Some("first"))],
            &["TabsList", "TabsTrigger", "TabsContent"],
            "Compose with TabsList, TabsTrigger and TabsContent",
        ),
        entry(
            "shadcn-separator",
            "shadcn:separator",
            "Separator*",
            "Separator",
            "@/components/ui/separator",
            vec![mapping(
                "orientation",
                "orientation",
                "enum",
                None,
                Some("horizontal"),
            )],
            &[],
            "Separator divider",
        ),
        entry(
            "shadcn-sidebar-nav-item",
            "shadcn:sidebar-nav-item",
            "SidebarNavItem*",
            "SidebarNavItem",
            "@/components/ui/sidebar",
            vec![
                mapping("active", "active", "boolean", None, Some("false")),
                mapping("label", "children", "string", None, Some("Dashboard")),
            ],
            &["Sidebar"],
            "Use inside Sidebar from @/components/ui/sidebar",
        ),
        entry(
            "shadcn-table",
            "shadcn:table",
            "Table*",
            "Table",
            "@/components/ui/table",
            vec![mapping("density", "density", "enum", None, Some("default"))],
            &["TableHeader", "TableBody", "TableRow", "TableHead", "TableCell"],
            "Compose with TableHeader, TableBody, TableRow, TableHead, TableCell",
        ),
        entry(
            "shadcn-skeleton",
            "shadcn:skeleton",
            "Skeleton*",
            "Skeleton",
            "@/components/ui/skeleton",
            vec![mapping("variant", "variant", "enum", None, Some("line"))],
            &[],
            "Loading placeholder shimmer",
        ),
        entry(
            "shadcn-alert",
            "shadcn:alert",
            "Alert*",
            "Alert",
            "@/components/ui/alert",
            vec![
                mapping("variant", "variant", "enum", None, Some("default")),
                mapping(
                    "description",
                    "children",
                    "string",
                    None,
                    Some("Revise os detalhes antes de continuar."),
                ),
            ],
            &["AlertTitle", "AlertDescription"],
            "shadcn/ui Alert with AlertTitle & AlertDescription",
        ),
        entry(
            "shadcn-progress",
            "shadcn:progress",
            "Progress*",
            "Progress",
            "@/components/ui/progress",
            vec![mapping("value", "value", "number", None, Some("50"))],
            &[],
            "Progress indicator (0..100)",
        ),
        entry(
            "shadcn-dialog",
            "shadcn:dialog",
            "Dialog*",
            "Dialog",
            "@/components/ui/dialog",
            vec![mapping("open", "open", "boolean", None, Some("false"))],
            &[
                "DialogTrigger",
                "DialogContent",
                "DialogHeader",
                "DialogTitle",
                "DialogDescription",
                "DialogFooter",
            ],
            "Compose with DialogTrigger, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter",
        ),
        entry(
            "shadcn-dropdown-menu",
            "shadcn:dropdown-menu",
            "DropdownMenu*",
            "DropdownMenu",
            "@/components/ui/dropdown-menu",
            vec![mapping("open", "open", "boolean", None, Some("false"))],
            &[
                "DropdownMenuTrigger",
                "DropdownMenuContent",
                "DropdownMenuItem",
                "DropdownMenuSeparator",
            ],
            "Compose with DropdownMenuTrigger, DropdownMenuContent, DropdownMenuItem",
        ),
        entry(
            "shadcn-tooltip",
            "shadcn:tooltip",
            "Tooltip*",
            "Tooltip",
            "@/components/ui/tooltip",
            vec![mapping("open", "open", "boolean", None, Some("false"))],
            &["TooltipProvider", "TooltipTrigger", "TooltipContent"],
            "Compose with TooltipTrigger and TooltipContent",
        ),
    ];

    let prop = |name: &str,
                prop_type: &str,
                required: bool,
                options: &[&str],
                default_value: &str| ComponentPropSpec {
        name: name.into(),
        prop_type: prop_type.into(),
        required,
        options: options.iter().map(|o| (*o).into()).collect(),
        default_value: Some(default_value.into()),
    };
    let comp = |id: &str,
                name: &str,
                file: &str,
                desc: &str,
                props: Vec<ComponentPropSpec>,
                preview: &str| ScannedComponent {
        id: id.into(),
        name: name.into(),
        file_path: format!("src/components/ui/{file}.tsx"),
        import_path: format!("@/components/ui/{file}"),
        export_type: "named".into(),
        description: Some(desc.into()),
        props,
        source_preview: preview.into(),
    };

    let catalog_components = vec![
        comp(
            "shadcn-comp-button",
            "Button",
            "button",
            "shadcn/ui Button (cva variants + Radix Slot asChild).",
            vec![
                prop(
                    "variant",
                    "'default' | 'destructive' | 'outline' | 'secondary' | 'ghost' | 'link'",
                    false,
                    &["default", "destructive", "outline", "secondary", "ghost", "link"],
                    "default",
                ),
                prop(
                    "size",
                    "'default' | 'xs' | 'sm' | 'lg' | 'icon' | 'icon-xs' | 'icon-sm' | 'icon-lg'",
                    false,
                    &["default", "xs", "sm", "lg", "icon", "icon-xs", "icon-sm", "icon-lg"],
                    "default",
                ),
                prop("children", "ReactNode", false, &[], "Continuar"),
            ],
            "import { Button } from '@/components/ui/button';\n\n<Button variant=\"default\">Continuar</Button>",
        ),
        comp(
            "shadcn-comp-badge",
            "Badge",
            "badge",
            "shadcn/ui Badge component.",
            vec![
                prop(
                    "variant",
                    "'default' | 'secondary' | 'destructive' | 'outline'",
                    false,
                    &["default", "secondary", "destructive", "outline"],
                    "secondary",
                ),
                prop("children", "ReactNode", false, &[], "Ativo"),
            ],
            "import { Badge } from '@/components/ui/badge';",
        ),
        comp(
            "shadcn-comp-avatar",
            "Avatar",
            "avatar",
            "shadcn/ui Avatar (AvatarImage + AvatarFallback).",
            vec![prop(
                "size",
                "'sm' | 'default' | 'lg'",
                false,
                &["sm", "default", "lg"],
                "default",
            )],
            "import { Avatar, AvatarImage, AvatarFallback } from '@/components/ui/avatar';",
        ),
        comp(
            "shadcn-comp-input",
            "Input",
            "input",
            "shadcn/ui Input (pair with Label).",
            vec![prop("placeholder", "string", false, &[], "nome@exemplo.com")],
            "import { Input } from '@/components/ui/input';",
        ),
        comp(
            "shadcn-comp-textarea",
            "Textarea",
            "textarea",
            "shadcn/ui multiline Textarea.",
            vec![
                prop("placeholder", "string", false, &[], "Escreva sua mensagem..."),
                prop("disabled", "boolean", false, &[], "false"),
            ],
            "import { Textarea } from '@/components/ui/textarea';",
        ),
        comp(
            "shadcn-comp-label",
            "Label",
            "label",
            "shadcn/ui Label.",
            vec![
                prop("required", "boolean", false, &[], "false"),
                prop("children", "ReactNode", false, &[], "Rótulo"),
            ],
            "import { Label } from '@/components/ui/label';",
        ),
        comp(
            "shadcn-comp-checkbox",
            "Checkbox",
            "checkbox",
            "shadcn/ui Checkbox.",
            vec![
                prop("checked", "boolean", false, &[], "false"),
                prop("disabled", "boolean", false, &[], "false"),
            ],
            "import { Checkbox } from '@/components/ui/checkbox';",
        ),
        comp(
            "shadcn-comp-switch",
            "Switch",
            "switch",
            "shadcn/ui Switch.",
            vec![
                prop("checked", "boolean", false, &[], "false"),
                prop("disabled", "boolean", false, &[], "false"),
            ],
            "import { Switch } from '@/components/ui/switch';",
        ),
        comp(
            "shadcn-comp-select",
            "Select",
            "select",
            "shadcn/ui Select (SelectTrigger, SelectValue, SelectContent, SelectItem).",
            vec![prop("disabled", "boolean", false, &[], "false")],
            "import { Select, SelectTrigger, SelectValue, SelectContent, SelectItem } from '@/components/ui/select';",
        ),
        comp(
            "shadcn-comp-card",
            "Card",
            "card",
            "shadcn/ui composable Card (CardHeader, CardTitle, CardDescription, CardContent, CardFooter).",
            vec![
                prop("label", "string", false, &[], "Receita mensal"),
                prop("value", "string", false, &[], "R$ 24.890,50"),
            ],
            "import { Card, CardHeader, CardTitle, CardDescription, CardContent, CardFooter } from '@/components/ui/card';",
        ),
        comp(
            "shadcn-comp-tabs",
            "Tabs",
            "tabs",
            "shadcn/ui Tabs (TabsList, TabsTrigger, TabsContent).",
            vec![prop("defaultValue", "string", false, &[], "first")],
            "import { Tabs, TabsList, TabsTrigger, TabsContent } from '@/components/ui/tabs';",
        ),
        comp(
            "shadcn-comp-separator",
            "Separator",
            "separator",
            "shadcn/ui Separator.",
            vec![prop(
                "orientation",
                "'horizontal' | 'vertical'",
                false,
                &["horizontal", "vertical"],
                "horizontal",
            )],
            "import { Separator } from '@/components/ui/separator';",
        ),
        comp(
            "shadcn-comp-sidebar-nav-item",
            "SidebarNavItem",
            "sidebar",
            "shadcn/ui Sidebar navigation item (use inside Sidebar).",
            vec![
                prop("active", "boolean", false, &[], "false"),
                prop("children", "ReactNode", false, &[], "Dashboard"),
            ],
            "import { Sidebar, SidebarNavItem } from '@/components/ui/sidebar';",
        ),
        comp(
            "shadcn-comp-table",
            "Table",
            "table",
            "shadcn/ui Table (TableHeader, TableBody, TableRow, TableHead, TableCell).",
            vec![prop(
                "density",
                "'default' | 'compact'",
                false,
                &["default", "compact"],
                "default",
            )],
            "import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '@/components/ui/table';",
        ),
        comp(
            "shadcn-comp-skeleton",
            "Skeleton",
            "skeleton",
            "shadcn/ui Skeleton loading placeholder.",
            vec![prop(
                "variant",
                "'line' | 'card' | 'avatar'",
                false,
                &["line", "card", "avatar"],
                "line",
            )],
            "import { Skeleton } from '@/components/ui/skeleton';",
        ),
        comp(
            "shadcn-comp-alert",
            "Alert",
            "alert",
            "shadcn/ui Alert callout (AlertTitle + AlertDescription).",
            vec![
                prop(
                    "variant",
                    "'default' | 'destructive'",
                    false,
                    &["default", "destructive"],
                    "default",
                ),
                prop(
                    "children",
                    "ReactNode",
                    false,
                    &[],
                    "Revise os detalhes antes de continuar.",
                ),
            ],
            "import { Alert, AlertTitle, AlertDescription } from '@/components/ui/alert';",
        ),
        comp(
            "shadcn-comp-progress",
            "Progress",
            "progress",
            "shadcn/ui Progress bar.",
            vec![prop("value", "number", false, &[], "50")],
            "import { Progress } from '@/components/ui/progress';",
        ),
        comp(
            "shadcn-comp-dialog",
            "Dialog",
            "dialog",
            "shadcn/ui modal Dialog.",
            vec![prop("open", "boolean", false, &[], "false")],
            "import { Dialog, DialogTrigger, DialogContent, DialogHeader, DialogTitle, DialogDescription, DialogFooter } from '@/components/ui/dialog';",
        ),
        comp(
            "shadcn-comp-dropdown-menu",
            "DropdownMenu",
            "dropdown-menu",
            "shadcn/ui DropdownMenu.",
            vec![prop("open", "boolean", false, &[], "false")],
            "import { DropdownMenu, DropdownMenuTrigger, DropdownMenuContent, DropdownMenuItem } from '@/components/ui/dropdown-menu';",
        ),
        comp(
            "shadcn-comp-tooltip",
            "Tooltip",
            "tooltip",
            "shadcn/ui Tooltip.",
            vec![prop("open", "boolean", false, &[], "false")],
            "import { Tooltip, TooltipTrigger, TooltipContent } from '@/components/ui/tooltip';",
        ),
    ];

    let mut reference_tokens: Vec<DesignToken> =
        crate::workspace::web_app::scheme::SHADCN_SEMANTIC_DEFAULTS
            .iter()
            .map(|(css_var, light_hex, dark_hex)| {
                let slug = css_var.trim_start_matches("--");
                let mut tok = DesignToken::profile_token(
                    format!("shadcn-tok-{slug}"),
                    format!("color/{slug}"),
                    *css_var,
                    "Theme",
                    "color",
                    dark_hex.to_uppercase(),
                    "Preset: shadcn/ui",
                );
                tok.mode_values
                    .insert("Light".into(), light_hex.to_uppercase());
                tok.mode_values
                    .insert("Dark".into(), dark_hex.to_uppercase());
                tok
            })
            .collect();
    reference_tokens.push(DesignToken::profile_token(
        "shadcn-tok-radius",
        "radius/control",
        "--radius",
        "Style",
        "dimension",
        "8px",
        "Preset: shadcn/ui",
    ));

    DesignSystemProfile {
        id: "shadcn-ui".into(),
        name: "shadcn/ui".into(),
        description: "Design System padrão shadcn/ui construído na spec shadcn Registry com Radix UI + Tailwind v4, 20 componentes, 32 tokens semânticos e 8 estilos.".into(),
        brand_color: "#E4E4E7".into(),
        spec: "shadcn-registry".into(),
        registry_url: Some(registry::DEFAULT_INDEX.into()),
        package_scope: "@/components/ui".into(),
        utils_import: Some("@/lib/utils".into()),
        primitives: "radix-ui".into(),
        framework: "react".into(),
        styling: "tailwind".into(),
        prompt_guidelines: "- Prefira tokens semânticos shadcn (`bg-background`, `bg-card`, `text-foreground`, `text-muted-foreground`, `border-border`, `bg-primary`).\n- Em `Card`, sempre decomponha com `CardHeader`, `CardTitle`/`CardDescription`, `CardContent` e `CardFooter`.\n- Em `Input`/`Textarea`/`Checkbox`/`Switch`, associe sempre um `<Label htmlFor=\"...\">` de `@/components/ui/label`.\n- Em `Alert`, use `AlertTitle` e `AlertDescription`; em `Dialog`/`Tabs`/`Select`/`Table`/`DropdownMenu`/`Tooltip`, use as subpeças canônicas.".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry {
            version: "1.0".into(),
            framework: "react".into(),
            styling: "tailwind".into(),
            entries,
        },
        reference_tokens,
        token_config: DesignSystemTokenConfig::default_for_stack("shadcn-registry", "tailwind"),
        catalog_components,
        agent_toolkit: None,
    }
}

/// The same components and tokens, with Base UI below them.
fn preset_shadcn_base_ui() -> DesignSystemProfile {
    let mut ds = preset_shadcn_ui();
    ds.id = "shadcn-base-ui".into();
    ds.description = "shadcn/ui com Base UI no lugar do Radix UI, a base de registries como o Cupertino UI.".into();
    ds.primitives = "base-ui".into();
    ds.registry_url = Some("https://ui.shadcn.com/r/styles/base-vega/registry.json".into());
    for component in &mut ds.catalog_components {
        if component.name == "Button" {
            component.description = Some("shadcn/ui Button (cva variants + Base UI render).".into());
        }
    }
    ds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_profile() -> CreateDesignSystemInput {
        CreateDesignSystemInput {
            name: "Studio UI".into(),
            description: "Componentes React do projeto".into(),
            brand_color: "#1560BD".into(),
            spec: "npm-package".into(),
            registry_url: None,
            package_scope: "@studio/ui".into(),
            utils_import: None,
            primitives: "native".into(),
            styling: "tokens_css".into(),
            prompt_guidelines: "Use os tokens do projeto".into(),
            clone_from_id: None,
        }
    }

    #[test]
    fn shadcn_is_the_only_builtin_profile() {
        let store = DesignSystemStore::with_builtin_presets();
        let ids: Vec<_> = store.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["shadcn-ui", "shadcn-base-ui"]);
        assert_eq!(store.active_id, "shadcn-ui");
        assert!(store.active().build_acp_context_block().contains("shadcn Registry (`components.json`"));
    }

    #[test]
    fn multiple_registry_libraries_leave_the_project_base_intact() {
        let mut store = DesignSystemStore::default();
        let index = r#"[
            {"name":"calendar-grid","dependencies":["@base-ui/react","radix-ui@1"]},
            {"name":"date-range","dependencies":["react-aria-components","@base-ui/react"]},
            {"name":"extra","dependencies":["unrelated-react-aria-tool"]}
        ]"#;
        let result = registry::parse_shadcn_registry_json(
            index,
            &store.active_id,
            &store.active().package_scope,
        )
        .unwrap();
        assert_eq!(result.detected_bases, ["radix", "base", "aria"]);
        assert_eq!(store.merge_registry_components_into_active(result.components, None), 3);
        assert_eq!(store.active().primitives, "radix-ui");
        assert_eq!(store.active().catalog_components.len(), 23);
    }

    #[test]
    fn legacy_library_names_share_one_label_without_changing_the_active_configuration() {
        let repo = tempfile::tempdir().unwrap();
        let mut store = DesignSystemStore::default();
        store.active_mut().name = "shadcn/ui (Default)".into();
        store.set_active("shadcn-base-ui").unwrap();
        store.active_mut().name = "shadcn/ui · Base UI".into();
        store.save_to_path(repo.path()).unwrap();
        let mut loaded = DesignSystemStore::load_from_path(repo.path()).unwrap().unwrap();
        assert!(loaded.profiles.iter().all(|p| p.name == "shadcn/ui"));
        assert_eq!(loaded.active_id, "shadcn-base-ui");
        assert_eq!(loaded.active().primitives, "base-ui");
        loaded.active_mut().name = "Minha marca".into();
        loaded.save_to_path(repo.path()).unwrap();
        let reopened = DesignSystemStore::load_from_path(repo.path()).unwrap().unwrap();
        assert_eq!(reopened.active().name, "Minha marca");
    }

    #[test]
    fn builtin_profiles_and_explicit_clones_keep_their_own_architecture() {
        let mut store = DesignSystemStore::default();
        assert!(store.set_active("banco-laranja").is_err());
        assert!(store
            .create_profile(CreateDesignSystemInput {
                clone_from_id: Some("banco-laranja".into()),
                ..new_profile()
            })
            .is_err());
        let shadcn = store.active_mut();
        assert_eq!(shadcn.spec, "shadcn-registry");
        assert!(shadcn.build_acp_context_block().contains("Radix UI: use `asChild`"));
        shadcn.primitives = "base-ui".into();
        assert!(shadcn.build_acp_context_block().contains("DO NOT use Radix `asChild`"));
        store.active_mut().code_connect.entries[1].import_path =
            "@/components/ui-extras/Button".into();

        let created = store
            .create_profile(CreateDesignSystemInput {
                clone_from_id: Some("shadcn-ui".into()),
                ..new_profile()
            })
            .unwrap();
        assert_eq!(created.code_connect.styling, "tokens_css");
        assert_eq!(
            created.code_connect.entries[0].import_path,
            "@studio/ui/button"
        );
        assert_eq!(
            created.code_connect.entries[1].import_path,
            "@/components/ui-extras/Button"
        );
        assert_eq!(
            created.catalog_components[0].import_path,
            "@studio/ui/button"
        );
    }

    #[test]
    fn a_new_profile_only_publishes_components_registered_in_that_profile() {
        let mut store = DesignSystemStore::default();
        let created = store.create_profile(new_profile()).unwrap();
        assert_eq!(store.active_id, created.id);
        assert!(created.catalog_components.is_empty());
        assert!(created.code_connect.entries.is_empty());
        assert_eq!(created.reference_tokens[0].value, created.brand_color);
        assert!(created.build_acp_context_block().contains("@studio/ui"));

        let component = ScannedComponent {
            id: "action".into(),
            name: "Action".into(),
            file_path: "packages/ui/src/Action.tsx".into(),
            import_path: "@studio/ui/Action".into(),
            export_type: "named".into(),
            description: None,
            props: vec![],
            source_preview: "export function Action() { return <button />; }".into(),
        };
        store.add_component_to_active(component).unwrap();
        store
            .active_mut()
            .code_connect
            .upsert_entry(CodeConnectEntry {
                id: "action-binding".into(),
                figma_component_key: Some("studio:action".into()),
                figma_name_pattern: "Action".into(),
                component_name: "Action".into(),
                import_path: "@studio/ui/Action".into(),
                export_type: "named".into(),
                storybook_id: None,
                prop_mappings: vec![],
                slots: vec![],
                notes: None,
                source: "manual".into(),
            });
        let repo = tempfile::tempdir().unwrap();
        store.save_to_path(repo.path()).unwrap();
        let loaded = DesignSystemStore::load_from_path(repo.path())
            .unwrap()
            .unwrap();
        assert_eq!(loaded.active_id, created.id);
        let profile = loaded.active();
        assert_eq!(profile.catalog_components.len(), 1);
        assert_eq!(profile.code_connect.entries.len(), 1);
        assert_eq!(
            profile
                .code_connect
                .find_match(Some("studio:action"), "Action")
                .unwrap()
                .import_path,
            profile.catalog_components[0].import_path,
        );
    }

    #[test]
    fn catalogs_preserve_same_named_exports_on_add_edit_merge_and_clone() {
        let mut store = DesignSystemStore::default();
        let profile = store.create_profile(new_profile()).unwrap();
        let mut first = preset_shadcn_ui().catalog_components.remove(0);
        let mut other = first.clone();
        other.id = "other".into();
        other.import_path = "@other/ui".into();
        store.add_component_to_active(first.clone()).unwrap();
        store.add_component_to_active(other.clone()).unwrap();
        first.id = "second-add".into();
        first.description = Some("Updated".into());
        store.add_component_to_active(first).unwrap();
        other.import_path = "@other/ui/Button".into();
        store.add_component_to_active(other.clone()).unwrap();
        assert_eq!(store.active().catalog_components.len(), 2);
        other.export_type = "default".into();
        let count =
            store.merge_registry_components_into_active(vec![other.clone(), other], None);
        assert_eq!(count, 1);
        let cloned = store
            .create_profile(CreateDesignSystemInput {
                clone_from_id: Some(profile.id),
                ..new_profile()
            })
            .unwrap();
        let items = &cloned.catalog_components;
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].description.as_deref(), Some("Updated"));
        assert_eq!(items[1].import_path, "@other/ui/Button");
        assert_eq!(items[2].export_type, "default");
        assert_eq!(
            items
                .iter()
                .map(|c| &c.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
    }

    #[cfg(unix)]
    #[test]
    fn profile_io_rejects_symlinks_in_the_directory_or_the_file() {
        use std::os::unix::fs::symlink;
        let store = DesignSystemStore::default();
        let outside = tempfile::tempdir().unwrap();
        let original = store.save_to_path(outside.path()).unwrap();
        for directory_link in [true, false] {
            let repo = tempfile::tempdir().unwrap();
            let folder = repo.path().join(".figmify");
            if directory_link {
                symlink(original.parent().unwrap(), &folder).unwrap();
            } else {
                std::fs::create_dir(&folder).unwrap();
                symlink(&original, folder.join("design-systems.json")).unwrap();
            }
            assert!(store.save_to_path(repo.path()).is_err());
            assert!(DesignSystemStore::load_from_path(repo.path()).is_err());
        }
    }

    #[test]
    fn migration_keeps_project_edits_and_backs_up_the_original_only_on_save() {
        for retired_id in ["banco-laranja", "acme-ds", "material-design-3", "cupertino-ui"] {
            let repo = tempfile::tempdir().unwrap();
            let mut old = DesignSystemStore::default();
            let custom = old.create_profile(new_profile()).unwrap();
            let mut retired = preset_shadcn_ui();
            retired.id = retired_id.into();
            retired.code_connect.entries[0].import_path = "@private/updated-button".into();
            old.profiles.insert(0, retired);
            old.active_id = retired_id.into();
            let path = old.save_to_path(repo.path()).unwrap();
            let original = std::fs::read(&path).unwrap();

            let loaded = DesignSystemStore::load_from_path(repo.path())
                .unwrap()
                .unwrap();
            assert_eq!(loaded.active_id, DesignSystemStore::default().active_id);
            assert!(loaded.profiles.iter().all(|p| p.id != retired_id));
            assert!(loaded.profiles.iter().any(|p| p.id == custom.id));
            assert_eq!(std::fs::read(&path).unwrap(), original);
            let count_files = || std::fs::read_dir(path.parent().unwrap()).unwrap().count();
            assert_eq!(count_files(), 1);
            loaded.save_to_path(repo.path()).unwrap();
            loaded.save_to_path(repo.path()).unwrap();
            assert_eq!(count_files(), 2);
            let backup = std::fs::read_dir(path.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p != &path)
                .unwrap();
            assert_eq!(std::fs::read(backup).unwrap(), original);
        }
    }

    #[test]
    fn saved_builtin_input_links_gain_the_disabled_state_unless_edited() {
        let repo = tempfile::tempdir().unwrap();
        let mut old = DesignSystemStore::default();
        for profile in &mut old.profiles {
            for entry in &mut profile.code_connect.entries {
                if ["shadcn-input", "shadcn-textarea"].contains(&entry.id.as_str()) {
                    entry.prop_mappings.retain(|m| m.code_prop == "placeholder");
                }
            }
        }
        let edited = |store: &DesignSystemStore| {
            store.profiles[1].code_connect.entries.iter()
                .find(|e| e.id == "shadcn-textarea").unwrap().prop_mappings.clone()
        };
        old.profiles[1].code_connect.entries.iter_mut()
            .find(|e| e.id == "shadcn-textarea").unwrap()
            .prop_mappings[0].default_value = Some("Conte o que aconteceu".into());
        old.save_to_path(repo.path()).unwrap();

        let loaded = DesignSystemStore::load_from_path(repo.path()).unwrap().unwrap();
        let props = |profile: usize, id: &str| {
            loaded.profiles[profile].code_connect.entries.iter()
                .find(|e| e.id == id).unwrap().prop_mappings.iter()
                .map(|m| m.code_prop.as_str()).collect::<Vec<_>>()
        };
        for id in ["shadcn-input", "shadcn-textarea"] {
            assert_eq!(props(0, id), ["placeholder", "disabled"], "{id}");
        }
        assert_eq!(props(1, "shadcn-input"), ["placeholder", "disabled"]);
        assert_eq!(edited(&loaded).len(), 1);
    }

    #[test]
    fn migration_never_retires_custom_profiles_or_changes_a_valid_selection() {
        let repo = tempfile::tempdir().unwrap();
        let mut old = DesignSystemStore::default();
        let mut local = old.create_profile(new_profile()).unwrap();
        local.id = "banco-laranja".into();
        old.active_id = local.id.clone();
        old.profiles = vec![local];
        old.save_to_path(repo.path()).unwrap();
        let loaded = DesignSystemStore::load_from_path(repo.path())
            .unwrap()
            .unwrap();
        assert_eq!(loaded.active_id, old.active_id);
        assert_eq!(loaded.active().name, "Studio UI");
    }

    #[test]
    fn token_config_validates_paths_persists_and_feeds_acp_context() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join("src")).unwrap();
        std::fs::write(repo.path().join("src/index.css"), ":root { --primary: #4F46E5; }").unwrap();

        let mut store = DesignSystemStore::default();
        let bad = UpdateDsTokenConfigInput {
            token_config: DesignSystemTokenConfig {
                format: "tailwind-v4".into(),
                target_files: vec!["../secret.css".into()],
                css_prefix: None,
                mode_strategy: "class-dark".into(),
                mappings: vec![],
                notes: None,
            },
            reference_tokens: None,
        };
        assert!(store.update_active_token_config(bad, Some(repo.path())).is_err());

        let good = UpdateDsTokenConfigInput {
            token_config: DesignSystemTokenConfig {
                format: "shadcn-css-vars".into(),
                target_files: vec!["src/index.css".into()],
                css_prefix: Some("--".into()),
                mode_strategy: "class-dark".into(),
                mappings: vec![TokenMappingEntry {
                    id: "".into(),
                    figma_token_name: "color/brand/primary".into(),
                    figma_collection: Some("Semantic".into()),
                    token_type: "color".into(),
                    code_token: "--primary".into(),
                    usage_hint: Some("bg-primary".into()),
                    mode_values: BTreeMap::from([("Light".into(), "#4F46E5".into())]),
                    source: "agent_suggested".into(),
                    notes: Some("Mapped by Devin".into()),
                }],
                notes: Some("Usa @theme inline".into()),
            },
            reference_tokens: None,
        };
        let updated = store.update_active_token_config(good, Some(repo.path())).unwrap();
        assert_eq!(updated.token_config.mappings.len(), 1);
        assert!(!updated.token_config.mappings[0].id.is_empty());
        let acp_ctx = updated.build_acp_context_block();
        assert!(acp_ctx.contains("#### Token Configuration"));
        assert!(acp_ctx.contains("src/index.css"));
        assert!(acp_ctx.contains("1 Figma → DS token binding"));

        store.save_to_path(repo.path()).unwrap();
        let reloaded = DesignSystemStore::load_from_path(repo.path()).unwrap().unwrap();
        assert_eq!(reloaded.active().token_config.target_files, vec!["src/index.css"]);
        assert_eq!(reloaded.active().token_config.mappings[0].code_token, "--primary");
    }

    #[test]
    fn shadcn_profile_ships_20_components_and_32_semantic_tokens_with_light_dark_modes() {
        let mut store = DesignSystemStore::with_builtin_presets();
        let ds = store.set_active("shadcn-ui").unwrap().clone();
        assert_eq!(ds.catalog_components.len(), 20);
        assert!(ds.code_connect.entries.len() >= 20);
        assert!(ds.reference_tokens.len() >= 33);
        let primary = ds
            .reference_tokens
            .iter()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        assert!(primary.mode_values.contains_key("Light"));
        assert!(primary.mode_values.contains_key("Dark"));
    }
}
