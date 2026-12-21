//! Read-only project files for the lazy file browser and local preview checks.
use crate::acp::files::scoped_entry;
use crate::ManagedAppState;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::State;
use walkdir::WalkDir;

const MAX_ENTRIES: usize = 1_000;
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Serialize)]
pub(crate) struct Directory {
    entries: Vec<Entry>,
    truncated: bool,
}

#[derive(Serialize)]
struct Entry {
    name: String,
    directory: bool,
}

fn visible(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains([':', '/', '\\'])
        && !name.contains(char::is_control)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "node_modules" | "target" | "dist" | "build" | "coverage" | "storybook-static"
        )
}

fn implementation_file(path: &Path) -> bool {
    const EXTENSIONS: &[&str] = &[
        "html",
        "htm",
        "css",
        "scss",
        "sass",
        "less",
        "styl",
        "pcss",
        "js",
        "mjs",
        "cjs",
        "jsx",
        "ts",
        "mts",
        "cts",
        "tsx",
        "vue",
        "svelte",
        "astro",
        "mdx",
        "json",
        "webmanifest",
        "php",
        "erb",
        "ejs",
        "pug",
        "hbs",
        "twig",
        "liquid",
        "razor",
        "svg",
        "png",
        "jpg",
        "jpeg",
        "webp",
        "gif",
        "avif",
        "ico",
        "woff",
        "woff2",
        "ttf",
        "otf",
        "wasm",
        "webm",
        "mp4",
    ];
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
        && name != "package-lock.json"
        && !name.contains(".test.")
        && !name.contains(".spec.")
}

// Only the digest stays in memory during a Code turn. Never send file contents
// or paths to the browser or the agent just to distinguish motion from edits.
pub(crate) fn implementation_digest(root: &Path) -> Result<[u8; 32], String> {
    const UNAVAILABLE: &str = "Não foi possível verificar os arquivos da implementação.";
    const LIMIT: &str = "O projeto excedeu o limite da verificação local de alterações.";
    let mut remaining = 256 * 1024 * 1024u64;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let entries = WalkDir::new(root)
        .follow_root_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || entry.file_name().to_str().is_some_and(|name| {
                    visible(name)
                        && !matches!(
                            name,
                            "test-results" | "playwright-report" | "__tests__" | "__snapshots__"
                        )
                })
        });
    for (index, item) in entries.enumerate() {
        if index > 50_000 {
            return Err(LIMIT.into());
        }
        let entry = item.map_err(|_| UNAVAILABLE)?;
        if entry.depth() == 0 && !entry.file_type().is_dir() {
            return Err(UNAVAILABLE.into());
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !implementation_file(path) {
            continue;
        }
        let relative = path.strip_prefix(root).map_err(|_| UNAVAILABLE)?;
        let name = relative.as_os_str().as_encoded_bytes();
        let mut file = fs::File::open(path).map_err(|_| UNAVAILABLE)?;
        let size = file.metadata().map_err(|_| UNAVAILABLE)?.len();
        remaining = remaining.checked_sub(size).ok_or(LIMIT)?;
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update(size.to_le_bytes());
        let mut left = size;
        while left > 0 {
            let len = left.min(buffer.len() as u64) as usize;
            file.read_exact(&mut buffer[..len])
                .map_err(|_| UNAVAILABLE)?;
            hash.update(&buffer[..len]);
            left -= len as u64;
        }
    }
    Ok(hash.finalize().into())
}

fn resolve(repo: &Path, relative: &str) -> Result<PathBuf, String> {
    if !relative.is_empty() && !relative.split('/').all(visible) {
        return Err("Caminho inválido ou oculto.".into());
    }
    // Repositories are canonicalized when selected. Reject a replaced root too.
    let path = scoped_entry(repo, relative).map_err(|_| "Caminho indisponível neste projeto.")?;
    if !path.starts_with(repo) {
        return Err("A pasta do projeto mudou. Selecione o repositório de novo.".into());
    }
    Ok(path)
}

fn list(repo: &Path, relative: &str) -> Result<Directory, String> {
    let folder = fs::read_dir(resolve(repo, relative)?)
        .map_err(|_| "Não foi possível abrir a pasta. Confira o caminho e as permissões.")?;
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in folder {
        let item = item.map_err(|_| "Não foi possível listar a pasta.")?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        let kind = item
            .file_type()
            .map_err(|_| "Não foi possível listar a pasta.")?;
        if !visible(&name) || !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        if entries.len() == MAX_ENTRIES {
            truncated = true;
            break;
        }
        entries.push(Entry {
            name,
            directory: kind.is_dir(),
        });
    }
    entries.sort_by_cached_key(|entry| (!entry.directory, entry.name.to_lowercase()));
    Ok(Directory { entries, truncated })
}

fn read(repo: &Path, relative: &str) -> Result<String, String> {
    let path = resolve(repo, relative)?;
    let unavailable = "Não foi possível ler o arquivo. Confira o caminho e as permissões.";
    if !path.is_file() {
        return Err("Arquivo indisponível. Atualize a lista de arquivos.".into());
    }
    let file = fs::File::open(path).map_err(|_| unavailable)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("A visualização aceita arquivos de até 1 MiB.".into());
    }
    let binary = "A visualização aceita apenas arquivos de texto em UTF-8.";
    if bytes.contains(&0) {
        return Err(binary.into());
    }
    let text = String::from_utf8(bytes).map_err(|_| binary)?;
    // Cover CR-only documents too. The viewer allocates a line number per row.
    let lines = text.split_inclusive(['\r', '\n']).count() - text.matches("\r\n").count();
    if lines > 20_000 {
        return Err("A visualização aceita arquivos de até 20 mil linhas.".into());
    }
    Ok(text)
}

async fn inspect<T: Send + 'static>(
    state: State<'_, ManagedAppState>,
    relative: String,
    operation: fn(&Path, &str) -> Result<T, String>,
) -> Result<T, String> {
    let repo = state
        .workspace
        .lock()
        .target_repo_path
        .clone()
        .ok_or("Selecione o repositório do projeto.")?;
    let root = repo.clone();
    let result = tokio::task::spawn_blocking(move || operation(&root, &relative))
        .await
        .map_err(|_| "Falha ao consultar o repositório.")?;
    if state.workspace.lock().target_repo_path.as_ref() != Some(&repo) {
        return Err("O repositório mudou. Atualize a lista de arquivos.".into());
    }
    result
}

#[tauri::command]
pub(crate) async fn list_repository_directory(
    state: State<'_, ManagedAppState>,
    relative_path: String,
) -> Result<Directory, String> {
    inspect(state, relative_path, list).await
}

#[tauri::command]
pub(crate) async fn read_repository_file(
    state: State<'_, ManagedAppState>,
    relative_path: String,
) -> Result<String, String> {
    inspect(state, relative_path, read).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_checks_source_paths_and_content_but_not_test_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.tsx"), "export const a=1").unwrap();
        let before = implementation_digest(root).unwrap();
        fs::create_dir(root.join("test-results")).unwrap();
        fs::write(root.join("test-results/screenshot.png"), "preview").unwrap();
        fs::write(root.join("src/main.test.tsx"), "test").unwrap();
        fs::write(root.join("src/main.spec.ts"), "test").unwrap();
        assert_eq!(implementation_digest(root).unwrap(), before);

        fs::rename(root.join("src/main.tsx"), root.join("src/page.tsx")).unwrap();
        let renamed = implementation_digest(root).unwrap();
        assert_ne!(renamed, before);
        fs::write(root.join("src/logo.svg"), "<svg/>").unwrap();
        assert_ne!(implementation_digest(root).unwrap(), renamed);
    }

    #[cfg(unix)]
    #[test]
    fn preview_ignores_links_and_rejects_a_replaced_root() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let root = dir.path();
        let before = implementation_digest(root).unwrap();
        let external = other.path().join("external.js");
        fs::write(&external, "value").unwrap();
        symlink(&external, root.join("app.js")).unwrap();
        symlink(other.path(), root.join("linked")).unwrap();
        assert_eq!(implementation_digest(root).unwrap(), before);
        assert!(implementation_digest(&root.join("linked")).is_err());
    }

    #[tokio::test]
    async fn no_automatic_preview_when_the_project_cannot_be_checked() {
        let dir = tempfile::tempdir().unwrap();
        let mut preview = crate::agent_turn::Preview::new(dir.path());
        fs::File::create(dir.path().join("video.mp4"))
            .unwrap()
            .set_len(257 * 1024 * 1024)
            .unwrap();
        assert!(preview.track_implementation().await.is_err());
        assert!(!preview.should_save(None, "image", true).await.unwrap());
    }

    #[test]
    fn lists_only_one_level_and_reads_relative_text_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::create_dir(root.join("node_modules")).unwrap();
        fs::write(root.join("Button.tsx"), "").unwrap();
        fs::write(root.join(".env"), "hidden").unwrap();
        let code = "// ação\r\nexport default 1;\n";
        fs::write(root.join("src/main.ts"), code).unwrap();
        let listing = list(root, "").unwrap();
        assert!(!listing.truncated);
        assert_eq!(listing.entries.len(), 2);
        assert_eq!(listing.entries[0].name, "src");
        assert!(listing.entries[0].directory);
        assert_eq!(listing.entries[1].name, "Button.tsx");
        assert!(!listing.entries[1].directory);
        assert_eq!(list(root, "src").unwrap().entries[0].name, "main.ts");
        assert_eq!(read(root, "src/main.ts").unwrap(), code);
        assert_eq!(read(root, "Button.tsx").unwrap(), "");
    }

    #[test]
    fn rejects_unsafe_paths_and_unrenderable_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().canonicalize().unwrap();
        for path in [
            ".env",
            "src/.git/config",
            "../file",
            "/etc/passwd",
            "C:/secret",
            "src\\file",
            "src/../file",
            "a\nb",
            "a//b",
            "node_modules/pkg",
        ] {
            assert!(resolve(root, path).is_err(), "{path}");
        }
        assert!(read(root, "").is_err());
        assert!(read(root, "missing").is_err());
        for invalid in [
            vec![0],
            vec![0xff],
            vec![b'a'; MAX_BYTES as usize + 1],
            vec![b'\n'; 20_001],
            vec![b'\r'; 20_001],
        ] {
            fs::write(root.join("bad"), invalid).unwrap();
            assert!(read(root, "bad").is_err());
        }
        fs::write(root.join("valid"), "\r\n".repeat(20_000)).unwrap();
        assert!(read(root, "valid").is_ok());
    }

    #[test]
    fn reports_truncated_directories() {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().canonicalize().unwrap();
        for n in 0..=MAX_ENTRIES {
            fs::write(root.join(format!("{n}.ts")), "").unwrap();
        }
        let result = list(root, "").unwrap();
        assert!(result.truncated);
        assert_eq!(result.entries.len(), MAX_ENTRIES);
    }

    #[cfg(unix)]
    #[test]
    fn skips_links_in_lists_and_rejects_them_on_direct_access() {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().canonicalize().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("secret"), "hidden").unwrap();
        std::os::unix::fs::symlink(other.path(), root.join("linked")).unwrap();
        std::os::unix::fs::symlink(other.path().join("secret"), root.join("alias")).unwrap();
        assert!(list(root, "").unwrap().entries.is_empty());
        assert!(list(root, "linked").is_err());
        assert!(read(root, "linked/secret").is_err());
        assert!(read(root, "alias").is_err());
    }
}
