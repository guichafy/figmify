//! Keep repository snapshots private. The UI reviews relative names and safe differences only.
use super::*;
use crate::acp::files::write_scoped_file;
use crate::design_systems::{registry, DesignSystemStore, PROFILES_FILE};
use crate::figma::parser::ParsedFigDocument;
use crate::workspace::web_app::{is_figmify_app, THEME_FILE};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf};

const CONFIG: &str = "components.json";
const HTML: &str = "index.html";
const STYLES: &str = "src/styles/index.css";
const MAIN: &str = "src/main.tsx";
const PROJECT: &str = "src/project.ts";
const MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeReview {
    compatible: bool,
    warnings: Vec<String>,
    files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileChange {
    path: String,
    kind: String,
    changes: Vec<String>,
}

impl CodeReview {
    pub(super) fn blocked(message: String) -> Self {
        Self {
            compatible: false,
            warnings: vec![message],
            files: Vec::new(),
        }
    }
}

pub(crate) type PendingThemeReferences = HashMap<(Option<PathBuf>, String), PendingProfile>;

#[derive(Default)]
pub(crate) struct PendingProfile {
    changes: Vec<studio::ThemeChange>,
    // Undo receives only the library ID. Remember which screen supplied its inherited modes.
    frames: HashMap<String, (String, String)>,
}

// The first local edit records the loaded profile value. Subsequent edits only change
// the proposal, never the baseline used to detect a concurrent edit in the repository.
fn combine_references(pending: &mut Vec<studio::ThemeChange>, changes: &[studio::ThemeChange]) {
    for change in changes {
        if let Some(previous) = pending
            .iter_mut()
            .find(|old| old.token == change.token && old.mode == change.mode)
        {
            let before = previous.before.take();
            *previous = change.clone();
            previous.before = before;
        } else {
            pending.push(change.clone());
        }
    }
    pending.retain(|change| change.before.as_ref() != Some(&change.after));
}

pub(super) fn record_publication(ws: &mut WorkspaceState, resolved: &ResolvedTheme) {
    let key = (ws.target_repo_path.clone(), ws.active_ds().id.clone());
    let preview = &resolved.preview;
    if preview.code_review.is_some() {
        ws.pending_theme_references.remove(&key);
    } else if !preview.profile_changes.is_empty() {
        let pending = ws.pending_theme_references.entry(key).or_default();
        combine_references(&mut pending.changes, &preview.profile_changes);
        if let Some(ctx) = &resolved.context {
            if let Some(target) = &ctx.target_doc_id {
                if let (Some(doc), Some(frame)) = (&ctx.doc_id, &ctx.frame_id) {
                    pending
                        .frames
                        .insert(target.clone(), (doc.clone(), frame.clone()));
                } else {
                    pending.frames.remove(target);
                }
            }
        }
    }
}

// History restores the library, including mode-specific aliases and newly created variables.
// Follow the same variable identities, keeping the disk baseline available for Redo.
fn follow_variables(
    doc: &ParsedFigDocument,
    store: &mut DesignSystemStore,
    profile: &PendingProfile,
    documents: &[ParsedFigDocument],
    context: Option<&ThemeContext>,
) {
    let pending = &profile.changes;
    if !pending.iter().any(|edit| edit.doc_id == doc.id) {
        return;
    }
    let env = crate::editor::modes::VariableEnv::from_documents(std::slice::from_ref(doc));
    let inherited = match context.filter(|c| c.target_doc_id.as_ref() == Some(&doc.id)) {
        Some(ctx) => ctx.modes.clone(),
        None => {
            let path = profile.frames.get(&doc.id).and_then(|(screen, frame)| {
                let source = documents.iter().find(|d| &d.id == screen)?;
                current::frame_path(source, frame)
            });
            current::collection_modes(doc, path.as_deref().unwrap_or_default())
        }
    };
    let tokens = &mut store.active_mut().reference_tokens;
    // A generated reference has no previous default. Undo its creation together
    // with the variable, then recreate it before restoring the modes on Redo.
    for edit in pending.iter().filter(|edit| {
        edit.doc_id == doc.id && edit.mode == "Atual" && edit.before.is_none()
    }) {
        let Some(id) = &edit.variable_id else { continue };
        let generated = plan::new_color_reference(&edit.token);
        if !doc.variables.iter().any(|v| v.id == *id) {
            tokens.retain(|t| t.id != generated.id || t.css_var != edit.token);
        } else if !tokens.iter().any(|t| t.css_var == edit.token) {
            tokens.push(generated);
        }
    }
    for edit in pending.iter().filter(|edit| edit.doc_id == doc.id) {
        let Some(id) = &edit.variable_id else {
            continue;
        };
        let Some(token) = tokens.iter_mut().find(|t| t.css_var == edit.token) else {
            continue;
        };
        let mut modes = inherited.clone();
        modes.insert(edit.collection_id.clone(), edit.mode_id.clone());
        let value = env.resolve_value(id, &modes, None).and_then(|value| {
            if edit.token == "--radius" {
                value.as_f64().map(|px| format!("{px}px"))
            } else {
                Color::parse(value.as_str()?).map(Color::to_hex)
            }
        });
        if edit.mode == "Atual" {
            // The profile's default may have belonged to the opposite mode before this edit.
            let reverted = edit.token != "--radius"
                && pending.iter().any(|other| {
                    other.token == edit.token
                        && other.mode != "Atual"
                        && other.mode_id == edit.mode_id
                        && other.before == value
                });
            if let Some(v) = value.filter(|_| !reverted).or_else(|| edit.before.clone()) {
                token.value = v;
            }
        } else if let Some(v) = value.or_else(|| edit.before.clone()) {
            token.mode_values.insert(edit.mode.clone(), v);
        } else {
            token.mode_values.remove(&edit.mode);
        }
    }
}

pub(crate) fn reconcile_theme_history(ws: &mut WorkspaceState, doc_id: &str) {
    let key = (ws.target_repo_path.clone(), ws.design_systems.active_id.clone());
    let Some(pending) = ws.pending_theme_references.get(&key) else {
        return;
    };
    if let Some(doc) = ws.documents.iter().find(|doc| doc.id == doc_id) {
        follow_variables(doc, &mut ws.design_systems, pending, &ws.documents, None);
    }
}

pub(super) fn reconcile_plan(ws: &WorkspaceState, plan: &mut ThemePlan) {
    let key = (ws.target_repo_path.clone(), plan.design_systems.active_id.clone());
    let Some(pending) = ws.pending_theme_references.get(&key) else {
        return;
    };
    // Direct editor transactions can also change the library between two theme requests.
    for doc in &ws.documents {
        follow_variables(
            doc,
            &mut plan.design_systems,
            pending,
            &ws.documents,
            plan.resolved.context.as_ref(),
        );
    }
}

pub(super) struct CodeSyncPlan {
    root: PathBuf,
    originals: BTreeMap<String, Option<String>>,
    writes: Vec<(String, String)>,
    profile_backup: Option<String>,
    pub(super) review: CodeReview,
    #[cfg(test)]
    before_write: Option<fn(&Path, usize) -> AppResult<()>>,
}

fn read(root: &Path, name: &str) -> AppResult<Option<String>> {
    let invalid = || {
        AppError::InvalidInput(format!("Não foi possível verificar {name}. Confira o tamanho, o formato e se o caminho contém links simbólicos."))
    };
    let path = scoped_entry(root, name).map_err(|_| invalid())?;
    if !path.try_exists().map_err(|_| invalid())? {
        return Ok(None);
    }
    let limit = if name == CONFIG {
        registry::MAX_CONFIG_BYTES
    } else {
        MAX_BYTES
    };
    match crate::dev_server::read_up_to(&path, limit) {
        Ok(Some(text)) => Ok(Some(text)),
        _ => Err(invalid()),
    }
}

impl CodeSyncPlan {
    fn track(&mut self, name: &str, required: bool) -> AppResult<()> {
        let old = read(&self.root, name)?;
        if required && old.is_none() {
            return Err(AppError::InvalidInput(format!("Falta {name} no projeto.")));
        }
        self.originals.insert(name.into(), old);
        Ok(())
    }

    fn stage(&mut self, name: &str, content: String, changes: Vec<String>) -> AppResult<()> {
        let old = self.originals[name].as_deref();
        if old == Some(content.as_str()) {
            return Ok(());
        }
        if content.len() as u64 > MAX_BYTES
            || (name == CONFIG && content.len() as u64 > registry::MAX_CONFIG_BYTES)
        {
            return Err(AppError::InvalidInput(format!(
                "O resultado de {name} ultrapassa o limite de tamanho."
            )));
        }
        self.review.files.push(FileChange {
            path: name.into(),
            kind: if old.is_none() { "create" } else { "update" }.into(),
            changes,
        });
        self.writes.push((name.into(), content));
        Ok(())
    }

    pub(super) fn signature(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        for (name, value) in &self.originals {
            hash.update(Sha256::digest(name));
            hash.update([value.is_some() as u8]);
            hash.update(Sha256::digest(value.as_deref().unwrap_or_default()));
        }
        for (name, content) in &self.writes {
            hash.update(Sha256::digest(name));
            hash.update(Sha256::digest(content));
        }
        hash.finalize().into()
    }

    fn check(&self, name: &str, expected: Option<&str>) -> AppResult<()> {
        if read(&self.root, name)?.as_deref() != expected {
            return Err(AppError::InvalidInput(format!(
                "{name} mudou. Atualize a revisão antes de aplicar."
            )));
        }
        Ok(())
    }

    fn restore(&self, name: &str, written: &str) -> bool {
        if self.check(name, Some(written)).is_err() {
            return false;
        }
        match &self.originals[name] {
            Some(old) => write_scoped_file(&self.root, name, old).is_ok(),
            None => scoped_entry(&self.root, name).is_ok_and(|path| fs::remove_file(path).is_ok()),
        }
    }

    fn write(&self, name: &str, content: &str) -> AppResult<()> {
        self.check(name, self.originals[name].as_deref())?;
        let failure = || AppError::InvalidInput(format!("Não foi possível gravar {name}."));
        if self.originals[name].is_some() {
            write_scoped_file(&self.root, name, content).map_err(|_| failure())?;
        } else {
            // New profiles and migration backups must never replace a concurrent creation.
            let path = scoped_entry(&self.root, name).map_err(|_| failure())?;
            let parent = path.parent().ok_or_else(failure)?;
            fs::create_dir_all(parent).map_err(|_| failure())?;
            let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| failure())?;
            file.write_all(content.as_bytes()).map_err(|_| failure())?;
            file.as_file().sync_all().map_err(|_| failure())?;
            file.persist_noclobber(path).map_err(|_| failure())?;
        }
        Ok(())
    }

    pub(super) fn publish(self) -> AppResult<Vec<String>> {
        for (name, original) in &self.originals {
            self.check(name, original.as_deref())?;
        }
        let mut written = Vec::new();
        let result = (|| {
            for (name, content) in &self.writes {
                #[cfg(test)]
                if let Some(hook) = self.before_write {
                    hook(&self.root, written.len())?;
                }
                self.write(name, content)?;
                written.push(name.clone());
            }
            // A dependency or an earlier destination might have changed during publication.
            for (name, original) in &self.originals {
                let expected = self
                    .writes
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, v)| v.as_str())
                    .or(original.as_deref());
                self.check(name, expected)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            let mut failed = Vec::new();
            let mut keep_backup = None;
            for (name, value) in self.writes[..written.len()].iter().rev() {
                if keep_backup == Some(name.as_str()) {
                    continue;
                }
                if !self.restore(name, value) {
                    failed.push(name.as_str());
                    if name == PROFILES_FILE {
                        // Until the original profile is restored, this may be the only copy.
                        keep_backup = self.profile_backup.as_deref();
                    }
                }
            }
            if !failed.is_empty() {
                let backup = keep_backup
                    .map(|name| format!(" Confira a cópia de segurança em {name}."))
                    .unwrap_or_default();
                return Err(AppError::InvalidInput(format!(
                    "A sincronização falhou. Confira e recupere manualmente {}. Alterações externas foram preservadas.{backup}", failed.join(", ")
                )));
            }
            return Err(error);
        }
        Ok(written)
    }
}

fn site_html(html: &str, dark: bool) -> AppResult<String> {
    let invalid = || {
        AppError::InvalidInput(
            "Não foi possível identificar a classe de <html> em index.html.".into(),
        )
    };
    let tag = Regex::new(r#"(?i)^\s*(?:<!doctype\s+html>\s*)?<html(?:\s+[\w:-]+(?:\s*=\s*(?:"[^"]*"|'[^']*'))?)*\s*>"#)
        .unwrap().find(html).ok_or_else(invalid)?;
    let attributes = Regex::new(r#"(?i)\s+([\w:-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'))?"#).unwrap();
    let mut classes = attributes
        .captures_iter(tag.as_str())
        .filter(|c| c[1].eq_ignore_ascii_case("class"));
    let mut next = html.to_owned();
    if let Some(attr) = classes.next() {
        if classes.next().is_some() {
            return Err(invalid());
        }
        let value = attr.get(2).or_else(|| attr.get(3)).ok_or_else(invalid)?;
        let mut values: Vec<_> = value.as_str().split_whitespace().collect();
        if values.contains(&"dark") == dark {
            return Ok(next);
        }
        if dark {
            values.push("dark");
        } else {
            values.retain(|v| *v != "dark");
        }
        if values.is_empty() {
            next.replace_range(attr.get(0).unwrap().range(), "");
        } else {
            next.replace_range(value.range(), &values.join(" "));
        }
    } else if dark {
        next.insert_str(tag.end() - 1, r#" class="dark""#);
    }
    Ok(next)
}

fn verify_layout(sync: &CodeSyncPlan) -> AppResult<String> {
    let text = |name: &str| sync.originals[name].as_deref().unwrap();
    let comments = Regex::new(r"(?s)/\*.*?\*/").unwrap();
    let styles = comments.replace_all(text(STYLES), "");
    let main = comments.replace_all(text(MAIN), "");
    let html = Regex::new(r"(?s)<!--.*?-->")
        .unwrap()
        .replace_all(text(HTML), "");
    if !Regex::new(r#"(?m)^\s*@import\s+["']\./theme\.css["']\s*;"#)
        .unwrap()
        .is_match(&styles)
        || !Regex::new(r#"(?m)^\s*import\s*["']\./styles/index\.css["']\s*;?\s*$"#)
            .unwrap()
            .is_match(&main)
        || !Regex::new(r#"(?i)<script\s+type=["']module["']\s+src=["']/src/main\.tsx["']\s*>"#)
            .unwrap()
            .is_match(&html)
    {
        return Err(AppError::InvalidInput(
            "Não foi possível confirmar a importação de src/styles/theme.css pelo app.".into(),
        ));
    }
    let theme = comments.replace_all(text(THEME_FILE), "");
    if !is_figmify_app(&sync.root) || !text(PROJECT).contains("export const project = {")
        || !Regex::new(r"^\s*:root\s*\{\s*--brand:[^;{}]+;\s*--brand-foreground:[^;{}]+;[^{}]*\}\s*(?:\.dark\s*\{[^{}]*\}\s*)?$").unwrap().is_match(&theme)
    {
        return Err(AppError::InvalidInput("Não foi possível confirmar que a folha inteira pertence ao tema gerado pelo Figmify.".into()));
    }
    Ok(theme.into_owned())
}

// Project values are not trusted. Display only validated literals for known variables.
fn css_changes(previous: &str, declarations: &str) -> Vec<String> {
    fn blocks(css: &str) -> impl Iterator<Item = (&str, &str)> {
        css.split('}')
            .filter_map(|block| block.trim().split_once('{'))
    }
    fn values(body: &str) -> impl Iterator<Item = (&str, &str)> {
        body.split(';')
            .filter_map(|rule| rule.split_once(':'))
            .map(|(name, value)| (name.trim(), value.trim()))
    }
    let mut changes = vec!["Substituir a folha de variáveis dos modos Claro e Escuro. O complemento Tailwind fica em src/styles/index.css.".into()];
    for (selector, next) in blocks(declarations) {
        let mode = if selector.trim() == ":root" {
            "Claro"
        } else {
            "Escuro"
        };
        let Some((_, body)) = blocks(previous).find(|(s, _)| s.trim() == selector.trim()) else {
            changes.push(format!(
                "{mode} · Novo bloco com {} variáveis",
                values(next).count()
            ));
            continue;
        };
        let mut old: BTreeMap<_, _> = values(body).collect();
        for (key, value) in values(next) {
            let before = old.remove(key);
            if before == Some(value) {
                continue;
            }
            let from = match before {
                None => "Novo",
                Some(v)
                    if v.len() <= 128
                        && (Color::parse(v).is_some()
                            || parse_radius_px(v).is_some()
                            || studio::supported_font(v)) =>
                {
                    v
                }
                _ => "Atual",
            };
            changes.push(format!("{mode} · {key} · {from} → {value}"));
        }
        if !old.is_empty() {
            changes.push(format!(
                "{mode} · {} variáveis anteriores serão removidas",
                old.len()
            ));
        }
    }
    changes
}

fn conflicting_profile() -> AppError {
    AppError::InvalidInput("O perfil ou uma referência do tema mudou fora do Figmify. Reabra o projeto antes de sincronizar.".into())
}

fn describe_reference(change: &studio::ThemeChange) -> String {
    let mode = match change.mode.as_str() {
        "Light" => "Claro",
        "Dark" => "Escuro",
        _ => "Atual",
    };
    let before = match change.before.as_deref() {
        Some(v)
            if v.len() <= 128 && (Color::parse(v).is_some() || parse_radius_px(v).is_some()) =>
        {
            v
        }
        Some(_) => "Atual",
        None => "Novo",
    };
    format!("{mode} · {} · {before} → {}", change.token, change.after)
}

// Work on the current JSON, including nested data unknown to this version of Figmify.
// Only a field in the reviewed delta may displace an existing value.
fn merge_references(
    profile: &mut Value,
    plan: &ThemePlan,
    edits: &[studio::ThemeChange],
) -> AppResult<Vec<String>> {
    let mut changes = Vec::new();
    let references = profile["referenceTokens"]
        .as_array_mut()
        .ok_or_else(conflicting_profile)?;
    for change in edits {
        let token = plan
            .design_systems
            .active()
            .reference_tokens
            .iter()
            .find(|t| t.css_var == change.token)
            .ok_or_else(conflicting_profile)?;
        let Some(current) = references.iter_mut().find(|v| v["id"] == token.id) else {
            if change.before.is_some() || references.iter().any(|v| v["cssVar"] == change.token) {
                return Err(conflicting_profile());
            }
            references.push(serde_json::to_value(token)?);
            changes.push(describe_reference(change));
            continue;
        };
        if current["cssVar"] != change.token {
            return Err(conflicting_profile());
        }
        let field = if change.mode == "Atual" {
            &mut current["value"]
        } else {
            &mut current["modeValues"][&change.mode]
        };
        if field.as_str() == Some(&change.after) {
            continue;
        }
        if field.as_str() != change.before.as_deref() {
            return Err(conflicting_profile());
        }
        *field = json!(change.after);
        changes.push(describe_reference(change));
    }
    Ok(changes)
}

fn profiles(sync: &mut CodeSyncPlan, ws: &WorkspaceState, plan: &ThemePlan) -> AppResult<()> {
    let store = &plan.design_systems;
    let key = (Some(sync.root.clone()), store.active_id.clone());
    let mut edits = ws
        .pending_theme_references
        .get(&key)
        .map(|pending| pending.changes.clone())
        .unwrap_or_default();
    edits.retain_mut(|edit| {
        let Some(token) = store
            .active()
            .reference_tokens
            .iter()
            .find(|t| t.css_var == edit.token)
        else {
            return false;
        };
        if edit.mode == "Atual" {
            edit.after.clone_from(&token.value);
        } else if let Some(value) = token.mode_values.get(&edit.mode) {
            edit.after.clone_from(value);
        } else {
            return false;
        }
        true
    });
    combine_references(&mut edits, &plan.resolved.preview.profile_changes);
    let Some(raw) = sync.originals[PROFILES_FILE].clone() else {
        let mut changes = vec!["Criar o arquivo de perfis com as referências do tema".into()];
        changes.extend(edits.iter().map(describe_reference));
        return sync.stage(
            PROFILES_FILE,
            serde_json::to_string_pretty(&serde_json::to_value(store)?)?,
            changes,
        );
    };
    let invalid =
        || AppError::InvalidInput("O arquivo .figmify/design-systems.json é inválido.".into());
    let previous: DesignSystemStore = serde_json::from_str(&raw).map_err(|_| invalid())?;
    let mut next: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
    let mut changes = Vec::new();
    if previous.needs_retired_backup() {
        let hash: String = Sha256::digest(&raw)
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let name = format!(".figmify/design-systems-backup-{hash}.json");
        sync.track(&name, false)?;
        if sync.originals[&name].as_ref().is_some_and(|v| v != &raw) {
            return Err(AppError::InvalidInput(
                "Já existe uma cópia diferente do perfil anterior.".into(),
            ));
        }
        sync.stage(
            &name,
            raw.clone(),
            vec!["Cópia do perfil antes da migração".into()],
        )?;
        sync.profile_backup = Some(name);
        let retired: Vec<_> = previous
            .profiles
            .iter()
            .filter(|p| p.is_retired_preset())
            .map(|p| p.id.as_str())
            .collect();
        let entries = next["profiles"].as_array_mut().ok_or_else(invalid)?;
        entries.retain(|entry| !retired.contains(&entry["id"].as_str().unwrap_or_default()));
        if retired.contains(&previous.active_id.as_str()) {
            if !entries.iter().any(|p| p["id"] == store.active_id) {
                entries.push(serde_json::to_value(store.active())?);
            }
            next["activeId"] = json!(store.active_id);
        }
        changes.push("Migrar os perfis antigos".into());
    }
    if next["activeId"] != store.active_id {
        return Err(conflicting_profile());
    }
    let active = next["profiles"]
        .as_array_mut()
        .ok_or_else(invalid)?
        .iter_mut()
        .find(|entry| entry["id"] == store.active_id)
        .ok_or_else(conflicting_profile)?;
    let fields = merge_references(active, plan, &edits)?;
    if !fields.is_empty() {
        changes.push(format!(
            "Atualizar as referências do tema ({})",
            fields.len()
        ));
        changes.extend(fields);
    }
    if changes.is_empty() {
        return Ok(());
    }
    sync.stage(PROFILES_FILE, serde_json::to_string_pretty(&next)?, changes)
}

pub(super) fn prepare_code_sync(ws: &WorkspaceState, plan: &ThemePlan) -> AppResult<CodeSyncPlan> {
    let root = ws
        .target_repo_path
        .clone()
        .ok_or_else(|| AppError::InvalidInput("Abra um projeto para sincronizar.".into()))?;
    let mut sync = CodeSyncPlan {
        root,
        originals: BTreeMap::new(),
        writes: vec![],
        profile_backup: None,
        review: CodeReview {
            compatible: true,
            warnings: vec![],
            files: vec![],
        },
        #[cfg(test)]
        before_write: None,
    };
    sync.track(CONFIG, true)?;
    let mut config = registry::parse_config(sync.originals[CONFIG].as_ref().unwrap().as_bytes())
        .ok_or_else(|| {
            AppError::InvalidInput("A configuração de components.json é inválida.".into())
        })?;
    let detected = registry::project_config(&config);
    if detected.css_variables != Some(true)
        || !matches!(
            detected.tailwind_css.as_deref(),
            Some(STYLES | "./src/styles/index.css")
        )
    {
        return Err(AppError::InvalidInput("Confira tailwind.css e cssVariables em components.json. O tema exige src/styles/index.css com variáveis CSS habilitadas.".into()));
    }
    for name in [STYLES, MAIN, HTML, PROJECT, THEME_FILE] {
        sync.track(name, true)?;
    }
    let previous_css = verify_layout(&sync)?;
    if plan.resolved.code_style.is_some() {
        // Local primitives take precedence over the base embedded in a preset.
        sync.track("src/components/ui/button.tsx", false)?;
        sync.track("package.json", false)?;
    }
    sync.track(PROFILES_FILE, false)?;
    profiles(&mut sync, ws, plan)?;
    let resolved = &plan.resolved;
    let preview = &resolved.preview;
    sync.stage(
        THEME_FILE,
        preview.css_declarations.clone(),
        css_changes(&previous_css, &preview.css_declarations),
    )?;
    let mut changes = vec![];
    if let Some(slug) = &resolved.code_style {
        if config["style"] != *slug {
            changes.push(format!(
                "Estilo · {} → {slug}",
                detected.style.as_deref().unwrap_or("Atual")
            ));
            config["style"] = json!(slug);
        }
    }
    if let Some(icon) = &preview.icon_library {
        if config["iconLibrary"] != *icon {
            changes.push(format!(
                "Ícones · {} → {icon}",
                detected.icon_library.as_deref().unwrap_or("Atuais")
            ));
            config["iconLibrary"] = json!(icon);
        }
    }
    if !changes.is_empty() {
        sync.stage(CONFIG, serde_json::to_string_pretty(&config)?, changes)?;
        sync.review.warnings.push("A configuração vale para novas adições. Os componentes e os pacotes instalados permanecem como estão.".into());
    }
    if let Some(mode) = plan.site_mode.as_deref() {
        let (dark, label) = match mode {
            "dark" => (true, "Escuro"),
            "light" => (false, "Claro"),
            _ => {
                return Err(AppError::InvalidInput(
                    "Escolha Claro ou Escuro para o site.".into(),
                ))
            }
        };
        let html = site_html(sync.originals[HTML].as_deref().unwrap(), dark)?;
        sync.stage(HTML, html, vec![format!("Modo inicial do site → {label}")])?;
    }
    Ok(sync)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::project::{Preset, ProjectRequest, Source};
    use std::fs;

    fn project(profile: &str) -> (tempfile::TempDir, WorkspaceState, ShadcnThemeInput) {
        let parent = tempfile::tempdir().unwrap();
        let ws = ProjectRequest::Create {
            parent: parent.path().into(),
            name: "ThemeReview".into(),
            profile_id: profile.into(),
            source: Source::Blank {
                preset: Preset::Desktop,
            },
        }
        .load(&DesignSystemStore::with_builtin_presets())
        .unwrap();
        let ctx = theme_context(&ws, None, None).unwrap();
        let input = ShadcnThemeInput {
            source_revision: Some(ctx.source_revision),
            edits: vec!["css".into()],
            css: Some(":root { --primary: #123456; }".into()),
            sync_to_code: true,
            ..Default::default()
        };
        (parent, ws, input)
    }

    fn state(ws: &WorkspaceState) -> Value {
        json!([
            ws.design_systems,
            ws.documents
                .iter()
                .map(|d| (&d.variables, &d.pages))
                .collect::<Vec<_>>(),
            ws.history
                .by_doc
                .iter()
                .map(|(id, h)| (id, h.undo_stack.len()))
                .collect::<BTreeMap<_, _>>()
        ])
    }

    #[test]
    fn syncing_the_reselected_canvas_style_uses_css_named_theme_variables() {
        let (_root, mut ws, mut input) = project("shadcn-ui");
        let id = theme_context(&ws, None, None).unwrap().target_doc_id.unwrap();
        let doc = ws.documents.iter_mut().find(|d| d.id == id).unwrap();
        let primary = doc.variables.iter_mut().find(|v| v.name == "color/primary").unwrap();
        primary.name = "--primary".into();
        primary.mode_values.insert("10:11".into(), json!("#123456"));
        let screen = ws.documents.iter().find(|d| d.role == DocumentRole::Screen).unwrap();
        let id = screen.id.clone();
        let frame = screen.pages[0].children[0].id.clone();
        let read = |ws: &WorkspaceState| theme_context(ws, Some(&id), Some(&frame)).unwrap();
        input.source_revision = Some(read(&ws).source_revision);
        input.doc_id = Some(id.clone());
        input.frame_id = Some(frame.clone());
        input.edits = vec!["style".into()];
        input.style = Some("nova".into());
        input.sync_to_code = false;
        let preview = preview_theme(&ws, &input).unwrap();
        assert_eq!(preview.light_tokens["--primary"], "#123456");
        apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        let ctx = read(&ws);
        assert_eq!(ctx.style, "Nova");
        input.source_revision = Some(ctx.source_revision);
        input.sync_to_code = true;
        let preview = preview_theme(&ws, &input).unwrap();
        assert!(preview.changes.is_empty());
        let (_, files) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert!(files.iter().any(|path| path == CONFIG));
        let css = fs::read_to_string(ws.target_repo_path.unwrap().join(THEME_FILE)).unwrap();
        assert!(css.contains("--primary: #123456;"));
    }

    #[test]
    fn sync_preflight_rejects_stale_files() {
        for profile in ["shadcn-ui", "shadcn-base-ui"] {
            let (_parent, mut ws, input) = project(profile);
            let root = ws.target_repo_path.clone().unwrap();
            let before = state(&ws);
            let preview = preview_theme(&ws, &input).unwrap();
            for name in [
                THEME_FILE,
                CONFIG,
                STYLES,
                HTML,
                MAIN,
                PROJECT,
                PROFILES_FILE,
            ] {
                let path = root.join(name);
                let old = fs::read_to_string(&path).unwrap();
                let external = format!("{old}\n");
                fs::write(&path, &external).unwrap();
                assert!(
                    apply_reviewed_theme(&mut ws, &input, &preview.review_id).is_err(),
                    "{name}"
                );
                assert_eq!(fs::read_to_string(&path).unwrap(), external);
                assert_eq!(state(&ws), before);
                fs::write(path, old).unwrap();
            }
        }
    }

    #[test]
    fn sync_failure_restores_previous_files() {
        let (_parent, mut ws, input) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let before = state(&ws);
        let profile = root.join(PROFILES_FILE);
        let old = fs::read(&profile).ok();
        let mut plan = prepare_theme(&ws, &input).unwrap();
        let sync = plan.code_sync.as_mut().expect("generated project");
        assert_eq!(sync.writes[0].0, PROFILES_FILE);
        assert_eq!(sync.writes[1].0, THEME_FILE);
        let css_before = fs::read(root.join(THEME_FILE)).unwrap();
        sync.before_write = Some(|_, index| {
            if index == 1 {
                Err(AppError::Io(std::io::Error::other("disk full")))
            } else {
                Ok(())
            }
        });
        assert!(publish_theme(&mut ws, plan)
            .unwrap_err()
            .to_string()
            .contains("disk full"));
        assert_eq!(fs::read(root.join(THEME_FILE)).unwrap(), css_before);
        assert!(
            fs::read(&profile).ok() == old,
            "changed profile on failed write"
        );
        assert_eq!(state(&ws), before);
    }

    #[test]
    fn sync_recovery_never_overwrites_concurrent_edits() {
        let (_parent, mut ws, input) = project("shadcn-base-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let before = state(&ws);
        let mut plan = prepare_theme(&ws, &input).unwrap();
        plan.code_sync.as_mut().unwrap().before_write = Some(|root, index| {
            if index == 1 {
                fs::write(root.join(PROFILES_FILE), "external").unwrap();
                fs::write(root.join(THEME_FILE), "external").unwrap();
            }
            Ok(())
        });
        let message = publish_theme(&mut ws, plan).unwrap_err().to_string();
        assert!(message.contains(PROFILES_FILE), "{message}");
        assert_eq!(
            fs::read_to_string(root.join(PROFILES_FILE)).unwrap(),
            "external"
        );
        assert_eq!(state(&ws), before);
    }

    #[test]
    fn sync_checks_configuration_imports_and_ownership_without_blocking_canvas() {
        let (_parent, mut ws, mut input) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let before = state(&ws);
        let check = |ws: &mut WorkspaceState, input: &ShadcnThemeInput| {
            let preview = preview_theme(ws, input).unwrap();
            let review = preview.code_review.unwrap();
            assert!(!review.compatible);
            assert!(review.files.is_empty());
            assert!(!preview.css_declarations.is_empty());
            assert!(apply_reviewed_theme(ws, input, &preview.review_id).is_err());
            assert_eq!(state(ws), before);
        };
        for (path, invalid) in [
            (CONFIG, "broken"),
            (
                CONFIG,
                r#"{"tailwind":{"css":"src/styles/index.css","cssVariables":false}}"#,
            ),
            (
                CONFIG,
                r#"{"tailwind":{"css":"src/global.css","cssVariables":true}}"#,
            ),
            (PROJECT, "// user project"),
            (STYLES, r#"/* @import "./theme.css"; */"#),
            (MAIN, r#"// import "./styles/index.css";"#),
            (THEME_FILE, ":root { --user: 1; }"),
        ] {
            let original = fs::read(root.join(path)).unwrap();
            fs::write(root.join(path), invalid).unwrap();
            check(&mut ws, &input);
            assert_eq!(fs::read_to_string(root.join(path)).unwrap(), invalid);
            fs::write(root.join(path), original).unwrap();
        }
        fs::remove_file(root.join(THEME_FILE)).unwrap();
        check(&mut ws, &input);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join(CONFIG), root.join(THEME_FILE)).unwrap();
            check(&mut ws, &input);
        }
        input.sync_to_code = false;
        let preview = preview_theme(&ws, &input).unwrap();
        assert!(preview.code_review.is_none());
        apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_ne!(state(&ws), before);
    }

    #[test]
    fn sync_code_only_uses_actual_paths_and_preserves_classes_without_history() {
        let (_parent, mut ws, mut input) = project("shadcn-base-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let old = fs::read_to_string(root.join(HTML)).unwrap().replace(
            "class=\"dark\"",
            "data-class='dark' class='extra dark large'",
        );
        fs::write(root.join(HTML), &old).unwrap();
        let cfg = fs::read_to_string(root.join(CONFIG)).unwrap();
        input.edits.clear();
        let before = state(&ws);
        let preview = preview_theme(&ws, &input).unwrap();
        let (_, written) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_eq!(fs::read_to_string(root.join(HTML)).unwrap(), old);
        assert_eq!(fs::read_to_string(root.join(CONFIG)).unwrap(), cfg);
        assert_eq!(
            fs::read_to_string(root.join(THEME_FILE)).unwrap(),
            preview.css_declarations
        );
        assert!(written.contains(&THEME_FILE.to_owned()));
        assert_eq!(state(&ws), before);
        input.site_mode = Some("light".into());
        let preview = preview_theme(&ws, &input).unwrap();
        let review = preview.code_review.unwrap();
        assert_eq!(review.files.len(), 1);
        assert_eq!(review.files[0].path, HTML);
        let (_, written) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_eq!(written, [HTML]);
        assert_eq!(
            fs::read_to_string(root.join(HTML)).unwrap(),
            old.replace("extra dark large", "extra large")
        );
        assert_eq!(state(&ws), before);
        assert!(preview_theme(&ws, &input)
            .unwrap()
            .code_review
            .unwrap()
            .files
            .is_empty());
    }

    #[test]
    fn sync_backup_and_configuration_review_is_stable_and_private() {
        let (_parent, mut ws, mut input) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let mut previous = serde_json::to_value(&ws.design_systems).unwrap();
        let mut retired = previous["profiles"][0].clone();
        retired["id"] = json!("cupertino-ui");
        previous["profiles"].as_array_mut().unwrap().push(retired);
        previous["profiles"][0]["extension"] = json!(true);
        let raw = serde_json::to_string(&previous).unwrap();
        fs::write(root.join(PROFILES_FILE), &raw).unwrap();
        let mut config: Value =
            serde_json::from_str(&fs::read_to_string(root.join(CONFIG)).unwrap()).unwrap();
        config["extension"] = json!({"note":"project-only"});
        config["registries"] = json!({"@example": "project-only"});
        fs::write(root.join(CONFIG), config.to_string()).unwrap();
        input.icon_library = Some("tabler".into());
        input.edits.push("iconLibrary".into());
        input.css = Some(":root { --primary: oklch(0.5 0.2 150); }".into());
        let preview = preview_theme(&ws, &input).unwrap();
        let review = preview.code_review.unwrap();
        assert!(!serde_json::to_string(&review)
            .unwrap()
            .contains("project-only"));
        let backup = &review.files[0].path;
        assert!(backup.starts_with(".figmify/design-systems-backup-"));
        assert!(!root.join(backup).exists());
        assert_eq!(fs::read_to_string(root.join(PROFILES_FILE)).unwrap(), raw);
        let (_, written) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_eq!(
            written,
            [backup.as_str(), PROFILES_FILE, THEME_FILE, CONFIG]
        );
        assert_eq!(fs::read_to_string(root.join(backup)).unwrap(), raw);
        let updated: Value =
            serde_json::from_str(&fs::read_to_string(root.join(PROFILES_FILE)).unwrap()).unwrap();
        assert_eq!(updated["profiles"][0]["extension"], true);
        config["iconLibrary"] = json!("tabler");
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(root.join(CONFIG)).unwrap()).unwrap();
        assert_eq!(saved, config);
        let css = fs::read_to_string(root.join(THEME_FILE)).unwrap();
        assert!(css.contains("--primary: oklch(0.5 0.2 150);"));
        assert_eq!(css, preview.css_declarations);
        assert!(review
            .files
            .iter()
            .any(|f| f.path == THEME_FILE
                && f.changes.iter().any(|change| change.contains("--primary"))));
    }

    #[test]
    fn sync_refresh_merges_only_reviewed_fields_after_an_external_profile_edit() {
        for site_only in [true, false] {
            let (_parent, mut ws, mut input) = project("shadcn-ui");
            let root = ws.target_repo_path.clone().unwrap();
            let profile = root.join(PROFILES_FILE);
            if site_only {
                input.edits.clear();
                input.site_mode = Some("light".into());
            }
            let before = state(&ws);
            let stale = preview_theme(&ws, &input).unwrap();
            let mut current = serde_json::to_value(&ws.design_systems).unwrap();
            let active = current["profiles"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|p| p["id"] == ws.active_ds().id)
                .unwrap();
            active["name"] = json!("External edit");
            let mut added = active.clone();
            added["id"] = json!("external");
            added["isBuiltin"] = json!(false);
            current["profiles"].as_array_mut().unwrap().push(added);
            let external = current.to_string();
            fs::write(&profile, &external).unwrap();

            assert!(apply_reviewed_theme(&mut ws, &input, &stale.review_id).is_err());
            assert_eq!(state(&ws), before);
            assert!(fs::read_to_string(&profile).unwrap() == external);
            let fresh = preview_theme(&ws, &input).unwrap();
            let review = fresh.code_review.unwrap();
            assert!(review.compatible);
            assert_eq!(
                review.files.iter().any(|f| f.path == PROFILES_FILE),
                !site_only
            );
            apply_reviewed_theme(&mut ws, &input, &fresh.review_id).unwrap();
            let saved = fs::read_to_string(&profile).unwrap();
            if site_only {
                assert!(saved == external);
            } else {
                let store: DesignSystemStore = serde_json::from_str(&saved).unwrap();
                assert_eq!(store.active().name, "External edit");
                assert!(store.profiles.iter().any(|p| p.id == "external"));
                let primary = store
                    .active()
                    .reference_tokens
                    .iter()
                    .find(|t| t.css_var == "--primary")
                    .unwrap();
                assert_eq!(primary.mode_values["Light"], "#123456");
            }
        }
    }

    #[test]
    fn sync_keeps_nested_profile_extensions_on_color_edit() {
        let (_parent, mut ws, input) = project("shadcn-ui");
        let profile = ws.target_repo_path.as_ref().unwrap().join(PROFILES_FILE);
        let mut current = serde_json::to_value(&ws.design_systems).unwrap();
        for entry in current["profiles"].as_array_mut().unwrap() {
            entry["tokenConfig"]["extension"] = json!({"child": [1, 2]});
            entry["codeConnect"]["extension"] = json!({"child": [3, 4]});
            entry["referenceTokens"][0]["extension"] = json!([5, 6]);
        }
        fs::write(&profile, current.to_string()).unwrap();
        let fresh = preview_theme(&ws, &input).unwrap();
        apply_reviewed_theme(&mut ws, &input, &fresh.review_id).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&profile).unwrap()).unwrap();
        for entry in saved["profiles"].as_array().unwrap() {
            assert_eq!(entry["tokenConfig"]["extension"]["child"], json!([1, 2]));
            assert_eq!(entry["codeConnect"]["extension"]["child"], json!([3, 4]));
            assert_eq!(entry["referenceTokens"][0]["extension"], json!([5, 6]));
        }
    }

    #[test]
    fn sync_keeps_migration_backup_if_third_write_fails_and_profile_changed() {
        let (_parent, mut ws, input) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let mut previous = serde_json::to_value(&ws.design_systems).unwrap();
        let mut retired = previous["profiles"][0].clone();
        retired["id"] = json!("cupertino-ui");
        previous["profiles"].as_array_mut().unwrap().push(retired);
        let raw = previous.to_string();
        fs::write(root.join(PROFILES_FILE), &raw).unwrap();
        let before = state(&ws);
        let mut plan = prepare_theme(&ws, &input).unwrap();
        let sync = plan.code_sync.as_mut().unwrap();
        let backup = sync.writes[0].0.clone();
        assert_eq!(sync.writes[1].0, PROFILES_FILE);
        assert_eq!(sync.writes[2].0, THEME_FILE);
        sync.before_write = Some(|root, index| {
            if index == 2 {
                fs::write(root.join(PROFILES_FILE), "external").unwrap();
                return Err(AppError::Io(std::io::Error::other("disk full")));
            }
            Ok(())
        });
        let message = publish_theme(&mut ws, plan).unwrap_err().to_string();
        assert!(
            root.join(&backup).is_file(),
            "lost original migration backup"
        );
        assert!(fs::read_to_string(root.join(&backup)).unwrap() == raw);
        assert!(message.contains(&backup) && message.contains(PROFILES_FILE));
        assert_eq!(
            fs::read_to_string(root.join(PROFILES_FILE)).unwrap(),
            "external"
        );
        assert_eq!(state(&ws), before);
    }

    #[test]
    fn sync_refresh_never_overwrites_a_conflicting_token_field() {
        let (_parent, mut ws, input) = project("shadcn-base-ui");
        let profile = ws.target_repo_path.as_ref().unwrap().join(PROFILES_FILE);
        let before = state(&ws);
        let stale = preview_theme(&ws, &input).unwrap();
        let mut external = ws.design_systems.clone();
        let primary = external
            .active_mut()
            .reference_tokens
            .iter_mut()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        primary.mode_values.insert("Light".into(), "#ABCD00".into());
        let raw = serde_json::to_string(&external).unwrap();
        fs::write(&profile, &raw).unwrap();
        assert!(apply_reviewed_theme(&mut ws, &input, &stale.review_id).is_err());
        let fresh = preview_theme(&ws, &input).unwrap();
        let review = fresh.code_review.unwrap();
        assert!(!review.compatible);
        assert!(review.warnings[0].contains("Reabra o projeto"));
        assert!(apply_reviewed_theme(&mut ws, &input, &fresh.review_id).is_err());
        assert!(fs::read_to_string(&profile).unwrap() == raw);
        assert_eq!(state(&ws), before);
    }

    fn edit_canvas_only(ws: &mut WorkspaceState, mut input: ShadcnThemeInput) -> ShadcnThemeInput {
        input.sync_to_code = false;
        let path = ws.target_repo_path.as_ref().unwrap().join(PROFILES_FILE);
        let old = fs::read(&path).unwrap();
        let preview = preview_theme(ws, &input).unwrap();
        let (_, files) = apply_reviewed_theme(ws, &input, &preview.review_id).unwrap();
        assert!(files.is_empty());
        assert!(fs::read(path).unwrap() == old);
        ShadcnThemeInput {
            source_revision: Some(theme_context(ws, None, None).unwrap().source_revision),
            sync_to_code: true,
            ..Default::default()
        }
    }

    fn sync_after_reopening(second_color: Option<&str>) {
        let (_parent, mut ws, first) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let mut input = edit_canvas_only(&mut ws, first);
        if let Some(color) = second_color {
            input.css = Some(format!(":root {{ --primary: {color}; }}"));
            input.edits = vec!["css".into()];
        }
        let before = state(&ws);
        let expected = second_color.unwrap_or("#123456");
        let preview = preview_theme(&ws, &input).unwrap();
        let review = preview.code_review.unwrap();
        assert!(review.compatible, "{:?}", review.warnings);
        let file = review
            .files
            .iter()
            .find(|f| f.path == PROFILES_FILE)
            .expect("pending profile");
        assert!(file
            .changes
            .iter()
            .any(|c| c.contains("--primary") && c.contains(expected)));
        let (_, written) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert!(written.iter().any(|name| name == PROFILES_FILE));
        let saved = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
        let primary = saved
            .active()
            .reference_tokens
            .iter()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        assert_eq!(primary.mode_values["Light"], expected);
        if second_color.is_none() {
            assert_eq!(state(&ws), before);
        }
        let reopened = ShadcnThemeInput {
            source_revision: Some(theme_context(&ws, None, None).unwrap().source_revision),
            sync_to_code: true,
            ..Default::default()
        };
        assert!(preview_theme(&ws, &reopened)
            .unwrap()
            .code_review
            .unwrap()
            .files
            .is_empty());
    }

    #[test]
    fn sync_includes_an_earlier_canvas_only_color_without_more_edits() {
        sync_after_reopening(None);
    }

    #[test]
    fn sync_compares_a_second_color_against_the_value_before_local_edits() {
        sync_after_reopening(Some("#985612"));
    }

    #[test]
    fn sync_rejects_a_concurrent_edit_to_a_pending_canvas_only_color() {
        let (_parent, mut ws, first) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let input = edit_canvas_only(&mut ws, first);
        let mut disk = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
        let primary = disk
            .active_mut()
            .reference_tokens
            .iter_mut()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        primary.mode_values.insert("Light".into(), "#AA1122".into());
        let profile = disk.save_to_path(&root).unwrap();
        let raw = fs::read(&profile).unwrap();
        let preview = preview_theme(&ws, &input).unwrap();
        assert!(!preview.code_review.unwrap().compatible);
        assert!(apply_reviewed_theme(&mut ws, &input, &preview.review_id).is_err());
        assert!(fs::read(&profile).unwrap() == raw);
    }

    #[test]
    fn sync_retry_preserves_pending_fields_and_the_original_disk_baseline() {
        let (_parent, mut ws, first) = project("shadcn-ui");
        let second = edit_canvas_only(&mut ws, first);
        let mut input = edit_canvas_only(
            &mut ws,
            ShadcnThemeInput {
                edits: vec!["css".into()],
                css: Some(":root { --primary: #222222; }".into()),
                ..second
            },
        );
        let mut plan = prepare_theme(&ws, &input).unwrap();
        plan.code_sync.as_mut().unwrap().before_write = Some(|_, index| {
            if index == 1 {
                return Err(AppError::Io(std::io::Error::other("disk full")));
            }
            Ok(())
        });
        assert!(publish_theme(&mut ws, plan).is_err());
        assert!(!ws.pending_theme_references.is_empty());
        input.css = Some(":root { --primary: #334455; }".into());
        input.edits = vec!["css".into()];
        let preview = preview_theme(&ws, &input).unwrap();
        assert!(preview.code_review.as_ref().unwrap().compatible);
        apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert!(ws.pending_theme_references.is_empty());
        let saved = DesignSystemStore::load_from_path(ws.target_repo_path.as_ref().unwrap())
            .unwrap()
            .unwrap();
        let primary = saved
            .active()
            .reference_tokens
            .iter()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        assert_eq!(primary.mode_values["Light"], "#334455");
    }

    #[test]
    fn sync_pending_references_belong_to_one_repository_and_profile() {
        let (_parent, mut ws, first) = project("shadcn-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let mut input = edit_canvas_only(&mut ws, first);
        let mut disk = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
        disk.set_active("shadcn-base-ui").unwrap();
        disk.save_to_path(&root).unwrap();
        ws.design_systems.set_active("shadcn-base-ui").unwrap();
        let check = |ws: &WorkspaceState, input: &mut ShadcnThemeInput| {
            input.source_revision = Some(theme_context(ws, None, None).unwrap().source_revision);
            let review = preview_theme(ws, input).unwrap().code_review.unwrap();
            assert!(review.compatible);
            assert!(review.files.iter().all(|f| f.path != PROFILES_FILE));
        };
        check(&ws, &mut input);
        let (_other_parent, other, _) = project("shadcn-ui");
        crate::workspace::Repository::load(other.target_repo_path.unwrap())
            .unwrap()
            .apply(&mut ws);
        assert!(ws.pending_theme_references.is_empty());
        check(&ws, &mut input);
    }

    #[test]
    fn sync_after_library_undo_and_redo_uses_the_visible_color_in_profile_and_css() {
        use crate::editor::library::{redo_in_workspace, undo_in_workspace};
        for redo in [false, true] {
            let (_parent, mut ws, first) = project("shadcn-ui");
            let root = ws.target_repo_path.clone().unwrap();
            let original = theme_context(&ws, None, None).unwrap();
            let library = original.target_doc_id.unwrap();
            let mut input = edit_canvas_only(&mut ws, first);
            undo_in_workspace(&mut ws.documents, &mut ws.history, &library).unwrap();
            if redo {
                redo_in_workspace(&mut ws.documents, &mut ws.history, &library).unwrap();
            }
            let ctx = theme_context(&ws, None, None).unwrap();
            let expected = if redo {
                "#123456"
            } else {
                &original.light_tokens["--primary"]
            };
            assert_eq!(ctx.light_tokens["--primary"], expected);
            input.source_revision = Some(ctx.source_revision);
            let preview = preview_theme(&ws, &input).unwrap();
            assert!(preview
                .css_declarations
                .contains(&format!("--primary: {expected};")));
            let review = preview.code_review.unwrap();
            assert!(review.compatible);
            assert_eq!(review.files.iter().any(|f| f.path == PROFILES_FILE), redo);
            apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
            let store = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
            for profile in [store.active(), ws.active_ds()] {
                let primary = profile
                    .reference_tokens
                    .iter()
                    .find(|t| t.css_var == "--primary")
                    .unwrap();
                assert_eq!(primary.mode_values["Light"], expected);
            }
            assert_eq!(
                fs::read_to_string(root.join(THEME_FILE)).unwrap(),
                preview.css_declarations
            );

            input.edits = vec!["css".into()];
            input.css = Some(":root { --primary: #112233; }".into());
            input.source_revision = Some(theme_context(&ws, None, None).unwrap().source_revision);
            let next = preview_theme(&ws, &input).unwrap();
            assert!(next.code_review.as_ref().unwrap().compatible);
            apply_reviewed_theme(&mut ws, &input, &next.review_id).unwrap();
            let store = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
            assert_eq!(
                store
                    .active()
                    .reference_tokens
                    .iter()
                    .find(|t| t.css_var == "--primary")
                    .unwrap()
                    .mode_values["Light"],
                "#112233"
            );
        }
    }

    #[test]
    fn history_reconciles_the_active_profile_without_writing_or_replaying_an_undone_color() {
        use crate::editor::library::{redo_in_workspace, undo_in_workspace};
        let (_parent, mut ws, mut first) = project("shadcn-base-ui");
        let root = ws.target_repo_path.clone().unwrap();
        let original = fs::read(root.join(PROFILES_FILE)).unwrap();
        let library = theme_context(&ws, None, None)
            .unwrap()
            .target_doc_id
            .unwrap();
        first.css = Some(":root { --primary: #123456; } .dark { --primary: #DDDDDD; }".into());
        let mut next = edit_canvas_only(&mut ws, first);
        for redo in [false, true, false] {
            if redo {
                redo_in_workspace(&mut ws.documents, &mut ws.history, &library).unwrap();
            } else {
                undo_in_workspace(&mut ws.documents, &mut ws.history, &library).unwrap();
            }
            reconcile_theme_history(&mut ws, &library);
            let active = ws
                .active_ds()
                .reference_tokens
                .iter()
                .find(|t| t.css_var == "--primary")
                .unwrap();
            let ctx = theme_context(&ws, None, None).unwrap();
            assert_eq!(active.mode_values["Light"], ctx.light_tokens["--primary"]);
            assert_eq!(active.mode_values["Dark"], ctx.dark_tokens["--primary"]);
            assert_eq!(
                active.value,
                if redo && ctx.color_mode == "light" {
                    &ctx.light_tokens["--primary"]
                } else {
                    &ctx.dark_tokens["--primary"]
                }
                .as_str()
            );
            assert!(fs::read(root.join(PROFILES_FILE)).unwrap() == original);
        }
        next.source_revision = Some(theme_context(&ws, None, None).unwrap().source_revision);
        next.edits = vec!["css".into()];
        next.css = Some(":root { --ring: #BB1234; }".into());
        let preview = preview_theme(&ws, &next).unwrap();
        let review = preview.code_review.as_ref().unwrap();
        assert!(review.compatible);
        assert!(!review
            .files
            .iter()
            .filter(|f| f.path == PROFILES_FILE)
            .flat_map(|f| &f.changes)
            .any(|change| change.contains("--primary")));
        apply_reviewed_theme(&mut ws, &next, &preview.review_id).unwrap();
        let saved = DesignSystemStore::load_from_path(&root).unwrap().unwrap();
        let primary = saved
            .active()
            .reference_tokens
            .iter()
            .find(|t| t.css_var == "--primary")
            .unwrap();
        assert_eq!(
            primary.mode_values["Light"],
            preview.light_tokens["--primary"]
        );
        assert_eq!(
            primary.mode_values["Dark"],
            preview.dark_tokens["--primary"]
        );
    }
}
