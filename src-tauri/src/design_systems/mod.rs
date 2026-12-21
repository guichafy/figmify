//! Multi-Design-System Profile engine with clean 3-Layer Modeling:
//!
//! 1. **Design System (Brand / Visual Layer):** `name`, `brand_color`, tokens, component catalog,
//!    Code Connect mappings, and brand accuracy rules (e.g. `Cupertino UI`, `Banco Laranja DS`, `shadcn/ui Default`).
//! 2. **Architecture / Spec (`spec`):** how components are distributed & structured
//!    (`shadcn-registry`, `npm-package`, `local-custom`) + `registry_url`, `package_scope`, `utils_import`.
//! 3. **Headless Primitives Engine (`primitives`):** behavioral/a11y composition API
//!    (`radix-ui` -> `asChild`, `base-ui` -> `render` prop, `react-aria` -> `onPress`, `native` -> HTML5).

pub mod registry;

use crate::code_connect::{CodeConnectEntry, CodeConnectRegistry, PropMapping};
use crate::error::{AppError, AppResult};
use crate::figma::tokens::DesignToken;
use crate::storybook::{ComponentPropSpec, ScannedComponent};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn default_spec() -> String {
    "local-custom".into()
}

fn default_primitives() -> String {
    "radix-ui".into()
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
    /// Default import prefix (e.g. "@/components/ui" or "@banco-laranja/ui")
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
    pub catalog_components: Vec<ScannedComponent>,
}

impl DesignSystemProfile {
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
            "material-design" => format!(
                "Google Material Design 3 (`{}`) — use official Material components, `ThemeProvider`, `sx` prop, and M3 color/shape/elevation tokens (DO NOT use Tailwind or shadcn).",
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
            "proprietary" => "Proprietary Design System primitives: follow strictly the component props documented in Code Connect & Storybook; do NOT assume Radix `asChild`, Base UI `render`, or MUI `sx`.",
            "material-ui" => "Material UI / M3 primitives (`@mui/material`): use `variant` (`contained`/`outlined`/`text`), `slotProps`, `sx` prop (8px spacing grid), and M3 theme palette tokens.",
            "base-ui" => "Base UI (`@base-ui-components/react`): use the `render` prop for polymorphic composition (DO NOT use Radix `asChild`), and style states with `data-open`, `data-checked`, `data-disabled`.",
            "radix-ui" => "Radix UI: use `asChild` for polymorphic composition and `data-[state=...]` attributes for state styling.",
            "react-aria" => "React Aria Components: prefer `onPress` over `onClick`, render props for state, and `data-hovered`/`data-pressed`/`data-focus-visible` selectors.",
            _ => "Native semantic HTML5 / Web Components primitives (`<button>`, `<dialog>`, `<details>`, `popover`) with standard accessibility attributes.",
        };

        let registry_line = self
            .registry_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|u| format!("\n- **Registry URL:** `{}`", u))
            .unwrap_or_default();

        format!(
            "### Active Design System Profile (3-Layer Specification)\n\
- **Layer 1 — Design System / Brand:** `{name}` (accent `{brand}`)\n\
- **Layer 2 — Architecture / Spec:** `{spec}` — {spec_note}{registry}\n\
- **Layer 3 — Headless Primitives:** `{primitives}` — {primitives_note}\n\
- **Target Stack:** React 19 + TypeScript (`{styling}`)\n\n\
#### Brand & Accuracy Guidelines\n\
{guidelines}",
            name = self.name,
            brand = self.brand_color,
            spec = self.spec,
            spec_note = spec_note,
            registry = registry_line,
            primitives = self.primitives,
            primitives_note = primitives_note,
            styling = self.styling,
            guidelines = self.prompt_guidelines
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

impl DesignSystemStore {
    pub fn with_builtin_presets() -> Self {
        Self {
            active_id: "acme-ds".into(),
            profiles: vec![
                preset_acme_ds(),
                preset_banco_laranja(),
                preset_material_design_3(),
                preset_shadcn_ui(),
                preset_cupertino_ui(),
            ],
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

        let (mut code_connect, reference_tokens, mut catalog_components) =
            if let Some(ref clone_id) = input.clone_from_id {
                if let Some(src) = self.profiles.iter().find(|p| &p.id == clone_id) {
                    let mut cc = src.code_connect.clone();
                    cc.styling = input.styling.clone();
                    let old_scope = src.package_scope.trim_end_matches('/');
                    let new_scope = input.package_scope.trim_end_matches('/');
                    if !old_scope.is_empty() && !new_scope.is_empty() && old_scope != new_scope {
                        for e in &mut cc.entries {
                            e.import_path = e.import_path.replace(old_scope, new_scope);
                        }
                    }
                    let mut comps = src.catalog_components.clone();
                    for c in &mut comps {
                        c.id = format!("{}-{}", id, c.name.to_lowercase());
                        if !old_scope.is_empty() && !new_scope.is_empty() {
                            c.import_path = c.import_path.replace(old_scope, new_scope);
                        }
                    }
                    (cc, src.reference_tokens.clone(), comps)
                } else {
                    (
                        CodeConnectRegistry {
                            styling: input.styling.clone(),
                            ..CodeConnectRegistry::default()
                        },
                        vec![],
                        vec![],
                    )
                }
            } else {
                (
                    CodeConnectRegistry {
                        styling: input.styling.clone(),
                        ..CodeConnectRegistry::default()
                    },
                    vec![DesignToken {
                        id: format!("{}-brand-primary", id),
                        name: "color/brand/primary".into(),
                        css_var: "--color-brand-primary".into(),
                        collection: input.name.clone(),
                        token_type: "color".into(),
                        value: input.brand_color.clone(),
                        source_doc: format!("Profile: {}", input.name),
                    }],
                    vec![],
                )
            };

        code_connect.styling = input.styling.clone();
        if catalog_components.is_empty() {
            let scope = input.package_scope.trim_end_matches('/');
            let file_name = if input.spec == "shadcn-registry" {
                "button"
            } else {
                "Button"
            };
            let imp = if scope.is_empty() {
                format!("@/components/ui/{}", file_name)
            } else {
                format!("{}/{}", scope, file_name)
            };
            catalog_components.push(ScannedComponent {
                id: format!("{}-button", id),
                name: "Button".into(),
                file_path: format!("src/components/{}/{}.tsx", slug, file_name),
                import_path: imp,
                export_type: "named".into(),
                description: Some(format!("Primary button component for {}.", input.name)),
                props: vec![
                    ComponentPropSpec {
                        name: "variant".into(),
                        prop_type: "'primary' | 'secondary' | 'ghost'".into(),
                        required: false,
                        options: vec!["primary".into(), "secondary".into(), "ghost".into()],
                        default_value: Some("primary".into()),
                    },
                    ComponentPropSpec {
                        name: "children".into(),
                        prop_type: "ReactNode".into(),
                        required: true,
                        options: vec![],
                        default_value: Some("Continuar".into()),
                    },
                ],
                story_file: None,
                storybook_id: None,
                source_preview: format!(
                    "export function Button({{ variant = 'primary', children }}: ButtonProps) {{\n  // {} ({} + {})\n  return <button data-variant={{variant}}>{{children}}</button>;\n}}",
                    input.name, input.spec, input.primitives
                ),
            });
        }

        let profile = DesignSystemProfile {
            id: id.clone(),
            name: input.name.trim().to_string(),
            description: input.description.trim().to_string(),
            brand_color: input.brand_color,
            spec: input.spec,
            registry_url: input.registry_url.filter(|s| !s.trim().is_empty()),
            package_scope: input.package_scope.trim().to_string(),
            utils_import: input.utils_import.filter(|s| !s.trim().is_empty()),
            primitives: input.primitives,
            framework: "react".into(),
            styling: input.styling,
            prompt_guidelines: input.prompt_guidelines,
            is_builtin: false,
            code_connect,
            reference_tokens,
            catalog_components,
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

        profile.name = input.name.trim().to_string();
        profile.description = input.description.trim().to_string();
        profile.brand_color = input.brand_color;
        profile.spec = input.spec;
        profile.registry_url = input.registry_url.filter(|s| !s.trim().is_empty());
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
        comp: ScannedComponent,
    ) -> AppResult<DesignSystemProfile> {
        let active = self.active_mut();
        if let Some(existing) = active
            .catalog_components
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case(&comp.name))
        {
            *existing = comp;
        } else {
            active.catalog_components.push(comp);
        }
        Ok(active.clone())
    }

    pub fn merge_registry_components_into_active(
        &mut self,
        components: Vec<ScannedComponent>,
        detected_primitives: Option<String>,
        registry_url: Option<String>,
    ) -> usize {
        let active = self.active_mut();
        let mut added = 0usize;
        if let Some(url) = registry_url.filter(|u| !u.trim().is_empty()) {
            active.registry_url = Some(url);
        }
        if let Some(prim) = detected_primitives {
            active.primitives = prim;
        }
        for comp in components {
            if !active
                .catalog_components
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(&comp.name))
            {
                active.catalog_components.push(comp);
                added += 1;
            }
        }
        added
    }

    pub fn save_to_path(&self, dir: &Path) -> AppResult<PathBuf> {
        let target_dir = dir.join(".figforge");
        std::fs::create_dir_all(&target_dir)?;
        let path = target_dir.join("design-systems.json");
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, json)?;
        Ok(path)
    }

    pub fn load_from_path(dir: &Path) -> AppResult<Option<Self>> {
        let path = dir.join(".figforge").join("design-systems.json");
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&path)?;
        let mut loaded: Self = serde_json::from_str(&raw)?;
        for builtin in Self::with_builtin_presets().profiles {
            if !loaded.profiles.iter().any(|p| p.id == builtin.id) {
                loaded.profiles.push(builtin);
            }
        }
        Ok(Some(loaded))
    }
}

fn preset_acme_ds() -> DesignSystemProfile {
    DesignSystemProfile {
        id: "acme-ds".into(),
        name: "Acme Design System".into(),
        description: "Design System de exemplo integrado ao arquivo AcmeDesignSystem.fig.".into(),
        brand_color: "#6366F1".into(),
        spec: "local-custom".into(),
        registry_url: None,
        package_scope: "@/components/ui".into(),
        utils_import: None,
        primitives: "native".into(),
        framework: "react".into(),
        styling: "tailwind".into(),
        prompt_guidelines: "- Reutilize os componentes de `@/components/ui/*` quando confirmar esses módulos no projeto. O catálogo Acme é uma demonstração.\n- Substitua cores hardcoded por CSS variables `--color-*` extraídas do `.fig`.\n- Marque componentes sem Code Connect com `TODO(code-connect)`.".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry::sample_acme_registry(),
        reference_tokens: vec![],
        catalog_components: crate::storybook::StorybookCatalog::sample_workbench_catalog().local_components,
    }
}

/// Preset 2: `shadcn/ui Default` — Spec: `shadcn-registry` + Primitives: `radix-ui`
fn preset_shadcn_ui() -> DesignSystemProfile {
    let entries = vec![
        CodeConnectEntry {
            id: "shadcn-btn-primary".into(),
            figma_component_key: Some("acme-ds:button-primary".into()),
            figma_name_pattern: "Button/Primary".into(),
            component_name: "Button".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-button--default".into()),
            prop_mappings: vec![
                PropMapping {
                    figma_prop: "variant".into(),
                    code_prop: "variant".into(),
                    prop_type: "enum".into(),
                    fixed_value: Some("default".into()),
                    default_value: Some("default".into()),
                },
                PropMapping {
                    figma_prop: "label".into(),
                    code_prop: "children".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("Continue".into()),
                },
            ],
            slots: vec![],
            notes: Some("shadcn/ui primary button (variant='default')".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "shadcn-btn-secondary".into(),
            figma_component_key: Some("acme-ds:button-secondary".into()),
            figma_name_pattern: "Button/Secondary".into(),
            component_name: "Button".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-button--outline".into()),
            prop_mappings: vec![
                PropMapping {
                    figma_prop: "variant".into(),
                    code_prop: "variant".into(),
                    prop_type: "enum".into(),
                    fixed_value: Some("outline".into()),
                    default_value: Some("outline".into()),
                },
                PropMapping {
                    figma_prop: "label".into(),
                    code_prop: "children".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("Export PDF".into()),
                },
            ],
            slots: vec![],
            notes: Some("shadcn/ui outline button".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "shadcn-badge".into(),
            figma_component_key: Some("acme-ds:badge-status".into()),
            figma_name_pattern: "Badge/Status".into(),
            component_name: "Badge".into(),
            import_path: "@/components/ui/badge".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-badge--secondary".into()),
            prop_mappings: vec![
                PropMapping {
                    figma_prop: "tone".into(),
                    code_prop: "variant".into(),
                    prop_type: "enum".into(),
                    fixed_value: Some("secondary".into()),
                    default_value: Some("secondary".into()),
                },
                PropMapping {
                    figma_prop: "label".into(),
                    code_prop: "children".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("Pro Active".into()),
                },
            ],
            slots: vec![],
            notes: Some("shadcn/ui Badge primitive".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "shadcn-input".into(),
            figma_component_key: Some("acme-ds:input-textfield".into()),
            figma_name_pattern: "Input/TextField".into(),
            component_name: "Input".into(),
            import_path: "@/components/ui/input".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-input--default".into()),
            prop_mappings: vec![PropMapping {
                figma_prop: "placeholder".into(),
                code_prop: "placeholder".into(),
                prop_type: "string".into(),
                fixed_value: None,
                default_value: Some("billing@acme.dev".into()),
            }],
            slots: vec![],
            notes: Some("Pair with <Label htmlFor=...> from @/components/ui/label".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "shadcn-card".into(),
            figma_component_key: Some("acme-ds:card-metric".into()),
            figma_name_pattern: "Card/Metric".into(),
            component_name: "Card".into(),
            import_path: "@/components/ui/card".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-card--default".into()),
            prop_mappings: vec![
                PropMapping {
                    figma_prop: "title".into(),
                    code_prop: "label".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("Monthly Spend".into()),
                },
                PropMapping {
                    figma_prop: "value".into(),
                    code_prop: "value".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("$2,480".into()),
                },
            ],
            slots: vec!["CardHeader".into(), "CardTitle".into(), "CardContent".into()],
            notes: Some("Compose with CardHeader, CardDescription, CardContent".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "shadcn-alert".into(),
            figma_component_key: Some("external:unmapped-promo-banner".into()),
            figma_name_pattern: "PromoBanner/*".into(),
            component_name: "Alert".into(),
            import_path: "@/components/ui/alert".into(),
            export_type: "named".into(),
            storybook_id: Some("ui-alert--default".into()),
            prop_mappings: vec![
                PropMapping {
                    figma_prop: "variant".into(),
                    code_prop: "variant".into(),
                    prop_type: "enum".into(),
                    fixed_value: Some("default".into()),
                    default_value: Some("default".into()),
                },
                PropMapping {
                    figma_prop: "message".into(),
                    code_prop: "children".into(),
                    prop_type: "string".into(),
                    fixed_value: None,
                    default_value: Some("Save 20% by switching to annual billing.".into()),
                },
            ],
            slots: vec!["AlertTitle".into(), "AlertDescription".into()],
            notes: Some("shadcn/ui Alert with AlertTitle & AlertDescription".into()),
            source: "manual".into(),
        },
    ];

    let catalog_components = vec![
        ScannedComponent {
            id: "shadcn-comp-button".into(),
            name: "Button".into(),
            file_path: "src/components/ui/button.tsx".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            description: Some("shadcn/ui Button (cva variants + Radix Slot asChild).".into()),
            props: vec![
                ComponentPropSpec {
                    name: "variant".into(),
                    prop_type: "'default' | 'destructive' | 'outline' | 'secondary' | 'ghost' | 'link'".into(),
                    required: false,
                    options: vec!["default".into(), "destructive".into(), "outline".into(), "secondary".into(), "ghost".into(), "link".into()],
                    default_value: Some("default".into()),
                },
                ComponentPropSpec {
                    name: "size".into(),
                    prop_type: "'default' | 'sm' | 'lg' | 'icon'".into(),
                    required: false,
                    options: vec!["default".into(), "sm".into(), "lg".into(), "icon".into()],
                    default_value: Some("default".into()),
                },
                ComponentPropSpec {
                    name: "children".into(),
                    prop_type: "ReactNode".into(),
                    required: true,
                    options: vec![],
                    default_value: Some("Upgrade Plan".into()),
                },
            ],
            story_file: None,
            storybook_id: Some("ui-button--default".into()),
            source_preview: "import { Button } from '@/components/ui/button';\n\n<Button variant=\"default\">Upgrade Plan</Button>".into(),
        },
        ScannedComponent {
            id: "shadcn-comp-badge".into(),
            name: "Badge".into(),
            file_path: "src/components/ui/badge.tsx".into(),
            import_path: "@/components/ui/badge".into(),
            export_type: "named".into(),
            description: Some("shadcn/ui Badge component.".into()),
            props: vec![
                ComponentPropSpec {
                    name: "variant".into(),
                    prop_type: "'default' | 'secondary' | 'destructive' | 'outline'".into(),
                    required: false,
                    options: vec!["default".into(), "secondary".into(), "destructive".into(), "outline".into()],
                    default_value: Some("secondary".into()),
                },
                ComponentPropSpec {
                    name: "children".into(),
                    prop_type: "ReactNode".into(),
                    required: true,
                    options: vec![],
                    default_value: Some("Pro Active".into()),
                },
            ],
            story_file: None,
            storybook_id: Some("ui-badge--secondary".into()),
            source_preview: "import { Badge } from '@/components/ui/badge';".into(),
        },
        ScannedComponent {
            id: "shadcn-comp-card".into(),
            name: "Card".into(),
            file_path: "src/components/ui/card.tsx".into(),
            import_path: "@/components/ui/card".into(),
            export_type: "named".into(),
            description: Some("shadcn/ui composable Card (CardHeader, CardTitle, CardDescription, CardContent).".into()),
            props: vec![
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("Monthly Spend".into()) },
                ComponentPropSpec { name: "value".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("$2,480".into()) },
            ],
            story_file: None,
            storybook_id: Some("ui-card--default".into()),
            source_preview: "import { Card, CardHeader, CardDescription, CardContent } from '@/components/ui/card';".into(),
        },
        ScannedComponent {
            id: "shadcn-comp-input".into(),
            name: "Input".into(),
            file_path: "src/components/ui/input.tsx".into(),
            import_path: "@/components/ui/input".into(),
            export_type: "named".into(),
            description: Some("shadcn/ui Input (pair with Label).".into()),
            props: vec![
                ComponentPropSpec { name: "placeholder".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("billing@acme.dev".into()) },
            ],
            story_file: None,
            storybook_id: Some("ui-input--default".into()),
            source_preview: "import { Input } from '@/components/ui/input';".into(),
        },
        ScannedComponent {
            id: "shadcn-comp-alert".into(),
            name: "Alert".into(),
            file_path: "src/components/ui/alert.tsx".into(),
            import_path: "@/components/ui/alert".into(),
            export_type: "named".into(),
            description: Some("shadcn/ui Alert callout (AlertTitle + AlertDescription).".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'default' | 'destructive'".into(), required: false, options: vec!["default".into(), "destructive".into()], default_value: Some("default".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Save 20% by switching to annual enterprise billing.".into()) },
            ],
            story_file: None,
            storybook_id: Some("ui-alert--default".into()),
            source_preview: "import { Alert, AlertTitle, AlertDescription } from '@/components/ui/alert';".into(),
        },
    ];

    let reference_tokens = vec![
        DesignToken { id: "shadcn-tok-bg".into(), name: "color/background".into(), css_var: "--background".into(), collection: "shadcn/ui".into(), token_type: "color".into(), value: "#09090B".into(), source_doc: "Preset: shadcn/ui".into() },
        DesignToken { id: "shadcn-tok-card".into(), name: "color/card".into(), css_var: "--card".into(), collection: "shadcn/ui".into(), token_type: "color".into(), value: "#18181B".into(), source_doc: "Preset: shadcn/ui".into() },
        DesignToken { id: "shadcn-tok-primary".into(), name: "color/primary".into(), css_var: "--primary".into(), collection: "shadcn/ui".into(), token_type: "color".into(), value: "#FAFAFA".into(), source_doc: "Preset: shadcn/ui".into() },
        DesignToken { id: "shadcn-tok-muted".into(), name: "color/muted-foreground".into(), css_var: "--muted-foreground".into(), collection: "shadcn/ui".into(), token_type: "color".into(), value: "#A1A1AA".into(), source_doc: "Preset: shadcn/ui".into() },
        DesignToken { id: "shadcn-tok-border".into(), name: "color/border".into(), css_var: "--border".into(), collection: "shadcn/ui".into(), token_type: "color".into(), value: "#27272A".into(), source_doc: "Preset: shadcn/ui".into() },
        DesignToken { id: "shadcn-tok-radius".into(), name: "radius/default".into(), css_var: "--radius".into(), collection: "shadcn/ui".into(), token_type: "dimension".into(), value: "8px".into(), source_doc: "Preset: shadcn/ui".into() },
    ];

    DesignSystemProfile {
        id: "shadcn-ui".into(),
        name: "shadcn/ui (Default)".into(),
        description: "Design System padrão New York/Default construído na spec shadcn Registry com Radix UI + Tailwind v4.".into(),
        brand_color: "#E4E4E7".into(),
        spec: "shadcn-registry".into(),
        registry_url: Some("https://ui.shadcn.com/r/registry.json".into()),
        package_scope: "@/components/ui".into(),
        utils_import: Some("@/lib/utils".into()),
        primitives: "radix-ui".into(),
        framework: "react".into(),
        styling: "tailwind".into(),
        prompt_guidelines: "- Prefira tokens semânticos shadcn (`bg-background`, `bg-card`, `text-foreground`, `text-muted-foreground`, `border-border`, `bg-primary`).\n- Em `Card`, sempre decomponha com `CardHeader`, `CardTitle`/`CardDescription` e `CardContent`.\n- Em `Input`, associe sempre um `<Label htmlFor=\"...\">`.\n- Em `Alert`, use `AlertTitle` e `AlertDescription`.".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry { version: "1.0".into(), framework: "react".into(), styling: "tailwind".into(), entries },
        reference_tokens,
        catalog_components,
    }
}

/// Preset 3: `Cupertino UI` — macOS HIG Design System built on **shadcn Registry + Base UI**!
fn preset_cupertino_ui() -> DesignSystemProfile {
    let entries = vec![
        CodeConnectEntry {
            id: "cup-btn-primary".into(),
            figma_component_key: Some("acme-ds:button-primary".into()),
            figma_name_pattern: "Button/Primary".into(),
            component_name: "Button".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("primary".into()), default_value: Some("primary".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Continue".into()) },
            ],
            slots: vec![],
            notes: Some("Cupertino UI macOS tinted primary button (Base UI)".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "cup-btn-secondary".into(),
            figma_component_key: Some("acme-ds:button-secondary".into()),
            figma_name_pattern: "Button/Secondary".into(),
            component_name: "Button".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("secondary".into()), default_value: Some("secondary".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Export PDF".into()) },
            ],
            slots: vec![],
            notes: Some("Cupertino UI macOS bevel secondary button".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "cup-badge".into(),
            figma_component_key: Some("acme-ds:badge-status".into()),
            figma_name_pattern: "Badge/Status".into(),
            component_name: "Badge".into(),
            import_path: "@/components/ui/badge".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![
                PropMapping { figma_prop: "tone".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("tinted".into()), default_value: Some("tinted".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Pro Active".into()) },
            ],
            slots: vec![],
            notes: Some("Cupertino UI translucent macOS badge".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "cup-input".into(),
            figma_component_key: Some("acme-ds:input-textfield".into()),
            figma_name_pattern: "Input/TextField".into(),
            component_name: "Input".into(),
            import_path: "@/components/ui/input".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![PropMapping { figma_prop: "placeholder".into(), code_prop: "placeholder".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("billing@acme.dev".into()) }],
            slots: vec![],
            notes: Some("Cupertino UI inset macOS field".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "cup-card".into(),
            figma_component_key: Some("acme-ds:card-metric".into()),
            figma_name_pattern: "Card/Metric".into(),
            component_name: "Card".into(),
            import_path: "@/components/ui/card".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![
                PropMapping { figma_prop: "title".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Monthly Spend".into()) },
                PropMapping { figma_prop: "value".into(), code_prop: "value".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("$2,480".into()) },
            ],
            slots: vec![],
            notes: Some("Cupertino UI vibrancy card panel".into()),
            source: "manual".into(),
        },
    ];

    let catalog_components = vec![
        ScannedComponent {
            id: "cup-comp-button".into(),
            name: "Button".into(),
            file_path: "src/components/ui/button.tsx".into(),
            import_path: "@/components/ui/button".into(),
            export_type: "named".into(),
            description: Some("Cupertino UI macOS Button (shadcn registry + Base UI render prop).".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'primary' | 'secondary' | 'ghost' | 'destructive'".into(), required: false, options: vec!["primary".into(), "secondary".into(), "ghost".into(), "destructive".into()], default_value: Some("primary".into()) },
                ComponentPropSpec { name: "size".into(), prop_type: "'sm' | 'md' | 'lg'".into(), required: false, options: vec!["sm".into(), "md".into(), "lg".into()], default_value: Some("md".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "ReactNode".into(), required: true, options: vec![], default_value: Some("Continue".into()) },
            ],
            story_file: None,
            storybook_id: None,
            source_preview: "import { Button } from '@/components/ui/button'; // Cupertino UI (shadcn + Base UI)".into(),
        },
        ScannedComponent {
            id: "cup-comp-badge".into(),
            name: "Badge".into(),
            file_path: "src/components/ui/badge.tsx".into(),
            import_path: "@/components/ui/badge".into(),
            export_type: "named".into(),
            description: Some("Cupertino UI macOS tinted status pill.".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'tinted' | 'solid' | 'outline'".into(), required: false, options: vec!["tinted".into(), "solid".into(), "outline".into()], default_value: Some("tinted".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Pro Active".into()) },
            ],
            story_file: None,
            storybook_id: None,
            source_preview: "import { Badge } from '@/components/ui/badge';".into(),
        },
        ScannedComponent {
            id: "cup-comp-card".into(),
            name: "Card".into(),
            file_path: "src/components/ui/card.tsx".into(),
            import_path: "@/components/ui/card".into(),
            export_type: "named".into(),
            description: Some("Cupertino UI translucent macOS surface card.".into()),
            props: vec![
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("Monthly Spend".into()) },
                ComponentPropSpec { name: "value".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("$2,480".into()) },
            ],
            story_file: None,
            storybook_id: None,
            source_preview: "import { Card } from '@/components/ui/card';".into(),
        },
        ScannedComponent {
            id: "cup-comp-input".into(),
            name: "Input".into(),
            file_path: "src/components/ui/input.tsx".into(),
            import_path: "@/components/ui/input".into(),
            export_type: "named".into(),
            description: Some("Cupertino UI macOS inset text field.".into()),
            props: vec![ComponentPropSpec { name: "placeholder".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("Search...".into()) }],
            story_file: None,
            storybook_id: None,
            source_preview: "import { Input } from '@/components/ui/input';".into(),
        },
        ScannedComponent {
            id: "cup-comp-segmented".into(),
            name: "SegmentedControl".into(),
            file_path: "src/components/ui/segmented-control.tsx".into(),
            import_path: "@/components/ui/segmented-control".into(),
            export_type: "named".into(),
            description: Some("Cupertino UI macOS segmented tab control powered by Base UI.".into()),
            props: vec![ComponentPropSpec { name: "value".into(), prop_type: "'day' | 'week' | 'month'".into(), required: false, options: vec!["day".into(), "week".into(), "month".into()], default_value: Some("week".into()) }],
            story_file: None,
            storybook_id: None,
            source_preview: "import { SegmentedControl } from '@/components/ui/segmented-control';".into(),
        },
    ];

    let reference_tokens = vec![
        DesignToken { id: "cup-accent".into(), name: "color/macos/accent-blue".into(), css_var: "--cupertino-accent".into(), collection: "Cupertino UI".into(), token_type: "color".into(), value: "#007AFF".into(), source_doc: "Preset: Cupertino UI".into() },
        DesignToken { id: "cup-surface".into(), name: "color/macos/window-bg".into(), css_var: "--cupertino-window".into(), collection: "Cupertino UI".into(), token_type: "color".into(), value: "#1C1C1E".into(), source_doc: "Preset: Cupertino UI".into() },
        DesignToken { id: "cup-card".into(), name: "color/macos/material-card".into(), css_var: "--cupertino-material".into(), collection: "Cupertino UI".into(), token_type: "color".into(), value: "#2C2C2E".into(), source_doc: "Preset: Cupertino UI".into() },
        DesignToken { id: "cup-radius".into(), name: "radius/macos/control".into(), css_var: "--cupertino-radius".into(), collection: "Cupertino UI".into(), token_type: "dimension".into(), value: "10px".into(), source_doc: "Preset: Cupertino UI".into() },
    ];

    DesignSystemProfile {
        id: "cupertino-ui".into(),
        name: "Cupertino UI".into(),
        description: "Design System inspirado no macOS/HIG construído sobre a especificação shadcn Registry + Base UI + Tailwind.".into(),
        brand_color: "#007AFF".into(),
        spec: "shadcn-registry".into(),
        registry_url: Some("https://www.cupertino-ui.com/r/registry.json".into()),
        package_scope: "@/components/ui".into(),
        utils_import: Some("@/lib/utils".into()),
        primitives: "base-ui".into(),
        framework: "react".into(),
        styling: "tailwind".into(),
        prompt_guidelines: "- Este Design System segue a estética macOS (Apple HIG) usando a arquitetura shadcn Registry com primitivos Base UI.\n- Use superfícies translúcidas (`backdrop-blur`), bordas hairline (`border-white/10`) e acento azul macOS (`#007AFF`).\n- Sempre use a prop `render` do Base UI para composição polimórfica (nunca `asChild` do Radix).\n- Componentes ausentes podem ser instalados do registry oficial Cupertino UI via shadcn CLI.".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry { version: "1.0".into(), framework: "react".into(), styling: "tailwind".into(), entries },
        reference_tokens,
        catalog_components,
    }
}

/// Preset 4: `Banco Laranja DS` — 100% Proprietary Brand Design System (aligned with LaranjaPay Showcase)
fn preset_banco_laranja() -> DesignSystemProfile {
    let entries = vec![
        CodeConnectEntry {
            id: "bl-btn-primary".into(),
            figma_component_key: Some("bl:btn:primary-md".into()),
            figma_name_pattern: "variant=Primary*".into(),
            component_name: "LaranjaButton".into(),
            import_path: "@banco-laranja/ui/Button".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-button--primary".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("brand".into()), default_value: Some("brand".into()) },
                PropMapping { figma_prop: "size".into(), code_prop: "size".into(), prop_type: "enum".into(), fixed_value: None, default_value: Some("md".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Confirmar Pix".into()) },
            ],
            slots: vec!["leadingIcon".into()],
            notes: Some("Botão institucional Laranja (#EC7000) com foco acessível WCAG AA".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-btn-secondary".into(),
            figma_component_key: Some("bl:btn:secondary-md".into()),
            figma_name_pattern: "variant=Secondary*".into(),
            component_name: "LaranjaButton".into(),
            import_path: "@banco-laranja/ui/Button".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-button--secondary".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("outline".into()), default_value: Some("outline".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Agendar".into()) },
            ],
            slots: vec![],
            notes: Some("Botão secundário institucional".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-btn-outline".into(),
            figma_component_key: Some("bl:btn:outline-md".into()),
            figma_name_pattern: "variant=Outline*".into(),
            component_name: "LaranjaButton".into(),
            import_path: "@banco-laranja/ui/Button".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-button--outline".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("outline".into()), default_value: Some("outline".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Saiba mais".into()) },
            ],
            slots: vec![],
            notes: Some("Botão contorno institucional laranja".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-btn-danger".into(),
            figma_component_key: Some("bl:btn:danger-md".into()),
            figma_name_pattern: "variant=Danger*".into(),
            component_name: "LaranjaButton".into(),
            import_path: "@banco-laranja/ui/Button".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-button--danger".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("danger".into()), default_value: Some("danger".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Bloquear".into()) },
            ],
            slots: vec![],
            notes: Some("Botão de ação crítica / bloqueio de segurança".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-tag-status".into(),
            figma_component_key: Some("bl:badge:brand".into()),
            figma_name_pattern: "tone=*".into(),
            component_name: "LaranjaTag".into(),
            import_path: "@banco-laranja/ui/Tag".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-tag--brand".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "tone".into(), code_prop: "tone".into(), prop_type: "enum".into(), fixed_value: Some("brand".into()), default_value: Some("brand".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Conta Prime".into()) },
            ],
            slots: vec![],
            notes: Some("Tag semântica do Banco Laranja DS (Success / Warning / Brand)".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-input".into(),
            figma_component_key: Some("bl:input:field".into()),
            figma_name_pattern: "LaranjaInput".into(),
            component_name: "LaranjaTextField".into(),
            import_path: "@banco-laranja/ui/TextField".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-textfield--default".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "label".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Chave Pix".into()) },
                PropMapping { figma_prop: "placeholder".into(), code_prop: "placeholder".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("CPF, e-mail ou chave aleatória".into()) },
            ],
            slots: vec![],
            notes: Some("Campo de formulário com suporte a máscaras bancárias e validação".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-kpi-card".into(),
            figma_component_key: Some("bl:card:surface".into()),
            figma_name_pattern: "LaranjaCard".into(),
            component_name: "LaranjaKpiCard".into(),
            import_path: "@banco-laranja/ui/KpiCard".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-kpicard--default".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "title".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Saldo / Fatura".into()) },
                PropMapping { figma_prop: "value".into(), code_prop: "value".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("R$ 48.920,45".into()) },
            ],
            slots: vec![],
            notes: Some("Card financeiro para indicadores, transações e valores monetários".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "bl-quick-action".into(),
            figma_component_key: Some("bl:tile:quick-action".into()),
            figma_name_pattern: "QuickActionTile".into(),
            component_name: "LaranjaQuickAction".into(),
            import_path: "@banco-laranja/ui/QuickAction".into(),
            export_type: "named".into(),
            storybook_id: Some("banco-laranja-quickaction--default".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "label".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Área Pix".into()) },
                PropMapping { figma_prop: "icon".into(), code_prop: "icon".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("pix".into()) },
            ],
            slots: vec!["icon".into()],
            notes: Some("Atalho rápido do SuperApp (Pix, Pagar, Cartões, Investir)".into()),
            source: "manual".into(),
        },
    ];

    let catalog_components = vec![
        ScannedComponent {
            id: "bl-comp-button".into(), name: "LaranjaButton".into(), file_path: "packages/ui/src/Button/LaranjaButton.tsx".into(), import_path: "@banco-laranja/ui/Button".into(), export_type: "named".into(),
            description: Some("Botão institucional do Banco Laranja DS com identidade #EC7000.".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'brand' | 'outline' | 'ghost' | 'danger'".into(), required: false, options: vec!["brand".into(), "outline".into(), "ghost".into(), "danger".into()], default_value: Some("brand".into()) },
                ComponentPropSpec { name: "size".into(), prop_type: "'sm' | 'md' | 'lg'".into(), required: false, options: vec!["sm".into(), "md".into(), "lg".into()], default_value: Some("md".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "ReactNode".into(), required: true, options: vec![], default_value: Some("Confirmar Pix".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-button--primary".into()),
            source_preview: "import { LaranjaButton } from '@banco-laranja/ui/Button';".into(),
        },
        ScannedComponent {
            id: "bl-comp-tag".into(), name: "LaranjaTag".into(), file_path: "packages/ui/src/Tag/LaranjaTag.tsx".into(), import_path: "@banco-laranja/ui/Tag".into(), export_type: "named".into(),
            description: Some("Tag de status e destaque institucional do Banco Laranja.".into()),
            props: vec![
                ComponentPropSpec { name: "tone".into(), prop_type: "'brand' | 'positive' | 'warning' | 'neutral'".into(), required: false, options: vec!["brand".into(), "positive".into(), "warning".into(), "neutral".into()], default_value: Some("brand".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Conta Prime".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-tag--brand".into()),
            source_preview: "import { LaranjaTag } from '@banco-laranja/ui/Tag';".into(),
        },
        ScannedComponent {
            id: "bl-comp-kpicard".into(), name: "LaranjaKpiCard".into(), file_path: "packages/ui/src/KpiCard/LaranjaKpiCard.tsx".into(), import_path: "@banco-laranja/ui/KpiCard".into(), export_type: "named".into(),
            description: Some("Card de resumo financeiro com tipografia tabular-nums.".into()),
            props: vec![
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Saldo Disponível".into()) },
                ComponentPropSpec { name: "value".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("R$ 48.920,45".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-kpicard--default".into()),
            source_preview: "import { LaranjaKpiCard } from '@banco-laranja/ui/KpiCard';".into(),
        },
        ScannedComponent {
            id: "bl-comp-textfield".into(), name: "LaranjaTextField".into(), file_path: "packages/ui/src/TextField/LaranjaTextField.tsx".into(), import_path: "@banco-laranja/ui/TextField".into(), export_type: "named".into(),
            description: Some("Campo de texto acessível do Banco Laranja DS.".into()),
            props: vec![
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Chave Pix".into()) },
                ComponentPropSpec { name: "placeholder".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("CPF, e-mail ou celular".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-textfield--default".into()),
            source_preview: "import { LaranjaTextField } from '@banco-laranja/ui/TextField';".into(),
        },
        ScannedComponent {
            id: "bl-comp-quickaction".into(), name: "LaranjaQuickAction".into(), file_path: "packages/ui/src/QuickAction/LaranjaQuickAction.tsx".into(), import_path: "@banco-laranja/ui/QuickAction".into(), export_type: "named".into(),
            description: Some("Tile de ação rápida com ícone vetorial do SuperApp LaranjaPay.".into()),
            props: vec![
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Área Pix".into()) },
                ComponentPropSpec { name: "icon".into(), prop_type: "'pix' | 'barcode' | 'card' | 'chart'".into(), required: false, options: vec!["pix".into(), "barcode".into(), "card".into(), "chart".into()], default_value: Some("pix".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-quickaction--default".into()),
            source_preview: "import { LaranjaQuickAction } from '@banco-laranja/ui/QuickAction';".into(),
        },
        ScannedComponent {
            id: "bl-comp-banner".into(), name: "LaranjaBanner".into(), file_path: "packages/ui/src/Banner/LaranjaBanner.tsx".into(), import_path: "@banco-laranja/ui/Banner".into(), export_type: "named".into(),
            description: Some("Banner promocional e de avisos institucionais Banco Laranja.".into()),
            props: vec![
                ComponentPropSpec { name: "tone".into(), prop_type: "'brand' | 'info' | 'warning'".into(), required: false, options: vec!["brand".into(), "info".into(), "warning".into()], default_value: Some("brand".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Ative o Cashback Turbo 5% no Pix Parcelado.".into()) },
            ],
            story_file: None, storybook_id: Some("banco-laranja-banner--brand".into()),
            source_preview: "import { LaranjaBanner } from '@banco-laranja/ui/Banner';".into(),
        },
    ];

    let reference_tokens = vec![
        DesignToken { id: "bl-tok-orange-500".into(), name: "color/brand/orange-500".into(), css_var: "--bl-orange-500".into(), collection: "Banco Laranja DS".into(), token_type: "color".into(), value: "#EC7000".into(), source_doc: "Preset: Banco Laranja DS".into() },
        DesignToken { id: "bl-tok-orange-600".into(), name: "color/brand/orange-600".into(), css_var: "--bl-orange-600".into(), collection: "Banco Laranja DS".into(), token_type: "color".into(), value: "#CC5E00".into(), source_doc: "Preset: Banco Laranja DS".into() },
        DesignToken { id: "bl-tok-navy-900".into(), name: "color/surface/navy-900".into(), css_var: "--bl-navy-900".into(), collection: "Banco Laranja DS".into(), token_type: "color".into(), value: "#141210".into(), source_doc: "Preset: Banco Laranja DS".into() },
        DesignToken { id: "bl-tok-surface-card".into(), name: "color/surface/card".into(), css_var: "--bl-surface-card".into(), collection: "Banco Laranja DS".into(), token_type: "color".into(), value: "#1F1B18".into(), source_doc: "Preset: Banco Laranja DS".into() },
        DesignToken { id: "bl-tok-radius-md".into(), name: "radius/md".into(), css_var: "--bl-radius-md".into(), collection: "Banco Laranja DS".into(), token_type: "dimension".into(), value: "12px".into(), source_doc: "Preset: Banco Laranja DS".into() },
    ];

    DesignSystemProfile {
        id: "banco-laranja".into(),
        name: "Banco Laranja DS".into(),
        description: "Stack 100% proprietária e independente do Banco Laranja (`@banco-laranja/ui`, CSS + Design Tokens `--bl-*`, zero shadcn/Tailwind/Radix).".into(),
        brand_color: "#EC7000".into(),
        spec: "proprietary-ds".into(),
        registry_url: None,
        package_scope: "@banco-laranja/ui".into(),
        utils_import: None,
        primitives: "proprietary".into(),
        framework: "react".into(),
        styling: "tokens_css".into(),
        prompt_guidelines: "- Stack 100% proprietária e independente: NÃO use Tailwind CSS, NÃO use shadcn/ui, NÃO use Radix UI.\n- O catálogo Banco Laranja é uma demonstração. Importe de `@banco-laranja/ui/*` somente quando o pacote estiver disponível no projeto. Caso contrário, use os componentes locais ou HTML semântico com os tokens de referência.\n- Estilize layouts extras apenas com CSS Modules / CSS padrão consumindo os Design Tokens `--bl-*` (`--bl-orange-500`, `--bl-navy-900`, `--bl-surface-card`, `--bl-radius-md`).\n- Garanta contraste mínimo WCAG AA em textos sobre fundo laranja `#EC7000`, use `font-variant-numeric: tabular-nums` e formatação monetária BRL (`R$`).".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry { version: "1.0".into(), framework: "react".into(), styling: "tokens_css".into(), entries },
        reference_tokens,
        catalog_components,
    }
}

/// Preset 5: `Material Design 3 (Google / MUI)` — 100% independent stack (`@mui/material` + `sx` + M3 tokens)
fn preset_material_design_3() -> DesignSystemProfile {
    let entries = vec![
        CodeConnectEntry {
            id: "m3-btn-primary".into(),
            figma_component_key: Some("acme-ds:button-primary".into()),
            figma_name_pattern: "Button/Primary".into(),
            component_name: "Button".into(),
            import_path: "@mui/material/Button".into(),
            export_type: "default".into(),
            storybook_id: Some("material-button--contained".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("contained".into()), default_value: Some("contained".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Continue".into()) },
            ],
            slots: vec!["startIcon".into(), "endIcon".into()],
            notes: Some("Material Design 3 Filled/Contained button".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "m3-btn-secondary".into(),
            figma_component_key: Some("acme-ds:button-secondary".into()),
            figma_name_pattern: "Button/Secondary".into(),
            component_name: "Button".into(),
            import_path: "@mui/material/Button".into(),
            export_type: "default".into(),
            storybook_id: Some("material-button--outlined".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("outlined".into()), default_value: Some("outlined".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Export PDF".into()) },
            ],
            slots: vec![],
            notes: Some("Material Design 3 Outlined button".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "m3-chip".into(),
            figma_component_key: Some("acme-ds:badge-status".into()),
            figma_name_pattern: "Badge/Status".into(),
            component_name: "Chip".into(),
            import_path: "@mui/material/Chip".into(),
            export_type: "default".into(),
            storybook_id: Some("material-chip--success".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "tone".into(), code_prop: "color".into(), prop_type: "enum".into(), fixed_value: Some("success".into()), default_value: Some("success".into()) },
                PropMapping { figma_prop: "label".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Pro Active".into()) },
            ],
            slots: vec![],
            notes: Some("Material 3 Chip (uses `label` prop instead of children)".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "m3-textfield".into(),
            figma_component_key: Some("acme-ds:input-textfield".into()),
            figma_name_pattern: "Input/TextField".into(),
            component_name: "TextField".into(),
            import_path: "@mui/material/TextField".into(),
            export_type: "default".into(),
            storybook_id: Some("material-textfield--outlined".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("outlined".into()), default_value: Some("outlined".into()) },
                PropMapping { figma_prop: "placeholder".into(), code_prop: "placeholder".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("billing@acme.dev".into()) },
            ],
            slots: vec![],
            notes: Some("Material 3 Outlined TextField".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "m3-card".into(),
            figma_component_key: Some("acme-ds:card-metric".into()),
            figma_name_pattern: "Card/Metric".into(),
            component_name: "Card".into(),
            import_path: "@mui/material/Card".into(),
            export_type: "default".into(),
            storybook_id: Some("material-card--outlined".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "variant".into(), code_prop: "variant".into(), prop_type: "enum".into(), fixed_value: Some("outlined".into()), default_value: Some("outlined".into()) },
                PropMapping { figma_prop: "title".into(), code_prop: "label".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Monthly Spend".into()) },
                PropMapping { figma_prop: "value".into(), code_prop: "value".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("$2,480".into()) },
            ],
            slots: vec!["CardContent".into(), "Typography".into()],
            notes: Some("Compose with <CardContent> and <Typography>".into()),
            source: "manual".into(),
        },
        CodeConnectEntry {
            id: "m3-alert".into(),
            figma_component_key: Some("external:unmapped-promo-banner".into()),
            figma_name_pattern: "PromoBanner/*".into(),
            component_name: "Alert".into(),
            import_path: "@mui/material/Alert".into(),
            export_type: "default".into(),
            storybook_id: Some("material-alert--warning".into()),
            prop_mappings: vec![
                PropMapping { figma_prop: "severity".into(), code_prop: "severity".into(), prop_type: "enum".into(), fixed_value: Some("warning".into()), default_value: Some("warning".into()) },
                PropMapping { figma_prop: "message".into(), code_prop: "children".into(), prop_type: "string".into(), fixed_value: None, default_value: Some("Save 20% by switching to annual enterprise billing.".into()) },
            ],
            slots: vec![],
            notes: Some("Material UI Alert with severity prop".into()),
            source: "manual".into(),
        },
    ];

    let catalog_components = vec![
        ScannedComponent {
            id: "m3-comp-button".into(), name: "Button".into(), file_path: "node_modules/@mui/material/Button/index.d.ts".into(), import_path: "@mui/material/Button".into(), export_type: "default".into(),
            description: Some("Google Material Design 3 Button (contained / outlined / text).".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'contained' | 'outlined' | 'text'".into(), required: false, options: vec!["contained".into(), "outlined".into(), "text".into()], default_value: Some("contained".into()) },
                ComponentPropSpec { name: "color".into(), prop_type: "'primary' | 'secondary' | 'error'".into(), required: false, options: vec!["primary".into(), "secondary".into(), "error".into()], default_value: Some("primary".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "ReactNode".into(), required: true, options: vec![], default_value: Some("Upgrade Plan".into()) },
            ],
            story_file: None, storybook_id: Some("material-button--contained".into()),
            source_preview: "import Button from '@mui/material/Button';\n\n<Button variant=\"contained\">Upgrade Plan</Button>".into(),
        },
        ScannedComponent {
            id: "m3-comp-chip".into(), name: "Chip".into(), file_path: "node_modules/@mui/material/Chip/index.d.ts".into(), import_path: "@mui/material/Chip".into(), export_type: "default".into(),
            description: Some("Material Design 3 Chip for status, filters, and tags.".into()),
            props: vec![
                ComponentPropSpec { name: "color".into(), prop_type: "'primary' | 'success' | 'warning' | 'default'".into(), required: false, options: vec!["primary".into(), "success".into(), "warning".into(), "default".into()], default_value: Some("success".into()) },
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Pro Active".into()) },
            ],
            story_file: None, storybook_id: Some("material-chip--success".into()),
            source_preview: "import Chip from '@mui/material/Chip';\n\n<Chip color=\"success\" label=\"Pro Active\" />".into(),
        },
        ScannedComponent {
            id: "m3-comp-card".into(), name: "Card".into(), file_path: "node_modules/@mui/material/Card/index.d.ts".into(), import_path: "@mui/material/Card".into(), export_type: "default".into(),
            description: Some("Material Design 3 Surface Card (elevated / filled / outlined).".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'elevation' | 'outlined'".into(), required: false, options: vec!["elevation".into(), "outlined".into()], default_value: Some("outlined".into()) },
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("Monthly Spend".into()) },
                ComponentPropSpec { name: "value".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("$2,480".into()) },
            ],
            story_file: None, storybook_id: Some("material-card--outlined".into()),
            source_preview: "import Card from '@mui/material/Card';\nimport CardContent from '@mui/material/CardContent';".into(),
        },
        ScannedComponent {
            id: "m3-comp-textfield".into(), name: "TextField".into(), file_path: "node_modules/@mui/material/TextField/index.d.ts".into(), import_path: "@mui/material/TextField".into(), export_type: "default".into(),
            description: Some("Material Design 3 TextField (outlined / filled).".into()),
            props: vec![
                ComponentPropSpec { name: "variant".into(), prop_type: "'outlined' | 'filled' | 'standard'".into(), required: false, options: vec!["outlined".into(), "filled".into(), "standard".into()], default_value: Some("outlined".into()) },
                ComponentPropSpec { name: "label".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("Billing Email".into()) },
                ComponentPropSpec { name: "placeholder".into(), prop_type: "string".into(), required: false, options: vec![], default_value: Some("billing@acme.dev".into()) },
            ],
            story_file: None, storybook_id: Some("material-textfield--outlined".into()),
            source_preview: "import TextField from '@mui/material/TextField';".into(),
        },
        ScannedComponent {
            id: "m3-comp-alert".into(), name: "Alert".into(), file_path: "node_modules/@mui/material/Alert/index.d.ts".into(), import_path: "@mui/material/Alert".into(), export_type: "default".into(),
            description: Some("Material Design 3 Alert banner (success / info / warning / error).".into()),
            props: vec![
                ComponentPropSpec { name: "severity".into(), prop_type: "'info' | 'success' | 'warning' | 'error'".into(), required: false, options: vec!["info".into(), "success".into(), "warning".into(), "error".into()], default_value: Some("warning".into()) },
                ComponentPropSpec { name: "children".into(), prop_type: "string".into(), required: true, options: vec![], default_value: Some("Save 20% by switching to annual enterprise billing.".into()) },
            ],
            story_file: None, storybook_id: Some("material-alert--warning".into()),
            source_preview: "import Alert from '@mui/material/Alert';".into(),
        },
    ];

    let reference_tokens = vec![
        DesignToken { id: "m3-primary".into(), name: "md/sys/color/primary".into(), css_var: "--md-sys-color-primary".into(), collection: "Material Design 3".into(), token_type: "color".into(), value: "#A8C7FA".into(), source_doc: "Preset: Material Design 3".into() },
        DesignToken { id: "m3-on-primary".into(), name: "md/sys/color/on-primary".into(), css_var: "--md-sys-color-on-primary".into(), collection: "Material Design 3".into(), token_type: "color".into(), value: "#062E6F".into(), source_doc: "Preset: Material Design 3".into() },
        DesignToken { id: "m3-surface".into(), name: "md/sys/color/surface".into(), css_var: "--md-sys-color-surface".into(), collection: "Material Design 3".into(), token_type: "color".into(), value: "#131314".into(), source_doc: "Preset: Material Design 3".into() },
        DesignToken { id: "m3-surface-container".into(), name: "md/sys/color/surface-container".into(), css_var: "--md-sys-color-surface-container".into(), collection: "Material Design 3".into(), token_type: "color".into(), value: "#1E1F20".into(), source_doc: "Preset: Material Design 3".into() },
        DesignToken { id: "m3-outline".into(), name: "md/sys/color/outline".into(), css_var: "--md-sys-color-outline".into(), collection: "Material Design 3".into(), token_type: "color".into(), value: "#8E918F".into(), source_doc: "Preset: Material Design 3".into() },
        DesignToken { id: "m3-shape-md".into(), name: "md/sys/shape/corner-medium".into(), css_var: "--md-sys-shape-corner-medium".into(), collection: "Material Design 3".into(), token_type: "dimension".into(), value: "12px".into(), source_doc: "Preset: Material Design 3".into() },
    ];

    DesignSystemProfile {
        id: "material-design-3".into(),
        name: "Material Design 3 (Google / MUI)".into(),
        description: "Stack Google Material Design 3 totalmente independente (`@mui/material`, `Stack`/`Box`, prop `sx`, tokens `--md-sys-*`, zero shadcn/Tailwind).".into(),
        brand_color: "#4285F4".into(),
        spec: "material-design".into(),
        registry_url: None,
        package_scope: "@mui/material".into(),
        utils_import: None,
        primitives: "material-ui".into(),
        framework: "react".into(),
        styling: "mui_sx".into(),
        prompt_guidelines: "- Stack Google Material Design 3 (MUI) 100% independente: NÃO use Tailwind CSS nem shadcn/ui.\n- Use componentes de layout `@mui/material/Stack`, `@mui/material/Box` e `@mui/material/Grid` com a prop `sx` baseada na grade de 8px (`gap: 3`, `p: 4`).\n- Use `Typography` com variantes M3 (`headlineSmall`, `titleMedium`, `bodyMedium`), `Chip` com prop `label`, `Button` com `variant=\"contained\" | \"outlined\"` e `Alert` com `severity`.\n- Respeite os tokens M3 (`--md-sys-color-*`, `theme.palette.*`).".into(),
        is_builtin: true,
        code_connect: CodeConnectRegistry { version: "1.0".into(), framework: "react".into(), styling: "mui_sx".into(), entries },
        reference_tokens,
        catalog_components,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multi_design_system_3_layer_modeling() {
        let mut store = DesignSystemStore::with_builtin_presets();
        assert_eq!(store.profiles.len(), 5);

        // Verify Banco Laranja DS is 100% independent of shadcn/Tailwind/Radix
        let bl = store.set_active("banco-laranja").unwrap();
        assert_eq!(bl.spec, "proprietary-ds");
        assert_eq!(bl.primitives, "proprietary");
        assert_eq!(bl.styling, "tokens_css");
        assert!(bl.build_acp_context_block().contains("DO NOT introduce shadcn, Tailwind, Radix"));

        // Verify Material Design 3 is 100% independent
        let m3 = store.set_active("material-design-3").unwrap();
        assert_eq!(m3.spec, "material-design");
        assert_eq!(m3.primitives, "material-ui");
        assert_eq!(m3.styling, "mui_sx");

        // Verify Cupertino UI uses shadcn Registry + Base UI
        let cupertino = store.set_active("cupertino-ui").unwrap();
        assert_eq!(cupertino.spec, "shadcn-registry");
        assert_eq!(cupertino.primitives, "base-ui");
        let acp_block = cupertino.build_acp_context_block();
        assert!(acp_block.contains("Base UI"));
        assert!(acp_block.contains("DO NOT use Radix `asChild`"));

        let created = store
            .create_profile(CreateDesignSystemInput {
                name: "Banco Laranja OpenCode".into(),
                description: "Versão shadcn registry do Banco Laranja".into(),
                brand_color: "#FF6200".into(),
                spec: "shadcn-registry".into(),
                registry_url: Some("https://ds.bancolaranja.internal/r/registry.json".into()),
                package_scope: "@/components/laranja".into(),
                utils_import: Some("@/lib/utils".into()),
                primitives: "base-ui".into(),
                styling: "tailwind".into(),
                prompt_guidelines: "Use tokens institucionais".into(),
                clone_from_id: Some("banco-laranja".into()),
            })
            .unwrap();

        assert_eq!(created.spec, "shadcn-registry");
        assert_eq!(created.primitives, "base-ui");
        assert!(created.code_connect.entries[0]
            .import_path
            .starts_with("@/components/laranja"));
    }
}
