//! Direct edits are limited to a style literal on the returned host element of a scanned export.
//! The client selects an edit and a CSS token, never a path, byte range or replacement string.
use super::metrics::{self, Metric};
use crate::acp::files::{scoped_entry, write_scoped_file};
use crate::design_systems::{
    tokens_scanner::{scan_repository_tokens, RepoTokensScan},
    DesignSystemProfile,
};
use crate::error::{AppError, AppResult};
use crate::storybook::ScannedComponent;
use crate::workspace::WorkspaceState;
use crate::ManagedAppState;
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::State;
use tree_sitter::{Node, Parser};
use uuid::Uuid;

const CHANGED: &str =
    "O arquivo, o perfil ou os tokens mudaram. Releia as sugestões antes de aplicar.";

fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StylePlan {
    revision: String,
    file_path: String,
    tokens: Vec<String>,
    metric_tokens: BTreeMap<String, &'static str>,
    edits: Vec<Edit>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    channel: &'static str,
    property: String,
    before: String,
    line: usize,
    tag: String,
    metric: Option<Metric>,
    #[serde(skip)]
    range: Range<usize>,
}

impl Edit {
    fn replacement(&self, token: &str) -> String {
        if let Some(metric) = &self.metric {
            return metric.template.replace("--token", token);
        }
        if self.property == "className" {
            let prefix = match self.channel {
                "background" => "bg",
                "border" => "border",
                _ => "text",
            };
            format!("{prefix}-[color:var({token})]")
        } else {
            format!("var({token})")
        }
    }
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|n| n.kind() != "comment")
        .collect()
}

fn unwrap(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(node.kind(), "parenthesized_expression" | "jsx_expression") {
        node = node.named_child(0)?;
    }
    Some(node)
}

fn returned_element<'a>(decl: Node<'a>, source: &str, name: &str) -> Option<Node<'a>> {
    let mut function = decl;
    if decl.kind() == "lexical_declaration" {
        let vars = children(decl);
        if vars.len() != 1 {
            return None;
        }
        function = vars[0];
    }
    if &source[function.child_by_field_name("name")?.byte_range()] != name {
        return None;
    }
    if function.kind() == "variable_declarator" {
        function = function.child_by_field_name("value")?;
    }
    if !matches!(
        function.kind(),
        "function_declaration" | "arrow_function" | "function_expression"
    ) {
        return None;
    }
    let mut body = function.child_by_field_name("body")?;
    if body.kind() == "statement_block" {
        let returns: Vec<_> = children(body)
            .into_iter()
            .filter(|n| n.kind() == "return_statement")
            .collect();
        if returns.len() != 1 {
            return None;
        }
        body = returns[0].named_child(0)?;
    }
    let element = unwrap(body)?;
    match element.kind() {
        "jsx_element" => element.child_by_field_name("open_tag"),
        "jsx_self_closing_element" => Some(element),
        _ => None,
    }
}

// A conditional may have two distinct literals. The live host prop selects the active one.
fn literals(node: Node<'_>) -> Vec<Node<'_>> {
    let Some(node) = unwrap(node) else {
        return vec![];
    };
    match node.kind() {
        "string" | "number" | "unary_expression" => vec![node],
        "ternary_expression" => ["consequence", "alternative"]
            .iter()
            .filter_map(|field| node.child_by_field_name(field).and_then(unwrap))
            .filter(|branch| matches!(branch.kind(), "string" | "number" | "unary_expression"))
            .collect(),
        _ => vec![],
    }
}

fn style_edits(source: &str, component: &ScannedComponent) -> AppResult<Vec<Edit>> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
        .map_err(|_| invalid("Não foi possível iniciar o leitor de TSX."))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| invalid("Não foi possível ler o TSX."))?;
    if tree.root_node().has_error() {
        return Err(invalid(
            "Corrija os erros de sintaxe do TSX antes de aplicar.",
        ));
    }
    let roots: Vec<_> = children(tree.root_node())
        .into_iter()
        .filter(|n| {
            n.kind() == "export_statement"
                && (n.children(&mut n.walk()).any(|c| c.kind() == "default")
                    == (component.export_type == "default"))
        })
        .filter_map(|n| {
            returned_element(
                n.child_by_field_name("declaration")?,
                source,
                &component.name,
            )
        })
        .collect();
    let [root] = roots.as_slice() else {
        return Ok(vec![]);
    };
    let Some(tag) = root.child_by_field_name("name") else {
        return Ok(vec![]);
    };
    let tag = &source[tag.byte_range()];
    if !tag.starts_with(|c: char| c.is_ascii_lowercase()) || tag.contains('.') || tag.len() > 80 {
        return Ok(vec![]);
    }
    let color = Regex::new(r"^(?:#[0-9a-fA-F]{3,8}|var\(--[a-zA-Z0-9_-]+\)|(?:rgba?|hsla?|oklch|oklab)\([0-9.,%+ /-]+\)|[a-zA-Z]+)$").unwrap();
    let utility = Regex::new(r"^(bg|text|border)-(?:[a-zA-Z][a-zA-Z0-9_-]*|\[(?:color:)?(?:#[0-9a-fA-F]{3,8}|var\(--[a-zA-Z0-9_-]+\))\])$").unwrap();
    let words = Regex::new(r"\S+").unwrap();
    let mut edits = Vec::new();
    let mut line = 1;
    let mut previous = 0;
    for attr in children(*root)
        .into_iter()
        .filter(|n| n.kind() == "jsx_attribute")
    {
        let fields = children(attr);
        let [key, value] = fields.as_slice() else {
            continue;
        };
        let Some(value) = unwrap(*value) else {
            continue;
        };
        let mut push = |channel, property: &str, range: Range<usize>, metric: Option<Metric>| {
            // AST nodes and the class names inside each literal are visited in source order.
            line += source[previous..range.start]
                .bytes()
                .filter(|&b| b == b'\n')
                .count();
            previous = range.start;
            edits.push(Edit {
                channel,
                property: property.into(),
                metric,
                before: source[range.clone()].into(),
                tag: tag.into(),
                line,
                range,
            });
        };
        match &source[key.byte_range()] {
            "style" if value.kind() == "object" => {
                for pair in children(value).into_iter().filter(|n| n.kind() == "pair") {
                    let Some(key) = pair.child_by_field_name("key") else {
                        continue;
                    };
                    let property = &source[key.byte_range()];
                    let channel = match property {
                        "background" | "backgroundColor" => "background",
                        "color" => "text",
                        "borderColor" | "border" => "border",
                        _ => "",
                    };
                    let Some(expression) = pair.child_by_field_name("value") else {
                        continue;
                    };
                    for literal in literals(expression) {
                        let numeric = literal.kind() != "string";
                        let mut range = if numeric {
                            literal.byte_range()
                        } else {
                            literal.start_byte() + 1..literal.end_byte() - 1
                        };
                        if channel.is_empty() {
                            for (part, metric) in
                                metrics::inline(property, &source[range.clone()], numeric)
                            {
                                push(
                                    metric.affects[0],
                                    property,
                                    range.start + part.start..range.start + part.end,
                                    Some(metric),
                                );
                            }
                            continue;
                        }
                        if numeric {
                            continue;
                        }
                        if property == "border" {
                            let Some((_, last)) = source[range.clone()].rsplit_once(' ') else {
                                continue;
                            };
                            range.start = range.end - last.len();
                        }
                        if color.is_match(&source[range.clone()]) {
                            push(channel, property, range, None);
                        }
                    }
                }
            }
            "className" => {
                for literal in literals(value) {
                    if literal.kind() != "string" {
                        continue;
                    }
                    let start = literal.start_byte() + 1;
                    let raw = &source[start..literal.end_byte() - 1];
                    for span in words.find_iter(raw) {
                        let word = span.as_str();
                        let offset = start + span.start();
                        if let Some(metric) = metrics::utility(word) {
                            push(
                                metric.affects[0],
                                "className",
                                offset..offset + word.len(),
                                Some(metric),
                            );
                            continue;
                        }
                        let Some(captures) = utility.captures(word) else {
                            continue;
                        };
                        let channel = match &captures[1] {
                            "bg" => "background",
                            "text" => "text",
                            _ => "border",
                        };
                        push(channel, "className", offset..offset + word.len(), None);
                    }
                }
            }
            _ => {}
        }
    }
    if edits.len() > 128 {
        return Err(invalid(
            "Há muitas declarações neste componente. Revise o código manualmente.",
        ));
    }
    Ok(edits)
}

#[derive(Clone)]
struct Target {
    repo: PathBuf,
    profile: DesignSystemProfile,
    component: ScannedComponent,
}

impl Target {
    fn new(ws: &WorkspaceState, id: &str) -> AppResult<Self> {
        let repo = ws
            .target_repo_path
            .clone()
            .ok_or_else(|| invalid("Selecione o repositório."))?;
        let component = ws
            .repo_scanned_components
            .iter()
            .find(|c| c.id == id && c.file_path.ends_with(".tsx"))
            .ok_or_else(|| invalid("Selecione um componente TSX do projeto."))?
            .clone();
        Ok(Self {
            repo,
            component,
            profile: ws.active_ds().clone(),
        })
    }

    fn plan(&self) -> AppResult<(StylePlan, String)> {
        let scan = scan_repository_tokens(&self.repo, &self.profile, &[], &[])?;
        self.plan_with(&scan)
    }

    fn plan_with(&self, scan: &RepoTokensScan) -> AppResult<(StylePlan, String)> {
        let file_path = self.component.file_path.clone();
        let source = read(&self.repo, &file_path)?;
        let edits = style_edits(&source, &self.component)?;
        let revision = Sha256::digest(serde_json::to_vec(&(
            &self.repo,
            &self.profile.id,
            &self.profile.token_config,
            &self.component.id,
            &self.component.name,
            &file_path,
            &source,
            &scan.repo_tokens,
        ))?)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
        let valid = Regex::new(r"^--[A-Za-z0-9_-]{1,128}$").unwrap();
        let mut tokens = Vec::new();
        let mut metric_tokens = BTreeMap::new();
        let mut mapped = BTreeMap::new();
        for mapping in &self.profile.token_config.mappings {
            let raw = mapping.code_token.trim();
            let name = raw
                .strip_prefix("var(")
                .and_then(|v| v.strip_suffix(')'))
                .unwrap_or(raw);
            if let Some(kind) = metrics::token_kind(&mapping.figma_token_name)
                .or_else(|| metrics::token_kind(&mapping.token_type))
            {
                mapped
                    .entry(name)
                    .and_modify(|prior| {
                        if *prior != Some(kind) {
                            *prior = None;
                        }
                    })
                    .or_insert(Some(kind));
            }
        }
        for entry in &scan.repo_tokens {
            if !valid.is_match(&entry.name)
                || !(entry.file_path.ends_with(".css") || entry.file_path.ends_with(".scss"))
            {
                continue;
            }
            if entry.token_type == "color" || entry.value.starts_with("var(") {
                tokens.push(entry.name.clone());
            }
            if let Some(kind) = metrics::token_kind(&entry.name)
                .or_else(|| mapped.get(entry.name.as_str()).copied().flatten())
            {
                metric_tokens.insert(entry.name.clone(), kind);
            }
        }
        tokens.sort();
        tokens.dedup();
        Ok((
            StylePlan {
                revision,
                file_path,
                edits,
                tokens,
                metric_tokens,
            },
            source,
        ))
    }
}

fn read(repo: &Path, relative: &str) -> AppResult<String> {
    let file =
        scoped_entry(repo, relative).map_err(|_| invalid("Caminho de componente inválido."))?;
    let meta = fs::metadata(&file)?;
    if !meta.is_file() || meta.len() > 1024 * 1024 || meta.permissions().readonly() {
        return Err(invalid(
            "O componente deve ser um TSX editável de até 1 MiB.",
        ));
    }
    Ok(fs::read_to_string(file)?)
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StyleChange {
    component_id: String,
    revision: String,
    edits: Vec<Selection>,
}

#[derive(Clone, Deserialize)]
struct Selection {
    edit: usize,
    token: String,
}

struct Undo {
    id: String,
    repo: PathBuf,
    profile: String,
    files: Vec<FileChange>,
}

struct FileChange {
    path: String,
    original: String,
    applied: String,
}

impl FileChange {
    fn versions(&self, reverse: bool) -> (&str, &str) {
        if reverse {
            (&self.applied, &self.original)
        } else {
            (&self.original, &self.applied)
        }
    }
}

#[derive(Default, Clone)]
pub(crate) struct StyleHistory(Arc<Mutex<Option<Undo>>>);

fn replace(
    ws: &mut WorkspaceState,
    repo: &Path,
    profile: &str,
    path: &str,
    old: &str,
    new: &str,
) -> AppResult<()> {
    if ws.target_repo_path.as_deref() != Some(repo)
        || ws.active_ds().id != profile
        || !ws
            .repo_scanned_components
            .iter()
            .any(|c| c.file_path == path)
        || read(repo, path)? != old
    {
        return Err(invalid(CHANGED));
    }
    write_scoped_file(repo, path, new)
        .map_err(|_| invalid("Não foi possível salvar o componente."))?;
    for item in ws
        .repo_scanned_components
        .iter_mut()
        .filter(|c| c.file_path == path)
    {
        item.source_preview = new.lines().take(28).collect::<Vec<_>>().join("\n");
    }
    Ok(())
}

// Preflight the entire set on apply and undo. Each replacement is atomic per file.
// If a later write fails, roll back only files whose bytes still match our write.
fn commit_files(ws: &mut WorkspaceState, change: &Undo, reverse: bool) -> AppResult<()> {
    if ws.target_repo_path.as_deref() != Some(&change.repo) || ws.active_ds().id != change.profile {
        return Err(invalid(CHANGED));
    }
    for file in &change.files {
        if read(&change.repo, &file.path)? != file.versions(reverse).0
            || !ws
                .repo_scanned_components
                .iter()
                .any(|c| c.file_path == file.path)
        {
            return Err(invalid(CHANGED));
        }
    }
    for (index, file) in change.files.iter().enumerate() {
        let (old, new) = file.versions(reverse);
        if let Err(error) = replace(ws, &change.repo, &change.profile, &file.path, old, new) {
            let mut failed = Vec::new();
            for previous in change.files[..index].iter().rev() {
                let (old, new) = previous.versions(reverse);
                if replace(ws, &change.repo, &change.profile, &previous.path, new, old).is_err() {
                    failed.push(previous.path.as_str());
                }
            }
            if !failed.is_empty() {
                return Err(invalid(&format!(
                    "O lote falhou. Confira os arquivos que não puderam ser restaurados — {}.",
                    failed.join(", ")
                )));
            }
            return Err(error);
        }
    }
    Ok(())
}

type Replacement = (Range<usize>, String);

fn selections(plan: &StylePlan, input: StyleChange) -> AppResult<Vec<Replacement>> {
    if plan.revision != input.revision
        || input.edits.is_empty()
        || input.edits.len() > plan.edits.len()
    {
        return Err(invalid(CHANGED));
    }
    let mut channels = BTreeSet::new();
    let mut replacements = Vec::new();
    for selection in input.edits {
        let edit = plan
            .edits
            .get(selection.edit)
            .ok_or_else(|| invalid(CHANGED))?;
        let token = &selection.token;
        let compatible = match &edit.metric {
            Some(metric) => {
                plan.metric_tokens.get(token) == Some(&metric.kind)
                    && metric.affects.iter().all(|key| channels.insert(*key))
            }
            None => plan.tokens.contains(token) && channels.insert(edit.channel),
        };
        if !compatible {
            return Err(invalid(
                "As correções se sobrepõem ou usam tokens incompatíveis. Revise as sugestões.",
            ));
        }
        let replacement = edit.replacement(token);
        if replacement == edit.before {
            return Err(invalid("O componente já usa esse token."));
        }
        replacements.push((edit.range.clone(), replacement));
    }
    Ok(replacements)
}

fn prepare_file(
    path: String,
    original: String,
    mut replacements: Vec<Replacement>,
) -> AppResult<FileChange> {
    // Offsets refer to the same immutable TSX. Commit once, after validating every selection.
    replacements.sort_unstable_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut applied = original.clone();
    let mut boundary = original.len();
    for (range, replacement) in replacements {
        if range.end > boundary {
            return Err(invalid(CHANGED));
        }
        boundary = range.start;
        applied.replace_range(range, &replacement);
    }
    // The undo path must be able to read the resulting file.
    if applied.len() > 1024 * 1024 {
        return Err(invalid(
            "As correções excedem o limite de 1 MiB do componente.",
        ));
    }
    Ok(FileChange {
        path,
        original,
        applied,
    })
}

fn apply(
    workspace: &Mutex<WorkspaceState>,
    history: &StyleHistory,
    input: StyleChange,
) -> AppResult<String> {
    apply_many(workspace, history, vec![input])
}

fn apply_many(
    workspace: &Mutex<WorkspaceState>,
    history: &StyleHistory,
    inputs: Vec<StyleChange>,
) -> AppResult<String> {
    let first = inputs
        .first()
        .ok_or_else(|| invalid("Selecione ao menos uma correção."))?;
    let mut target = Target::new(&workspace.lock(), &first.component_id)?;
    let scan = scan_repository_tokens(&target.repo, &target.profile, &[], &[])?;
    let mut grouped = BTreeMap::<String, Vec<StyleChange>>::new();
    for input in inputs {
        grouped
            .entry(input.component_id.clone())
            .or_default()
            .push(input);
    }
    let mut files = BTreeMap::<String, (String, Vec<Replacement>)>::new();
    for (component_id, requests) in grouped {
        target.component = workspace
            .lock()
            .repo_scanned_components
            .iter()
            .find(|c| c.id == component_id && c.file_path.ends_with(".tsx"))
            .cloned()
            .ok_or_else(|| invalid(CHANGED))?;
        let (plan, source) = target.plan_with(&scan)?;
        let (original, edits) = files
            .entry(plan.file_path.clone())
            .or_insert_with(|| (source.clone(), Vec::new()));
        if *original != source {
            return Err(invalid(CHANGED));
        }
        for request in requests {
            edits.extend(selections(&plan, request)?);
        }
    }
    let change = Undo {
        id: Uuid::new_v4().to_string(),
        repo: target.repo,
        profile: target.profile.id,
        files: files
            .into_iter()
            .map(|(path, (source, edits))| prepare_file(path, source, edits))
            .collect::<AppResult<_>>()?,
    };
    let mut last = history.0.lock();
    let mut ws = workspace.lock();
    if ws.active_ds().token_config != target.profile.token_config {
        return Err(invalid(CHANGED));
    }
    commit_files(&mut ws, &change, false)?;
    let id = change.id.clone();
    *last = Some(change);
    Ok(id)
}

fn undo(workspace: &Mutex<WorkspaceState>, history: &StyleHistory, id: &str) -> AppResult<()> {
    let mut last = history.0.lock();
    let change = last
        .as_ref()
        .filter(|c| c.id == id)
        .ok_or_else(|| invalid("Este ajuste não está mais disponível."))?;
    commit_files(&mut workspace.lock(), change, true)?;
    *last = None;
    Ok(())
}

#[tauri::command]
pub(crate) async fn plan_linked_styles(
    component_ids: Vec<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<BTreeMap<String, StylePlan>> {
    let workspace = state.workspace.clone();
    tokio::task::spawn_blocking(move || {
        let ids: BTreeSet<_> = component_ids.into_iter().collect();
        let (mut target, components) = {
            let ws = workspace.lock();
            let components: Vec<_> = ws
                .repo_scanned_components
                .iter()
                .filter(|c| ids.contains(&c.id) && c.file_path.ends_with(".tsx"))
                .cloned()
                .collect();
            let Some(first) = components.first() else {
                return Ok(BTreeMap::new());
            };
            (Target::new(&ws, &first.id)?, components)
        };
        let scan = scan_repository_tokens(&target.repo, &target.profile, &[], &[])?;
        let mut plans = BTreeMap::new();
        for component in components {
            target.component = component;
            // An unreadable TSX still allows measurement, but cannot offer automatic fixes.
            if let Ok((plan, _)) = target.plan_with(&scan) {
                plans.insert(target.component.id.clone(), plan);
            }
        }
        Ok(plans)
    })
    .await
    .map_err(|_| invalid("Não foi possível analisar os vínculos."))?
}

#[tauri::command]
pub(crate) async fn apply_linked_styles(
    inputs: Vec<StyleChange>,
    state: State<'_, ManagedAppState>,
    history: State<'_, StyleHistory>,
) -> AppResult<String> {
    let _turn = state.reserve_turn()?;
    let workspace = state.workspace.clone();
    let history = history.inner().clone();
    tokio::task::spawn_blocking(move || apply_many(&workspace, &history, inputs))
        .await
        .map_err(|_| invalid("Não foi possível aplicar o lote."))?
}

#[tauri::command]
pub(crate) async fn plan_component_styles(
    component_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<StylePlan> {
    let target = Target::new(&state.workspace.lock(), &component_id)?;
    tokio::task::spawn_blocking(move || target.plan().map(|(plan, _)| plan))
        .await
        .map_err(|_| invalid("Não foi possível analisar o componente."))?
}

#[tauri::command]
pub(crate) async fn apply_component_style(
    input: StyleChange,
    state: State<'_, ManagedAppState>,
    history: State<'_, StyleHistory>,
) -> AppResult<String> {
    let _turn = state.reserve_turn()?;
    let workspace = state.workspace.clone();
    let history = history.inner().clone();
    tokio::task::spawn_blocking(move || apply(&workspace, &history, input))
        .await
        .map_err(|_| invalid("Não foi possível aplicar o estilo."))?
}

#[tauri::command]
pub(crate) async fn undo_component_style(
    id: String,
    state: State<'_, ManagedAppState>,
    history: State<'_, StyleHistory>,
) -> AppResult<()> {
    let _turn = state.reserve_turn()?;
    let workspace = state.workspace.clone();
    let history = history.inner().clone();
    tokio::task::spawn_blocking(move || undo(&workspace, &history, &id))
        .await
        .map_err(|_| invalid("Não foi possível desfazer a alteração."))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storybook::scan_repository_components;

    const SOURCE: &str = r##"// café #123456
export function Button({ primary }) {
  return (<button style={{background: primary ? "#123456" : "#789abc", color: 'white', border: '1px solid var(--line)'}}>
    <span style={{ color: "#123456" }}>Enviar</span>
  </button>);
}
export function Other() { return <button style={{ background: "#123456" }} />; }
"##;
    fn fixture() -> (tempfile::TempDir, Mutex<WorkspaceState>, StyleChange) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/Button.tsx"), SOURCE).unwrap();
        fs::write(
            root.join("src/index.css"),
            ":root { --action: #cf0000; --line: #123456; }",
        )
        .unwrap();
        let mut ws = WorkspaceState::empty();
        ws.target_repo_path = Some(root.into());
        ws.repo_scanned_components = scan_repository_components(root).unwrap();
        let component_id = ws
            .repo_scanned_components
            .iter()
            .find(|c| c.name == "Button")
            .unwrap()
            .id
            .clone();
        let (plan, _) = Target::new(&ws, &component_id).unwrap().plan().unwrap();
        assert_eq!(
            plan.edits
                .iter()
                .map(|e| e.before.as_str())
                .collect::<Vec<_>>(),
            ["#123456", "#789abc", "white", "var(--line)"]
        );
        assert_eq!(plan.edits[0].line, 3);
        let change = StyleChange {
            component_id,
            revision: plan.revision,
            edits: vec![Selection {
                edit: 0,
                token: "--action".into(),
            }],
        };
        (dir, Mutex::new(ws), change)
    }

    #[test]
    fn rolls_back_prior_writes_when_a_later_compare_and_replace_fails() {
        let (dir, ws, _) = fixture();
        let path = "src/Button.tsx";
        let change = Undo {
            id: "test".into(),
            repo: dir.path().to_owned(),
            profile: ws.lock().active_ds().id.clone(),
            // Simulate an unexpected change between preflight and the second write.
            files: ["first", "second"]
                .map(|value| FileChange {
                    path: path.into(),
                    original: SOURCE.into(),
                    applied: value.into(),
                })
                .into(),
        };
        assert!(commit_files(&mut ws.lock(), &change, false).is_err());
        assert_eq!(fs::read_to_string(dir.path().join(path)).unwrap(), SOURCE);
    }

    #[test]
    fn edits_two_exports_in_one_file_and_another_file_with_a_single_guarded_undo() {
        let (dir, ws, _) = fixture();
        let a = dir.path().join("src/Button.tsx");
        let b = dir.path().join("src/Label.tsx");
        let label =
            "export function Label() { return <span style={{ color: 'white' }}>Texto</span>; }";
        fs::write(&b, label).unwrap();
        ws.lock().repo_scanned_components = scan_repository_components(dir.path()).unwrap();
        let request = |name: &str| {
            let state = ws.lock();
            let id = &state
                .repo_scanned_components
                .iter()
                .find(|c| c.name == name)
                .unwrap()
                .id;
            StyleChange {
                component_id: id.clone(),
                revision: Target::new(&state, id).unwrap().plan().unwrap().0.revision,
                edits: vec![Selection {
                    edit: 0,
                    token: "--line".into(),
                }],
            }
        };
        let mut button = request("Button");
        button.edits[0].token = "--action".into();
        let inputs = vec![request("Label"), button, request("Other")];
        let history = StyleHistory::default();
        fs::write(&b, "// changed").unwrap();
        assert!(apply_many(&ws, &history, inputs.clone()).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), SOURCE);
        fs::write(&b, label).unwrap();
        let mut duplicated = inputs.clone();
        duplicated.push(inputs[0].clone());
        assert!(apply_many(&ws, &history, duplicated).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), SOURCE);
        let id = apply_many(&ws, &history, inputs).unwrap();
        let after_a = SOURCE
            .replace("? \"#123456\"", "? \"var(--action)\"")
            .replace("background: \"#123456\"", "background: \"var(--line)\"");
        let after_b = label.replace("'white'", "'var(--line)'");
        assert_eq!(fs::read_to_string(&a).unwrap(), after_a);
        assert_eq!(fs::read_to_string(&b).unwrap(), after_b);
        fs::write(&b, "// external").unwrap();
        assert!(undo(&ws, &history, &id).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), after_a);
        assert_eq!(fs::read_to_string(&b).unwrap(), "// external");
        fs::write(&b, after_b).unwrap();
        undo(&ws, &history, &id).unwrap();
        assert_eq!(fs::read_to_string(a).unwrap(), SOURCE);
        assert_eq!(fs::read_to_string(b).unwrap(), label);
    }

    #[test]
    fn applies_unordered_styles_once_and_undoes_the_entire_batch() {
        let (dir, ws, mut input) = fixture();
        let file = dir.path().join("src/Button.tsx");
        let source = r##"// café
export const Button = () => <button style={{background: "#123456", fontSize: 14, padding: '4px 8px', borderRadius: 6}} />;"##;
        fs::write(&file, source).unwrap();
        fs::write(dir.path().join("src/index.css"), ":root { --action: #cf0000; --font-size-body: 1rem; --space-md: 16px; --space-sm: 8px; --radius-lg: 12px; }").unwrap();
        input.revision = Target::new(&ws.lock(), &input.component_id)
            .unwrap()
            .plan()
            .unwrap()
            .0
            .revision;
        input.edits = [
            (1, "--font-size-body"),
            (3, "--space-md"),
            (4, "--radius-lg"),
            (0, "--action"),
            (2, "--space-sm"),
        ]
        .into_iter()
        .map(|(edit, token)| Selection {
            edit,
            token: token.into(),
        })
        .collect();
        let history = StyleHistory::default();
        let id = apply(&ws, &history, input.clone()).unwrap();
        let expected = r##"// café
export const Button = () => <button style={{background: "var(--action)", fontSize: "var(--font-size-body)", padding: 'var(--space-sm) var(--space-md)', borderRadius: "var(--radius-lg)"}} />;"##;
        assert_eq!(fs::read_to_string(&file).unwrap(), expected);
        assert!(apply(&ws, &history, input).is_err());
        undo(&ws, &history, &id).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), source);
        assert!(undo(&ws, &history, &id).is_err());
    }

    #[test]
    fn fails_closed_on_empty_duplicate_conflicting_or_invalid_selections() {
        let (dir, ws, mut input) = fixture();
        let file = dir.path().join("src/Button.tsx");
        let history = StyleHistory::default();
        for (edit, token) in [
            (0, "--action"),
            (1, "--line"),
            (2, "--missing"),
            (99, "--action"),
            (3, "--line"),
        ] {
            input.edits.truncate(1);
            input.edits.push(Selection {
                edit,
                token: token.into(),
            });
            assert!(apply(&ws, &history, input.clone()).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
        }
        input.edits.clear();
        assert!(apply(&ws, &history, input).is_err());
        assert!(history.0.lock().is_none());
    }

    #[test]
    fn changes_one_branch_and_restores_exact_bytes() {
        let (dir, ws, input) = fixture();
        let history = StyleHistory::default();
        let id = apply(&ws, &history, input).unwrap();
        let path = dir.path().join("src/Button.tsx");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            SOURCE.replace("? \"#123456\"", "? \"var(--action)\"")
        );
        assert!(undo(&ws, &history, "wrong").is_err());
        undo(&ws, &history, &id).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), SOURCE);
        assert!(undo(&ws, &history, &id).is_err());
    }

    #[test]
    fn preserves_border_width_and_style_and_does_not_recolor_child_text() {
        for (index, before, after) in [
            (2, "color: 'white'", "color: 'var(--action)'"),
            (3, "1px solid var(--line)", "1px solid var(--action)"),
        ] {
            let (dir, ws, mut input) = fixture();
            input.edits[0].edit = index;
            apply(&ws, &StyleHistory::default(), input).unwrap();
            assert_eq!(
                fs::read_to_string(dir.path().join("src/Button.tsx")).unwrap(),
                SOURCE.replace(before, after)
            );
            assert_eq!(
                fs::read_to_string(dir.path().join("src/index.css")).unwrap(),
                ":root { --action: #cf0000; --line: #123456; }"
            );
        }
    }

    #[test]
    fn never_overwrites_edits_or_trusts_client_strings() {
        let (dir, ws, mut input) = fixture();
        let history = StyleHistory::default();
        let path = dir.path().join("src/Button.tsx");
        fs::write(&path, "// changed").unwrap();
        assert!(apply(&ws, &history, input.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "// changed");
        fs::write(&path, SOURCE).unwrap();
        input.edits[0].token = "--missing".into();
        assert!(apply(&ws, &history, input).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), SOURCE);
    }

    #[test]
    fn rejects_changed_tokens_and_stale_undo() {
        let (dir, ws, input) = fixture();
        let history = StyleHistory::default();
        fs::write(
            dir.path().join("src/index.css"),
            ":root { --action: #eee; }",
        )
        .unwrap();
        assert!(apply(&ws, &history, input).is_err());
        let (dir, ws, input) = fixture();
        let id = apply(&ws, &history, input).unwrap();
        let path = dir.path().join("src/Button.tsx");
        fs::write(&path, "// external edit").unwrap();
        assert!(undo(&ws, &history, &id).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "// external edit");
    }

    #[test]
    fn parses_static_utilities_and_skips_computed_styles_and_other_exports() {
        let (_dir, ws, _) = fixture();
        let comp = &ws.lock().repo_scanned_components[0];
        let edits = style_edits(r##"export const Button = () => <button className="bg-[#123456] hover:bg-blue-500 text-white" style={{color: theme.fg}} />;"##,comp).unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].replacement("--action"), "bg-[color:var(--action)]");
        assert!(style_edits(
            "export const Button = () => <Other style={{color:'red'}} />;",
            comp
        )
        .unwrap()
        .is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_source_replaced_with_a_link() {
        let (dir, ws, input) = fixture();
        let path = dir.path().join("src/Button.tsx");
        let other = dir.path().join("original");
        fs::rename(&path, &other).unwrap();
        std::os::unix::fs::symlink(&other, &path).unwrap();
        assert!(apply(&ws, &StyleHistory::default(), input).is_err());
        assert_eq!(fs::read_to_string(other).unwrap(), SOURCE);
    }
    #[test]
    fn rewrites_numeric_styles_and_shorthand_slots_without_touching_siblings() {
        let (dir, ws, mut input) = fixture();
        let file = dir.path().join("src/Button.tsx");
        let source = r#"export function Button() {
  return <button style={{fontSize: 14, fontFamily: 'Open Sans', fontWeight: 400, lineHeight: 1.5, letterSpacing: -0.5,
    padding: "4px 8px 6px", gap: 4, borderRadius: "4px 6px 8px 10px"}} />;
}"#;
        fs::write(&file, source).unwrap();
        fs::write(dir.path().join("src/index.css"), ":root { --font-size-body: 1rem; --font-sans: Inter; --font-weight-semibold: 600; --line-height-body: 1.25; --tracking-normal: 0px; --space-md: 16px; --radius-lg: 16px; }").unwrap();
        let (plan, _) = Target::new(&ws.lock(), &input.component_id)
            .unwrap()
            .plan()
            .unwrap();
        input.revision = plan.revision;
        input.edits[0].token = "--radius-lg".into();
        let history = StyleHistory::default();
        assert!(apply(&ws, &history, input.clone()).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), source);
        for (index, token, before, after) in [
            (
                0,
                "--font-size-body",
                "fontSize: 14",
                r#"fontSize: "var(--font-size-body)""#,
            ),
            (1, "--font-sans", "'Open Sans'", "'var(--font-sans)'"),
            (
                2,
                "--font-weight-semibold",
                "fontWeight: 400",
                r#"fontWeight: "var(--font-weight-semibold)""#,
            ),
            (
                3,
                "--line-height-body",
                "lineHeight: 1.5",
                r#"lineHeight: "var(--line-height-body)""#,
            ),
            (
                4,
                "--tracking-normal",
                "letterSpacing: -0.5",
                r#"letterSpacing: "var(--tracking-normal)""#,
            ),
            (6, "--space-md", "4px 8px 6px", "4px var(--space-md) 6px"),
            (8, "--space-md", "gap: 4", r#"gap: "var(--space-md)""#),
            (
                11,
                "--radius-lg",
                "4px 6px 8px 10px",
                "4px 6px var(--radius-lg) 10px",
            ),
        ] {
            input.edits[0].edit = index;
            input.edits[0].token = token.into();
            let id = apply(&ws, &history, input.clone()).unwrap();
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                source.replace(before, after)
            );
            undo(&ws, &history, &id).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), source);
        }
    }

    #[test]
    fn matches_custom_names_by_profile_and_invalidates_stale_mappings() {
        let (dir, ws, mut input) = fixture();
        let file = dir.path().join("src/Button.tsx");
        let source = "export const Button = () => <button style={{padding: 4}} />;";
        fs::write(&file, source).unwrap();
        fs::write(
            dir.path().join("src/index.css"),
            ":root { --unit-md: 16px; }",
        )
        .unwrap();
        let mapping = serde_json::from_value(serde_json::json!({
            "id": "unit", "figmaTokenName": "Spacing/Medium", "tokenType": "dimension",
            "codeToken": "var(--unit-md)"
        }))
        .unwrap();
        ws.lock().active_ds_mut().token_config.mappings = vec![mapping];
        let (plan, _) = Target::new(&ws.lock(), &input.component_id)
            .unwrap()
            .plan()
            .unwrap();
        assert_eq!(plan.metric_tokens["--unit-md"], "spacing");
        input.revision = plan.revision;
        input.edits[0].token = "--unit-md".into();
        ws.lock().active_ds_mut().token_config.mappings[0].figma_token_name =
            "Spacing/Large".into();
        assert!(apply(&ws, &StyleHistory::default(), input).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), source);
    }

    #[test]
    fn handles_static_metric_utilities_and_rejects_dynamic_values() {
        let (_dir, ws, _) = fixture();
        let comp = &ws.lock().repo_scanned_components[0];
        let edits = style_edits(r#"export const Button = () => <button className="px-4 rounded-lg text-sm font-bold gap-x-2 hover:p-3" style={{fontSize: theme.size, padding: - inset, fontFamily: typeof name, borderRadius: size * 2}} />;"#,comp).unwrap();
        assert_eq!(edits.len(), 5);
        assert_eq!(edits[0].replacement("--space-sm"), "px-[var(--space-sm)]");
        assert_eq!(
            edits[1].replacement("--radius-lg"),
            "rounded-[var(--radius-lg)]"
        );
        assert_eq!(
            edits[2].replacement("--font-size-md"),
            "text-[length:var(--font-size-md)]"
        );
        assert_eq!(
            edits[3].replacement("--font-weight-bold"),
            "font-[number:var(--font-weight-bold)]"
        );
        assert_eq!(
            edits[4].replacement("--space-sm"),
            "gap-x-[var(--space-sm)]"
        );
    }
}
