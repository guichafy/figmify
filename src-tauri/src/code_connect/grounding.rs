//! Read-only joins. Never expose component source, SVG markup or package contents.
use super::{component_identity, CodeConnectRegistry};
use crate::{
    acp::files::scoped_entry,
    design_systems::tokens_scanner::scan_repository_tokens,
    error::{AppError, AppResult},
    figma::{parser::FigNode, shadcn_kit::shadcn_icon_slugs},
    storybook::ScannedComponent,
    workspace::WorkspaceState,
    ManagedAppState,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use walkdir::WalkDir;

fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn parts(name: &str) -> Vec<&str> {
    name.split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('='))
        .collect()
}

fn dice(a: &str, b: &str) -> f64 {
    if a == b && !a.is_empty() {
        return 1.;
    }
    let a = a.chars().collect::<Vec<_>>();
    let b = b.chars().collect::<Vec<_>>();
    if a.len() < 2 || b.len() < 2 {
        return 0.;
    }
    let mut counts = BTreeMap::new();
    for pair in a.windows(2) {
        *counts.entry(pair).or_insert(0usize) += 1;
    }
    let shared = b
        .windows(2)
        .filter(|pair| {
            if let Some(n) = counts.get_mut(*pair).filter(|n| **n > 0) {
                *n -= 1;
                true
            } else {
                false
            }
        })
        .count();
    2. * shared as f64 / (a.len() + b.len() - 2) as f64
}

fn axes(name: &str, props: &[String]) -> BTreeSet<String> {
    let mut fields: BTreeSet<_> = props.iter().cloned().collect();
    for item in name.split(['/', ',']) {
        if let Some((axis, _)) = item.split_once('=') {
            fields.insert(axis.trim().to_string());
        }
    }
    fields.retain(|f| !f.is_empty());
    fields
}

fn has_prop(c: &ScannedComponent, p: &str) -> bool {
    c.props.iter().any(|prop| key(&prop.name) == key(p))
}
pub(super) fn rank<'a>(
    name: &str,
    props: &[String],
    repo: &'a [ScannedComponent],
) -> Vec<(f64, &'a ScannedComponent)> {
    let segments = parts(name);
    if segments.is_empty() {
        return vec![];
    }
    let base = key(segments[0]);
    let joined = key(&segments.join(""));
    let axes = axes(name, props);
    let mut candidates: Vec<_> = repo
        .iter()
        .filter_map(|c| {
            let k = key(&c.name);
            let similarity = dice(&joined, &k).max(0.96 * dice(&base, &k));
            let bonus = axes.iter().filter(|axis| has_prop(c, axis)).count().min(4) as f64 * 0.06;
            (similarity >= 0.68).then_some((similarity + bonus, c))
        })
        .collect();
    candidates.sort_by(|(a, x), (b, y)| {
        b.total_cmp(a).then_with(|| {
            (&x.import_path, &x.name, &x.file_path).cmp(&(&y.import_path, &y.name, &y.file_path))
        })
    });
    candidates
}

fn component(
    name: &str,
    component_key: Option<&str>,
    props: &[String],
    registry: &CodeConnectRegistry,
    repo: &[ScannedComponent],
) -> Value {
    let saved = registry.find_match(component_key, name);
    let existing = saved.and_then(|s| {
        repo.iter().find(|c| {
            c.name == s.component_name
                && c.import_path == s.import_path
                && c.export_type == s.export_type
        })
    });
    let ranked = rank(name, props, repo);
    let best = existing.or_else(|| ranked.first().map(|v| v.1));
    let describe = |c: &ScannedComponent| json!({"component":c.name,"file":c.file_path,"importPath":c.import_path,"exportType":c.export_type});
    let (matched, missing): (Vec<_>, Vec<_>) = axes(name, props).into_iter().partition(|p| {
        best.is_some_and(|c| {
            let mapped = saved.and_then(|s| {
                s.prop_mappings
                    .iter()
                    .find(|m| m.figma_prop.eq_ignore_ascii_case(p))
            });
            has_prop(c, mapped.map_or(p, |m| &m.code_prop))
        })
    });
    let ambiguous: Vec<_> = ranked
        .iter()
        .skip(1)
        .take_while(|(s, _)| ranked[0].0 - s <= 0.0500001)
        .filter(|_| existing.is_none())
        .map(|(_, c)| describe(c))
        .collect();
    json!({"name":name,"componentKey":component_key,"match":best.map(describe),"matchedProps":matched,
        "unmatchedProps":missing,"ambiguousWith":ambiguous,"staleOverride":saved.is_some() && existing.is_none()})
}

fn icon_name(s: &str) -> String {
    let s = s.rsplit('/').next().unwrap_or(s);
    let k = key(s);
    let k = k.strip_prefix("icon").unwrap_or(&k);
    k.strip_suffix("icon").unwrap_or(k).to_string()
}

fn read(root: &Path, rel: &str) -> Option<String> {
    let path = scoped_entry(root, rel).ok()?;
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 512 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn icon_map(root: &Path, icons: BTreeMap<String, BTreeSet<String>>) -> Vec<Value> {
    if icons.is_empty() {
        return vec![];
    }
    let mut files: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let colors =
        regex::Regex::new(r#"(?i)\b(?:fill|stroke)\s*(?:=|:)\s*["']?([^"'\s;>]+)"#).unwrap();
    let walker = WalkDir::new(root)
        .max_depth(9)
        .follow_root_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            e.depth() == 0
                || (!n.starts_with('.')
                    && !matches!(
                        n.as_ref(),
                        "node_modules" | "dist" | "target" | "build" | "coverage"
                    ))
        });
    for entry in walker
        .flatten()
        .take(40_000)
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("svg") {
            continue;
        }
        let name = icon_name(&path.file_stem().unwrap().to_string_lossy());
        if !icons.contains_key(&name) {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let Some(svg) = read(root, &rel) else {
            continue;
        };
        if !svg.contains("<svg") {
            continue;
        }
        let mut current = false;
        let mut fixed = false;
        for m in colors.captures_iter(&svg) {
            match m[1].to_ascii_lowercase().as_str() {
                "none" => {}
                "currentcolor" => current = true,
                _ => fixed = true,
            }
        }
        let contract = match (current, fixed) {
            (true, false) => "currentColor",
            (true, true) => "mixed",
            _ => "fixed",
        };
        files
            .entry(name)
            .or_default()
            .push(json!({"source":rel,"color":contract,"import":"url",
            "recolor":if current {"inline-only"} else {"none"}}));
    }
    let manifest = read(root, "package.json")
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    if ["dependencies", "devDependencies"]
        .iter()
        .any(|k| manifest[k]["lucide-react"].is_string())
    {
        let mut exports: BTreeMap<String, String> = shadcn_icon_slugs()
            .iter()
            .map(|slug| {
                let export = slug
                    .split('-')
                    .map(|s| format!("{}{}", &s[..1].to_uppercase(), &s[1..]))
                    .collect();
                (key(slug), export)
            })
            .collect();
        // A regular local installation can supply the exact names beyond
        // the kit. Linked package stores stay outside the access boundary.
        if let Some(index) = read(root, "node_modules/lucide-react/dist/esm/icons/index.js") {
            let names = regex::Regex::new(
                r"(?m)^\s*export\s*\{\s*default\s+as\s+([A-Z][A-Za-z0-9]*)\s*\}\s*from\s*",
            )
            .unwrap();
            for entry in names.captures_iter(&index) {
                exports.insert(key(&entry[1]), entry[1].to_owned());
            }
        }
        for (name, export) in exports {
            if icons.contains_key(&name) {
                files.entry(name).or_default().push(json!({"source":"lucide-react","export":export,"color":"currentColor","import":"component","recolor":"color"}));
            }
        }
    }
    icons.into_iter().map(|(name,ids)|json!({"name":name,"nodeIds":ids,"matches":files.remove(&name).unwrap_or_default()})).collect()
}

pub(crate) fn report(ws: &WorkspaceState) -> AppResult<Value> {
    let root = ws.target_repo_path.as_deref().ok_or_else(|| {
        AppError::InvalidInput("Abra um projeto para conferir os vínculos.".into())
    })?;
    let registry = &ws.active_ds().code_connect;
    let mut found: BTreeMap<(String, Option<String>), BTreeSet<String>> = BTreeMap::new();
    let mut icons: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for doc in &ws.documents {
        for fc in &doc.components {
            found
                .entry((fc.name.clone(), fc.component_key.clone()))
                .or_default()
                .extend(fc.variant_properties.iter().cloned());
        }
        let mut stack: Vec<&FigNode> = doc.pages.iter().collect();
        while let Some(node) = stack.pop() {
            stack.extend(&node.children);
            let identity = component_identity(node);
            let is_icon = identity.is_some_and(|id| id.is_icon(node));
            if let Some(id) = identity.filter(|_| !is_icon) {
                let name = if id.variant().is_some()
                    && registry
                        .find_match(id.key, id.component())
                        .map(|entry| &entry.id)
                        != registry.find_component(id).map(|entry| &entry.id)
                {
                    id.name
                } else {
                    id.component()
                };
                let props = found
                    .entry((name.to_owned(), id.key.map(str::to_owned)))
                    .or_default();
                if let Some(variant) = id.variant() {
                    props.extend(axes(variant, &[]));
                }
                props.extend(node.variant_properties.keys().cloned());
                props.extend(node.component_prop_defs.iter().map(|p| p.name.clone()));
                if let Some(i) = &node.instance_ref {
                    props.extend(i.component_prop_values.keys().cloned());
                }
            }
            let (name, k) =
                identity.map_or((node.name.as_str(), None), |id| (id.component(), id.key));
            let slug = k.and_then(|s| s.strip_prefix("shadcn:icon/"));
            if is_icon
                || node.node_type == "VECTOR"
                || slug.is_some()
                || name.to_lowercase().contains("icon")
            {
                let name = icon_name(slug.unwrap_or(name));
                if !matches!(
                    name.trim_end_matches(|c: char| c.is_ascii_digit()),
                    "" | "vector" | "path" | "group" | "shape" | "rectangle" | "frame"
                ) {
                    icons
                        .entry(name)
                        .or_default()
                        .insert(format!("{}:{}", doc.id, node.id));
                }
            }
        }
    }
    for saved in &registry.entries {
        if !found.keys().any(|(name, k)| {
            registry
                .find_match(k.as_deref(), name)
                .is_some_and(|m| m.id == saved.id)
        }) {
            found
                .entry((
                    saved.figma_name_pattern.clone(),
                    saved.figma_component_key.clone(),
                ))
                .or_default();
        }
    }
    let components: Vec<_> = found
        .into_iter()
        .map(|((name, k), props)| {
            component(
                &name,
                k.as_deref(),
                &props.into_iter().collect::<Vec<_>>(),
                registry,
                &ws.repo_scanned_components,
            )
        })
        .collect();
    let tokens = ws.design_tokens();
    let scan = scan_repository_tokens(
        root,
        ws.active_ds(),
        &tokens.tokens,
        &tokens.observed_tokens,
    )?;
    Ok(json!({"components":components,"tokens":scan.matches,"icons":icon_map(root,icons)}))
}

#[tauri::command]
pub async fn design_grounding(state: tauri::State<'_, ManagedAppState>) -> AppResult<Value> {
    let ws = state.workspace.clone();
    tokio::task::spawn_blocking(move || report(&ws.lock()))
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao analisar o projeto.".into()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_instances_use_set_for_ranking_and_variant_for_props() {
        use crate::figma::shadcn_kit::make_frame;
        let root = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        ws.target_repo_path = Some(root.path().to_owned());
        let mut button = ws.active_ds().catalog_components[0].clone();
        button.name = "ProjectButton".into();
        button.props.truncate(1);
        button.props[0].name = "size".into();
        ws.repo_scanned_components = vec![button];
        let mut instance = make_frame("i".into(), "d", "Custom", 0., 0., 96., 40., None, None);
        instance.node_type = "INSTANCE".into();
        instance.instance_ref = Some(
            serde_json::from_value(json!({
                "componentName":"Size=Small, State=Busy","setName":"ProjectButton",
                "resolution":"local","overrides":{}
            }))
            .unwrap(),
        );
        let mut icon = instance.clone();
        icon.id = "plus".into();
        icon.component_key = Some("shadcn:icon/plus".into());
        ws.documents[0].pages[0].children = vec![instance, icon];
        let data = report(&ws).unwrap();
        let components = data["components"].as_array().unwrap();
        let entry = components
            .iter()
            .find(|c| c["name"] == "ProjectButton")
            .unwrap();
        assert_eq!(entry["match"]["component"], "ProjectButton");
        assert_eq!(entry["matchedProps"], json!(["Size"]));
        assert_eq!(entry["unmatchedProps"], json!(["State"]));
        assert!(!components
            .iter()
            .any(|c| c["componentKey"] == "shadcn:icon/plus"));
        assert!(data["icons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "plus"));
    }

    #[test]
    fn grounding_ranks_real_names_and_reports_ambiguous_or_stale_choices() {
        let ws = WorkspaceState::initialize_with_sample();
        let mut button = ws.active_ds().catalog_components[0].clone();
        button.name = "Button".into();
        button.import_path = "@/b".into();
        button.props.truncate(1);
        button.props[0].name = "size".into();
        let mut another = button.clone();
        another.import_path = "@/a".into();
        let repo = [button, another];
        assert!(rank("Size=Large, State=Hover", &[], &repo).is_empty());
        let saved = &ws.active_ds().code_connect;
        let v = component(
            "Button/Primary/Size=Large, State=Hover",
            saved.entries[0].figma_component_key.as_deref(),
            &[],
            saved,
            &repo,
        );
        assert_eq!(v["match"]["importPath"], "@/a");
        assert_eq!(v["matchedProps"], json!(["Size"]));
        assert_eq!(v["unmatchedProps"], json!(["State"]));
        assert_eq!(v["ambiguousWith"][0]["importPath"], "@/b");
        assert_eq!(v["staleOverride"], true);
        let mut repo = repo;
        repo[1].props.clear();
        assert_eq!(
            rank("Button/Size=Small", &[], &repo)[0].1.import_path,
            "@/b"
        );
    }
    #[test]
    fn template_variants_and_named_drawings_use_their_component_identity() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        ws.target_repo_path = Some(repo.path().into());
        let doc = &mut ws.documents[1];
        let mut button = crate::figma::parser::find_node(doc, "2:18")
            .unwrap()
            .clone();
        let reference = button.instance_ref.as_mut().unwrap();
        reference.component_name = Some("Density=Comfortable, Status=Pending".into());
        reference.set_name = Some("ProjectCard".into());
        let mut icon = button.clone();
        icon.id = "clock".into();
        icon.width = 16.;
        icon.height = 16.;
        let reference = icon.instance_ref.as_mut().unwrap();
        reference.set_name = None;
        reference.component_name = Some("Alarm Clock Plus".into());
        let mut path = icon.clone();
        path.instance_ref = None;
        path.node_type = "VECTOR".into();
        path.name = "Vector".into();
        path.children.clear();
        icon.children = vec![path];
        doc.pages[0].children = vec![button, icon];
        fs::write(
            repo.path().join("package.json"),
            r#"{"dependencies":{"lucide-react":"1"}}"#,
        )
        .unwrap();
        let icons = repo.path().join("node_modules/lucide-react/dist/esm/icons");
        fs::create_dir_all(&icons).unwrap();
        fs::write(
            icons.join("index.js"),
            "export { default as AlarmClockPlus } from './alarm-clock-plus.js';",
        )
        .unwrap();
        let data = report(&ws).unwrap();
        let card = data["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "ProjectCard")
            .unwrap();
        assert!(card["unmatchedProps"]
            .as_array()
            .unwrap()
            .contains(&json!("Density")));
        let alarm = data["icons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "alarmclockplus")
            .unwrap();
        assert_eq!(alarm["matches"][0]["export"], "AlarmClockPlus");
    }

    #[test]
    fn icon_contracts_exclude_links_and_distinguish_urls_from_components() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"lucide-react":"1"}}"#,
        )
        .unwrap();
        fs::write(
            root.join("plus.svg"),
            r#"<svg stroke="currentColor" fill="none"/>"#,
        )
        .unwrap();
        fs::write(root.join("minus.svg"), r#"<svg fill="red"/>"#).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("plus.svg"), root.join("icon-plus.svg")).unwrap();
        let v = icon_map(
            root,
            ["plus", "minus"]
                .into_iter()
                .map(|n| (n.to_string(), BTreeSet::new()))
                .collect(),
        );
        assert_eq!(v[0]["matches"][0]["color"], "fixed");
        assert_eq!(v[1]["matches"].as_array().unwrap().len(), 2);
        assert_eq!(v[1]["matches"][0]["color"], "currentColor");
        assert_eq!(v[1]["matches"][0]["import"], "url");
        assert_eq!(v[1]["matches"][1]["import"], "component");
    }
}
