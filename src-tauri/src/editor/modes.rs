//! Orthogonal Variable Modes engine (`Dark` / `Light` / `High Contrast` + `.fig` native Collections).
//!
//! Architectural boundary (zero conflict with TopBar Active Design System):
//! - **Active Design System (TopBar)** owns brand identity (`brandColor`), stack, components,
//!   and semantic `referenceTokens` (e.g. shadcn/ui `--primary`).
//! - **Variable Modes (Canvas / Frame)** own orthogonal appearance/context modes *within* the active DS
//!   (`dark`, `light`, `high-contrast`, or any native `VariableCollection` modes imported from a `.fig` file).

use crate::design_systems::DesignSystemProfile;
use crate::editor::ops::{find_node_mut, parse_hex_color};
use crate::error::{AppError, AppResult};
use crate::figma::parser::{
    extract_variable_alias_guid, FigNode, ParsedFigDocument, RawFigmaVariable, RgbaColor,
    VariableCollection, VariableMode,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const MAX_ALIAS_DEPTH: usize = 64;

/// Unilateral library -> screen variable propagation record (mirrors `ComponentChange`).
#[derive(Debug, Clone)]
pub struct VariableChange {
    library: String,
    before_variables: Vec<RawFigmaVariable>,
    before_collections: Vec<VariableCollection>,
    variables: Vec<RawFigmaVariable>,
    collections: Vec<VariableCollection>,
}

impl VariableChange {
    pub(crate) fn between(
        before_vars: &[RawFigmaVariable],
        before_cols: &[VariableCollection],
        library: &ParsedFigDocument,
    ) -> Option<Self> {
        if before_vars == library.variables.as_slice()
            && before_cols == library.variable_collections.as_slice()
        {
            return None;
        }
        Some(Self {
            library: library.id.clone(),
            before_variables: before_vars.to_vec(),
            before_collections: before_cols.to_vec(),
            variables: library.variables.clone(),
            collections: library.variable_collections.clone(),
        })
    }

    pub(crate) fn same_library(&self, other: &Self) -> bool {
        self.library == other.library
    }

    pub(crate) fn absorb(&mut self, later: &Self) {
        self.variables.clone_from(&later.variables);
        self.collections.clone_from(&later.collections);
    }

    /// Re-resolve every bound variable on `doc` against this library snapshot.
    pub(crate) fn apply(&self, doc: &mut ParsedFigDocument) -> Vec<String> {
        refresh_after_variable_change(doc, &self.before_variables, &self.before_collections, Some(self))
    }
}

/// Orthogonal appearance modes that apply cleanly inside ANY active Design System.
pub fn builtin_theme_modes() -> Vec<VariableMode> {
    vec![
        VariableMode {
            mode_id: "dark".into(),
            name: "Dark".into(),
        },
        VariableMode {
            mode_id: "light".into(),
            name: "Light".into(),
        },
        VariableMode {
            mode_id: "high-contrast".into(),
            name: "High Contrast".into(),
        },
    ]
}

fn resolve_ds_aware_mode_color(
    mode_id: &str,
    token_name: &str,
    active_ds: Option<&DesignSystemProfile>,
) -> Option<RgbaColor> {
    let norm = token_name.to_lowercase();
    let mode = mode_id.to_lowercase();
    let ds_brand = active_ds
        .map(|d| d.brand_color.as_str())
        .unwrap_or("#6366F1");

    // 1. Primary / Brand tokens ALWAYS derive from the Active Design System's brand identity!
    if norm.contains("brand/primary")
        || norm.contains("color/primary")
        || norm == "primary"
        || norm.contains("accent")
    {
        return parse_hex_color(ds_brand);
    }

    // 2. Check if the Active Design System defines an explicit reference token with matching name
    if let Some(ds) = active_ds {
        if mode == "light" || mode == "dark" {
            if let Some(ref_tk) = ds.reference_tokens.iter().find(|t| {
                t.token_type == "color"
                    && (t.name.eq_ignore_ascii_case(token_name)
                        || t.name.to_lowercase().ends_with(&format!("/{}", norm)))
            }) {
                // Only use raw reference token directly for brand/status tokens; surface/text adapt to Light/Dark
                if !norm.contains("surface") && !norm.contains("background") && !norm.contains("text")
                {
                    if let Some(c) = parse_hex_color(&ref_tk.value) {
                        return Some(c);
                    }
                }
            }
        }
    }

    // 3. Orthogonal Surface / Text / Border / Status resolution tailored per active DS & Mode
    let hex = match mode.as_str() {
        "light" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                "#F8FAFC"
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                "#FFFFFF"
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                "#0F172A"
            } else if norm.contains("text/muted") || norm.contains("muted") {
                "#475569"
            } else if norm.contains("success") {
                "#16A34A"
            } else if norm.contains("border") {
                "#CBD5E1"
            } else {
                return None;
            }
        }
        "high-contrast" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                "#000000"
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                "#0A0A0A"
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                "#FFFFFF"
            } else if norm.contains("text/muted") || norm.contains("muted") {
                "#E2E8F0"
            } else if norm.contains("success") {
                "#4ADE80"
            } else if norm.contains("border") {
                "#FFFFFF"
            } else {
                return None;
            }
        }
        // "dark" (default)
        _ => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                "#0F1118"
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                "#191C27"
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                "#F3F5FA"
            } else if norm.contains("text/muted") || norm.contains("muted") {
                "#94A3B8"
            } else if norm.contains("success") {
                "#22C55E"
            } else if norm.contains("border") {
                "#2E3548"
            } else {
                return None;
            }
        }
    };

    parse_hex_color(hex)
}

fn norm_token(raw: &str) -> String {
    raw.trim().to_lowercase()
}

// Preview, review and application must target the same variable, including CSS names.
pub(crate) fn variable_index(
    variables: &[RawFigmaVariable],
    collection: &VariableCollection,
    name: &str,
) -> Option<usize> {
    let target = norm_token(name);
    let short = target.trim_start_matches("color/").trim_start_matches("--");
    let mut fallback = None;
    for (index, var) in variables.iter().enumerate() {
        if var.collection_id != collection.id
            && !(var.collection_id.is_empty() && var.collection_name.eq_ignore_ascii_case(&collection.name))
        {
            continue;
        }
        let full = norm_token(&var.name);
        if full == target {
            return Some(index);
        }
        if fallback.is_none() && full.trim_start_matches("color/").trim_start_matches("--") == short {
            fallback = Some(index);
        }
    }
    fallback
}

fn norm_mode(raw: &str) -> String {
    raw.trim().to_lowercase().replace(' ', "-")
}

pub(crate) struct VariableEnv<'a> {
    collections: Vec<&'a VariableCollection>,
    by_id: HashMap<&'a str, &'a RawFigmaVariable>,
    by_name: HashMap<String, Vec<&'a RawFigmaVariable>>,
}

impl<'a> VariableEnv<'a> {
    pub(crate) fn from_documents(documents: &'a [ParsedFigDocument]) -> Self {
        Self::from_sources(documents.iter().map(|doc| (doc.variables.as_slice(), doc.variable_collections.as_slice())))
    }

    fn from_sources(
        sources: impl IntoIterator<Item = (&'a [RawFigmaVariable], &'a [VariableCollection])>,
    ) -> Self {
        let mut collections = Vec::new();
        let mut by_id = HashMap::new();
        let mut by_name: HashMap<String, Vec<&'a RawFigmaVariable>> = HashMap::new();
        for (variables, cols) in sources {
            collections.extend(cols);
            for var in variables {
                by_id.entry(var.id.as_str()).or_insert(var);
                let full = norm_token(&var.name);
                by_name.entry(full.clone()).or_default().push(var);
                let stripped = full.trim_start_matches("color/").trim_start_matches("--");
                if stripped != full {
                    by_name.entry(stripped.to_string()).or_default().push(var);
                }
            }
        }
        Self {
            collections,
            by_id,
            by_name,
        }
    }

    fn collection_for_var(&self, var: &RawFigmaVariable) -> Option<&'a VariableCollection> {
        self.collections
            .iter()
            .copied()
            .find(|c| !var.collection_id.is_empty() && c.id == var.collection_id)
            .or_else(|| {
                self.collections
                    .iter()
                    .copied()
                    .find(|c| c.name.eq_ignore_ascii_case(&var.collection_name))
            })
    }

    fn find_collection(&self, collection_ref: &str) -> Option<&'a VariableCollection> {
        let norm = norm_token(collection_ref);
        self.collections
            .iter()
            .copied()
            .find(|c| c.id == collection_ref || norm_token(&c.name) == norm)
    }

    fn find_collection_for_mode(&self, mode_ref: &str) -> Option<(&'a VariableCollection, String)> {
        let norm = norm_mode(mode_ref);
        for col in &self.collections {
            if let Some(m) = col
                .modes
                .iter()
                .find(|m| m.mode_id == mode_ref || norm_mode(&m.name) == norm)
            {
                return Some((*col, m.mode_id.clone()));
            }
        }
        None
    }

    fn resolve_mode_id(&self, col: &VariableCollection, requested: &str) -> String {
        let norm = norm_mode(requested);
        col.modes
            .iter()
            .find(|m| m.mode_id == requested || norm_mode(&m.name) == norm)
            .map(|m| m.mode_id.clone())
            .unwrap_or_else(|| requested.to_string())
    }

    fn lookup_var(&self, token_ref: &str) -> Option<&'a RawFigmaVariable> {
        if let Some(v) = self.by_id.get(token_ref) {
            return Some(*v);
        }
        let norm = norm_token(token_ref);
        if let Some(list) = self.by_name.get(&norm) {
            return list.first().copied();
        }
        let stripped = norm.trim_start_matches("color/").trim_start_matches("--");
        self.by_name.get(stripped).and_then(|list| list.first().copied())
    }

    pub(crate) fn resolve_value(
        &self,
        token_ref: &str,
        active_modes: &HashMap<String, String>,
        fallback_mode: Option<&str>,
    ) -> Option<Value> {
        let var = self.lookup_var(token_ref)?;
        let mut visited = HashSet::new();
        self.resolve_var_inner(var, active_modes, fallback_mode, &mut visited, 0)
    }

    fn resolve_var_inner(
        &self,
        var: &RawFigmaVariable,
        active_modes: &HashMap<String, String>,
        fallback_mode: Option<&str>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> Option<Value> {
        if depth >= MAX_ALIAS_DEPTH || !visited.insert(var.id.clone()) {
            return None;
        }
        let col = self.collection_for_var(var);
        let requested_mode = col
            .and_then(|c| {
                active_modes
                    .get(&c.id)
                    .or_else(|| active_modes.get(&c.name))
                    .map(String::as_str)
            })
            .or_else(|| fallback_mode.filter(|fallback| {
                col.is_none_or(|c| c.modes.iter().any(|m| {
                    m.mode_id == *fallback || norm_mode(&m.name) == norm_mode(fallback)
                }))
            }))
            .or_else(|| col.map(|c| c.default_mode_id.as_str()));

        let mut candidate_keys: Vec<String> = Vec::new();
        if let Some(req) = requested_mode {
            candidate_keys.push(req.to_string());
            if let Some(c) = col {
                let resolved_id = self.resolve_mode_id(c, req);
                if !candidate_keys.contains(&resolved_id) {
                    candidate_keys.push(resolved_id);
                }
                if let Some(m) = c.modes.iter().find(|m| {
                    m.mode_id == req || norm_mode(&m.name) == norm_mode(req)
                }) {
                    let lname = norm_mode(&m.name);
                    if !candidate_keys.contains(&lname) {
                        candidate_keys.push(lname);
                    }
                    if !candidate_keys.contains(&m.name) {
                        candidate_keys.push(m.name.clone());
                    }
                }
            }
        }

        // Same-collection aliases can point through a color into another, independently
        // selected palette. Their cached literal only represents that palette's default.
        for key in &candidate_keys {
            if let Some(super::color_formulas::ColorFormula::Alias { base }) = var.color_formulas.get(key) {
                let target = self.by_id.get(base.as_str()).copied()?;
                return self.resolve_var_inner(target, active_modes, fallback_mode, visited, depth + 1);
            }
        }
        let raw_val = candidate_keys
            .iter()
            .find_map(|k| {
                var.mode_values.get(k).or_else(|| {
                    let kn = norm_mode(k);
                    var.mode_values
                        .iter()
                        .find(|(mk, _)| norm_mode(mk) == kn)
                        .map(|(_, v)| v)
                })
            });
        // Sparse Style variables use the selected kit preset, never another preset's value.
        if raw_val.is_none() {
            if let Some(styles) = col.filter(|c| c.name.eq_ignore_ascii_case("Style")) {
                let mode = styles.modes.iter().find(|m| candidate_keys.contains(&m.mode_id));
                if let Some(value) = mode.and_then(|m| {
                    crate::figma::shadcn_kit::variables::style_variable_default(var, &m.name)
                }) {
                    return Some(value);
                }
            }
        }
        let raw_val = raw_val.unwrap_or(&var.value);

        if let Some(alias_id) = extract_variable_alias_guid(raw_val) {
            let target = self.by_id.get(alias_id.as_str()).copied()?;
            return self.resolve_var_inner(target, active_modes, fallback_mode, visited, depth + 1);
        }
        if raw_val.is_null() {
            None
        } else {
            Some(raw_val.clone())
        }
    }
}

#[derive(Clone, Default)]
struct ModeScope {
    modes: HashMap<String, String>,
    fallback: Option<String>,
}

impl ModeScope {
    fn at(&self, node: &FigNode) -> Self {
        let mut scope = self.clone();
        scope.modes.extend(node.active_modes.clone());
        if let Some(mode) = &node.active_mode_id {
            scope.fallback = Some(mode.clone());
        }
        scope
    }

    fn color(&self, env: &VariableEnv<'_>, token: &str) -> Option<RgbaColor> {
        env.resolve_value(token, &self.modes, self.fallback.as_deref())
            .and_then(|v| parse_hex_color(v.as_str()?))
    }
}

fn apply_resolved_modes_walk(
    node: &mut FigNode,
    before: (&VariableEnv<'_>, &ModeScope),
    after: (&VariableEnv<'_>, &ModeScope),
    active_ds: Option<&DesignSystemProfile>,
    mutated: &mut Vec<String>,
) {
    let node = &mut **node;
    let (env, scope) = after;
    let mut changed = false;

    let fills = node.fills.iter_mut().map(|paint| (paint, true));
    let strokes = node.strokes.iter_mut().map(|paint| (paint, false));
    for (paint, fill) in fills.chain(strokes) {
        let Some(token) = &paint.bound_variable else { continue };
        let resolved = scope.color(env, token).or_else(|| {
            scope.fallback.as_deref().and_then(|m| resolve_ds_aware_mode_color(m, token, active_ds))
        });
        let Some(mut next) = resolved else { continue };
        // Older badges store their local tint in the fill's alpha, separate from
        // paint opacity. Only keep a tint that did not come from the previous token.
        if let Some(old) = paint.color.as_ref().filter(|c| fill && c.a < 0.95) {
            if before.1.color(before.0, token).is_none_or(|c| (c.a - old.a).abs() > 1e-5) {
                next.a = old.a;
            }
        }
        if paint.color.as_ref() != Some(&next) {
            paint.color = Some(next);
            changed = true;
        }
    }

    // Resolve dimension (FLOAT) and typography (STRING) bindings from `bound_variables`
    let bindings: Vec<(String, String)> = node
        .bound_variables
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (field, token_ref) in bindings {
        let Some(val) = env.resolve_value(&token_ref, &scope.modes, scope.fallback.as_deref()) else {
            continue;
        };
        match field.as_str() {
            "cornerRadius" => {
                if let Some(num) = val.as_f64() {
                    let next = num.max(0.0);
                    if (node.corner_radius - next).abs() > 1e-4 {
                        node.corner_radius = next;
                        node.corner_radii = None;
                        changed = true;
                    }
                }
            }
            "itemSpacing" => {
                if let (Some(al), Some(num)) = (&mut node.auto_layout, val.as_f64()) {
                    let next = num.max(0.0);
                    if (al.spacing - next).abs() > 1e-4 {
                        al.spacing = next;
                        changed = true;
                    }
                }
            }
            "paddingTop" => {
                if let (Some(al), Some(num)) = (&mut node.auto_layout, val.as_f64()) {
                    let next = num.max(0.0);
                    if (al.padding_top - next).abs() > 1e-4 {
                        al.padding_top = next;
                        changed = true;
                    }
                }
            }
            "paddingRight" => {
                if let (Some(al), Some(num)) = (&mut node.auto_layout, val.as_f64()) {
                    let next = num.max(0.0);
                    if (al.padding_right - next).abs() > 1e-4 {
                        al.padding_right = next;
                        changed = true;
                    }
                }
            }
            "paddingBottom" => {
                if let (Some(al), Some(num)) = (&mut node.auto_layout, val.as_f64()) {
                    let next = num.max(0.0);
                    if (al.padding_bottom - next).abs() > 1e-4 {
                        al.padding_bottom = next;
                        changed = true;
                    }
                }
            }
            "paddingLeft" => {
                if let (Some(al), Some(num)) = (&mut node.auto_layout, val.as_f64()) {
                    let next = num.max(0.0);
                    if (al.padding_left - next).abs() > 1e-4 {
                        al.padding_left = next;
                        changed = true;
                    }
                }
            }
            "strokeWeight" => {
                if let Some(num) = val.as_f64() {
                    let next = num.max(0.0);
                    if (node.stroke_weight - next).abs() > 1e-4 {
                        node.stroke_weight = next;
                        changed = true;
                    }
                }
            }
            "height" => {
                if let Some(num) = val.as_f64() {
                    let next = num.max(1.0);
                    if (node.height - next).abs() > 1e-4 {
                        node.height = next;
                        changed = true;
                    }
                }
            }
            "fontFamily" => {
                if let (Some(text), Some(family)) = (&mut node.text, val.as_str()) {
                    if !family.trim().is_empty() && text.font_family != family {
                        text.font_family = family.to_string();
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }

    if changed {
        mutated.push(node.id.clone());
    }
    for ch in &mut node.children {
        let old = before.1.at(ch);
        let new = scope.at(ch);
        apply_resolved_modes_walk(ch, (before.0, &old), (env, &new), active_ds, mutated);
    }
}

/// Switch a single `VariableCollection` mode on `node_id` without disturbing other active collections.
pub fn apply_collection_mode_to_node(
    documents: &[ParsedFigDocument],
    doc: &mut ParsedFigDocument,
    node_id: &str,
    collection_id: &str,
    mode_id: &str,
    active_ds: Option<&DesignSystemProfile>,
) -> AppResult<Vec<String>> {
    let env = VariableEnv::from_documents(documents);
    let (canonical_col_id, canonical_mode_id, is_theme_like) =
        if let Some(col) = env.find_collection(collection_id) {
            let mid = env.resolve_mode_id(col, mode_id);
            let theme_like = norm_token(&col.name).contains("theme")
                || norm_token(&col.name).contains("color")
                || col.modes.iter().any(|m| {
                    let nm = norm_mode(&m.name);
                    nm == "dark" || nm == "light"
                });
            (col.id.clone(), mid, theme_like)
        } else {
            (collection_id.to_string(), mode_id.to_string(), true)
        };

    // A frame inherits independent color and style modes from its page.
    let page = doc.pages.iter().find(|p| p.children.iter().any(|child| child.id == node_id));
    let inherited = page.map(|p| ModeScope::default().at(p)).unwrap_or_default();
    let root = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;
    let old = inherited.at(root);
    root.active_modes
        .insert(canonical_col_id.clone(), canonical_mode_id.clone());
    if is_theme_like {
        root.active_mode_id = Some(canonical_mode_id.clone());
    }

    let mut mutated = vec![node_id.to_string()];
    apply_resolved_modes_walk(
        root,
        (&env, &old),
        (&env, &inherited.at(root)),
        active_ds,
        &mut mutated,
    );
    crate::editor::layout::recompute_document_layouts(doc);
    Ok(mutated)
}

/// Apply `mode_id` to `node_id` and every descendant inside `doc`, deriving brand/semantic
/// colors from `active_ds` + any `.fig`-native `VariableCollection` mode values.
pub fn apply_variable_mode_to_node(
    documents: &[ParsedFigDocument],
    doc: &mut ParsedFigDocument,
    node_id: &str,
    mode_id: &str,
    active_ds: Option<&DesignSystemProfile>,
) -> AppResult<Vec<String>> {
    let env = VariableEnv::from_documents(documents);
    if let Some((col, resolved_mode_id)) = env.find_collection_for_mode(mode_id) {
        let col_id = col.id.clone();
        return apply_collection_mode_to_node(
            documents,
            doc,
            node_id,
            &col_id,
            &resolved_mode_id,
            active_ds,
        );
    }

    let root = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;
    let old = ModeScope::default().at(root);
    root.active_mode_id = Some(mode_id.to_string());
    let mut mutated = vec![node_id.to_string()];
    apply_resolved_modes_walk(
        root,
        (&env, &old),
        (&env, &ModeScope::default().at(root)),
        active_ds,
        &mut mutated,
    );
    crate::editor::layout::recompute_document_layouts(doc);
    Ok(mutated)
}

fn refresh_pages(
    pages: &mut crate::figma::parser::Pages,
    before: &VariableEnv<'_>,
    after: &VariableEnv<'_>,
    active_ds: Option<&DesignSystemProfile>,
) -> Vec<String> {
    let mut mutated = Vec::new();
    for page in pages {
        let scope = ModeScope::default().at(page);
        apply_resolved_modes_walk(page, (before, &scope), (after, &scope), active_ds, &mut mutated);
    }
    mutated
}

/// Re-resolve every node in `doc` against current variable definitions across `documents`.
pub fn refresh_document_for_variables(
    documents: &[ParsedFigDocument],
    doc: &mut ParsedFigDocument,
    active_ds: Option<&DesignSystemProfile>,
) -> Vec<String> {
    let before = VariableEnv::from_sources([(doc.variables.as_slice(), doc.variable_collections.as_slice())]);
    let after = VariableEnv::from_documents(documents);
    let mutated = refresh_pages(&mut doc.pages, &before, &after, active_ds);
    if !mutated.is_empty() {
        crate::editor::layout::recompute_document_layouts(doc);
    }
    mutated
}

/// Local variables take precedence over both snapshots of a propagating library.
pub(super) fn refresh_after_variable_change(
    doc: &mut ParsedFigDocument,
    old_variables: &[RawFigmaVariable],
    old_collections: &[VariableCollection],
    library: Option<&VariableChange>,
) -> Vec<String> {
    let local = (doc.variables.as_slice(), doc.variable_collections.as_slice());
    let before = VariableEnv::from_sources(
        library.map(|_| local).into_iter().chain([(old_variables, old_collections)]),
    );
    let after = VariableEnv::from_sources(
        std::iter::once(local).chain(library.map(|lib| (lib.variables.as_slice(), lib.collections.as_slice()))),
    );
    let mutated = refresh_pages(&mut doc.pages, &before, &after, None);
    if !mutated.is_empty() {
        crate::editor::layout::recompute_document_layouts(doc);
    }
    mutated
}

/// Re-resolve frames that already have an explicit `active_mode_id` whenever the user switches
/// the Active Design System in the TopBar — keeps the Canvas consistent without dirtying unrelated frames.
pub fn refresh_active_modes_for_design_system(
    documents: &mut [ParsedFigDocument],
    active_ds: &DesignSystemProfile,
) {
    let docs_ro = documents.to_vec();
    for doc in documents.iter_mut() {
        let targets: Vec<(String, Option<String>, HashMap<String, String>)> = doc
            .pages
            .iter()
            .flat_map(|p| p.children.iter())
            .filter(|f| f.active_mode_id.is_some() || !f.active_modes.is_empty())
            .map(|f| (f.id.clone(), f.active_mode_id.clone(), f.active_modes.clone()))
            .collect();
        for (frame_id, mode_id, modes) in targets {
            if !modes.is_empty() {
                for (col_id, mid) in modes {
                    let _ = apply_collection_mode_to_node(
                        &docs_ro,
                        doc,
                        &frame_id,
                        &col_id,
                        &mid,
                        Some(active_ds),
                    );
                }
            } else if let Some(mid) = mode_id {
                let _ = apply_variable_mode_to_node(&docs_ro, doc, &frame_id, &mid, Some(active_ds));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::create_blank_document;
    use crate::figma::parser::{
        AutoLayout, DocumentRole, Paint, RawFigmaVariable, TextStyle, VariableCollection,
    };
    use serde_json::json;

    fn multi_collection_doc() -> ParsedFigDocument {
        let mut doc = create_blank_document("MultiMode.fig".into(), DocumentRole::Screen, Some("desktop"));
        doc.variable_collections = vec![
            VariableCollection {
                id: "10:1".into(),
                name: "Theme".into(),
                default_mode_id: "dark".into(),
                modes: vec![
                    VariableMode { mode_id: "light".into(), name: "Light".into() },
                    VariableMode { mode_id: "dark".into(), name: "Dark".into() },
                ],
            },
            VariableCollection {
                id: "10:2".into(),
                name: "Style".into(),
                default_mode_id: "vega".into(),
                modes: vec![
                    VariableMode { mode_id: "vega".into(), name: "Vega".into() },
                    VariableMode { mode_id: "lyra".into(), name: "Lyra".into() },
                ],
            },
        ];
        doc.variables = vec![
            RawFigmaVariable {
                id: "10:101".into(),
                doc_id: doc.id.clone(),
                name: "color/background".into(),
                collection_id: "10:1".into(),
                collection_name: "Theme".into(),
                value_type: "COLOR".into(),
                value: json!("#09090B"),
                mode_values: HashMap::from([
                    ("light".into(), json!("#FFFFFF")),
                    ("dark".into(), json!("#09090B")),
                ]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "10:102".into(),
                doc_id: doc.id.clone(),
                name: "color/foreground".into(),
                collection_id: "10:1".into(),
                collection_name: "Theme".into(),
                value_type: "COLOR".into(),
                value: json!("#FAFAFA"),
                mode_values: HashMap::from([
                    ("light".into(), json!("#09090B")),
                    ("dark".into(), json!("#FAFAFA")),
                ]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "10:201".into(),
                doc_id: doc.id.clone(),
                name: "radius/control".into(),
                collection_id: "10:2".into(),
                collection_name: "Style".into(),
                value_type: "FLOAT".into(),
                value: json!(8.0),
                mode_values: HashMap::from([("vega".into(), json!(8.0)), ("lyra".into(), json!(0.0))]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "10:202".into(),
                doc_id: doc.id.clone(),
                name: "spacing/control-x".into(),
                collection_id: "10:2".into(),
                collection_name: "Style".into(),
                value_type: "FLOAT".into(),
                value: json!(16.0),
                mode_values: HashMap::from([("vega".into(), json!(16.0)), ("lyra".into(), json!(14.0))]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "10:203".into(),
                doc_id: doc.id.clone(),
                name: "font/sans".into(),
                collection_id: "10:2".into(),
                collection_name: "Style".into(),
                value_type: "STRING".into(),
                value: json!("Inter"),
                mode_values: HashMap::from([
                    ("vega".into(), json!("Inter")),
                    ("lyra".into(), json!("JetBrains Mono")),
                ]),
                color_formulas: Default::default(),
                alias_target: None,
            },
        ];

        let frame = &mut doc.pages[0].children[0];
        frame.fills[0].bound_variable = Some("color/background".into());
        frame.corner_radius = 8.0;
        frame.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 12.0,
            padding_top: 16.0,
            padding_right: 16.0,
            padding_bottom: 16.0,
            padding_left: 16.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        frame.bound_variables.insert("cornerRadius".into(), "radius/control".into());
        frame.bound_variables.insert("paddingLeft".into(), "spacing/control-x".into());
        let mut label = frame.clone();
        label.id = "1:20".into();
        label.node_type = "TEXT".into();
        label.name = "Heading".into();
        label.auto_layout = None;
        label.children.clear();
        label.fills = vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: parse_hex_color("#FAFAFA"),
            image_hash: None,
            bound_variable: Some("color/foreground".into()),
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }];
        label.text = Some(TextStyle {
            characters: "Title".into(),
            font_family: "Inter".into(),
            font_style: "SemiBold".into(),
            font_weight: 600,
            font_size: 16.0,
            line_height: Some(24.0),
            line_height_ratio: None,
            letter_spacing: Some(0.0),
            letter_spacing_ratio: None,
            text_align: "LEFT".into(),
            styled_segments: vec![],
            shared_style: None, auto_width: false, max_lines: None,
        });
        label.bound_variables = HashMap::from([("fontFamily".into(), "font/sans".into())]);
        frame.children.push(label);
        doc
    }

    #[test]
    fn multi_collection_modes_apply_color_radius_padding_and_font_simultaneously() {
        let mut doc = multi_collection_doc();
        let frame_id = doc.pages[0].children[0].id.clone();

        let snap1 = vec![doc.clone()];
        apply_collection_mode_to_node(&snap1, &mut doc, &frame_id, "10:1", "light", None).unwrap();
        let snap2 = vec![doc.clone()];
        apply_collection_mode_to_node(&snap2, &mut doc, &frame_id, "10:2", "lyra", None).unwrap();

        let frame = &doc.pages[0].children[0];
        assert_eq!(frame.active_modes.get("10:1").map(String::as_str), Some("light"));
        assert_eq!(frame.active_modes.get("10:2").map(String::as_str), Some("lyra"));
        assert_eq!(frame.fills[0].color.as_ref().unwrap().to_hex(), "#FFFFFF");
        assert_eq!(frame.corner_radius, 0.0);
        assert_eq!(frame.auto_layout.as_ref().unwrap().padding_left, 14.0);
        assert_eq!(frame.children[0].fills[0].color.as_ref().unwrap().to_hex(), "#09090B");
        assert_eq!(frame.children[0].text.as_ref().unwrap().font_family, "JetBrains Mono");
        // taffy must reposition the child using updated padding_left
        assert_eq!(frame.children[0].x, 14.0);
    }

    #[test]
    fn cyclic_and_multihop_variable_aliases_resolve_without_infinite_loop() {
        let mut doc = multi_collection_doc();
        let frame_id = doc.pages[0].children[0].id.clone();
        // Add a primitive collection and a cyclic alias pair
        doc.variable_collections.push(VariableCollection {
            id: "10:3".into(),
            name: "Primitives".into(),
            default_mode_id: "default".into(),
            modes: vec![VariableMode { mode_id: "default".into(), name: "Default".into() }],
        });
        doc.variables.push(RawFigmaVariable {
            id: "10:301".into(),
            doc_id: doc.id.clone(),
            name: "zinc/50".into(),
            collection_id: "10:3".into(),
            collection_name: "Primitives".into(),
            value_type: "COLOR".into(),
            value: json!("#FAFAFA"),
            mode_values: HashMap::from([("default".into(), json!("#FAFAFA"))]),
            color_formulas: Default::default(),
            alias_target: None,
        });
        doc.variables.push(RawFigmaVariable {
            id: "10:302".into(),
            doc_id: doc.id.clone(),
            name: "cycle/a".into(),
            collection_id: "10:1".into(),
            collection_name: "Theme".into(),
            value_type: "COLOR".into(),
            value: json!({ "alias": { "guid": { "sessionID": 10, "localID": 303 } } }),
            mode_values: HashMap::from([(
                "light".into(),
                json!({ "alias": { "guid": { "sessionID": 10, "localID": 303 } } }),
            )]),
            color_formulas: Default::default(),
            alias_target: Some("cycle/b".into()),
        });
        doc.variables.push(RawFigmaVariable {
            id: "10:303".into(),
            doc_id: doc.id.clone(),
            name: "cycle/b".into(),
            collection_id: "10:1".into(),
            collection_name: "Theme".into(),
            value_type: "COLOR".into(),
            value: json!({ "alias": { "guid": { "sessionID": 10, "localID": 302 } } }),
            mode_values: HashMap::from([(
                "light".into(),
                json!({ "alias": { "guid": { "sessionID": 10, "localID": 302 } } }),
            )]),
            color_formulas: Default::default(),
            alias_target: Some("cycle/a".into()),
        });
        // Re-point color/background light mode to alias primitive zinc/50
        doc.variables[0].mode_values.insert(
            "light".into(),
            json!({ "alias": { "guid": { "sessionID": 10, "localID": 301 } } }),
        );
        doc.pages[0].children[0].strokes = vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: parse_hex_color("#112233"),
            image_hash: None,
            bound_variable: Some("cycle/a".into()),
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }];

        let snap = vec![doc.clone()];
        apply_collection_mode_to_node(&snap, &mut doc, &frame_id, "10:1", "light", None).unwrap();
        // Multi-hop cross-collection alias resolves to primitive zinc/50
        assert_eq!(doc.pages[0].children[0].fills[0].color.as_ref().unwrap().to_hex(), "#FAFAFA");
        // Cyclic alias does not loop and leaves stroke color intact
        assert_eq!(doc.pages[0].children[0].strokes[0].color.as_ref().unwrap().to_hex(), "#112233");
    }
}
