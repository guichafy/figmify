//! Direct package-manager execution, PATH discovery, secret redaction,
//! local URL extraction, and process-group termination (no orphan dev servers).

use super::detect::PackageManager;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::process::{Child, Command};

const MAX_LOG_LINE_CHARS: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ServerSignal {
    Conflict(super::conflict::Hint),
    Ready { url: String, port: u16 },
    BlockedPort(u16),
}

pub(crate) fn strip_ansi(input: &str) -> String {
    static ANSI_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\-_])")
            .unwrap()
    });
    let cleaned = ANSI_RE.replace_all(input, "");
    // Progress spinners use carriage return `\r` to overwrite a line in place.
    let segment = cleaned
        .rsplit('\r')
        .find(|part| !part.trim().is_empty())
        .unwrap_or(cleaned.as_ref());
    segment.trim_end_matches(['\r', '\n']).to_owned()
}

pub(crate) fn redact_secrets(input: &str) -> String {
    static BEARER_RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)\b(bearer)\s+[^\s'\x22;,]+").unwrap());
    static URL_CREDS_RE: LazyLock<regex::Regex> =
        // With a password, or a token alone. The host ends at the first slash, so scoped paths such
        // as `/@scope/pkg` stay visible, and so do addresses in the query.
        LazyLock::new(|| {
            regex::Regex::new(r"(?i)(https?://)(?:[^/\s:@]+:[^/\s]+|[^/\s?#]+)@").unwrap()
        });
    static KEY_VALUE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?i)\b([a-z0-9_.-]*(?:token|secret|api[_-]?key|password|passwd|credential|authorization|cookie|private[_-]?key)[a-z0-9_.-]*)\s*([:=])\s*(?:'[^']*'|"[^"]*"|[^\s,;]+)"#,
        )
        .unwrap()
    });
    static PRIVATE_KEY_RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"-----BEGIN [^\n]*PRIVATE KEY-----.*").unwrap());

    let out = BEARER_RE.replace_all(input, "$1 [oculto]");
    let out = URL_CREDS_RE.replace_all(&out, "$1[oculto]@");
    let out = KEY_VALUE_RE.replace_all(&out, "$1$2[oculto]");
    let out = PRIVATE_KEY_RE.replace_all(&out, "[chave privada oculta]");
    let mut truncated: String = out.chars().take(MAX_LOG_LINE_CHARS).collect();
    if truncated.len() < out.len() {
        truncated.push('…');
    }
    truncated
}

pub(crate) fn sanitize_log_line(raw: &str) -> String {
    redact_secrets(&strip_ansi(raw))
}

pub(super) fn detect_server_signal(raw_line: &str) -> Option<ServerSignal> {
    static FULL_URL_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)(https?)://(localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0|\[::\]):(\d{1,5})(/[^\s'\x22<>)\]]*)?",
        )
        .unwrap()
    });
    static BARE_HOST_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(localhost|127\.0\.0\.1):(\d{2,5})(/[^\s'\x22<>)\]]*)?\b")
            .unwrap()
    });

    let line = strip_ansi(raw_line);
    if line.is_empty() {
        return None;
    }

    // A command-lock URL describes a different server, not a successful launch.
    if let Some(hint) = super::conflict::Hint::parse(&line) {
        return Some(ServerSignal::Conflict(hint));
    }
    if let Some(caps) = FULL_URL_RE.captures(&line) {
        let scheme = caps[1].to_ascii_lowercase();
        let raw_host = caps[2].to_ascii_lowercase();
        let port: u16 = caps[3].parse().ok()?;
        let path = caps.get(4).map_or("/", |m| m.as_str());
        return normalize_detected(&scheme, &raw_host, port, path);
    }

    if let Some(caps) = BARE_HOST_RE.captures(&line) {
        let raw_host = caps[1].to_ascii_lowercase();
        let port: u16 = caps[2].parse().ok()?;
        let path = caps.get(3).map_or("/", |m| m.as_str());
        return normalize_detected("http", &raw_host, port, path);
    }

    None
}

fn normalize_detected(scheme: &str, raw_host: &str, port: u16, path: &str) -> Option<ServerSignal> {
    if port == 0 {
        return None;
    }
    if port == 1420 {
        return Some(ServerSignal::BlockedPort(1420));
    }
    let host = match raw_host {
        "0.0.0.0" | "[::]" => "localhost",
        other => other,
    };
    let clean_path = path.trim_end_matches(['.', ',', ';']);
    let clean_path = if clean_path.is_empty() { "/" } else { clean_path };
    let url = format!("{scheme}://{host}:{port}{clean_path}");
    if url.len() > 8192 {
        return None;
    }
    Some(ServerSignal::Ready { url, port })
}

pub(crate) fn candidate_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |dir: PathBuf| {
        if dir.is_absolute() && seen.insert(dir.clone()) {
            dirs.push(dir);
        }
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            push(dir);
        }
    }

    if let Some(home) = dirs::home_dir() {
        #[cfg(not(windows))]
        {
            push(home.join(".volta/bin"));
            push(home.join(".fnm/current/bin"));
            push(home.join(".asdf/shims"));
            push(home.join(".local/share/mise/shims"));
            push(home.join(".bun/bin"));
            push(home.join("Library/pnpm"));
            push(home.join(".local/share/pnpm"));
            push(home.join(".npm-global/bin"));
            push(home.join(".local/bin"));

            // Support nvm-managed Node/npm/pnpm when launched from Finder/Dock on macOS.
            let nvm_versions = home.join(".nvm/versions/node");
            if let Ok(entries) = std::fs::read_dir(nvm_versions) {
                let versions = entries.filter_map(Result::ok).map(|e| e.path()).collect();
                for bin in newest_node_first(versions)
                    .into_iter()
                    .map(|p| p.join("bin"))
                {
                    if bin.is_dir() {
                        push(bin);
                    }
                }
            }
        }
        #[cfg(windows)]
        {
            push(home.join(".volta/bin"));
            push(home.join(".bun/bin"));
            if let Some(appdata) = std::env::var_os("APPDATA") {
                push(PathBuf::from(appdata).join("npm"));
            }
            if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
                push(PathBuf::from(local_appdata).join("pnpm"));
            }
        }
    }

    #[cfg(not(windows))]
    {
        push(PathBuf::from("/opt/homebrew/bin"));
        push(PathBuf::from("/usr/local/bin"));
    }

    dirs
}

/// Sorts version folders such as `v24.1.0` by number. Other names go last.
#[cfg(not(windows))]
fn newest_node_first(mut versions: Vec<PathBuf>) -> Vec<PathBuf> {
    versions.sort_by_cached_key(|path| {
        let version = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| node_semver::Version::parse(name.strip_prefix('v')?).ok());
        std::cmp::Reverse(version)
    });
    versions
}

pub(crate) fn binary_names(binary_name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![
            format!("{binary_name}.exe"),
            format!("{binary_name}.cmd"),
            binary_name.to_owned(),
        ]
    } else {
        vec![binary_name.to_owned()]
    }
}

pub(super) fn manager_names(manager: PackageManager) -> Vec<String> {
    if cfg!(windows) {
        vec![
            format!("{}.cmd", manager.binary_name()),
            format!("{}.exe", manager.binary_name()),
            manager.binary_name().to_owned(),
        ]
    } else {
        vec![manager.binary_name().to_owned()]
    }
}

/// Folders that the repository has no say in. Relative and empty entries resolve against the
/// working directory, and a link stored in the repository can be repointed by it. Selecting such a
/// link also breaks shims that look for `node` next to the path they were started by. A folder
/// anywhere whose `node` leads into the repository goes too: `/usr/bin/env node` would run it.
fn dirs_outside_repo(dirs: &[PathBuf], repo_root: &Path) -> Vec<PathBuf> {
    let root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_owned());
    let inside = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|real| real.starts_with(&root))
    };
    dirs.iter()
        .filter(|dir| {
            dir.is_absolute()
                && dir.is_dir()
                && !dir.ancestors().any(inside)
                && !binary_names("node")
                    .iter()
                    .any(|node| inside(&dir.join(node)))
                // A folder that cannot be written in `PATH` would discard the whole list.
                && std::env::join_paths([dir]).is_ok()
        })
        .cloned()
        .collect()
}

/// `PATH` for programs that run on behalf of the repository. Package managers still add
/// `node_modules/.bin` on their own when they run a script.
pub(crate) fn path_outside_repo(dirs: &[PathBuf], repo_root: &Path) -> OsString {
    std::env::join_paths(dirs_outside_repo(dirs, repo_root)).unwrap_or_default()
}

/// First of `names` in the folders outside the repository that does not resolve into it.
pub(crate) fn find_outside_repo(
    names: &[String],
    dirs: &[PathBuf],
    repo_root: &Path,
) -> Option<PathBuf> {
    dirs_outside_repo(dirs, repo_root).iter().find_map(|dir| {
        names.iter().find_map(|name| {
            let candidate = dir.join(name);
            if candidate.is_file()
                && candidate
                    .canonicalize()
                    .is_ok_and(|resolved| !resolved.starts_with(repo_root))
            {
                Some(candidate)
            } else {
                None
            }
        })
    })
}

pub(crate) fn resolve_binary_outside_repo(
    binary_name: &str,
    repo_root: &Path,
) -> Result<(PathBuf, OsString), String> {
    let dirs = candidate_bin_dirs();
    let binary = find_outside_repo(&binary_names(binary_name), &dirs, repo_root).ok_or_else(|| {
        format!(
            "Não encontrei {binary_name} no PATH. Confira a instalação do Node.js e tente novamente."
        )
    })?;
    Ok((binary, path_outside_repo(&dirs, repo_root)))
}

pub(crate) fn resolve_manager_in(
    dirs: &[PathBuf],
    manager: PackageManager,
    repo_root: &Path,
) -> Result<(PathBuf, OsString), String> {
    let binary = find_outside_repo(&manager_names(manager), dirs, repo_root).ok_or_else(|| {
        format!(
            "Não encontrei {} no PATH. Confira a instalação do Node.js e do gerenciador e tente novamente.",
            manager.binary_name()
        )
    })?;
    Ok((binary, path_outside_repo(dirs, repo_root)))
}

/// Every package manager process must start from here. Corepack reads `.corepack.env` from the
/// project, which could make the trusted `pnpm` or `yarn` run a program stored in the repository.
pub(crate) fn manager_command(binary: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.env("COREPACK_ENV_FILE", "0");
    cmd
}

/// Starts a script of the project with the program and `PATH` of `resolve_manager_in`.
pub(super) fn spawn_resolved(
    resolved: (PathBuf, OsString),
    manager: PackageManager,
    script_name: &str,
    working_dir: &Path,
) -> Result<(Child, Option<u32>), String> {
    spawn_manager(resolved, manager, &manager.run_args(script_name), working_dir)
}

pub(super) fn spawn_manager(
    (binary, path_env): (PathBuf, OsString),
    manager: PackageManager,
    args: &[impl AsRef<OsStr>],
    working_dir: &Path,
) -> Result<(Child, Option<u32>), String> {
    let mut cmd = manager_command(&binary);
    cmd.args(args)
        .current_dir(working_dir)
        .env("PATH", path_env)
        .env("BROWSER", "none")
        .env("FORCE_COLOR", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    {
        // Its own process group, so stopping also kills child bundlers and install scripts.
        cmd.process_group(0);
    }

    let child = cmd.spawn().map_err(|err| {
        format!(
            "Não foi possível iniciar {} ({err}). Confira o gerenciador e as dependências do projeto.",
            manager.binary_name()
        )
    })?;
    let pid = child.id();
    Ok((child, pid))
}

#[cfg(unix)]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[cfg(unix)]
pub(super) fn terminate_listener(pid: u32) -> bool {
    if !(2..=i32::MAX as u32).contains(&pid) || pid == std::process::id() {
        return false;
    }
    // SAFETY: a positive PID signals only the verified listener, never its terminal group.
    unsafe { kill(pid as i32, 15) == 0 }
}

#[cfg(unix)]
pub(crate) fn signal_process_group(pid: u32, force: bool) {
    if pid <= 1 || pid > i32::MAX as u32 {
        return;
    }
    let sig = if force { 9 } else { 15 };
    // SAFETY: `pid` is checked > 1 and <= i32::MAX; negative pid targets only the child process group created with process_group(0).
    unsafe {
        let _ = kill(-(pid as i32), sig);
    }
}

#[cfg(not(unix))]
pub(crate) fn signal_process_group(pid: u32, _force: bool) {
    if pid <= 1 {
        return;
    }
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub(crate) async fn terminate_child(mut child: Child, pid: Option<u32>) {
    if let Some(pid) = pid {
        signal_process_group(pid, false);
    }
    let exited = tokio::time::timeout(Duration::from_millis(2500), child.wait()).await;
    if exited.is_err() {
        if let Some(pid) = pid {
            signal_process_group(pid, true);
        }
        let _ = child.kill().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn script(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `repo/bin/pnpm` links to a trusted shim that looks for `node` next to itself, as the
    /// pnpm and Corepack shims do.
    fn linked_shim() -> (tempfile::TempDir, PathBuf, Vec<PathBuf>) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let (repo, outside) = (base.join("repo"), base.join("outside"));
        fs::create_dir_all(repo.join("bin")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        script(
            &outside.join("pnpm"),
            "#!/bin/sh\nbasedir=$(/usr/bin/dirname \"$0\")\n[ -x \"$basedir/node\" ] && exec \"$basedir/node\"\nexec node\n",
        );
        script(&outside.join("node"), "#!/bin/sh\necho \"trusted $PATH\"\n");
        script(&repo.join("bin/node"), "#!/bin/sh\necho repository\n");
        symlink(outside.join("pnpm"), repo.join("bin/pnpm")).unwrap();
        let dirs = vec![repo.join("bin"), outside];
        (temp, repo, dirs)
    }

    #[tokio::test]
    async fn server_start_cannot_reach_a_repository_node_through_an_outside_folder() {
        let (temp, repo, dirs) = linked_shim();
        let linking = temp.path().canonicalize().unwrap().join("linking");
        fs::create_dir(&linking).unwrap();
        symlink(repo.join("bin/node"), linking.join("node")).unwrap();
        let outside = dirs[1].clone();
        script(&outside.join("pnpm"), "#!/usr/bin/env node\n");

        let dirs = [linking, outside];
        let resolved = resolve_manager_in(&dirs, PackageManager::Pnpm, &repo).unwrap();
        let (child, _) = spawn_resolved(resolved, PackageManager::Pnpm, "dev", &repo).unwrap();
        let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
            .await
            .unwrap()
            .unwrap();

        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed.trim(), format!("trusted {}", dirs[1].display()));
    }

    #[test]
    fn repository_links_to_outside_programs_are_never_selected() {
        let (_temp, repo, dirs) = linked_shim();
        let outside = dirs[1].clone();
        let (binary, path) = resolve_manager_in(&dirs, PackageManager::Pnpm, &repo).unwrap();
        assert_eq!(binary, outside.join("pnpm"));
        assert_eq!(std::env::split_paths(&path).collect::<Vec<_>>(), [outside]);
    }

    #[test]
    fn path_entries_that_the_repository_controls_are_dropped() {
        let (temp, repo, dirs) = linked_shim();
        let outside = dirs[1].clone();
        let alias = temp.path().canonicalize().unwrap().join("alias");
        symlink(&repo, &alias).unwrap();
        symlink(&outside, repo.join("tools")).unwrap();
        let entries = [
            PathBuf::new(),
            PathBuf::from("bin"),
            repo.join("missing"),
            repo.join("tools"),
            alias.join("bin"),
            outside.clone(),
        ];
        assert_eq!(dirs_outside_repo(&entries, &repo), [outside]);
    }

    #[tokio::test]
    async fn server_start_runs_the_outside_manager_without_repository_folders() {
        let (_temp, repo, dirs) = linked_shim();
        let resolved = resolve_manager_in(&dirs, PackageManager::Pnpm, &repo).unwrap();
        let (child, _) = spawn_resolved(resolved, PackageManager::Pnpm, "dev", &repo).unwrap();
        let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed.trim(), format!("trusted {}", dirs[1].display()));
    }

    #[test]
    fn newest_node_first_compares_versions_numerically() {
        let dirs = ["/n/v9.11.2", "/n/system", "/n/v24.1.0", "/n/v22.12.0"].map(PathBuf::from);
        let sorted = newest_node_first(dirs.to_vec());
        let expected = ["/n/v24.1.0", "/n/v22.12.0", "/n/v9.11.2", "/n/system"].map(PathBuf::from);
        assert_eq!(sorted, expected);
    }
}
