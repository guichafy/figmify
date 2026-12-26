//! Local, per-project chat history strictly separated between Canvas (`design`)
//! and Code (`code`). Stored under `<data_local_dir>/dev.figmify.app/chats-v1/`
//! keyed by canonical repository SHA-256 so chat logs stay private to this
//! machine and never pollute the user's repository.

use crate::acp::turn::Mode;
use crate::error::{AppError, AppResult};
use crate::ManagedAppState;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tauri::State;
use tempfile::NamedTempFile;

const MAX_CHATS_PER_MODE: usize = 100;
const MAX_TURNS_PER_CHAT: usize = 200;
const MAX_TITLE_CHARS: usize = 120;
const MAX_AUTO_TITLE_CHARS: usize = 72;
const MAX_PREVIEW_CHARS: usize = 120;
const MAX_REQUEST_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatTarget {
    pub doc_id: String,
    pub node_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatTool {
    pub id: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatPlanEntry {
    pub content: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurn {
    pub id: String,
    pub mode: Mode,
    pub request: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_kind: Option<String>,
    #[serde(default)]
    pub target: Option<ChatTarget>,
    #[serde(default)]
    pub mock: bool,
    #[serde(default)]
    pub response: String,
    #[serde(default)]
    pub tools: Vec<ChatTool>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub plan: Vec<ChatPlanEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThread {
    pub id: String,
    pub mode: Mode,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_kind: Option<String>,
    #[serde(default)]
    pub turns: Vec<ChatTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatSummary {
    pub id: String,
    pub mode: Mode,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub turn_count: usize,
    pub last_preview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_kind: Option<String>,
}

fn mode_segment(mode: Mode) -> &'static str {
    match mode {
        Mode::Design => "design",
        Mode::Code => "code",
    }
}

fn validate_chat_id(id: &str) -> AppResult<()> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !valid {
        return Err(AppError::InvalidInput(
            "Identificador de conversa inválido.".into(),
        ));
    }
    Ok(())
}

fn collapse_and_truncate(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    let mut count = 0;
    for ch in collapsed.chars() {
        if count >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
        count += 1;
    }
    out
}

fn truncate_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_owned();
    out.push_str("\n…");
    out
}

fn sanitize_result(mut result: Value) -> Value {
    if let Some(obj) = result.as_object_mut() {
        // Never persist large inline base64 screenshots in history JSON; keep screenshotPath.
        if obj.contains_key("screenshot") {
            obj.insert("screenshot".into(), Value::Null);
        }
        if let Some(comp) = obj.get_mut("comparison").and_then(Value::as_object_mut) {
            if comp.contains_key("reference") {
                comp.insert("reference".into(), Value::String(String::new()));
            }
            comp.remove("comparisonImage");
        }
    }
    result
}

fn sanitize_thread(mut thread: ChatThread) -> AppResult<ChatThread> {
    validate_chat_id(&thread.id)?;
    let mode = thread.mode;
    if thread.turns.len() > MAX_TURNS_PER_CHAT {
        let drop_count = thread.turns.len() - MAX_TURNS_PER_CHAT;
        thread.turns.drain(0..drop_count);
    }
    for turn in &mut thread.turns {
        // Enforce strict Canvas vs Code separation on every persisted turn.
        turn.mode = mode;
        turn.request = truncate_bytes(&turn.request, MAX_REQUEST_BYTES);
        turn.response = truncate_bytes(&turn.response, MAX_RESPONSE_BYTES);
        if let Some(err) = &mut turn.error {
            *err = truncate_bytes(err, 8 * 1024);
        }
        if let Some(res) = turn.result.take() {
            turn.result = Some(sanitize_result(res));
        }
    }

    let cleaned_title = collapse_and_truncate(&thread.title, MAX_TITLE_CHARS);
    thread.title = if !cleaned_title.is_empty() {
        cleaned_title
    } else if let Some(first) = thread.turns.first() {
        let derived = collapse_and_truncate(&first.request, MAX_AUTO_TITLE_CHARS);
        if derived.is_empty() {
            "Nova conversa".into()
        } else {
            derived
        }
    } else {
        "Nova conversa".into()
    };

    if mode == Mode::Design {
        thread.task_kind = None;
    } else if let Some(kind) = &thread.task_kind {
        if !matches!(kind.as_str(), "tokens_suggest" | "tokens_configure" | "design_diff") {
            thread.task_kind = None;
        }
    }

    Ok(thread)
}

fn summarize(thread: &ChatThread) -> ChatSummary {
    let last_preview = thread
        .turns
        .last()
        .map(|turn| {
            let source = if !turn.request.trim().is_empty() {
                turn.request.as_str()
            } else {
                turn.response.as_str()
            };
            collapse_and_truncate(source, MAX_PREVIEW_CHARS)
        })
        .unwrap_or_default();
    let target_name = thread
        .turns
        .iter()
        .rev()
        .find_map(|turn| turn.target.as_ref().map(|t| t.name.clone()));
    ChatSummary {
        id: thread.id.clone(),
        mode: thread.mode,
        title: thread.title.clone(),
        created_at: thread.created_at,
        updated_at: thread.updated_at,
        turn_count: thread.turns.len(),
        last_preview,
        target_name,
        task_kind: thread.task_kind.clone(),
    }
}

struct ChatStore(PathBuf);

impl ChatStore {
    fn scoped(root: &Path, repo: &Path, mode: Mode) -> AppResult<Self> {
        let canonical = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
        let digest = Sha256::new()
            .chain_update(canonical.as_os_str().as_encoded_bytes())
            .finalize();
        Ok(Self(
            root.join("dev.figmify.app")
                .join("chats-v1")
                .join(URL_SAFE_NO_PAD.encode(digest))
                .join(mode_segment(mode)),
        ))
    }

    fn for_repo(repo: &Path, mode: Mode) -> AppResult<Self> {
        let root = dirs::data_local_dir().ok_or_else(|| {
            AppError::InvalidInput("Diretório de dados locais indisponível.".into())
        })?;
        Self::scoped(&root, repo, mode)
    }

    fn thread_path(&self, id: &str) -> AppResult<PathBuf> {
        validate_chat_id(id)?;
        Ok(self.0.join(format!("{id}.json")))
    }

    fn list(&self) -> AppResult<Vec<ChatSummary>> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut summaries = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(thread) = serde_json::from_slice::<ChatThread>(&bytes) else {
                continue;
            };
            summaries.push(summarize(&thread));
        }
        summaries.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        Ok(summaries)
    }

    fn load(&self, id: &str) -> AppResult<ChatThread> {
        let path = self.thread_path(id)?;
        let bytes = fs::read(&path).map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                AppError::NotFound("Conversa não encontrada no histórico.".into())
            } else {
                e.into()
            }
        })?;
        let thread: ChatThread = serde_json::from_slice(&bytes)?;
        Ok(thread)
    }

    fn save(&self, thread: ChatThread) -> AppResult<ChatSummary> {
        let mut thread = sanitize_thread(thread)?;
        let path = self.thread_path(&thread.id)?;
        let _guard = WRITE_LOCK.lock();
        fs::create_dir_all(&self.0)?;
        if thread.updated_at < thread.created_at {
            thread.updated_at = thread.created_at;
        }
        let mut tmp = NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer(&mut tmp, &thread)?;
        tmp.persist(&path).map_err(|e| e.error)?;
        self.prune_locked()?;
        Ok(summarize(&thread))
    }

    fn rename(&self, id: &str, title: &str) -> AppResult<ChatSummary> {
        let cleaned = collapse_and_truncate(title, MAX_TITLE_CHARS);
        if cleaned.is_empty() {
            return Err(AppError::InvalidInput(
                "Informe um título para a conversa.".into(),
            ));
        }
        let path = self.thread_path(id)?;
        let _guard = WRITE_LOCK.lock();
        let bytes = fs::read(&path).map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                AppError::NotFound("Conversa não encontrada no histórico.".into())
            } else {
                e.into()
            }
        })?;
        let mut thread: ChatThread = serde_json::from_slice(&bytes)?;
        thread.title = cleaned;
        let mut tmp = NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer(&mut tmp, &thread)?;
        tmp.persist(&path).map_err(|e| e.error)?;
        Ok(summarize(&thread))
    }

    fn delete(&self, id: &str) -> AppResult<()> {
        let path = self.thread_path(id)?;
        let _guard = WRITE_LOCK.lock();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn prune_locked(&self) -> AppResult<()> {
        let mut summaries = self.list()?;
        if summaries.len() <= MAX_CHATS_PER_MODE {
            return Ok(());
        }
        for stale in summaries.drain(MAX_CHATS_PER_MODE..) {
            if let Ok(path) = self.thread_path(&stale.id) {
                let _ = fs::remove_file(path);
            }
        }
        Ok(())
    }
}

fn current_repo(state: &ManagedAppState) -> Option<PathBuf> {
    state.workspace.lock().target_repo_path.clone()
}

#[tauri::command]
pub async fn list_chat_history(
    mode: Mode,
    state: State<'_, ManagedAppState>,
) -> AppResult<Vec<ChatSummary>> {
    let Some(repo) = current_repo(&state) else {
        return Ok(Vec::new());
    };
    tokio::task::spawn_blocking(move || ChatStore::for_repo(&repo, mode)?.list())
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub async fn load_chat_thread(
    mode: Mode,
    chat_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<ChatThread> {
    let repo = current_repo(&state).ok_or_else(|| {
        AppError::InvalidInput("Selecione um repositório para abrir o histórico.".into())
    })?;
    tokio::task::spawn_blocking(move || ChatStore::for_repo(&repo, mode)?.load(&chat_id))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub async fn save_chat_thread(
    thread: ChatThread,
    state: State<'_, ManagedAppState>,
) -> AppResult<ChatSummary> {
    let repo = current_repo(&state).ok_or_else(|| {
        AppError::InvalidInput("Selecione um repositório para salvar o histórico.".into())
    })?;
    let mode = thread.mode;
    tokio::task::spawn_blocking(move || ChatStore::for_repo(&repo, mode)?.save(thread))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub async fn rename_chat_thread(
    mode: Mode,
    chat_id: String,
    title: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<ChatSummary> {
    let repo = current_repo(&state).ok_or_else(|| {
        AppError::InvalidInput("Selecione um repositório para renomear a conversa.".into())
    })?;
    tokio::task::spawn_blocking(move || ChatStore::for_repo(&repo, mode)?.rename(&chat_id, &title))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[tauri::command]
pub async fn delete_chat_thread(
    mode: Mode,
    chat_id: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<()> {
    let repo = current_repo(&state).ok_or_else(|| {
        AppError::InvalidInput("Selecione um repositório para excluir a conversa.".into())
    })?;
    tokio::task::spawn_blocking(move || ChatStore::for_repo(&repo, mode)?.delete(&chat_id))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use serde_json::json;

    fn sample_turn(mode: Mode, request: &str, response: &str) -> ChatTurn {
        ChatTurn {
            id: "turn-1".into(),
            mode,
            request: request.into(),
            task_kind: None,
            target: Some(ChatTarget {
                doc_id: "doc-1".into(),
                node_id: "1:1".into(),
                name: "Tela Login".into(),
            }),
            mock: false,
            response: response.into(),
            tools: vec![ChatTool {
                id: "t1".into(),
                title: "Read file".into(),
                status: "completed".into(),
            }],
            files: vec!["src/Login.tsx".into()],
            plan: vec![ChatPlanEntry {
                content: "Criar tela".into(),
                status: "completed".into(),
            }],
            result: Some(json!({
                "model": "SWE-2.1",
                "stopReason": "end_turn",
                "screenshot": "data:image/png;base64,HUGEBLOB",
                "screenshotPath": ".figmify/preview-1.png",
                "tokenBaseline": {"format": "tailwind-v4", "tokens": []},
                "comparison": {
                    "reference": "data:image/png;base64,HUGEREF",
                    "comparisonImage": "data:image/png;base64,HUGECOMP",
                    "checks": 1,
                    "measurements": [0.5],
                    "final": {
                        "width": 1040, "height": 720, "total": 748800,
                        "above16": 10, "pctAbove16": 0.01, "maeRgb": 0.1,
                        "regionsTruncated": false, "regions": []
                    }
                },
                "appliedSkills": [],
                "warnings": [],
                "activity": { "completedTools": 1, "failedTools": 0, "filesWritten": [] }
            })),
            error: None,
        }
    }

    #[test]
    fn separates_design_and_code_histories_per_project_and_strips_image_blobs() {
        let data_root = tempfile::tempdir().unwrap();
        let repo_a = tempfile::tempdir().unwrap();
        let repo_b = tempfile::tempdir().unwrap();

        let design_a = ChatStore::scoped(data_root.path(), repo_a.path(), Mode::Design).unwrap();
        let code_a = ChatStore::scoped(data_root.path(), repo_a.path(), Mode::Code).unwrap();
        let design_b = ChatStore::scoped(data_root.path(), repo_b.path(), Mode::Design).unwrap();

        let now = Utc::now();
        let design_thread = ChatThread {
            id: "chat-design-1".into(),
            mode: Mode::Design,
            title: "".into(),
            created_at: now - Duration::minutes(5),
            updated_at: now - Duration::minutes(5),
            task_kind: Some("tokens_suggest".into()),
            turns: vec![sample_turn(
                Mode::Code, // must be coerced to Mode::Design
                "Crie uma tela de login com o Design System",
                "Frame criado no Canvas.",
            )],
        };
        let code_thread = ChatThread {
            id: "chat-code-1".into(),
            mode: Mode::Code,
            title: "Implementar Login".into(),
            created_at: now,
            updated_at: now,
            task_kind: Some("tokens_configure".into()),
            turns: vec![sample_turn(
                Mode::Code,
                "Implemente a tela de login em React",
                "Arquivo salvo em src/Login.tsx.",
            )],
        };

        let saved_design = design_a.save(design_thread).unwrap();
        assert_eq!(saved_design.mode, Mode::Design);
        assert_eq!(
            saved_design.title,
            "Crie uma tela de login com o Design System"
        );
        assert_eq!(saved_design.task_kind, None);
        assert_eq!(saved_design.target_name.as_deref(), Some("Tela Login"));

        let saved_code = code_a.save(code_thread).unwrap();
        assert_eq!(saved_code.mode, Mode::Code);
        assert_eq!(saved_code.task_kind.as_deref(), Some("tokens_configure"));

        assert_eq!(design_a.list().unwrap().len(), 1);
        assert_eq!(design_a.list().unwrap()[0].id, "chat-design-1");
        assert_eq!(code_a.list().unwrap().len(), 1);
        assert_eq!(code_a.list().unwrap()[0].id, "chat-code-1");
        assert!(design_b.list().unwrap().is_empty());

        let loaded_design = design_a.load("chat-design-1").unwrap();
        assert_eq!(loaded_design.turns[0].mode, Mode::Design);

        let loaded_code = code_a.load("chat-code-1").unwrap();
        let res = loaded_code.turns[0].result.as_ref().unwrap();
        assert!(res["screenshot"].is_null());
        assert_eq!(res["screenshotPath"], ".figmify/preview-1.png");
        // Without it, the proposal of a reopened chat would lose the links that the agent left out.
        assert_eq!(res["tokenBaseline"]["format"], "tailwind-v4");
        assert_eq!(res["comparison"]["reference"], "");
        assert!(res["comparison"].get("comparisonImage").is_none());
        assert_eq!(res["comparison"]["final"]["pctAbove16"], 0.01);

        let renamed = code_a.rename("chat-code-1", "  Login   v2  ").unwrap();
        assert_eq!(renamed.title, "Login v2");
        assert_eq!(code_a.load("chat-code-1").unwrap().title, "Login v2");

        code_a.delete("chat-code-1").unwrap();
        assert!(code_a.list().unwrap().is_empty());
        assert_eq!(design_a.list().unwrap().len(), 1);
    }

    #[test]
    fn rejects_invalid_or_path_traversal_chat_ids() {
        let data_root = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let store = ChatStore::scoped(data_root.path(), repo.path(), Mode::Code).unwrap();
        for bad in ["", "../escape", "a/b", "chat.json", "space id"] {
            assert!(store.load(bad).is_err(), "expected error for {bad:?}");
            assert!(store.delete(bad).is_err(), "expected error for {bad:?}");
        }
    }
}
