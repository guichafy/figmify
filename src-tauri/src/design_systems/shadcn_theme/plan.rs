//! Build the review from isolated transactions, including propagation and calculated colors.
use super::*;
use crate::design_systems::DesignSystemStore;
use crate::editor::modes::VariableEnv;
use crate::editor::{color_formulas::ColorFormula, history::EditorHistoryStore};
use crate::figma::parser::{
    extract_variable_alias_guid, FigNode, ParsedFigDocument, RawFigmaVariable,
};
use sha2::{Digest, Sha256};
use studio::ThemeChange;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AffectedFrame {
    doc_id: String,
    doc_name: String,
    frame_id: String,
    frame_name: String,
}

pub(super) struct ThemePlan {
    pub(super) resolved: ResolvedTheme,
    pub(super) code_sync: Option<sync::CodeSyncPlan>,
    pub(super) site_mode: Option<String>,
    pub(super) design_systems: DesignSystemStore,
    pub(super) documents: Vec<ParsedFigDocument>,
    pub(super) history: EditorHistoryStore,
    transactions: Vec<TransactionRequest>,
}

fn mode<'a>(col: &'a VariableCollection, name: &str) -> Option<&'a VariableMode> {
    col.modes.iter().find(|m| m.name.eq_ignore_ascii_case(name))
}

// Only extend the chosen collection. Another file may have the same GUID or name.
fn collection(
    doc: &ParsedFigDocument,
    id: Option<&str>,
    name: &str,
    needed: &[&str],
) -> VariableCollection {
    let kit = crate::figma::shadcn_kit::variables::build_collections_and_variables(&doc.id).0;
    let mut defaults = kit.into_iter().find(|c| c.name == name).unwrap();
    let existing = doc
        .variable_collections
        .iter()
        .find(|c| id.map_or_else(|| c.name.eq_ignore_ascii_case(name), |id| c.id == id));
    if let Some(existing) = existing {
        let mut col = existing.clone();
        for m in defaults.modes {
            if needed.iter().any(|s| s.eq_ignore_ascii_case(&m.name))
                && mode(&col, &m.name).is_none()
            {
                let mut new = m;
                let mut next = 101;
                while col.modes.iter().any(|m| m.mode_id == new.mode_id) {
                    new.mode_id = format!("10:{next}");
                    next += 1;
                }
                col.modes.push(new);
            }
        }
        return col;
    }
    let taken = |id: &str| {
        doc.variable_collections.iter().any(|c| c.id == id)
            || doc.variables.iter().any(|v| v.id == id)
            || crate::figma::parser::find_node(doc, id).is_some()
    };
    if taken(&defaults.id) {
        let mut next = if name == "Style" { 502 } else { 501 };
        while taken(&format!("10:{next}")) {
            next += 2;
        }
        defaults.id = format!("10:{next}");
    }
    defaults
}

pub(super) fn variable<'a>(
    doc: &'a ParsedFigDocument,
    col: &VariableCollection,
    name: &str,
) -> Option<&'a RawFigmaVariable> {
    let index = crate::editor::modes::variable_index(&doc.variables, col, name)?;
    doc.variables.get(index)
}

fn formatted(value: &Value) -> Option<String> {
    value
        .as_f64()
        .map(|v| format!("{v}px"))
        .or_else(|| value.as_str().map(String::from))
}

fn conversion(var: &RawFigmaVariable, mid: &str) -> Option<String> {
    match var.color_formulas.get(mid) {
        Some(ColorFormula::Alpha { .. }) => Some("Alpha"),
        Some(ColorFormula::Mix { .. }) => Some("Mix"),
        Some(ColorFormula::Alias { .. }) => Some("Alias"),
        None if var
            .mode_values
            .get(mid)
            .and_then(extract_variable_alias_guid)
            .is_some()
            || (var.alias_target.is_some() && var.color_formulas.is_empty()) =>
        {
            Some("Alias")
        }
        None => None,
    }
    .map(String::from)
}

fn updates(
    doc: &ParsedFigDocument,
    theme: &VariableCollection,
    styles: &VariableCollection,
    resolved: &ResolvedTheme,
) -> AppResult<Vec<VariableUpdate>> {
    let mut updates = Vec::new();
    let preview = &resolved.preview;
    let ctx = resolved.context.as_ref();
    let mut add = |col: &VariableCollection,
                   name: String,
                   kind: &str,
                   mode_name: &str,
                   value: Value|
     -> AppResult<()> {
        let mid = &mode(col, mode_name)
            .ok_or_else(|| AppError::InvalidInput("O modo do tema não está disponível.".into()))?
            .mode_id;
        if let Some(var) = variable(doc, col, &name) {
            if var.value_type != kind {
                return Err(AppError::InvalidInput(format!(
                    "Tipo incompatível em {name}."
                )));
            }
            // An explicit color edit can match the cached default of an alias while
            // differing from the effective color of the selected frame.
            if var.mode_values.get(mid).and_then(formatted) == formatted(&value)
                && !(kind == "COLOR" && ctx.is_some() && conversion(var, mid).is_some())
            {
                return Ok(());
            }
        }
        updates.push(VariableUpdate {
            collection_name: col.id.clone(),
            variable_name: name,
            value_type: kind.into(),
            mode_values: HashMap::from([(mid.clone(), value)]),
        });
        Ok(())
    };
    for (key, light) in &preview.light_tokens {
        let dark = &preview.dark_tokens[key];
        let name = format!("color/{}", &key[2..]);
        let old = variable(doc, theme, &name);
        let light_changed = ctx.is_none_or(|c| c.light_tokens.get(key) != Some(light));
        let dark_changed = ctx.is_none_or(|c| c.dark_tokens.get(key) != Some(dark));
        if !light_changed && !dark_changed {
            continue;
        }
        for (mode_name, changed, value) in [
            ("Light", light_changed, light),
            ("Dark", dark_changed, dark),
        ] {
            // A new variable and a sparse variable both fall back to their primary
            // value. Materialize the other mode before the edit can change that fallback.
            let has_value = old.is_some_and(|v| {
                mode(theme, mode_name).is_some_and(|m| {
                    v.mode_values
                        .keys()
                        .any(|k| k == &m.mode_id || k.eq_ignore_ascii_case(mode_name))
                })
            });
            if changed || !has_value {
                add(theme, name.clone(), "COLOR", mode_name, json!(value))?;
            }
        }
    }
    if resolved.change_radius {
        for (_, name, px) in preview.metrics.radii() {
            add(styles, name.into(), "FLOAT", &preview.style, json!(px))?;
        }
    }
    for (&name, px) in &resolved.density_updates {
        add(styles, name.into(), "FLOAT", &preview.style, json!(px))?;
    }
    for (key, value) in &resolved.style_updates {
        add(
            styles,
            key[2..].replace('-', "/"),
            "STRING",
            &preview.style,
            json!(value),
        )?;
    }
    Ok(updates)
}

// Gallery thumbnails need the same mode-local recalculation as a staged edit.
// Keep pages, images, other documents and the workspace history out of this operation.
pub(super) fn resolve_gallery_colors(
    doc: &ParsedFigDocument,
    resolved: &mut ResolvedTheme,
) -> AppResult<()> {
    let Some(ctx) = resolved.context.as_ref() else { return Ok(()) };
    let theme = collection(doc, ctx.theme_collection_id.as_deref(), "Theme", &["Light", "Dark"]);
    let styles = collection(doc, ctx.style_collection_id.as_deref(), "Style", &[&resolved.preview.style]);
    let changes = updates(doc, &theme, &styles, resolved)?.into_iter()
        .filter(|update| update.collection_name == theme.id)
        .collect::<Vec<_>>();
    if changes.is_empty() {
        return Ok(());
    }
    let mut copy = crate::editor::create_blank_document(doc.name.clone(), doc.role.clone(), None);
    copy.id = doc.id.clone();
    copy.variable_collections = doc.variable_collections.clone();
    copy.variables = doc.variables.clone();
    let mut ops = Vec::new();
    if !copy.variable_collections.contains(&theme) {
        ops.push(EditorOp::ExtendVariableCollection { collection: theme });
    }
    ops.push(EditorOp::UpdateDocumentVariables { updates: changes, create_missing: true });
    crate::editor::ops::apply_ops_to_document(&mut copy, &ops)?;
    variable_changes(resolved, doc, &copy);
    Ok(())
}

// Inspect the final document, since a manual color edit can remove a dependency.
// Follow both inputs of Mix, including indirect dependencies, within this mode.
fn contrast_dependencies<'a>(
    doc: Option<&'a ParsedFigDocument>,
    theme_id: Option<&str>,
) -> impl Fn(&str, &str, &str) -> bool + 'a {
    let theme = doc.and_then(|doc| doc.variable_collections.iter().find(|c| {
        theme_id.map_or_else(|| c.name.eq_ignore_ascii_case("Theme"), |id| c.id == id)
    }));
    let variables: HashMap<_, _> = doc.into_iter().flat_map(|d| &d.variables)
        .map(|v| (v.id.as_str(), v)).collect();
    move |side, background, foreground| {
        let (Some(doc), Some(theme)) = (doc, theme) else { return false };
        let Some(side) = mode(theme, side) else { return false };
        let find = |token: &str| variable(doc, theme, &format!("color/{}", &token[2..]));
        let (Some(surface), Some(text)) = (find(background), find(foreground)) else { return false };
        let mut visited = std::collections::HashSet::new();
        let mut pending = vec![surface];
        while let Some(var) = pending.pop() {
            if var.id == text.id {
                return true;
            }
            if !visited.insert(&var.id) {
                continue;
            }
            let mut follow = |id: &str| {
                if let Some(next) = variables.get(id) {
                    pending.push(*next);
                }
            };
            match var.color_formulas.get(&side.mode_id) {
                Some(ColorFormula::Alias { base } | ColorFormula::Alpha { base, .. }) => follow(base),
                Some(ColorFormula::Mix { base, other, .. }) => {
                    follow(base);
                    follow(other);
                }
                None => {
                    let raw = var.mode_values.get(&side.mode_id).unwrap_or(&var.value);
                    if let Some(id) = extract_variable_alias_guid(raw) {
                        follow(&id);
                    }
                }
            }
        }
        false
    }
}

impl ThemePlan {
    fn transactions(
        &mut self,
        ws: &WorkspaceState,
        input: &ShadcnThemeInput,
        label: &str,
        source: &str,
    ) -> AppResult<()> {
        let ctx = self.resolved.context.as_ref();
        let Some(target) = ctx
            .and_then(|c| c.target_doc_id.as_ref())
            .and_then(|id| ws.documents.iter().find(|d| &d.id == id))
            .or_else(|| studio::target(ws).map(|i| &ws.documents[i]))
        else {
            return Ok(());
        };
        let theme = collection(
            target,
            ctx.and_then(|c| c.theme_collection_id.as_deref()),
            "Theme",
            &["Light", "Dark"],
        );
        let styles = collection(
            target,
            ctx.and_then(|c| c.style_collection_id.as_deref()),
            "Style",
            &[&self.resolved.preview.style],
        );
        let updates = updates(target, &theme, &styles, &self.resolved)?;
        let preview = &mut self.resolved.preview;
        let style = self.resolved.change_style.then_some(preview.style.clone());
        let mut initial = Vec::new();
        for (col, requested) in [
            (&theme, input.active_color_mode.as_ref()),
            (&styles, style.as_ref()),
        ] {
            if (requested.is_some() || updates.iter().any(|u| u.collection_name == col.id))
                && !target.variable_collections.contains(col)
            {
                let old = target.variable_collections.iter().find(|c| c.id == col.id);
                let list = |c: &VariableCollection| {
                    c.modes
                        .iter()
                        .map(|m| m.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                preview.changes.push(ThemeChange {
                    doc_id: target.id.clone(),
                    doc_name: target.name.clone(),
                    collection_id: col.id.clone(),
                    mode: "Coleção".into(),
                    token: col.name.clone(),
                    before: old.map(list),
                    after: list(col),
                    ..Default::default()
                });
                initial.push(EditorOp::ExtendVariableCollection {
                    collection: col.clone(),
                });
            }
        }
        if !updates.is_empty() {
            initial.push(EditorOp::UpdateDocumentVariables {
                updates,
                create_missing: true,
            });
        }
        for doc in std::iter::once(target).chain(
            ws.documents
                .iter()
                .filter(|d| d.id != target.id && d.role == DocumentRole::Screen),
        ) {
            let mut ops = std::mem::take(&mut initial);
            if doc.role == DocumentRole::Screen || ws.documents.len() == 1 {
                for page in doc.pages.iter() {
                    for frame in page.children.iter().filter(|f| f.node_type == "FRAME") {
                        for (col, requested, key) in [
                            (&styles, style.as_ref(), "Estilo"),
                            (&theme, input.active_color_mode.as_ref(), "Modo das telas"),
                        ] {
                            let Some(name) = requested else { continue };
                            let next = mode(col, name).ok_or_else(|| {
                                AppError::InvalidInput("Modo desconhecido.".into())
                            })?;
                            let before = current::active_mode(col, &[page, frame]);
                            if before == Some(next) {
                                continue;
                            }
                            preview.changes.push(ThemeChange {
                                doc_id: doc.id.clone(),
                                doc_name: doc.name.clone(),
                                collection_id: col.id.clone(),
                                mode_id: next.mode_id.clone(),
                                frame_id: Some(frame.id.clone()),
                                frame_name: Some(frame.name.clone()),
                                mode: col.name.clone(),
                                token: key.into(),
                                before: before.map(|m| m.name.clone()),
                                after: next.name.clone(),
                                ..Default::default()
                            });
                            ops.push(EditorOp::SetCollectionMode {
                                library_id: Some(target.id.clone()),
                                node_id: frame.id.clone(),
                                collection_id: col.id.clone(),
                                mode_id: next.mode_id.clone(),
                            });
                        }
                    }
                }
            }
            if !ops.is_empty() {
                self.transactions.push(TransactionRequest {
                    doc_id: doc.id.clone(),
                    ops,
                    label: label.into(),
                    source: source.into(),
                    coalesce_key: None,
                });
            }
        }
        Ok(())
    }

    fn stage(&mut self, ws: &WorkspaceState, origin: Option<&str>) -> AppResult<Sha256> {
        for request in &self.transactions {
            execute_in_workspace(&mut self.documents, &mut self.history, request)?;
        }
        let mut signature = Sha256::new();
        for (before, after) in ws.documents.iter().zip(&self.documents) {
            let changed_variables = before.variables != after.variables
                || before.variable_collections != after.variable_collections;
            if !changed_variables && before.pages == after.pages {
                continue;
            }
            // Gate on all changed documents, independent of which details are shown.
            self.resolved.preview.requires_review |= origin != Some(after.id.as_str());
            for (p, q) in before.pages.iter().zip(after.pages.iter()) {
                review_layers(
                    p,
                    q,
                    after,
                    &mut self.resolved.preview.affected_frames,
                    &mut signature,
                )?;
            }
            if changed_variables {
                signature.update(serde_json::to_vec(&serde_json::to_value((
                    &after.id,
                    &after.variable_collections,
                    &after.variables,
                ))?)?);
                variable_changes(&mut self.resolved, before, after);
                review_style_aliases(&mut self.resolved, after);
            }
            let preview = &mut self.resolved.preview;
            if !preview.changes.iter().any(|c| c.doc_id == after.id)
                && !preview.affected_frames.iter().any(|f| f.doc_id == after.id)
            {
                preview
                    .warnings
                    .push(format!("Vínculos atualizados em {}.", after.name));
            }
        }
        Ok(signature)
    }
}

// Include bindings and effective values in the review without sending layer contents to IPC.
// A parent frame is affected even when only its descendants changed.
fn review_layers(
    before: &FigNode,
    after: &FigNode,
    doc: &ParsedFigDocument,
    affected: &mut Vec<AffectedFrame>,
    signature: &mut Sha256,
) -> AppResult<()> {
    if before == after {
        return Ok(());
    }
    let shallow = |node: &FigNode| {
        let mut layer = (**node).clone();
        layer.children.clear();
        layer
    };
    let old = shallow(before);
    let new = shallow(after);
    if old != new || new.node_type == "FRAME" || before.children.len() != after.children.len() {
        signature.update(serde_json::to_vec(&serde_json::to_value((
            &doc.id, old, &new,
        ))?)?);
        affected.push(AffectedFrame {
            doc_id: doc.id.clone(),
            doc_name: doc.name.clone(),
            frame_id: new.id,
            frame_name: new.name,
        });
    }
    for (p, q) in before.children.iter().zip(&after.children) {
        review_layers(p, q, doc, affected, signature)?;
    }
    Ok(())
}

// An alias can change its effective value without changing any bytes of its variable.
// Re-read the proposed mode after all transactions, before validating or signing it.
fn review_style_aliases(resolved: &mut ResolvedTheme, after: &ParsedFigDocument) {
    let context = resolved.context.as_ref();
    if context
        .and_then(|c| c.target_doc_id.as_ref())
        .is_some_and(|id| id != &after.id)
    {
        return;
    }
    let styles = after.variable_collections.iter().find(|c| {
        context
            .and_then(|ctx| ctx.style_collection_id.as_ref())
            .map_or_else(|| c.name.eq_ignore_ascii_case("Style"), |id| &c.id == id)
    });
    let preview = &mut resolved.preview;
    let Some(styles) = styles else { return };
    let Some(selected) = mode(styles, &preview.style) else {
        return;
    };
    let modes = context.map(|ctx| ctx.modes.clone()).unwrap_or_default();
    let mut final_metrics =
        current::style_values(Some(after), Some(styles), modes, &preview.style).metrics;
    if preview.style.eq_ignore_ascii_case("Lyra") {
        final_metrics.set_radius(0.);
    }
    for ((name, previous), (_, next)) in preview
        .metrics
        .measurements()
        .into_iter()
        .zip(final_metrics.measurements())
    {
        if previous == next {
            continue;
        }
        let Some(var) = variable(after, styles, name) else {
            continue;
        };
        let token = if name == "radius/control" {
            preview.radius = Some(format!("{}rem", next / 16.));
            "--radius".into()
        } else {
            format!("--{}", name.replace('/', "-"))
        };
        preview.changes.push(ThemeChange {
            doc_id: after.id.clone(),
            doc_name: after.name.clone(),
            collection_id: styles.id.clone(),
            mode_id: selected.mode_id.clone(),
            variable_id: Some(var.id.clone()),
            mode: selected.name.clone(),
            token,
            before: Some(format!("{previous}px")),
            after: format!("{next}px"),
            derived: true,
            ..Default::default()
        });
    }
    preview.metrics = final_metrics;
}

fn variable_changes(
    resolved: &mut ResolvedTheme,
    before: &ParsedFigDocument,
    after: &ParsedFigDocument,
) {
    let preview = &mut resolved.preview;
    let context = resolved.context.as_ref();
    let mut environments = None;
    for var in &after.variables {
        let Some(col) = after
            .variable_collections
            .iter()
            .find(|c| c.id == var.collection_id)
        else {
            continue;
        };
        let old = before.variables.iter().find(|v| v.id == var.id);
        let theme = col.name.eq_ignore_ascii_case("Theme")
            && context
                .and_then(|ctx| ctx.theme_collection_id.as_ref())
                .is_none_or(|id| id == &col.id);
        if old == Some(var) && (!theme || var.color_formulas.is_empty()) {
            continue;
        }
        for mode in &col.modes {
            let mid = &mode.mode_id;
            let derived = var.color_formulas.contains_key(mid);
            let converted = old.filter(|_| !derived).and_then(|v| conversion(v, mid));
            // Formula caches describe the default palette. A different palette inherited
            // by the frame can change the visible result even if both caches are equal.
            let (prev, value) = if theme && (derived || converted.is_some()) {
                let (original, proposed) = environments.get_or_insert_with(|| {
                    (
                        VariableEnv::from_documents(std::slice::from_ref(before)),
                        VariableEnv::from_documents(std::slice::from_ref(after)),
                    )
                });
                let mut modes = context.map(|ctx| ctx.modes.clone()).unwrap_or_default();
                modes.insert(col.id.clone(), mid.clone());
                let color = |env: &VariableEnv<'_>| {
                    let value = env.resolve_value(&var.id, &modes, None)?;
                    Color::parse(value.as_str()?).map(Color::to_hex)
                };
                (old.and_then(|_| color(original)), color(proposed))
            } else {
                (
                    old.and_then(|v| v.mode_values.get(mid)).and_then(formatted),
                    var.mode_values.get(mid).and_then(formatted),
                )
            };
            let Some(value) = value else {
                continue;
            };
            if prev.as_ref() == Some(&value) {
                continue;
            }
            let token = match var.name.as_str() {
                "radius/control" => "--radius".into(),
                name => format!(
                    "--{}",
                    name.trim_start_matches("color/")
                        .trim_start_matches("--")
                        .replace('/', "-")
                ),
            };
            if derived && theme && preview.light_tokens.contains_key(&token) {
                let (tokens, css, raw) = if mode.name.eq_ignore_ascii_case("Light") {
                    (
                        &mut preview.light_tokens,
                        &mut preview.light_css,
                        &mut resolved.light_css,
                    )
                } else if mode.name.eq_ignore_ascii_case("Dark") {
                    (
                        &mut preview.dark_tokens,
                        &mut preview.dark_css,
                        &mut resolved.dark_css,
                    )
                } else {
                    continue;
                };
                for map in [tokens, css, raw] {
                    map.insert(token.clone(), value.clone());
                }
            }
            preview.changes.push(ThemeChange {
                doc_id: after.id.clone(),
                doc_name: after.name.clone(),
                collection_id: col.id.clone(),
                mode_id: mid.clone(),
                variable_id: Some(var.id.clone()),
                mode: mode.name.clone(),
                token,
                before: prev,
                after: value,
                conversion: converted,
                derived,
                ..Default::default()
            });
        }
    }
}

pub(super) fn new_color_reference(key: &str) -> DesignToken {
    let slug = key.trim_start_matches("--");
    DesignToken::profile_token(
        format!("shadcn-tok-{slug}"),
        format!("color/{slug}"),
        key,
        "Theme",
        "color",
        String::new(),
        "Tema shadcn",
    )
}

fn profile_changes(plan: &mut ThemePlan, input: &ShadcnThemeInput) {
    let profile = plan.design_systems.active_mut();
    let preview = &mut plan.resolved.preview;
    let ctx = plan.resolved.context.as_ref();
    let active = input
        .active_color_mode
        .as_deref()
        .or_else(|| ctx.map(|c| c.color_mode.as_str()))
        .unwrap_or("dark");
    let mut record = |key: &str, mode: &str, before: Option<String>, value: &str| {
        if before.as_deref() != Some(value) {
            let source_mode = match (key, mode) {
                ("--radius", _) => preview.style.as_str(),
                (_, "Atual") => active,
                _ => mode,
            };
            let source = preview.changes.iter().find(|entry| {
                entry.token == key
                    && entry.mode.eq_ignore_ascii_case(source_mode)
                    && entry.variable_id.is_some()
            });
            preview.profile_changes.push(ThemeChange {
                doc_id: source.map(|entry| entry.doc_id.clone()).unwrap_or_default(),
                collection_id: source
                    .map(|entry| entry.collection_id.clone())
                    .unwrap_or_default(),
                mode_id: source
                    .map(|entry| entry.mode_id.clone())
                    .unwrap_or_default(),
                variable_id: source.and_then(|entry| entry.variable_id.clone()),
                mode: mode.into(),
                token: key.into(),
                before,
                after: value.into(),
                ..Default::default()
            });
        }
    };
    for (key, light) in &preview.light_tokens {
        let dark = &preview.dark_tokens[key];
        let light_changed = ctx.is_none_or(|c| c.light_tokens.get(key) != Some(light));
        let dark_changed = ctx.is_none_or(|c| c.dark_tokens.get(key) != Some(dark));
        if !light_changed && !dark_changed {
            continue;
        }
        let existing = profile
            .reference_tokens
            .iter()
            .position(|t| t.css_var == *key);
        let index = existing.unwrap_or_else(|| {
            let index = profile.reference_tokens.len();
            profile.reference_tokens.push(new_color_reference(key));
            index
        });
        let token = &mut profile.reference_tokens[index];
        let light_active = active.eq_ignore_ascii_case("Light");
        let update_default = existing.is_none()
            || if light_active {
                light_changed
            } else {
                dark_changed
            };
        for (mode, changed, value) in [
            ("Light", light_changed, light),
            ("Dark", dark_changed, dark),
        ] {
            if changed || (update_default && !token.mode_values.contains_key(mode)) {
                let previous = token.mode_values.insert(mode.into(), value.clone());
                record(key, mode, previous, value);
            }
        }
        if update_default {
            let value = if light_active { light } else { dark };
            record(key, "Atual", existing.map(|_| token.value.clone()), value);
            token.value.clone_from(value);
        }
    }
    if plan.resolved.change_radius
        && (ctx.is_none() || preview.changes.iter().any(|v| v.token == "--radius"))
    {
        if let Some(token) = profile
            .reference_tokens
            .iter_mut()
            .find(|t| t.css_var == "--radius")
        {
            let next = format!("{}px", preview.metrics.radius_control);
            record("--radius", "Atual", Some(token.value.clone()), &next);
            token.value = next;
        }
    }
}

pub(super) fn prepare_theme(ws: &WorkspaceState, input: &ShadcnThemeInput) -> AppResult<ThemePlan> {
    prepare_theme_as(ws, input, None, "user")
}

pub(super) fn prepare_theme_as(
    ws: &WorkspaceState,
    input: &ShadcnThemeInput,
    label: Option<String>,
    source: &str,
) -> AppResult<ThemePlan> {
    let resolved = resolve_theme(ws, input)?;
    let edited = resolved
        .context
        .as_ref()
        .map(|ctx| current::edited_input(input, ctx))
        .transpose()?;
    let input = edited.as_ref().unwrap_or(input);
    let label = label.unwrap_or_else(|| format!("Tema shadcn ({})", resolved.preview.style));
    let mut plan = ThemePlan {
        resolved,
        code_sync: None,
        site_mode: input.site_mode.clone().or_else(|| {
            // Legacy calls used the same explicit choice for the screens and the site.
            input
                .source_revision
                .is_none()
                .then(|| input.active_color_mode.clone())
                .flatten()
        }),
        design_systems: ws.design_systems.clone(),
        documents: ws.documents.clone(),
        history: ws.history.clone(),
        transactions: vec![],
    };
    plan.transactions(ws, input, &label, source)?;
    let mut signature = plan.stage(ws, input.doc_id.as_deref())?;
    let preview = &plan.resolved.preview;
    if input.saved.is_some() || input
        .metric_overrides
        .as_ref()
        .is_some_and(|values| values.keys().any(|key| key.starts_with("sizeControl")))
        || preview
            .changes
            .iter()
            .any(|change| change.derived && change.token.starts_with("--size-control-"))
    {
        preview.metrics.validate_heights()?;
    }
    sync::reconcile_plan(ws, &mut plan);
    profile_changes(&mut plan, input);
    plan.resolved.preview.css_declarations =
        format_exact_theme_css(&plan.resolved, &plan.design_systems.active().brand_color);
    if input.sync_to_code {
        plan.resolved.preview.code_review = Some(match sync::prepare_code_sync(ws, &plan) {
            Ok(sync) => {
                signature.update(sync.signature());
                let review = sync.review.clone();
                plan.code_sync = Some(sync);
                review
            }
            Err(AppError::InvalidInput(message)) => sync::CodeReview::blocked(message),
            Err(error) => return Err(error),
        });
    }
    let context = plan.resolved.context.as_ref();
    let target = context.and_then(|ctx| ctx.target_doc_id.as_ref())
        .and_then(|id| plan.documents.iter().find(|doc| &doc.id == id))
        .or_else(|| studio::target(ws).map(|idx| &plan.documents[idx]));
    let preview = &mut plan.resolved.preview;
    // Formula results from the staged documents can change the final colors.
    preview.evaluate_contrast(contrast_dependencies(target, context.and_then(|ctx| ctx.theme_collection_id.as_deref())));
    preview.requires_review |= input.sync_to_code
        || input.edits.iter().any(|e| e == "replace")
        || preview
            .changes
            .iter()
            .any(|c| c.conversion.is_some() || c.mode == "Coleção");
    if !preview.changes.is_empty() && preview.affected_frames.is_empty() {
        preview
            .warnings
            .push("Nenhuma camada vinculada mudou de aparência.".into());
    }
    // Serialize via Value so map ordering cannot invalidate a review.
    let snapshot = serde_json::to_value((input, &*preview))?;
    signature.update(serde_json::to_vec(&snapshot)?);
    preview.review_id = signature
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::editor::{
        create_blank_document,
        library::{redo_in_workspace, undo_in_workspace},
    };
    use crate::figma::{
        parser::{parse_fig_bytes_with_archive, ParsedFigDocument},
        roundtrip::serialize_document_to_fig_bytes,
        shadcn_kit::variables::build_collections_and_variables,
    };

    fn screen(name: &str) -> ParsedFigDocument {
        let mut doc = create_blank_document(name.into(), DocumentRole::Screen, None);
        let frame = &mut doc.pages[0].children[0];
        frame.active_mode_id = Some("10:11".into());
        frame.active_modes.insert("10:1".into(), "10:11".into());
        frame
            .bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        frame.corner_radius = 8.;
        doc
    }

    fn workspace() -> WorkspaceState {
        let mut ws = WorkspaceState::empty();
        let mut lib =
            create_blank_document("Biblioteca.ds.fig".into(), DocumentRole::DesignSystem, None);
        (lib.variable_collections, lib.variables) = build_collections_and_variables(&lib.id);
        ws.documents = vec![lib, screen("A.fig"), screen("B.fig")];
        ws
    }

    fn input(ws: &WorkspaceState) -> ShadcnThemeInput {
        let ctx = theme_context(ws, Some(&ws.documents[1].id), Some("1:10")).unwrap();
        ShadcnThemeInput {
            doc_id: ctx.doc_id,
            frame_id: ctx.frame_id,
            source_revision: Some(ctx.source_revision),
            edits: vec!["style".into(), "radius".into()],
            style: Some("maia".into()),
            radius: Some("16px".into()),
            ..Default::default()
        }
    }

    #[test]
    fn density_changes_only_edited_measures_and_supports_undo() {
        let mut ws = workspace();
        let mut data = serde_json::to_value(input(&ws)).unwrap();
        data["edits"] = json!(["metricOverrides"]);
        let parse = |overrides: Value| {
            let mut draft = data.clone();
            draft["metricOverrides"] = overrides;
            serde_json::from_value::<ShadcnThemeInput>(draft).unwrap()
        };
        let edit = parse(json!({"sizeControlMd": 38., "spacingGap": 0.}));
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.metrics.size_control_md, 38.);
        assert_eq!(preview.metrics.spacing_gap, 0.);
        assert_eq!(preview.changes.len(), 2);
        assert!(preview
            .changes
            .iter()
            .any(|c| c.token == "--size-control-md"
                && c.before.as_deref() == Some("36px")
                && c.after == "38px"));
        for invalid in [
            json!({"radiusControl": 12}),
            json!({"spacingCard": -1}),
            json!({"sizeControlSm": 0}),
            json!({"sizeControlMd": 40}),
        ] {
            assert!(preview_theme(&ws, &parse(invalid)).is_err());
        }
        let lib = ws.documents[0].id.clone();
        let before = ws.documents[0].variables.clone();
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        assert_ne!(before, ws.documents[0].variables);
        undo_in_workspace(&mut ws.documents, &mut ws.history, &lib).unwrap();
        assert_eq!(before, ws.documents[0].variables);
    }

    #[test]
    fn density_validates_resolved_aliases_and_reviews_derived_measures() {
        let mut ws = workspace();
        let mode = shadcn_style_values("Vega").unwrap().mode_id;
        for var in &mut ws.documents[0].variables {
            if var.name == "spacing/card" {
                var.mode_values.insert(mode.into(), json!(36.));
            } else if var.name == "size/control-md" {
                var.mode_values.insert(
                    mode.into(),
                    json!({"alias": {"guid": {"sessionID": 10, "localID": 206}}}),
                );
            }
        }
        let mut edit = input(&ws);
        edit.edits = vec!["metricOverrides".into()];
        edit.metric_overrides = Some(BTreeMap::from([("spacingCard".into(), 42.)]));
        let before = ws.documents[0].variables.clone();
        assert!(preview_theme(&ws, &edit).is_err());
        assert!(apply_theme_to_workspace(&mut ws, &edit, false).is_err());
        assert_eq!(ws.documents[0].variables, before);

        // The final medium height is 38. Checking against the original 36 would reject 37.
        edit.metric_overrides = Some(BTreeMap::from([
            ("spacingCard".into(), 38.),
            ("sizeControlSm".into(), 37.),
        ]));
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.metrics.size_control_md, 38.);
        assert!(preview.changes.iter().any(|change| change.derived
            && change.token == "--size-control-md"
            && change.before.as_deref() == Some("36px")
            && change.after == "38px"
            && change.conversion.is_none()));
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        let height = ws.documents[0]
            .variables
            .iter()
            .find(|v| v.name == "size/control-md")
            .unwrap();
        assert!(super::extract_variable_alias_guid(&height.mode_values[mode]).is_some());
        let library = &ws.documents[0];
        let state = &ws.history.by_doc[&library.id];
        let bytes = serialize_document_to_fig_bytes(
            library,
            None,
            &state.mutated_node_ids,
            &state.deleted_node_ids,
        )
        .unwrap();
        let (reopened, _) = parse_fig_bytes_with_archive(
            &bytes,
            None,
            library.name.clone(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let height = reopened
            .variables
            .iter()
            .find(|v| v.name == "size/control-md")
            .unwrap();
        assert_eq!(
            super::extract_variable_alias_guid(&height.mode_values[mode]).as_deref(),
            Some("10:206")
        );
    }

    #[test]
    fn review_matches_every_applied_change() {
        let mut ws = workspace();
        let input = input(&ws);
        let preview = preview_theme(&ws, &input).unwrap();
        for (key, before, after) in [
            ("--radius", "14px", "16px"),
            ("--radius-card", "20px", "18px"),
            ("--radius-badge", "999px", "14px"),
        ] {
            assert!(preview.changes.iter().any(|c| c.token == key
                && c.before.as_deref() == Some(before)
                && c.after == after));
        }
        assert_eq!(
            preview
                .changes
                .iter()
                .filter(|c| c.token == "Estilo")
                .count(),
            2
        );
        let (applied, _) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_eq!(preview.review_id, applied.review_id);
        for change in &preview.changes {
            if let Some(id) = &change.variable_id {
                let var = ws.documents[0]
                    .variables
                    .iter()
                    .find(|v| &v.id == id)
                    .unwrap();
                assert_eq!(
                    change.after,
                    format!("{}px", var.mode_values[&change.mode_id].as_f64().unwrap())
                );
            }
        }
        for doc in &ws.documents[1..] {
            let frame = &doc.pages[0].children[0];
            assert_eq!(frame.active_mode_id.as_deref(), Some("10:11"));
            assert_eq!(frame.corner_radius, 16.);
        }
        let lib = ws.documents[0].id.clone();
        undo_in_workspace(&mut ws.documents, &mut ws.history, &lib).unwrap();
        assert_eq!(ws.documents[1].pages[0].children[0].corner_radius, 14.);
        redo_in_workspace(&mut ws.documents, &mut ws.history, &lib).unwrap();
        assert_eq!(ws.documents[1].pages[0].children[0].corner_radius, 16.);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("A.fig");
        let doc = &ws.documents[1];
        let history = &ws.history.by_doc[&doc.id];
        let bytes = serialize_document_to_fig_bytes(
            doc,
            None,
            &history.mutated_node_ids,
            &history.deleted_node_ids,
        )
        .unwrap();
        std::fs::write(&path, bytes).unwrap();
        let saved = parse_fig_bytes_with_archive(
            &std::fs::read(path).unwrap(),
            None,
            "A.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap()
        .0;
        assert_eq!(saved.pages[0].children[0].corner_radius, 16.);
    }

    #[test]
    fn stale_review_cannot_mutate() {
        let mut ws = workspace();
        let request = input(&ws);
        let preview = preview_theme(&ws, &request).unwrap();
        let mut other = request.clone();
        other.radius = Some("12px".into());
        assert!(apply_reviewed_theme(&mut ws, &other, &preview.review_id).is_err());
        ws.documents[2].pages[0].children[0].name = "Renamed".into();
        assert!(apply_reviewed_theme(&mut ws, &request, &preview.review_id).is_err());
        assert!(ws.history.by_doc.is_empty());
    }

    #[test]
    fn failed_second_document_preserves_history() {
        let mut ws = workspace();
        ws.documents[2].id = ws.documents[1].id.clone();
        ws.documents[2].pages[0].children[0].id = "1:11".into();
        let request = input(&ws);
        let old = ws.documents[0].variables.clone();
        assert!(apply_theme_to_workspace(&mut ws, &request, false).is_err());
        assert!(ws.history.by_doc.is_empty());
        assert_eq!(old, ws.documents[0].variables);
    }

    #[test]
    fn color_edit_recalculates_dependencies_without_converting_them() {
        use crate::editor::color_formulas::ColorFormula;
        let mut ws = workspace();
        let doc = &mut ws.documents[0];
        let id = |name: &str| {
            doc.variables
                .iter()
                .find(|v| v.name == name)
                .unwrap()
                .id
                .clone()
        };
        let base = id("color/primary");
        let other = id("color/background");
        let alias = id("color/ring");
        let mix = id("color/card");
        let formulas = [
            (alias, ColorFormula::Alias { base: base.clone() }),
            (
                mix,
                ColorFormula::Mix {
                    base,
                    other,
                    percent: 50.,
                },
            ),
        ];
        for (id, formula) in &formulas {
            let var = doc.variables.iter_mut().find(|v| &v.id == id).unwrap();
            var.color_formulas.insert("10:11".into(), formula.clone());
        }
        let mut edit = input(&ws);
        edit.edits = vec!["css".into()];
        edit.css = Some(":root { --primary: #000000; }".into());
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.light_tokens["--ring"], "#000000");
        assert_eq!(preview.light_tokens["--card"], "#808080");
        assert_eq!(preview.changes.iter().filter(|c| c.derived).count(), 2);
        assert!(preview.changes.iter().all(|c| c.conversion.is_none()));
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        for (id, formula) in &formulas {
            let var = ws.documents[0]
                .variables
                .iter()
                .find(|v| &v.id == id)
                .unwrap();
            assert_eq!(&var.color_formulas["10:11"], formula);
        }
        edit.source_revision = input(&ws).source_revision;
        edit.css = Some(":root { --card: #123456; }".into());
        let next = preview_theme(&ws, &edit).unwrap();
        assert!(next.requires_review);
        assert_eq!(next.changes.len(), 1);
        assert_eq!(next.changes[0].conversion.as_deref(), Some("Mix"));
    }

    #[test]
    fn partial_collections_preserve_unedited_colors_and_undo_reverts_creation() {
        for (partial, missing_reference) in [(false, false), (true, false), (false, true)] {
            let mut ws = workspace();
            if missing_reference {
                ws.active_ds_mut().reference_tokens.retain(|t| t.css_var != "--primary");
            }
            ws.documents.remove(0);
            let doc = &mut ws.documents[1];
            if partial {
                let mut col = build_collections_and_variables(&doc.id).0.remove(0);
                col.id = "custom".into();
                col.modes.remove(0);
                doc.variable_collections.push(col);
            }
            let old = doc.variable_collections.clone();
            let id = doc.id.clone();
            let read = |ws: &WorkspaceState| theme_context(ws, Some(&id), Some("1:10")).unwrap();
            let initial = read(&ws);
            let mut edit = input(&ws);
            edit.edits = vec!["css".into()];
            edit.css = Some(":root { --primary: #123456; }".into());
            let preview = preview_theme(&ws, &edit).unwrap();
            assert!(preview.requires_review);
            assert_eq!(preview.changes.len(), 3);
            assert!(preview.changes.iter().all(|c| c.doc_id == id));
            apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
            let doc = &ws.documents[1];
            assert_eq!(doc.variables.len(), 1);
            assert_eq!(doc.variable_collections.len(), 1);
            assert_eq!(
                doc.variables[0].mode_values["10:12"],
                preview.dark_tokens["--primary"]
            );
            assert_eq!(doc.variables[0].mode_values["10:11"], "#123456");
            if partial {
                assert_eq!(doc.variables[0].collection_id, "custom");
            }
            undo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
            assert_eq!(ws.documents[1].variable_collections, old);
            assert!(ws.documents[1].variables.is_empty());
            reconcile_theme_history(&mut ws, &id);
            let restored = read(&ws);
            assert_eq!(ws.active_ds().reference_tokens.iter().all(|t| t.css_var != "--primary"), missing_reference);
            assert_eq!(restored.light_tokens, initial.light_tokens);
            assert_eq!(restored.dark_tokens, initial.dark_tokens);
            edit.source_revision = Some(restored.source_revision);
            assert_eq!(preview_theme(&ws, &edit).unwrap().changes.len(), 3);
            redo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
            reconcile_theme_history(&mut ws, &id);
            assert_eq!(read(&ws).light_tokens["--primary"], "#123456");
            let token = ws.active_ds().reference_tokens.iter().find(|t| t.css_var == "--primary").unwrap();
            assert_eq!(token.mode_values["Light"], "#123456");
            assert_eq!(ws.documents[1].variables[0].mode_values["10:11"], "#123456");
        }
    }

    #[test]
    fn sparse_style_bindings_follow_the_preview_without_writing_defaults() {
        let mut ws = workspace();
        let mode = shadcn_style_values("Nova").unwrap().mode_id;
        for var in &mut ws.documents[0].variables {
            if matches!(var.name.as_str(), "size/control-md" | "radius/card" | "font/sans") {
                var.mode_values.remove(mode);
                if var.name == "font/sans" {
                    var.value = json!("Georgia");
                }
            }
        }
        let frame = &mut ws.documents[1].pages[0].children[0];
        frame.bound_variables.insert("height".into(), "size/control-md".into());
        frame.bound_variables.insert("cornerRadius".into(), "radius/card".into());
        let mut edit = input(&ws);
        edit.edits = vec!["style".into()];
        edit.style = Some("nova".into());
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.metrics.size_control_md, 32.);
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        let frame = &ws.documents[1].pages[0].children[0];
        assert_eq!(frame.height, preview.metrics.size_control_md);
        assert_eq!(frame.corner_radius, preview.metrics.radius_card);
        let env = crate::editor::modes::VariableEnv::from_documents(&ws.documents);
        let font = env.resolve_value("font/sans", &frame.active_modes, None).unwrap();
        assert_eq!(font, preview.metrics.font_sans);
        assert!(!ws.history.by_doc.contains_key(&ws.documents[0].id));
    }

    #[test]
    fn bound_fill_alpha_follows_variable_edits_modes_and_history() {
        let mut ws = workspace();
        let lib = ws.documents[0].id.clone();
        for doc in &mut ws.documents[1..] {
            let fill = &mut doc.pages[0].children[0].fills[0];
            fill.bound_variable = Some("color/primary".into());
            fill.opacity = 0.75;
        }
        // Older badges encode their local tint in the fill color itself.
        ws.documents[2].pages[0].children[0].fills[0].color.as_mut().unwrap().a = 0.18;
        let check = |ws: &WorkspaceState, alpha: f64| {
            let badge = &ws.documents[2].pages[0].children[0].fills[0];
            assert_eq!(badge.color.as_ref().unwrap().a, 0.18);
            let fill = &ws.documents[1].pages[0].children[0].fills[0];
            assert_eq!(fill.opacity, 0.75);
            assert!((fill.color.as_ref().unwrap().a - alpha).abs() < 1e-5);
        };
        let apply = |ws: &mut WorkspaceState, color: &str| {
            let mut edit = input(ws);
            edit.edits = vec!["css".into()];
            edit.css = Some(format!(":root {{ --primary: {color}; }}"));
            let preview = preview_theme(ws, &edit).unwrap();
            apply_reviewed_theme(ws, &edit, &preview.review_id).unwrap();
        };
        let half = 128. / 255.;
        apply(&mut ws, "#16A34A80");
        check(&ws, half);
        apply(&mut ws, "#16A34AFF");
        check(&ws, 1.);
        undo_in_workspace(&mut ws.documents, &mut ws.history, &lib).unwrap();
        check(&ws, half);
        redo_in_workspace(&mut ws.documents, &mut ws.history, &lib).unwrap();
        check(&ws, 1.);
        apply(&mut ws, "#16A34A80");
        for (mode, alpha) in [("dark", 1.), ("light", half)] {
            let mut edit = input(&ws);
            edit.edits = vec!["activeColorMode".into()];
            edit.active_color_mode = Some(mode.into());
            let preview = preview_theme(&ws, &edit).unwrap();
            apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
            check(&ws, alpha);
        }
        apply(&mut ws, "#16A34A");
        check(&ws, 1.);
    }

    #[test]
    fn exact_theme_variable_wins_over_an_earlier_short_name() {
        let mut ws = workspace();
        let lib = &mut ws.documents[0];
        let full = lib.variables.iter().find(|v| v.name == "color/primary").unwrap();
        let id = full.id.clone();
        let mut short = full.clone();
        short.id = "10:777".into();
        short.name = "primary".into();
        short.mode_values.insert("10:11".into(), json!("#123456"));
        lib.variables.insert(0, short.clone());
        let mut edit = input(&ws);
        edit.edits = vec!["css".into()];
        edit.css = Some(":root { --primary: #456789; }".into());
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.changes.len(), 1);
        assert_eq!(preview.changes[0].variable_id.as_ref(), Some(&id));
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        let context = theme_context(&ws, edit.doc_id.as_deref(), edit.frame_id.as_deref()).unwrap();
        assert_eq!(context.light_tokens["--primary"], "#456789");
        assert_eq!(ws.documents[0].variables[0], short);
    }

    #[test]
    fn explicit_matching_style_only_changes_other_frames() {
        let mut ws = workspace();
        ws.documents[1].pages[0].children[0].active_modes.insert("10:2".into(), "10:22".into());
        let mut edit = input(&ws);
        edit.edits.clear();
        edit.style = Some("nova".into());
        assert!(preview_theme(&ws, &edit).unwrap().changes.is_empty());
        edit.edits.push("style".into());
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.changes.len(), 1);
        assert_eq!(preview.changes[0].doc_id, ws.documents[2].id);
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        edit.source_revision = input(&ws).source_revision;
        assert!(preview_theme(&ws, &edit).unwrap().changes.is_empty());
    }

    #[test]
    fn style_only_does_not_record_an_empty_library_transaction() {
        let mut ws = workspace();
        let mut edit = input(&ws);
        edit.edits = vec!["style".into()];
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.changes.len(), 2);
        assert_eq!(preview.affected_frames.len(), 2);
        assert!(preview.profile_changes.is_empty());
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        assert!(!ws.history.by_doc.contains_key(&ws.documents[0].id));
        for doc in &ws.documents[1..] {
            assert_eq!(doc.pages[0].children[0].corner_radius, 14.);
            assert_eq!(ws.history.by_doc[&doc.id].undo_stack.len(), 1);
        }
    }

    #[test]
    fn duplicate_variable_guids_keep_the_local_height_alias() {
        let mut ws = workspace();
        let mut second =
            create_blank_document("Second.ds.fig".into(), DocumentRole::DesignSystem, None);
        (second.variable_collections, second.variables) =
            build_collections_and_variables(&second.id);
        let mode = shadcn_style_values("Vega").unwrap().mode_id;
        for variable in &mut second.variables {
            if variable.name == "spacing/card" {
                variable.value = json!(36.);
                variable.mode_values.insert(mode.into(), json!(36.));
            } else if variable.name == "size/control-md" {
                variable.value = json!({"alias": "10:206"});
                variable
                    .mode_values
                    .insert(mode.into(), variable.value.clone());
            }
        }
        let selected = second.id.clone();
        ws.documents.insert(1, second);
        crate::figma::parser::resolve_cross_file_references(&mut ws.documents);
        let height = ws.documents[1]
            .variables
            .iter()
            .find(|v| v.name == "size/control-md")
            .unwrap();
        assert_eq!(height.value, json!(36.));
        assert_eq!(height.mode_values[mode], json!({"alias": "10:206"}));

        let ctx = theme_context(&ws, Some(&selected), None).unwrap();
        let edit = ShadcnThemeInput {
            doc_id: Some(selected),
            source_revision: Some(ctx.source_revision),
            edits: vec!["metricOverrides".into()],
            metric_overrides: Some(BTreeMap::from([("spacingCard".into(), 38.)])),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.metrics.size_control_md, 38.);
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        let library = &ws.documents[1];
        let state = &ws.history.by_doc[&library.id];
        let bytes = serialize_document_to_fig_bytes(
            library,
            None,
            &state.mutated_node_ids,
            &state.deleted_node_ids,
        )
        .unwrap();
        ws.documents[1] = parse_fig_bytes_with_archive(
            &bytes,
            None,
            library.name.clone(),
            DocumentRole::DesignSystem,
        )
        .unwrap()
        .0;
        crate::figma::parser::resolve_cross_file_references(&mut ws.documents);
        let ctx = theme_dialog_context(&ws, Some(&ws.documents[1].id), None).unwrap();
        let metrics = serde_json::to_value(ctx).unwrap();
        assert_eq!(metrics["metrics"]["sizeControlMd"].as_f64(), Some(38.));
        let height = ws.documents[1]
            .variables
            .iter()
            .find(|v| v.name == "size/control-md")
            .unwrap();
        assert_eq!(
            super::extract_variable_alias_guid(&height.mode_values[mode]).as_deref(),
            Some("10:206")
        );
    }

    #[test]
    fn duplicate_collection_ids_use_the_selected_library_for_mode_changes() {
        let mut ws = workspace();
        let mut other = ws.documents[0].clone();
        other.id = "other-library".into();
        other.name = "Other.ds.fig".into();
        let radius = other
            .variables
            .iter_mut()
            .find(|v| v.name == "radius/control")
            .unwrap();
        radius.mode_values.insert("10:23".into(), json!(41.));
        let selected = ws.documents[0].id.clone();
        ws.documents.insert(0, other);
        let ctx = theme_context(&ws, Some(&selected), None).unwrap();
        let edit = ShadcnThemeInput {
            doc_id: Some(selected),
            source_revision: Some(ctx.source_revision),
            edits: vec!["style".into()],
            style: Some("maia".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.metrics.radius_control, 14.);
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        assert_eq!(ws.documents[2].pages[0].children[0].corner_radius, 14.);
    }
    #[test]
    fn review_includes_nested_frames_and_standalone_instances() {
        let mut ws = workspace();
        ws.documents[1].pages[0].children[0].node_type = "INSTANCE".into();
        let outer = &mut ws.documents[2].pages[0].children[0];
        let mut child = outer.clone();
        child.id = "1:11".into();
        outer.node_type = "SECTION".into();
        outer.bound_variables.clear();
        outer.children.push(child);
        let ctx = theme_context(&ws, Some(&ws.documents[0].id), None).unwrap();
        let edit = ShadcnThemeInput {
            doc_id: ctx.doc_id,
            source_revision: Some(ctx.source_revision),
            edits: vec!["radius".into()],
            radius: Some("16px".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &edit).unwrap();
        assert!(preview.requires_review);
        for (i, id) in [(1, "1:10"), (2, "1:11")] {
            assert!(preview
                .affected_frames
                .iter()
                .any(|f| f.doc_id == ws.documents[i].id && f.frame_id == id));
        }
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        assert_eq!(ws.documents[1].pages[0].children[0].corner_radius, 16.);
        assert_eq!(
            ws.documents[2].pages[0].children[0].children[0].corner_radius,
            16.
        );
    }

    #[test]
    fn stale_binding_in_affected_frame_cannot_apply() {
        let mut ws = workspace();
        let frame = &mut ws.documents[1].pages[0].children[0];
        let mut child = frame.clone();
        child.id = "1:11".into();
        frame.children.push(child);
        let mut edit = input(&ws);
        edit.edits = vec!["style".into()];
        let first = preview_theme(&ws, &edit).unwrap();
        ws.documents[1].pages[0].children[0].children[0]
            .bound_variables
            .insert("cornerRadius".into(), "radius/card".into());
        assert!(apply_reviewed_theme(&mut ws, &edit, &first.review_id).is_err());
        assert!(ws.history.by_doc.is_empty());
        assert_eq!(
            ws.documents[1].pages[0].children[0].children[0].corner_radius,
            8.
        );
        let next = preview_theme(&ws, &edit).unwrap();
        assert_ne!(next.review_id, first.review_id);
        apply_reviewed_theme(&mut ws, &edit, &next.review_id).unwrap();
        assert_eq!(
            ws.documents[1].pages[0].children[0].children[0].corner_radius,
            20.
        );
    }

    #[test]
    fn single_mode_creation_preserves_the_other_color_after_reopen() {
        for (css, mode) in [
            (":root { --primary: #123456; }", "Light"),
            (".dark { --primary: #123456; }", "Dark"),
        ] {
            let mut ws = workspace();
            ws.documents[0]
                .variables
                .retain(|v| v.name != "color/primary");
            ws.active_ds_mut()
                .reference_tokens
                .retain(|t| t.css_var != "--primary");
            let mut edit = input(&ws);
            edit.edits = vec!["css".into()];
            edit.css = Some(css.into());
            let before =
                theme_context(&ws, edit.doc_id.as_deref(), edit.frame_id.as_deref()).unwrap();
            let preview = preview_theme(&ws, &edit).unwrap();
            let light = if mode == "Light" {
                "#123456"
            } else {
                &before.light_tokens["--primary"]
            };
            let dark = if mode == "Dark" {
                "#123456"
            } else {
                &before.dark_tokens["--primary"]
            };
            apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
            let check = |ws: &WorkspaceState| {
                let ctx =
                    theme_context(ws, edit.doc_id.as_deref(), edit.frame_id.as_deref()).unwrap();
                assert_eq!(ctx.light_tokens["--primary"], light);
                assert_eq!(ctx.dark_tokens["--primary"], dark);
                let profile = ws
                    .active_ds()
                    .reference_tokens
                    .iter()
                    .find(|t| t.css_var == "--primary")
                    .unwrap();
                assert_eq!(profile.mode_values["Light"], light);
                assert_eq!(profile.mode_values["Dark"], dark);
                assert_eq!(profile.value, light);
            };
            check(&ws);
            let doc = &ws.documents[0];
            let history = &ws.history.by_doc[&doc.id];
            let bytes = serialize_document_to_fig_bytes(
                doc,
                None,
                &history.mutated_node_ids,
                &history.deleted_node_ids,
            )
            .unwrap();
            ws.documents[0] = parse_fig_bytes_with_archive(
                &bytes,
                None,
                "Biblioteca.ds.fig".into(),
                DocumentRole::DesignSystem,
            )
            .unwrap()
            .0;
            check(&ws);
        }
    }
}
