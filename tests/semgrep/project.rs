// Test cases for .semgrep/project.yml. Run with `pnpm test:semgrep`.

fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // ruleid: non-atomic-file-write
    std::fs::write(path, bytes)?;
    // ruleid: non-atomic-file-write
    fs::write(path, bytes)
}

fn save_atomically(mut temp: NamedTempFile, path: &Path, bytes: &[u8]) {
    // ok: non-atomic-file-write
    temp.write_all(bytes).unwrap();
    temp.persist(path).unwrap();
}

#[cfg(test)]
mod tests {
    #[test]
    fn fixture() {
        // ok: non-atomic-file-write
        std::fs::write("fixture", b"data").unwrap();
    }
}

// ruleid: sync-tauri-command
#[tauri::command]
fn open_file(path: String) -> AppResult<String> {
    load(path)
}

// ruleid: sync-tauri-command
#[tauri::command]
pub(crate) fn list(state: State<'_, ManagedAppState>) -> Vec<String> {
    state.list()
}

// ok: sync-tauri-command
#[tauri::command]
async fn connect(url: String) -> AppResult<()> {
    open(url).await
}

// ok: sync-tauri-command
fn helper() -> u32 {
    1
}
