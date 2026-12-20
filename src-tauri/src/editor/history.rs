//! Per-document Undo/Redo `HistoryStack` with gesture coalescing and AI batch labeling.

use crate::figma::parser::FigNode;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_HISTORY_ENTRIES: usize = 100;
const COALESCE_WINDOW_MS: i64 = 650;

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub label: String,
    pub source: String,
    pub coalesce_key: Option<String>,
    pub timestamp_ms: i64,
    pub before_pages: Vec<FigNode>,
    pub after_pages: Vec<FigNode>,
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
    pub mutated_node_ids: HashSet<String>,
    /// Nodes deleted since initial load — used by `.fig` Round-Trip Patcher.
    pub deleted_node_ids: HashSet<String>,
    /// Node IDs highlighted in the Canvas as created/updated by the latest AI MCP batch.
    pub last_ai_node_ids: Vec<String>,
}

impl DocumentEditState {
    pub fn record(
        &mut self,
        label: String,
        source: String,
        coalesce_key: Option<String>,
        before_pages: Vec<FigNode>,
        after_pages: Vec<FigNode>,
        mutated: &[String],
        deleted: &[String],
    ) {
        let now = Utc::now().timestamp_millis();
        self.redo_stack.clear();
        self.dirty = true;
        for id in mutated {
            self.mutated_node_ids.insert(id.clone());
            self.deleted_node_ids.remove(id);
        }
        for id in deleted {
            self.deleted_node_ids.insert(id.clone());
            self.mutated_node_ids.remove(id);
        }
        if source == "ai_mcp" {
            self.last_ai_node_ids = mutated.to_vec();
        }

        // Coalesce rapid updates (e.g., inspector number scrubbing or color dragging)
        if let (Some(key), Some(last)) = (coalesce_key.as_ref(), self.undo_stack.last_mut()) {
            if last.coalesce_key.as_deref() == Some(key.as_str())
                && now - last.timestamp_ms <= COALESCE_WINDOW_MS
            {
                last.after_pages = after_pages;
                last.timestamp_ms = now;
                last.label = label;
                return;
            }
        }

        self.undo_stack.push(HistoryEntry {
            label,
            source,
            coalesce_key,
            timestamp_ms: now,
            before_pages,
            after_pages,
        });

        if self.undo_stack.len() > MAX_HISTORY_ENTRIES {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self) -> Option<Vec<FigNode>> {
        let entry = self.undo_stack.pop()?;
        let restored = entry.before_pages.clone();
        self.redo_stack.push(entry);
        self.dirty = true;
        Some(restored)
    }

    pub fn redo(&mut self) -> Option<Vec<FigNode>> {
        let entry = self.redo_stack.pop()?;
        let restored = entry.after_pages.clone();
        self.undo_stack.push(entry);
        self.dirty = true;
        Some(restored)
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
