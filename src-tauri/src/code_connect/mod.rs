//! Local Code Connect Registry (`figmify.connect.json`) — 100% independent of Figma Dev Mode.
//!
//! Maps Figma `componentKey`s and canonical names to React/TypeScript Design System components,
//! props and slots, with automatic repository component discovery.

mod metrics;
pub mod shadcn_match;
pub(crate) mod styles;

use crate::error::{AppError, AppResult};
use crate::figma::parser::{ComponentCatalogEntry, FigNode};
use crate::storybook::ScannedComponent;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropMapping {
    pub figma_prop: String,
    pub code_prop: String,
    pub prop_type: String,
    pub fixed_value: Option<String>,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeConnectEntry {
    pub id: String,
    pub figma_component_key: Option<String>,
    pub figma_name_pattern: String,
    pub component_name: String,
    pub import_path: String,
    /// "named" | "default"
    pub export_type: String,
    // Preserve legacy metadata when an existing binding is edited or exported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storybook_id: Option<String>,
    pub prop_mappings: Vec<PropMapping>,
    pub slots: Vec<String>,
    pub notes: Option<String>,
    /// "manual" | "auto_discovered" | "agent_suggested"
    pub source: String,
}

/// How a layer names its component. A variant is called "Style=Text, Icon=On" in the file, so the
/// set comes along: it is the name people recognize and the one the bindings use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComponentIdentity<'a> {
    pub name: &'a str,
    pub set: Option<&'a str>,
    pub key: Option<&'a str>,
}

impl<'a> ComponentIdentity<'a> {
    pub(crate) fn component(&self) -> &'a str {
        self.set.unwrap_or(self.name)
    }

    pub(crate) fn variant(&self) -> Option<&'a str> {
        self.set.map(|_| self.name)
    }

    /// Icons and logos have no React component to link. A small checkbox is also drawn with
    /// shapes, so a variant of a component that shadcn has is never an icon.
    pub(crate) fn is_icon(&self, node: &FigNode) -> bool {
        let control = self.set.is_some_and(|set| shadcn_match::classify_unmapped_shadcn_instance(set).is_some());
        self.key.is_some_and(|key| key.starts_with("shadcn:icon/"))
            || node.instance_ref.is_some() && !control && is_drawing(node)
    }
}

/// A small instance made only of shapes.
fn is_drawing(node: &FigNode) -> bool {
    const SHAPES: [&str; 7] = ["VECTOR", "BOOLEAN_OPERATION", "ELLIPSE", "RECTANGLE", "LINE", "STAR", "REGULAR_POLYGON"];
    let (mut drawn, mut pending) = (false, node.children.iter().collect::<Vec<_>>());
    while let Some(layer) = pending.pop() {
        let holder = matches!(layer.node_type.as_str(), "FRAME" | "GROUP");
        if !holder && !SHAPES.contains(&layer.node_type.as_str()) {
            return false;
        }
        drawn |= matches!(layer.node_type.as_str(), "VECTOR" | "BOOLEAN_OPERATION");
        pending.extend(&layer.children);
    }
    drawn && node.width.max(node.height) <= 64.0
}

/// The semantic IR and get_implementation_context must resolve the same component.
/// Normal frames and text with coincidentally matching names are not components.
pub(crate) fn component_identity(node: &FigNode) -> Option<ComponentIdentity<'_>> {
    let instance = node.instance_ref.as_ref();
    if instance.is_none()
        && !node.is_component_set
        && !matches!(node.node_type.as_str(), "SYMBOL" | "COMPONENT" | "INSTANCE")
    {
        return None;
    }
    let name = instance
        .and_then(|i| i.component_name.as_deref())
        .unwrap_or(&node.name);
    let key = node
        .component_key
        .as_deref()
        .or_else(|| instance?.component_key.as_deref());
    let set = instance.and_then(|i| i.set_name.as_deref());
    Some(ComponentIdentity { name, set, key })
}

impl CodeConnectEntry {
    /// Only mapped props belong on the target component. A layer override with
    /// no mapping may still be useful to the agent as separate design data.
    pub(crate) fn resolve_props(&self, node: &FigNode) -> (Map<String, Value>, Vec<&str>) {
        let mut props = Map::new();
        let mut defaults = Vec::new();
        for mapping in &self.prop_mappings {
            if mapping.code_prop.trim().is_empty() {
                continue;
            }
            let value = mapping
                .fixed_value
                .as_ref()
                .map(|v| Value::String(v.clone()))
                .or_else(|| {
                    node.instance_ref
                        .as_ref()?
                        .override_for(&mapping.figma_prop)
                        .filter(|value| !value.is_null())
                        .cloned()
                })
                .or_else(|| {
                    node.instance_ref
                        .as_ref()?
                        .component_prop_for(&mapping.figma_prop)
                        .filter(|value| !value.is_null())
                        .cloned()
                })
                .or_else(|| {
                    node.variant_properties
                        .get(&mapping.figma_prop)
                        .or_else(|| {
                            node.variant_properties
                                .iter()
                                .find(|(name, _)| name.eq_ignore_ascii_case(&mapping.figma_prop))
                                .map(|(_, value)| value)
                        })
                        .map(|v| Value::String(v.clone()))
                })
                .or_else(|| state_flag(node, mapping))
                .or_else(|| {
                    mapping.default_value.as_ref().map(|v| {
                        defaults.push(mapping.code_prop.as_str());
                        Value::String(v.clone())
                    })
                });
            if let Some(value) = value {
                props.insert(mapping.code_prop.clone(), value);
            }
        }
        (props, defaults)
    }
}

/// Figma kits often model a boolean such as `disabled` as one value of a `state` axis.
fn state_flag(node: &FigNode, mapping: &PropMapping) -> Option<Value> {
    if mapping.prop_type != "boolean" {
        return None;
    }
    node.variant_properties
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("state"))
        .filter(|(_, value)| value.eq_ignore_ascii_case(&mapping.figma_prop))
        .map(|_| Value::String("true".into()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeConnectRegistry {
    pub version: String,
    pub framework: String,
    pub styling: String,
    pub entries: Vec<CodeConnectEntry>,
}

impl Default for CodeConnectRegistry {
    fn default() -> Self {
        Self {
            version: "1.0".into(),
            framework: "react".into(),
            styling: "tailwind".into(),
            entries: Vec::new(),
        }
    }
}

impl CodeConnectRegistry {
    /// Mappings of the `AcmeDesignSystem.fig` fixture.
    #[cfg(test)]
    pub fn sample_acme_registry() -> Self {
        Self {
            version: "1.0".into(),
            framework: "react".into(),
            styling: "tailwind".into(),
            entries: vec![
                CodeConnectEntry {
                    id: "cc-btn-primary".into(),
                    figma_component_key: Some("shadcn-ui:button-primary".into()),
                    figma_name_pattern: "Button/Primary".into(),
                    component_name: "Button".into(),
                    import_path: "@/components/ui/Button".into(),
                    export_type: "named".into(),
                    storybook_id: None,
                    prop_mappings: vec![
                        PropMapping {
                            figma_prop: "variant".into(),
                            code_prop: "variant".into(),
                            prop_type: "enum".into(),
                            fixed_value: Some("primary".into()),
                            default_value: Some("primary".into()),
                        },
                        PropMapping {
                            figma_prop: "label".into(),
                            code_prop: "children".into(),
                            prop_type: "string".into(),
                            fixed_value: None,
                            default_value: Some("Continue".into()),
                        },
                    ],
                    slots: vec!["leftIcon".into(), "rightIcon".into()],
                    notes: Some("Primary brand action button".into()),
                    source: "manual".into(),
                },
                CodeConnectEntry {
                    id: "cc-btn-secondary".into(),
                    figma_component_key: Some("shadcn-ui:button-secondary".into()),
                    figma_name_pattern: "Button/Secondary".into(),
                    component_name: "Button".into(),
                    import_path: "@/components/ui/Button".into(),
                    export_type: "named".into(),
                    storybook_id: None,
                    prop_mappings: vec![
                        PropMapping {
                            figma_prop: "variant".into(),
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
                            default_value: Some("Cancel".into()),
                        },
                    ],
                    slots: vec![],
                    notes: Some("Secondary outlined button".into()),
                    source: "manual".into(),
                },
                CodeConnectEntry {
                    id: "cc-badge-status".into(),
                    figma_component_key: Some("shadcn-ui:badge-status".into()),
                    figma_name_pattern: "Badge/Status".into(),
                    component_name: "StatusBadge".into(),
                    import_path: "@/components/ui/StatusBadge".into(),
                    export_type: "named".into(),
                    storybook_id: None,
                    prop_mappings: vec![
                        PropMapping {
                            figma_prop: "tone".into(),
                            code_prop: "tone".into(),
                            prop_type: "enum".into(),
                            fixed_value: Some("success".into()),
                            default_value: Some("success".into()),
                        },
                        PropMapping {
                            figma_prop: "label".into(),
                            code_prop: "children".into(),
                            prop_type: "string".into(),
                            fixed_value: None,
                            default_value: Some("Active".into()),
                        },
                    ],
                    slots: vec![],
                    notes: Some("Semantic pill indicator".into()),
                    source: "manual".into(),
                },
                CodeConnectEntry {
                    id: "cc-input-textfield".into(),
                    figma_component_key: Some("shadcn-ui:input-textfield".into()),
                    figma_name_pattern: "Input/TextField".into(),
                    component_name: "TextField".into(),
                    import_path: "@/components/ui/TextField".into(),
                    export_type: "named".into(),
                    storybook_id: None,
                    prop_mappings: vec![PropMapping {
                        figma_prop: "placeholder".into(),
                        code_prop: "placeholder".into(),
                        prop_type: "string".into(),
                        fixed_value: None,
                        default_value: Some("Enter value...".into()),
                    }],
                    slots: vec![],
                    notes: Some("Accessible labeled input field".into()),
                    source: "manual".into(),
                },
                CodeConnectEntry {
                    id: "cc-card-metric".into(),
                    figma_component_key: Some("shadcn-ui:card-metric".into()),
                    figma_name_pattern: "Card/Metric".into(),
                    component_name: "MetricCard".into(),
                    import_path: "@/components/ui/MetricCard".into(),
                    export_type: "named".into(),
                    storybook_id: None,
                    prop_mappings: vec![
                        PropMapping {
                            figma_prop: "title".into(),
                            code_prop: "label".into(),
                            prop_type: "string".into(),
                            fixed_value: None,
                            default_value: Some("Metric".into()),
                        },
                        PropMapping {
                            figma_prop: "value".into(),
                            code_prop: "value".into(),
                            prop_type: "string".into(),
                            fixed_value: None,
                            default_value: Some("0".into()),
                        },
                    ],
                    slots: vec![],
                    notes: Some("KPI summary card".into()),
                    source: "manual".into(),
                },
            ],
        }
    }

    /// A binding made for one variant wins over the one of its set.
    pub(crate) fn find_component(&self, identity: ComponentIdentity<'_>) -> Option<&CodeConnectEntry> {
        self.find_match(identity.key, identity.name)
            .or_else(|| self.find_match(None, identity.set?))
    }

    /// Match a Figma component instance by `componentKey` first, then exact name, then prefix/wildcard.
    pub fn find_match(
        &self,
        component_key: Option<&str>,
        figma_name: &str,
    ) -> Option<&CodeConnectEntry> {
        if let Some(key) = component_key {
            if let Some(found) = self
                .entries
                .iter()
                .find(|e| e.figma_component_key.as_deref() == Some(key))
            {
                return Some(found);
            }
            // Variant symbols in a ComponentSet carry keys like "shadcn:button/default/default"
            // under their set's base key "shadcn:button". Match that explicit base key cleanly.
            if let Some(found) = self.entries.iter().find(|e| {
                e.figma_component_key.as_deref().is_some_and(|ekey| {
                    !ekey.is_empty()
                        && key
                            .strip_prefix(ekey)
                            .is_some_and(|rest| rest.starts_with('/'))
                })
            }) {
                return Some(found);
            }
        }

        let needle = figma_name.trim().to_lowercase();
        if let Some(found) = self
            .entries
            .iter()
            .find(|e| e.figma_name_pattern.trim().to_lowercase() == needle)
        {
            return Some(found);
        }

        // Wildcard prefix match (e.g., "Button/*")
        self.entries.iter().find(|e| {
            let pat = e.figma_name_pattern.trim().to_lowercase();
            if let Some(prefix) = pat.strip_suffix('*') {
                needle.starts_with(prefix)
            } else {
                false
            }
        })
    }

    pub fn upsert_entry(&mut self, mut entry: CodeConnectEntry) -> CodeConnectEntry {
        if entry.id.is_empty() {
            entry.id = format!("cc-{}", &Uuid::new_v4().to_string()[..8]);
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.id == entry.id) {
            *existing = entry.clone();
        } else {
            self.entries.push(entry.clone());
        }
        entry
    }

    pub fn remove_entry(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() < before
    }

    /// Load `figmify.connect.json` from a repository directory if it exists.
    pub fn load_from_repo(repo_dir: &Path) -> AppResult<Option<Self>> {
        // A cloned repository must not make the app read through a link to a file outside it.
        let path = crate::acp::files::scoped_entry(repo_dir, "figmify.connect.json").map_err(|error| {
            let linked = std::fs::symlink_metadata(repo_dir.join("figmify.connect.json"))
                .is_ok_and(|meta| meta.is_symlink());
            AppError::InvalidInput(if linked {
                "O arquivo figmify.connect.json do projeto precisa ser um arquivo comum, não um link."
                    .into()
            } else {
                error
            })
        })?;
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&path)?;
        let parsed: Self = serde_json::from_str(&raw)?;
        Ok(Some(parsed))
    }

    /// Save `figmify.connect.json` to a repository directory.
    pub fn save_to_repo(&self, repo_dir: &Path) -> AppResult<String> {
        let pretty = serde_json::to_string_pretty(self)?;
        let path = crate::acp::files::write_scoped_file(repo_dir, "figmify.connect.json", &pretty)
            .map_err(AppError::InvalidInput)?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Auto-discover candidate Code Connect mappings by matching loaded Figma components
    /// against scanned React/TypeScript components from the target repository.
    pub fn auto_discover(
        &self,
        figma_components: &[ComponentCatalogEntry],
        repo_components: &[ScannedComponent],
    ) -> Vec<CodeConnectEntry> {
        let mut suggestions = Vec::new();

        for fc in figma_components {
            if self
                .find_match(fc.component_key.as_deref(), &fc.name)
                .is_some()
            {
                continue;
            }

            let fig_segments: Vec<String> = fc
                .name
                .split(&['/', '-', '_', ' '][..])
                .filter(|s| !s.is_empty())
                .map(|s| s.to_lowercase())
                .collect();
            let fig_joined = fig_segments.join("");
            let fig_base = fig_segments.first().cloned().unwrap_or_default();

            let matched_repo = repo_components.iter().find(|rc| {
                let rname = rc.name.to_lowercase();
                rname == fig_joined
                    || rname == fig_base
                    || fig_joined.contains(&rname)
                    || rname.contains(&fig_base) && fig_base.len() >= 4
            });

            if let Some(rc) = matched_repo {
                let mut prop_mappings = Vec::new();
                // If Figma name looks like `Button/Primary`, auto-map second segment as `variant` if prop exists
                if fig_segments.len() >= 2 {
                    if let Some(variant_prop) = rc.props.iter().find(|p| {
                        p.name == "variant" || p.name == "tone" || p.name == "size"
                    }) {
                        prop_mappings.push(PropMapping {
                            figma_prop: variant_prop.name.clone(),
                            code_prop: variant_prop.name.clone(),
                            prop_type: "enum".into(),
                            fixed_value: Some(fig_segments[1].clone()),
                            default_value: variant_prop.default_value.clone(),
                        });
                    }
                }
                for p in rc.props.iter().take(4) {
                    if prop_mappings.iter().any(|m| m.code_prop == p.name) {
                        continue;
                    }
                    prop_mappings.push(PropMapping {
                        figma_prop: p.name.clone(),
                        code_prop: p.name.clone(),
                        prop_type: p.prop_type.clone(),
                        fixed_value: None,
                        default_value: p.default_value.clone(),
                    });
                }

                suggestions.push(CodeConnectEntry {
                    id: format!("cc-auto-{}", &Uuid::new_v4().to_string()[..8]),
                    figma_component_key: fc.component_key.clone(),
                    figma_name_pattern: fc.name.clone(),
                    component_name: rc.name.clone(),
                    import_path: rc.import_path.clone(),
                    export_type: rc.export_type.clone(),
                    storybook_id: None,
                    prop_mappings,
                    slots: vec![],
                    notes: Some(format!(
                        "Auto-discovered from {}",
                        rc.file_path
                    )),
                    source: "auto_discovered".into(),
                });
            }
        }

        suggestions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_is_linked_by_the_name_of_its_set_unless_it_has_its_own_binding() {
        let mut registry = CodeConnectRegistry::sample_acme_registry();
        let mut entry = registry.entries[0].clone();
        entry.figma_component_key = None;
        entry.figma_name_pattern = "Botão".into();
        entry.component_name = "Whole".into();
        let mut pinned = entry.clone();
        pinned.figma_name_pattern = "Style=Text, Icon=On".into();
        pinned.component_name = "Pinned".into();
        registry.entries = vec![entry, pinned];
        let find = |name, set| {
            registry.find_component(ComponentIdentity { name, set, key: Some("file:key") }).map(|e| e.component_name.as_str())
        };
        assert_eq!(find("Style=Text, Icon=Off", Some("Botão")), Some("Whole"));
        assert_eq!(find("Style=Text, Icon=On", Some("Botão")), Some("Pinned"));
        assert_eq!(find("Style=Text, Icon=Off", None), None);
    }

    #[test]
    fn a_figma_state_axis_turns_on_the_boolean_prop_with_the_same_name() {
        let doc = crate::editor::create_blank_document(
            "Kit.ds.fig".into(),
            crate::figma::parser::DocumentRole::DesignSystem,
            None,
        );
        let mut node = doc.pages[0].children[0].clone();
        let entry = CodeConnectEntry {
            prop_mappings: vec![PropMapping {
                figma_prop: "disabled".into(),
                code_prop: "disabled".into(),
                prop_type: "boolean".into(),
                fixed_value: None,
                default_value: Some("false".into()),
            }],
            ..CodeConnectRegistry::sample_acme_registry().entries.remove(0)
        };
        for (state, expected) in [("Disabled", "true"), ("default", "false")] {
            node.variant_properties = [("state".into(), state.into())].into();
            let (props, defaults) = entry.resolve_props(&node);
            assert_eq!(props["disabled"], Value::String(expected.into()), "{state}");
            assert_eq!(defaults.is_empty(), expected == "true");
        }
    }

    #[test]
    fn editing_the_returned_mapping_reuses_the_assigned_id() {
        let mut registry = CodeConnectRegistry::default();
        let mut draft = CodeConnectRegistry::sample_acme_registry().entries.remove(0);
        draft.id.clear();
        let mut saved = registry.upsert_entry(draft);
        assert!(!saved.id.is_empty());
        saved.component_name = "NewButton".into();
        registry.upsert_entry(saved.clone());
        assert_eq!(registry.entries.len(), 1);
        assert_eq!(registry.entries[0].id, saved.id);
        assert_eq!(registry.entries[0].component_name, "NewButton");
    }

    #[test]
    fn exporting_replaces_the_file_instead_of_truncating_it() {
        let repo = tempfile::tempdir().unwrap();
        let path = repo.path().join("figmify.connect.json");
        let peer = repo.path().join("peer.json");
        std::fs::write(&peer, "original").unwrap();
        std::fs::hard_link(&peer, &path).unwrap();

        CodeConnectRegistry::sample_acme_registry().save_to_repo(repo.path()).unwrap();

        assert_eq!(std::fs::read_to_string(&peer).unwrap(), "original");
        assert!(CodeConnectRegistry::load_from_repo(repo.path()).unwrap().is_some());
    }

    #[test]
    fn test_code_connect_priority_matching() {
        let reg = CodeConnectRegistry::sample_acme_registry();
        let m1 = reg
            .find_match(Some("shadcn-ui:button-primary"), "Renamed Button")
            .unwrap();
        assert_eq!(m1.component_name, "Button");

        let m2 = reg.find_match(None, "card/metric").unwrap();
        assert_eq!(m2.component_name, "MetricCard");

        assert!(reg
            .find_match(Some("unknown"), "PromoBanner/AnnualDiscount")
            .is_none());
    }
    #[cfg(unix)]
    #[test]
    fn a_linked_export_is_not_loaded() {
        let repo = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        CodeConnectRegistry::sample_acme_registry().save_to_repo(other.path()).unwrap();
        let link = repo.path().join("figmify.connect.json");
        for target in ["figmify.connect.json", "missing.json"] {
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(other.path().join(target), &link).unwrap();
            let error = CodeConnectRegistry::load_from_repo(repo.path()).unwrap_err().to_string();
            assert!(error.contains("figmify.connect.json"), "{error}");
        }
        std::fs::remove_file(&link).unwrap();
        assert!(CodeConnectRegistry::load_from_repo(repo.path()).unwrap().is_none());
    }

    #[test]
    fn a_missing_repository_is_not_reported_as_a_link() {
        let repo = tempfile::tempdir().unwrap();
        let error = CodeConnectRegistry::load_from_repo(&repo.path().join("gone")).unwrap_err().to_string();
        assert!(!error.contains("link"), "{error}");
    }
}
