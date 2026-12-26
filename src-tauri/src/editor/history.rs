//! Per-document Undo/Redo `HistoryStack` with gesture coalescing and AI batch labeling.

use crate::editor::components::ComponentChange;
use crate::editor::modes::VariableChange;
use crate::figma::parser::{Pages, ParsedFigDocument, RawFigmaVariable, VariableCollection};
use crate::figma::shared::Shared;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_HISTORY_ENTRIES: usize = 100;
const COALESCE_WINDOW_MS: i64 = 650;

/// Which nodes differ from the loaded file, as the `.fig` writer needs to know.
#[derive(Debug, Clone, Default)]
pub struct ChangedIds {
    mutated: Shared<HashSet<String>>,
    deleted: Shared<HashSet<String>>,
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub label: String,
    pub source: String,
    pub coalesce_key: Option<String>,
    pub timestamp_ms: i64,
    pub before_pages: Pages,
    pub after_pages: Pages,
    pub before_variables: Option<Vec<RawFigmaVariable>>,
    pub after_variables: Option<Vec<RawFigmaVariable>>,
    pub before_collections: Option<Vec<VariableCollection>>,
    pub after_collections: Option<Vec<VariableCollection>>,
    pub before_ids: ChangedIds,
    pub after_ids: ChangedIds,
    /// How many library changes the snapshots already include.
    seen_library_changes: usize,
    seen_variable_changes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStatus {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub undo_count: usize,
    pub redo_count: usize,
    pub dirty: bool,
    pub last_ai_node_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentEditState {
    pub undo_stack: Vec<HistoryEntry>,
    pub redo_stack: Vec<HistoryEntry>,
    pub dirty: bool,
    /// Nodes modified/created since initial load — used by `.fig` Round-Trip Patcher.
    pub mutated_node_ids: Shared<HashSet<String>>,
    /// Nodes deleted since initial load — used by `.fig` Round-Trip Patcher.
    pub deleted_node_ids: Shared<HashSet<String>>,
    /// Node IDs highlighted in the Canvas as created/updated by the latest AI MCP batch.
    pub last_ai_node_ids: Vec<String>,
    /// Component changes received from other documents. Undo here does not revert them.
    library_changes: Vec<ComponentChange>,
    /// Variable changes received from library documents. Undo here does not revert them.
    variable_changes: Vec<VariableChange>,
}

impl DocumentEditState {
    pub fn record(
        &mut self,
        label: String,
        source: String,
        coalesce_key: Option<String>,
        before_pages: Pages,
        after_pages: Pages,
        mutated: &[String],
        deleted: &[String],
    ) {
        self.record_inner(
            label,
            source,
            coalesce_key,
            before_pages,
            after_pages,
            None,
            None,
            None,
            None,
            mutated,
            deleted,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_with_variables(
        &mut self,
        label: String,
        source: String,
        coalesce_key: Option<String>,
        before_pages: Pages,
        after_pages: Pages,
        before_variables: Vec<RawFigmaVariable>,
        after_variables: Vec<RawFigmaVariable>,
        before_collections: Vec<VariableCollection>,
        after_collections: Vec<VariableCollection>,
        mutated: &[String],
        deleted: &[String],
    ) {
        self.record_inner(
            label,
            source,
            coalesce_key,
            before_pages,
            after_pages,
            Some(before_variables),
            Some(after_variables),
            Some(before_collections),
            Some(after_collections),
            mutated,
            deleted,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn record_inner(
        &mut self,
        label: String,
        source: String,
        coalesce_key: Option<String>,
        before_pages: Pages,
        after_pages: Pages,
        before_variables: Option<Vec<RawFigmaVariable>>,
        after_variables: Option<Vec<RawFigmaVariable>>,
        before_collections: Option<Vec<VariableCollection>>,
        after_collections: Option<Vec<VariableCollection>>,
        mutated: &[String],
        deleted: &[String],
    ) {
        let now = Utc::now().timestamp_millis();
        let before_ids = self.changed_ids();
        self.redo_stack.clear();
        self.mark_changed(mutated, deleted);
        if source == "ai_mcp" {
            self.last_ai_node_ids = mutated.to_vec();
        }

        let after_ids = self.changed_ids();

        // Coalesce rapid updates (e.g., inspector number scrubbing or color dragging)
        if before_variables.is_none() {
            if let (Some(key), Some(last)) = (coalesce_key.as_ref(), self.undo_stack.last_mut()) {
                if last.coalesce_key.as_deref() == Some(key.as_str())
                    && last.seen_library_changes == self.library_changes.len()
                    && last.seen_variable_changes == self.variable_changes.len()
                    && now - last.timestamp_ms <= COALESCE_WINDOW_MS
                {
                    last.after_pages = after_pages;
                    last.after_ids = after_ids;
                    last.timestamp_ms = now;
                    last.label = label;
                    return;
                }
            }
        }

        self.undo_stack.push(HistoryEntry {
            label,
            source,
            coalesce_key,
            timestamp_ms: now,
            before_pages,
            after_pages,
            before_variables,
            after_variables,
            before_collections,
            after_collections,
            before_ids,
            after_ids,
            seen_library_changes: self.library_changes.len(),
            seen_variable_changes: self.variable_changes.len(),
        });

        if self.undo_stack.len() > MAX_HISTORY_ENTRIES {
            self.undo_stack.remove(0);
        }
    }

    /// Restore `doc` to before the latest entry. `false` when there is none.
    pub fn undo(&mut self, doc: &mut ParsedFigDocument) -> bool {
        let Some(entry) = self.undo_stack.pop() else { return false };
        doc.pages = entry.before_pages.clone();
        if let Some(vars) = &entry.before_variables {
            doc.variables = vars.clone();
        }
        if let Some(cols) = &entry.before_collections {
            doc.variable_collections = cols.clone();
        }
        self.restore_ids(entry.before_ids.clone());
        let seen = entry.seen_library_changes;
        let seen_vars = entry.seen_variable_changes;
        self.redo_stack.push(entry);
        self.replay_library_changes(doc, seen, seen_vars);
        true
    }

    pub fn redo(&mut self, doc: &mut ParsedFigDocument) -> bool {
        let Some(entry) = self.redo_stack.pop() else { return false };
        doc.pages = entry.after_pages.clone();
        if let Some(vars) = &entry.after_variables {
            doc.variables = vars.clone();
        }
        if let Some(cols) = &entry.after_collections {
            doc.variable_collections = cols.clone();
        }
        self.restore_ids(entry.after_ids.clone());
        let seen = entry.seen_library_changes;
        let seen_vars = entry.seen_variable_changes;
        self.undo_stack.push(entry);
        self.replay_library_changes(doc, seen, seen_vars);
        true
    }

    fn replay_library_changes(&mut self, doc: &mut ParsedFigDocument, seen: usize, seen_vars: usize) {
        for at in seen..self.library_changes.len() {
            let (mutated, deleted) = self.library_changes[at].apply(doc);
            self.mark_changed(&mutated, &deleted);
        }
        for at in seen_vars..self.variable_changes.len() {
            let mutated = self.variable_changes[at].apply(doc);
            self.mark_changed(&mutated, &[]);
        }
        self.dirty = true;
    }

    fn mark_changed(&mut self, mutated: &[String], deleted: &[String]) {
        self.dirty = true;
        for id in mutated {
            self.mutated_node_ids.insert(id.clone());
            self.deleted_node_ids.remove(id);
        }
        for id in deleted {
            self.deleted_node_ids.insert(id.clone());
            self.mutated_node_ids.remove(id);
        }
    }

    /// Keep a library change to repeat it over snapshots taken before it arrived.
    fn keep_library_change(&mut self, change: &ComponentChange) {
        let len = self.library_changes.len();
        let mut entries = self.undo_stack.iter().chain(&self.redo_stack).peekable();
        if entries.peek().is_none() {
            return;
        }
        // With no entry since the previous one, a drag in the library adds up to a single change.
        let nothing_between = entries.all(|entry| entry.seen_library_changes < len);
        match self.library_changes.last_mut() {
            Some(last) if nothing_between && last.same_library(change) => last.absorb(change),
            _ => self.library_changes.push(change.clone()),
        }
    }

    fn keep_variable_change(&mut self, change: &VariableChange) {
        let len = self.variable_changes.len();
        let mut entries = self.undo_stack.iter().chain(&self.redo_stack).peekable();
        if entries.peek().is_none() {
            return;
        }
        let nothing_between = entries.all(|entry| entry.seen_variable_changes < len);
        match self.variable_changes.last_mut() {
            Some(last) if nothing_between && last.same_library(change) => last.absorb(change),
            _ => self.variable_changes.push(change.clone()),
        }
    }

    fn changed_ids(&self) -> ChangedIds {
        ChangedIds {
            mutated: self.mutated_node_ids.clone(),
            deleted: self.deleted_node_ids.clone(),
        }
    }

    fn restore_ids(&mut self, ids: ChangedIds) {
        self.mutated_node_ids = ids.mutated;
        self.deleted_node_ids = ids.deleted;
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn status(&self) -> HistoryStatus {
        HistoryStatus {
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_label: self.undo_stack.last().map(|e| e.label.clone()),
            redo_label: self.redo_stack.last().map(|e| e.label.clone()),
            undo_count: self.undo_stack.len(),
            redo_count: self.redo_stack.len(),
            dirty: self.dirty,
            last_ai_node_ids: self.last_ai_node_ids.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EditorHistoryStore {
    pub by_doc: HashMap<String, DocumentEditState>,
}

impl EditorHistoryStore {
    /// Apply another document's component change to `doc`, which becomes unsaved if it uses them.
    pub(crate) fn follow_library(&mut self, change: &ComponentChange, doc: &mut ParsedFigDocument) {
        let (mutated, deleted) = change.apply(doc);
        if !mutated.is_empty() || !deleted.is_empty() {
            self.get_or_create(&doc.id).mark_changed(&mutated, &deleted);
        }
        // Even with nothing to change now, undo may bring back an instance that predates it.
        if let Some(state) = self.by_doc.get_mut(&doc.id) {
            state.keep_library_change(change);
        }
    }

    /// Apply another document's variable change to `doc`, marking it dirty when any bound node updates.
    pub(crate) fn follow_variables(&mut self, change: &VariableChange, doc: &mut ParsedFigDocument) {
        let mutated = change.apply(doc);
        if !mutated.is_empty() {
            self.get_or_create(&doc.id).mark_changed(&mutated, &[]);
        }
        if let Some(state) = self.by_doc.get_mut(&doc.id) {
            state.keep_variable_change(change);
        }
    }

    pub fn get_or_create(&mut self, doc_id: &str) -> &mut DocumentEditState {
        self.by_doc.entry(doc_id.to_string()).or_default()
    }

    pub fn status_map(&self) -> HashMap<String, HistoryStatus> {
        self.by_doc
            .iter()
            .map(|(k, v)| (k.clone(), v.status()))
            .collect()
    }
}
