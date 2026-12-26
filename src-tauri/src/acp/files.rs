//! Repository-scoped ACP filesystem callbacks, also used by export and the file viewer.

use serde_json::Value;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// A name in the form that the file systems compare, in upper case. APFS opens `.ssh` for
/// `.\u{17f}sh` and `.\u{df}h`, which only the full case mappings reveal, and HFS+ also skips
/// invisible characters.
pub(super) fn folded_name(name: &str) -> String {
    let visible: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
        })
        .collect();
    visible.to_lowercase().to_uppercase()
}

/// Detect repositories and linked worktrees without following .git files,
/// consulting local configuration, or granting access to Git internals.
pub(crate) fn is_git_root(root: &Path) -> bool {
    fs::symlink_metadata(root.join(".git")).is_ok_and(|meta| meta.is_dir() || meta.is_file())
}

fn is_protected(name: &str) -> bool {
    let folded = folded_name(name);
    matches!(
        folded.as_str(),
        ".GIT" | ".SSH" | ".DEVIN" | ".CLAUDE" | ".CODEX" | ".VSCODE" | ".MCP.JSON"
    ) || folded.contains(':')
}

/// Folder of a skill from Figmify's own catalog. Agents and the interface never choose it: this is
/// the only way into `.claude`, which stays protected for every path that they send.
pub(crate) fn skill_entry(cwd: &Path, claude: bool, id: &'static str) -> Result<PathBuf, String> {
    let home = if claude { ".claude" } else { ".agents" };
    entry(cwd, &format!("{home}/skills/{id}"), claude.then_some(home))
}

/// Reject traversal, links (including dangling ones) and non-regular files. Checking only
/// the final path would miss symlinks in an existing ancestor of a new file.
pub(crate) fn scoped_entry(cwd: &Path, requested: &str) -> Result<PathBuf, String> {
    entry(cwd, requested, None)
}

fn entry(cwd: &Path, requested: &str, allowed: Option<&str>) -> Result<PathBuf, String> {
    let root = cwd.canonicalize().map_err(|e| e.to_string())?;
    if !root.is_dir() {
        return Err("Expected a repository directory".into());
    }
    let path = Path::new(requested);
    let relative = if path.is_absolute() {
        path.strip_prefix(&root)
            .or_else(|_| path.strip_prefix(cwd))
            .map_err(|_| "Path outside the target repository")?
    } else {
        path
    };
    let mut resolved = root.clone();
    for part in relative.components() {
        match part {
            Component::CurDir => continue,
            Component::Normal(name) => {
                let at_root = resolved == root;
                if is_protected(&name.to_string_lossy())
                    && !(at_root && allowed.is_some_and(|allowed| name == allowed))
                {
                    return Err("Protected repository path".into());
                }
                resolved.push(name);
            }
            _ => return Err("Invalid repository path".into()),
        }
        match fs::symlink_metadata(&resolved) {
            Ok(meta) if !meta.is_dir() && !meta.is_file() => {
                return Err("Links and special files are outside the ACP file scope".into())
            }
            Ok(_) => {
                let canonical = resolved.canonicalize().map_err(|e| e.to_string())?;
                if !canonical.starts_with(&root) {
                    return Err("Path outside the target repository".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(resolved)
}

pub(super) fn scoped_path(cwd: &Path, requested: &str) -> Result<PathBuf, String> {
    let resolved = scoped_entry(cwd, requested)?;
    if requested.trim().is_empty() || resolved.is_dir() {
        return Err("Expected a file path inside the target repository".into());
    }
    Ok(resolved)
}

pub(crate) fn write_scoped_file(
    cwd: &Path,
    requested: &str,
    content: &str,
) -> Result<PathBuf, String> {
    write_scoped_bytes(cwd, requested, content.as_bytes())
}

pub(crate) fn write_scoped_bytes(
    cwd: &Path,
    requested: &str,
    content: &[u8],
) -> Result<PathBuf, String> {
    let path = scoped_path(cwd, requested)?;
    let parent = path.parent().ok_or("Invalid repository path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    // Replace instead of truncating: a hard-linked destination must not mutate its peers.
    crate::fs_atomic::replace_file(&path, content).map_err(|e| e.to_string())?;
    Ok(path)
}

pub(super) fn read_scoped_file(cwd: &Path, params: &Value) -> Result<String, String> {
    let requested = params["path"].as_str().ok_or("Missing path")?;
    let path = scoped_path(cwd, requested)?;
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let line = params["line"].as_u64().unwrap_or(1).max(1);
    let limit = params["limit"].as_u64().unwrap_or(u64::MAX);
    if line == 1 && limit == u64::MAX {
        return Ok(content);
    }
    Ok(content
        .split_inclusive('\n')
        .skip((line - 1) as usize)
        .take(limit as usize)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(unix)]
    #[test]
    fn a_new_scoped_file_gets_the_usual_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("usual"), "x").unwrap();
        let written = write_scoped_file(root.path(), "figmify.connect.json", "{}").unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&written), mode(&root.path().join("usual")));
    }

    #[test]
    fn scoped_files_support_nested_paths_and_one_based_lines() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let file = write_scoped_file(dir, "src/ui/A.tsx", "one\r\ntwo á\r\nthree").unwrap();
        assert_eq!(
            read_scoped_file(dir, &json!({"path":file, "line":2, "limit":1})).unwrap(),
            "two á\r\n"
        );
        assert!(write_scoped_file(dir, "../other", "").is_err());
        assert!(write_scoped_file(dir, ".git/hooks/post-checkout", "").is_err());
        assert!(write_scoped_file(dir, "", "").is_err());
    }

    #[test]
    fn protects_claude_and_codex_directories() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        assert_eq!(
            write_scoped_file(dir, ".claude/settings.json", "{}"),
            Err("Protected repository path".into())
        );
        assert_eq!(
            read_scoped_file(dir, &json!({"path": ".claude/hooks.json"})),
            Err("Protected repository path".into())
        );
        assert_eq!(
            write_scoped_file(dir, ".codex/config.toml", ""),
            Err("Protected repository path".into())
        );
    }

    #[test]
    fn protects_every_spelling_the_file_system_takes_for_a_protected_name() {
        const SPELLINGS: &[(&str, &str)] = &[
            (".ssh", ".\u{17f}\u{17f}h"),
            (".ssh", ".\u{df}h"),
            (".ssh", ".S\u{17f}H"),
            (".vscode", ".v\u{17f}code"),
            (".git", ".g\u{200c}it"),
            (".git", "\u{feff}.git"),
        ];
        for exists in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path();
            for (name, spelling) in SPELLINGS {
                if exists {
                    fs::create_dir_all(dir.join(name)).unwrap();
                }
                let path = format!("{spelling}/config");
                assert_eq!(
                    write_scoped_file(dir, &path, "x"),
                    Err("Protected repository path".into()),
                    "{path:?}, exists: {exists}"
                );
                assert!(!dir.join(name).join("config").exists(), "{path:?}");
            }
        }
    }

    #[test]
    fn keeps_accented_names_that_are_not_protected() {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "src/A\u{e7}\u{e3}o.tsx",
            "Stra\u{df}e/\u{fb01}m.ts",
            ".github/\u{17f}.yml",
            "\u{65e5}\u{672c}.md",
        ] {
            write_scoped_file(root.path(), path, "x").unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks_or_truncate_external_hard_links() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let original = other.path().join("file");
        fs::write(&original, "original").unwrap();
        let dir = root.path();
        std::os::unix::fs::symlink(other.path(), dir.join("linked")).unwrap();
        std::os::unix::fs::symlink(other.path().join("missing"), dir.join("dangling")).unwrap();
        assert!(read_scoped_file(dir, &json!({"path":"linked/file"})).is_err());
        assert!(write_scoped_file(dir, "linked/new/file", "").is_err());
        assert!(write_scoped_file(dir, "dangling", "").is_err());
        fs::hard_link(&original, dir.join("hard")).unwrap();
        write_scoped_file(dir, "hard", "edited").unwrap();
        assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    }
}
