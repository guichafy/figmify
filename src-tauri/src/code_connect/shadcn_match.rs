//! Community shadcn/ui Figma kit auto-discovery (Obra, shadcncraft, Pietro Schirano,
//! Sitsiilia Bergmann) and read-only unmapped component classification (`OC /` vs `@shadcn/*`).

use crate::code_connect::{CodeConnectEntry, CodeConnectRegistry, PropMapping};
use crate::figma::parser::{FigNode, ParsedFigDocument};
use crate::storybook::ScannedComponent;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmappedHint {
    /// "obra_custom" | "shadcn_registry_item"
    pub suggested_kind: String,
    pub suggested_item: Option<String>,
    pub note: String,
}

const COMMUNITY_PREFIXES: &[&str] = &[
    "primitives",
    "ui",
    "components",
    "forms",
    "inputs",
    "navigation",
    "feedback",
    "overlays",
    "data display",
    "data-display",
    "shadcn",
    "base",
    "elements",
    "layout",
    "surfaces",
];

const OFFICIAL_SHADCN_ITEMS: &[&str] = &[
    "accordion",
    "alert",
    "alert-dialog",
    "aspect-ratio",
    "avatar",
    "badge",
    "breadcrumb",
    "button",
    "calendar",
    "card",
    "carousel",
    "chart",
    "checkbox",
    "collapsible",
    "combobox",
    "command",
    "context-menu",
    "data-table",
    "date-picker",
    "dialog",
    "drawer",
    "dropdown-menu",
    "form",
    "hover-card",
    "input",
    "input-otp",
    "label",
    "menubar",
    "navigation-menu",
    "pagination",
    "popover",
    "progress",
    "radio-group",
    "resizable",
    "scroll-area",
    "select",
    "separator",
    "sheet",
    "sidebar",
    "skeleton",
    "slider",
    "sonner",
    "switch",
    "table",
    "tabs",
    "textarea",
    "toast",
    "toggle",
    "toggle-group",
    "tooltip",
];

fn is_obra_custom_name(raw_name: &str) -> bool {
    raw_name
        .split('/')
        .any(|seg| seg.trim().eq_ignore_ascii_case("oc"))
}

fn compact_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn to_kebab(s: &str) -> String {
    let mut out = String::new();
    let mut prev_lower_or_digit = false;
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower_or_digit {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
            prev_lower_or_digit = false;
        }
    }
    out.trim_matches('-').to_string()
}

/// Normalize community shadcn Figma component names (stripping organizational folders like
/// `Primitives/`, `UI /`, `Overlays /`). Returns `None` for Obra custom (`OC / ...`) layers.
pub fn normalize_shadcn_figma_name(raw_name: &str) -> Option<String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() || is_obra_custom_name(trimmed) {
        return None;
    }
    let mut segments: Vec<&str> = trimmed
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    while segments.len() > 1 {
        let head = segments[0].to_lowercase();
        if COMMUNITY_PREFIXES.contains(&head.as_str()) {
            segments.remove(0);
        } else {
            break;
        }
    }
    let stem = segments
        .first()
        .copied()
        .unwrap_or(trimmed)
        .split(',')
        .next()
        .unwrap_or(trimmed)
        .trim();
    if stem.is_empty() || stem.contains('=') {
        return None;
    }
    Some(stem.to_string())
}

/// Read-only diagnostic classification for unmapped instances from community shadcn `.fig` kits.
pub fn classify_unmapped_shadcn_instance(figma_name: &str) -> Option<UnmappedHint> {
    if is_obra_custom_name(figma_name) {
        return Some(UnmappedHint {
            suggested_kind: "obra_custom".into(),
            suggested_item: None,
            note: "Camada exclusiva do kit Obra (`OC /`). Vincule a um componente local do projeto."
                .into(),
        });
    }
    let normalized = normalize_shadcn_figma_name(figma_name)?;
    let kebab = to_kebab(&normalized);
    let compact = compact_alnum(&normalized);
    let matched_slug = OFFICIAL_SHADCN_ITEMS
        .iter()
        .copied()
        .find(|slug| *slug == kebab || compact_alnum(slug) == compact)?;
    Some(UnmappedHint {
        suggested_kind: "shadcn_registry_item".into(),
        suggested_item: Some(format!("@shadcn/{matched_slug}")),
        note: format!(
            "Componente oficial shadcn ainda ausente no projeto. Instale `@shadcn/{matched_slug}` em Code."
        ),
    })
}

fn map_figma_prop_synonym(figma_prop: &str) -> Option<&'static str> {
    match figma_prop.trim().to_lowercase().as_str() {
        "variant" | "type" | "style" | "appearance" => Some("variant"),
        "size" => Some("size"),
        "disabled" | "isdisabled" => Some("disabled"),
        "checked" | "selected" | "ischecked" => Some("checked"),
        "label" | "title" | "text" => Some("children"),
        "placeholder" => Some("placeholder"),
        "required" => Some("required"),
        "orientation" => Some("orientation"),
        "active" => Some("active"),
        "density" => Some("density"),
        _ => None,
    }
}

fn collect_node_prop_names(documents: &[ParsedFigDocument]) -> HashMap<String, Vec<String>> {
    let mut props_by_identity: HashMap<String, Vec<String>> = HashMap::new();
    fn walk(node: &FigNode, out: &mut HashMap<String, Vec<String>>) {
        if node.is_component_set
            || matches!(node.node_type.as_str(), "SYMBOL" | "COMPONENT" | "INSTANCE")
        {
            let mut names: Vec<String> = Vec::new();
            for k in node.variant_properties.keys() {
                if !names.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                    names.push(k.clone());
                }
            }
            for def in &node.component_prop_defs {
                if !names.iter().any(|x| x.eq_ignore_ascii_case(&def.name)) {
                    names.push(def.name.clone());
                }
            }
            if let Some(ref iref) = node.instance_ref {
                for k in iref.component_prop_values.keys() {
                    if !names.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                        names.push(k.clone());
                    }
                }
            }
            if !names.is_empty() {
                if let Some(ref key) = node.component_key {
                    out.entry(format!("key:{key}")).or_default().extend(names.clone());
                }
                if let Some(set) = node.instance_ref.as_ref().and_then(|link| link.set_name.as_ref()) {
                    out.entry(format!("name:{}", set.to_lowercase())).or_default().extend(names.clone());
                }
                out.entry(format!("name:{}", node.name.to_lowercase()))
                    .or_default()
                    .extend(names);
            }
        }
        for c in &node.children {
            walk(c, out);
        }
    }
    for doc in documents {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            walk(p, &mut props_by_identity);
        }
    }
    props_by_identity
}

/// Sets used on the pages but kept only in the hidden library of the file, out of the catalog.
fn sets_in_use(doc: &ParsedFigDocument) -> BTreeSet<&str> {
    let mut sets = BTreeSet::new();
    let mut pending: Vec<_> = doc.pages.iter().collect();
    while let Some(node) = pending.pop() {
        pending.extend(&node.children);
        sets.extend(node.instance_ref.as_ref().and_then(|link| link.set_name.as_deref()));
    }
    sets
}

/// Auto-discover Code Connect entries for community shadcn `.fig` kits against confirmed
/// components in the repository / active profile without ever overwriting existing entries
/// or fabricating non-existent components or props.
pub fn discover_shadcn_entries(
    documents: &[ParsedFigDocument],
    existing: &CodeConnectRegistry,
    confirmed_components: &[ScannedComponent],
) -> Vec<CodeConnectEntry> {
    let mut suggestions = Vec::new();
    let mut seen_patterns: HashSet<String> = HashSet::new();
    let node_props = collect_node_prop_names(documents);

    for doc in documents {
        let catalog = doc.components.iter()
            .map(|c| (c.name.as_str(), c.component_key.as_ref(), c.variant_properties.as_slice(), c.is_component_set));
        for (name, key, variant_properties, is_set) in catalog.chain(sets_in_use(doc).into_iter().map(|set| (set, None, &[][..], true))) {
            if existing
                .find_match(key.map(String::as_str), name)
                .is_some()
            {
                continue;
            }
            if key
                .is_some_and(|k| k.starts_with("shadcn:icon/"))
            {
                continue;
            }
            let Some(normalized) = normalize_shadcn_figma_name(name) else {
                continue;
            };
            // Kits shorten the name of the control. Without states, "Check" is only an icon.
            let norm_compact = match compact_alnum(&normalized).as_str() {
                "check" if is_set => "checkbox".to_string(),
                other => other.to_string(),
            };
            if norm_compact.is_empty() {
                continue;
            }
            let Some(rc) = confirmed_components
                .iter()
                .find(|c| compact_alnum(&c.name) == norm_compact)
            else {
                continue;
            };
            if !seen_patterns.insert(name.to_lowercase()) {
                continue;
            }

            let mut figma_props: Vec<String> = variant_properties.to_vec();
            if let Some(key) = key {
                if let Some(extra) = node_props.get(&format!("key:{key}")) {
                    for p in extra {
                        if !figma_props.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                            figma_props.push(p.clone());
                        }
                    }
                }
            }
            if let Some(extra) = node_props.get(&format!("name:{}", name.to_lowercase())) {
                for p in extra {
                    if !figma_props.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                        figma_props.push(p.clone());
                    }
                }
            }

            let mut prop_mappings: Vec<PropMapping> = Vec::new();
            for fp in &figma_props {
                let candidate_code_prop = map_figma_prop_synonym(fp).unwrap_or(fp.as_str());
                let Some(confirmed_prop) = rc
                    .props
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(candidate_code_prop))
                else {
                    continue;
                };
                if prop_mappings
                    .iter()
                    .any(|m| m.code_prop == confirmed_prop.name)
                {
                    continue;
                }
                prop_mappings.push(PropMapping {
                    figma_prop: fp.clone(),
                    code_prop: confirmed_prop.name.clone(),
                    prop_type: if !confirmed_prop.options.is_empty() {
                        "enum".into()
                    } else {
                        confirmed_prop.prop_type.clone()
                    },
                    fixed_value: None,
                    default_value: confirmed_prop.default_value.clone(),
                });
            }

            suggestions.push(CodeConnectEntry {
                id: format!("cc-shadcn-{}", &Uuid::new_v4().to_string()[..8]),
                figma_component_key: key.cloned(),
                figma_name_pattern: name.to_owned(),
                component_name: rc.name.clone(),
                import_path: rc.import_path.clone(),
                export_type: rc.export_type.clone(),
                storybook_id: None,
                prop_mappings,
                slots: vec![],
                notes: Some(format!(
                    "Descoberto automaticamente para kit shadcn ({})",
                    rc.file_path
                )),
                source: "auto_discovered".into(),
            });
        }
    }

    suggestions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_connect::PropMapping;
    use crate::editor::create_blank_document;
    use crate::figma::parser::{ComponentCatalogEntry, ComponentPropDef, DocumentRole, InstanceRef};
    use crate::storybook::ComponentPropSpec;
    use serde_json::json;
    use std::collections::HashMap;

    fn make_confirmed_comp(name: &str, import_path: &str, props: &[&str]) -> ScannedComponent {
        ScannedComponent {
            id: format!("repo-{}", name.to_lowercase()),
            name: name.into(),
            file_path: format!("src/components/ui/{}.tsx", name.to_lowercase()),
            import_path: import_path.into(),
            export_type: "named".into(),
            description: None,
            props: props
                .iter()
                .map(|p| ComponentPropSpec {
                    name: (*p).into(),
                    prop_type: "string".into(),
                    required: false,
                    options: vec![],
                    default_value: None,
                })
                .collect(),
            source_preview: String::new(),
        }
    }

    #[test]
    fn the_set_of_an_instance_from_a_hidden_library_is_suggested() {
        let mut doc = create_blank_document("Tela.fig".into(), DocumentRole::Screen, None);
        let mut inst = doc.pages[0].children[0].clone();
        inst.node_type = "INSTANCE".into();
        inst.variant_properties = HashMap::from([("State".into(), "On".into())]);
        inst.instance_ref = Some(InstanceRef {
            symbol_id: None,
            component_key: None,
            component_name: Some("State=On".into()),
            set_name: Some("Check".into()),
            resolution: "local".into(),
            source_doc_id: None,
            overrides: HashMap::new(),
            component_prop_values: HashMap::new(),
        });
        doc.pages[0].children = vec![inst];
        doc.components.clear();
        let none = CodeConnectRegistry { entries: vec![], ..CodeConnectRegistry::sample_acme_registry() };
        let checkbox = make_confirmed_comp("Checkbox", "@/components/ui/checkbox", &["checked"]);
        let found = discover_shadcn_entries(&[doc], &none, &[checkbox]);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].figma_name_pattern.as_str(), found[0].component_name.as_str()), ("Check", "Checkbox"));
    }

    #[test]
    fn community_kits_auto_discover_confirmed_components_and_separate_obra_custom_and_missing_registry_items() {
        let mut doc = create_blank_document("CommunityKit.fig".into(), DocumentRole::DesignSystem, None);
        let base_node = doc.pages[0].children[0].clone();

        let make_inst = |id: &str, name: &str, key: &str, vprops: &[(&str, &str)], pdefs: Vec<ComponentPropDef>| {
            let mut n = base_node.clone();
            n.id = id.into();
            n.name = name.into();
            n.node_type = "INSTANCE".into();
            n.component_key = Some(key.into());
            n.variant_properties = vprops.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
            n.component_prop_defs = pdefs;
            n.instance_ref = Some(InstanceRef {
                symbol_id: None,
                component_key: Some(key.into()),
                component_name: Some(name.into()),
                set_name: None,
                resolution: "unresolved_external".into(),
                source_doc_id: None,
                overrides: HashMap::new(),
                component_prop_values: HashMap::new(),
            });
            n
        };

        doc.pages[0].children = vec![
            make_inst(
                "1:50",
                "Primitives/Button",
                "kit:btn",
                &[("Variant", "Outline"), ("Size", "sm")],
                vec![ComponentPropDef {
                    id: "1:1".into(),
                    name: "Disabled".into(),
                    prop_type: "BOOLEAN".into(),
                    default_value: json!(false),
                    preferred_values: vec![],
                }],
            ),
            make_inst("1:51", "UI / Input", "kit:inp", &[("State", "default")], vec![
                ComponentPropDef {
                    id: "1:2".into(),
                    name: "Placeholder".into(),
                    prop_type: "TEXT".into(),
                    default_value: json!("Search..."),
                    preferred_values: vec![],
                },
            ]),
            make_inst("1:52", "OC / Timeline", "obra:timeline", &[], vec![]),
            make_inst("1:53", "Overlays / Accordion", "kit:accordion", &[], vec![]),
        ];
        doc.components = vec![
            ComponentCatalogEntry {
                doc_id: doc.id.clone(),
                doc_name: doc.name.clone(),
                node_id: "1:50".into(),
                name: "Primitives/Button".into(),
                component_key: Some("kit:btn".into()),
                is_component_set: true,
                width: 100.0,
                height: 36.0,
                description: None,
                variant_properties: vec!["Variant".into(), "Size".into()],
            },
            ComponentCatalogEntry {
                doc_id: doc.id.clone(),
                doc_name: doc.name.clone(),
                node_id: "1:51".into(),
                name: "UI / Input".into(),
                component_key: Some("kit:inp".into()),
                is_component_set: true,
                width: 240.0,
                height: 36.0,
                description: None,
                variant_properties: vec!["State".into()],
            },
            ComponentCatalogEntry {
                doc_id: doc.id.clone(),
                doc_name: doc.name.clone(),
                node_id: "1:52".into(),
                name: "OC / Timeline".into(),
                component_key: Some("obra:timeline".into()),
                is_component_set: true,
                width: 300.0,
                height: 120.0,
                description: None,
                variant_properties: vec![],
            },
            ComponentCatalogEntry {
                doc_id: doc.id.clone(),
                doc_name: doc.name.clone(),
                node_id: "1:53".into(),
                name: "Overlays / Accordion".into(),
                component_key: Some("kit:accordion".into()),
                is_component_set: true,
                width: 320.0,
                height: 160.0,
                description: None,
                variant_properties: vec![],
            },
        ];

        let confirmed = vec![
            make_confirmed_comp("Button", "@/components/ui/button", &["variant", "size", "disabled", "children"]),
            make_confirmed_comp("Input", "@/components/ui/input", &["placeholder"]),
        ];

        // 1. Fresh registry discovers Button and Input, NEVER OC / Timeline or missing Accordion
        let discovered = discover_shadcn_entries(&[doc.clone()], &CodeConnectRegistry::default(), &confirmed);
        assert_eq!(discovered.len(), 2, "got: {discovered:?}");
        let btn = discovered.iter().find(|e| e.component_name == "Button").unwrap();
        assert_eq!(btn.figma_component_key.as_deref(), Some("kit:btn"));
        assert!(btn.prop_mappings.iter().any(|m| m.figma_prop == "Variant" && m.code_prop == "variant"));
        assert!(btn.prop_mappings.iter().any(|m| m.figma_prop == "Size" && m.code_prop == "size"));
        assert!(btn.prop_mappings.iter().any(|m| m.figma_prop == "Disabled" && m.code_prop == "disabled"));
        let inp = discovered.iter().find(|e| e.component_name == "Input").unwrap();
        assert!(inp.prop_mappings.iter().any(|m| m.figma_prop == "Placeholder" && m.code_prop == "placeholder"));

        // 2. Existing manual entry for Button is NEVER overwritten or duplicated
        let mut existing = CodeConnectRegistry::default();
        existing.entries.push(CodeConnectEntry {
            id: "manual-btn".into(),
            figma_component_key: Some("kit:btn".into()),
            figma_name_pattern: "Primitives/Button".into(),
            component_name: "CustomButton".into(),
            import_path: "@/components/CustomButton".into(),
            export_type: "named".into(),
            storybook_id: None,
            prop_mappings: vec![PropMapping {
                figma_prop: "label".into(),
                code_prop: "children".into(),
                prop_type: "string".into(),
                fixed_value: None,
                default_value: None,
            }],
            slots: vec![],
            notes: None,
            source: "manual".into(),
        });
        let discovered_with_manual = discover_shadcn_entries(&[doc], &existing, &confirmed);
        assert_eq!(discovered_with_manual.len(), 1);
        assert_eq!(discovered_with_manual[0].component_name, "Input");

        // 3. Unmapped diagnostics separate Obra custom (`OC /`) vs missing official `@shadcn/*`
        assert_eq!(normalize_shadcn_figma_name("OC / Timeline"), None);
        let obra = classify_unmapped_shadcn_instance("OC / Timeline").unwrap();
        assert_eq!(obra.suggested_kind, "obra_custom");
        assert_eq!(obra.suggested_item, None);

        let acc = classify_unmapped_shadcn_instance("Overlays / Accordion").unwrap();
        assert_eq!(acc.suggested_kind, "shadcn_registry_item");
        assert_eq!(acc.suggested_item.as_deref(), Some("@shadcn/accordion"));
    }
}
