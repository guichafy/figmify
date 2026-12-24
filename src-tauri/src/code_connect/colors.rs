//! Direct edits are limited to a color literal on the returned host element of a scanned export.
//! The client selects an edit and a CSS token, never a path, byte range or replacement string.
use crate::acp::files::{scoped_entry, write_scoped_file};
use crate::design_systems::{tokens_scanner::scan_repository_tokens, DesignSystemProfile};
use crate::error::{AppError, AppResult};
use crate::storybook::ScannedComponent;
use crate::workspace::WorkspaceState;
use crate::ManagedAppState;
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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
pub(crate) struct ColorPlan {
    revision: String,
    file_path: String,
    tokens: Vec<String>,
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
    #[serde(skip)]
    range: Range<usize>,
}

impl Edit {
    fn replacement(&self, token: &str) -> String {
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
        "string" => vec![node],
        "ternary_expression" => ["consequence", "alternative"]
            .iter()
            .filter_map(|field| node.child_by_field_name(field).and_then(unwrap))
            .filter(|branch| branch.kind() == "string")
            .collect(),
        _ => vec![],
    }
}

fn color_edits(source: &str, component: &ScannedComponent) -> AppResult<Vec<Edit>> {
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
        let mut push = |channel, property: &str, range: Range<usize>| {
            // AST nodes and the class names inside each literal are visited in source order.
            line += source[previous..range.start]
                .bytes()
                .filter(|&b| b == b'\n')
                .count();
            previous = range.start;
            edits.push(Edit {
                channel,
                property: property.into(),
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
                        _ => continue,
                    };
                    let Some(expression) = pair.child_by_field_name("value") else {
                        continue;
                    };
                    for literal in literals(expression) {
                        let mut range = literal.start_byte() + 1..literal.end_byte() - 1;
                        if property == "border" {
                            let Some((_, last)) = source[range.clone()].rsplit_once(' ') else {
                                continue;
                            };
                            range.start = range.end - last.len();
                        }
                        if color.is_match(&source[range.clone()]) {
                            push(channel, property, range);
                        }
                    }
                }
            }
            "className" => {
                for literal in literals(value) {
                    let start = literal.start_byte() + 1;
                    let raw = &source[start..literal.end_byte() - 1];
                    for span in words.find_iter(raw) {
                        let word = span.as_str();
                        let Some(captures) = utility.captures(word) else {
                            continue;
                        };
                        let channel = match &captures[1] {
                            "bg" => "background",
                            "text" => "text",
                            _ => "border",
                        };
                        let offset = start + span.start();
                        push(channel, "className", offset..offset + word.len());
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

    fn plan(&self) -> AppResult<(ColorPlan, String)> {
        let file_path = self.component.file_path.clone();
        let source = read(&self.repo, &file_path)?;
        let edits = color_edits(&source, &self.component)?;
        let scan = scan_repository_tokens(&self.repo, &self.profile, &[], &[])?;
        let revision = Sha256::digest(serde_json::to_vec(&(
            &self.repo,
            &self.profile.id,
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
        let mut tokens: Vec<_> = scan
            .repo_tokens
            .into_iter()
            .filter(|t| {
                valid.is_match(&t.name)
                    && (t.token_type == "color" || t.value.starts_with("var("))
                    && (t.file_path.ends_with(".css") || t.file_path.ends_with(".scss"))
            })
            .map(|t| t.name)
            .collect();
        tokens.sort();
        tokens.dedup();
        Ok((
            ColorPlan {
                revision,
                file_path,
                edits,
                tokens,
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
pub(crate) struct ColorChange {
    component_id: String,
    revision: String,
    edit: usize,
    token: String,
}

struct Undo {
    id: String,
    repo: PathBuf,
    profile: String,
    path: String,
    original: String,
    applied: String,
}

#[derive(Default, Clone)]
pub(crate) struct ColorHistory(Arc<Mutex<Option<Undo>>>);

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

fn apply(
    workspace: &Mutex<WorkspaceState>,
    history: &ColorHistory,
    input: ColorChange,
) -> AppResult<String> {
    let target = Target::new(&workspace.lock(), &input.component_id)?;
    let (plan, original) = target.plan()?;
    if plan.revision != input.revision || !plan.tokens.contains(&input.token) {
        return Err(invalid(CHANGED));
    }
    let edit = plan.edits.get(input.edit).ok_or_else(|| invalid(CHANGED))?;
    let mut applied = original.clone();
    applied.replace_range(edit.range.clone(), &edit.replacement(&input.token));
    if applied == original {
        return Err(invalid("O componente já usa esse token."));
    }
    replace(
        &mut workspace.lock(),
        &target.repo,
        &target.profile.id,
        &plan.file_path,
        &original,
        &applied,
    )?;
    let id = Uuid::new_v4().to_string();
    *history.0.lock() = Some(Undo {
        id: id.clone(),
        repo: target.repo,
        profile: target.profile.id,
        path: plan.file_path,
        original,
        applied,
    });
    Ok(id)
}

fn undo(workspace: &Mutex<WorkspaceState>, history: &ColorHistory, id: &str) -> AppResult<()> {
    let mut last = history.0.lock();
    let change = last
        .as_ref()
        .filter(|c| c.id == id)
        .ok_or_else(|| invalid("Este ajuste não está mais disponível."))?;
    replace(
        &mut workspace.lock(),
        &change.repo,
        &change.profile,
        &change.path,
        &change.applied,
        &change.original,
    )?;
    *last = None;
    Ok(())
}

#[tauri::command]
pub(crate) async fn plan_component_colors(
    component_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<ColorPlan> {
    let target = Target::new(&state.workspace.lock(), &component_id)?;
    tokio::task::spawn_blocking(move || target.plan().map(|(plan, _)| plan))
        .await
        .map_err(|_| invalid("Não foi possível analisar o componente."))?
}

#[tauri::command]
pub(crate) async fn apply_component_color(
    input: ColorChange,
    state: State<'_, ManagedAppState>,
    history: State<'_, ColorHistory>,
) -> AppResult<String> {
    let _turn = state.reserve_turn()?;
    let workspace = state.workspace.clone();
    let history = history.inner().clone();
    tokio::task::spawn_blocking(move || apply(&workspace, &history, input))
        .await
        .map_err(|_| invalid("Não foi possível aplicar a cor."))?
}

#[tauri::command]
pub(crate) async fn undo_component_color(
    id: String,
    state: State<'_, ManagedAppState>,
    history: State<'_, ColorHistory>,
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
    fn fixture() -> (tempfile::TempDir, Mutex<WorkspaceState>, ColorChange) {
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
        let change = ColorChange {
            component_id,
            revision: plan.revision,
            edit: 0,
            token: "--action".into(),
        };
        (dir, Mutex::new(ws), change)
    }

    #[test]
    fn changes_one_branch_and_restores_exact_bytes() {
        let (dir, ws, input) = fixture();
        let history = ColorHistory::default();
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
            input.edit = index;
            apply(&ws, &ColorHistory::default(), input).unwrap();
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
        let history = ColorHistory::default();
        let path = dir.path().join("src/Button.tsx");
        fs::write(&path, "// changed").unwrap();
        assert!(apply(&ws, &history, input.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "// changed");
        fs::write(&path, SOURCE).unwrap();
        input.token = "--missing".into();
        assert!(apply(&ws, &history, input).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), SOURCE);
    }

    #[test]
    fn rejects_changed_tokens_and_stale_undo() {
        let (dir, ws, input) = fixture();
        let history = ColorHistory::default();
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
        let edits = color_edits(r##"export const Button = () => <button className="bg-[#123456] hover:bg-blue-500 text-white" style={{color: theme.fg}} />;"##,comp).unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].replacement("--action"), "bg-[color:var(--action)]");
        assert!(color_edits(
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
        assert!(apply(&ws, &ColorHistory::default(), input).is_err());
        assert_eq!(fs::read_to_string(other).unwrap(), SOURCE);
    }
}
