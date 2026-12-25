//! Reports whether Node.js, the package manager and Chrome are available. It runs before the
//! person confirms a project, so it must never execute anything stored in the repository.

use super::detect::{self, read_limited, safe_file, PackageManager};
use super::install::InstallStore;
use super::runner::{self, manager_command, signal_process_group};
use crate::error::{AppError, AppResult};
use node_semver::Version;
use serde::Serialize;
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;

/// Minimum of the projects that Figmify creates, whatever their `engines` says today.
const CREATED_NODE: &str = "22.12.0";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_PROBE_OUTPUT: u64 = 256;
const MAX_REQUIRED_CHARS: usize = 100;

const NODE_HELP: &str = "https://nodejs.org/pt-br/download";
const CHROME_HELP: &str = "https://www.google.com/chrome/";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolStatus {
    pub name: &'static str,
    pub ok: bool,
    pub version: Option<String>,
    pub required: Option<String>,
    pub help_url: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnvironmentReport {
    pub node: ToolStatus,
    pub manager: ToolStatus,
    pub chrome: ToolStatus,
}

/// What was found on disk, before running anything.
struct Tools {
    node: Option<PathBuf>,
    manager: PackageManager,
    manager_binary: Option<PathBuf>,
    /// `PATH` of the version checks, without the repository's folders.
    path: OsString,
    chrome: bool,
}

fn manager_help(manager: PackageManager) -> &'static str {
    match manager {
        PackageManager::Npm => NODE_HELP,
        PackageManager::Pnpm => "https://pnpm.io/installation",
        PackageManager::Yarn => "https://yarnpkg.com/getting-started/install",
        PackageManager::Bun => "https://bun.sh/docs/installation",
    }
}

/// `root` must be canonical.
fn locate(root: &Path, manager: PackageManager, dirs: &[PathBuf], chrome: bool) -> Tools {
    Tools {
        node: runner::find_outside_repo(&runner::binary_names("node"), dirs, root),
        manager,
        manager_binary: runner::find_outside_repo(&runner::manager_names(manager), dirs, root),
        // npm and Corepack shims start with `/usr/bin/env node`, which searches `PATH` again.
        path: runner::path_outside_repo(dirs, root),
        chrome,
    }
}

/// Runs `binary --version` away from the repository, so that its `.nvmrc`, `.npmrc` or
/// `packageManager` cannot choose what runs. `None` when the answer is not a version.
async fn probe_version(binary: &Path, path: &OsStr, limit: Duration) -> Option<String> {
    let mut command = manager_command(binary);
    command
        .arg("--version")
        .current_dir(std::env::temp_dir())
        .env("PATH", path)
        // A Corepack shim would otherwise download a package manager just to answer.
        .env("COREPACK_ENABLE_NETWORK", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);

    let mut child = command.spawn().ok()?;
    let pid = child.id();
    let stdout = child.stdout.take()?;
    // A grandchild can keep the pipe open, so reading shares the deadline with waiting.
    let answer = tokio::time::timeout(limit, async {
        let mut output = Vec::new();
        stdout
            .take(MAX_PROBE_OUTPUT)
            .read_to_end(&mut output)
            .await
            .ok()?;
        child.wait().await.ok()?.success().then_some(output)
    })
    .await;
    // Every way of not getting an answer also ends whatever the program left running.
    let Ok(Some(output)) = answer else {
        if let Some(pid) = pid {
            signal_process_group(pid, true);
        }
        let _ = child.kill().await;
        return None;
    };
    let output = String::from_utf8_lossy(&output);
    let text = output.trim();
    Version::parse(text.strip_prefix('v').unwrap_or(text))
        .ok()
        .map(|version| version.to_string())
}

async fn report(
    tools: Tools,
    created: bool,
    engines: Option<String>,
    limit: Duration,
) -> EnvironmentReport {
    let probe = |binary: Option<PathBuf>| {
        let path = tools.path.clone();
        async move {
            match binary {
                Some(binary) => (true, probe_version(&binary, &path, limit).await),
                None => (false, None),
            }
        }
    };
    let ((node_found, node_version), (manager_found, manager_version)) = tokio::join!(
        probe(tools.node.clone()),
        probe(tools.manager_binary.clone())
    );

    // An unknown version does not block: nothing proves that it is old.
    let old_node = created
        && node_version
            .as_deref()
            .and_then(|version| Version::parse(version).ok())
            .zip(Version::parse(CREATED_NODE).ok())
            .is_some_and(|(version, minimum)| version < minimum);

    EnvironmentReport {
        node: ToolStatus {
            name: "Node.js",
            ok: node_found && !old_node,
            version: node_version,
            required: if created {
                Some(CREATED_NODE.into())
            } else {
                engines
            },
            help_url: NODE_HELP,
        },
        manager: ToolStatus {
            name: tools.manager.binary_name(),
            ok: manager_found,
            version: manager_version,
            required: None,
            help_url: manager_help(tools.manager),
        },
        chrome: ToolStatus {
            name: "Google Chrome",
            ok: tools.chrome,
            version: None,
            required: None,
            help_url: CHROME_HELP,
        },
    }
}

/// Text of `engines.node` from the script's package, or else from the root. Only shown.
fn required_engine(root: &Path, cwd_relative: &str) -> Option<String> {
    let read = |relative: &str| {
        let path = safe_file(root, relative).ok()??;
        let manifest: Value = serde_json::from_str(&read_limited(&path).ok()?).ok()?;
        let text: String = manifest["engines"]["node"]
            .as_str()?
            .trim()
            .chars()
            .filter(|character| !character.is_control())
            .take(MAX_REQUIRED_CHARS)
            .collect();
        (!text.is_empty()).then_some(text)
    };
    (!cwd_relative.is_empty())
        .then(|| read(&format!("{cwd_relative}/package.json")))
        .flatten()
        .or_else(|| read("package.json"))
}

/// Everything that is read from disk. `installs` tells whether Figmify created the project.
fn inspect_in(
    repo: &Path,
    target_id: &str,
    installs: Option<&InstallStore>,
    dirs: &[PathBuf],
    chrome: bool,
) -> AppResult<(Tools, bool, Option<String>)> {
    let root = repo.canonicalize().map_err(|_| {
        AppError::InvalidInput("Não foi possível acessar a pasta do repositório.".into())
    })?;
    let plan = detect::inspect_with_stores(&root, None, installs)
        .map_err(AppError::InvalidInput)?
        .ok_or_else(|| {
            AppError::InvalidInput(
                "Nenhum servidor de desenvolvimento identificado neste repositório.".into(),
            )
        })?;
    let target = plan
        .targets
        .iter()
        .find(|t| t.id == target_id)
        .ok_or_else(|| {
            AppError::InvalidInput("O script selecionado mudou. Atualize e tente novamente.".into())
        })?;
    let tools = locate(&root, target.package_manager, dirs, chrome);
    let engines = required_engine(&root, &target.cwd_relative);
    Ok((tools, target.install.created, engines))
}

/// Checks what the script `target_id` of the repository needs.
pub(super) async fn inspect(repo: PathBuf, target_id: String) -> AppResult<EnvironmentReport> {
    let (tools, created, engines) = tokio::task::spawn_blocking(move || {
        inspect_in(
            &repo,
            &target_id,
            InstallStore::local().ok().as_ref(),
            &runner::candidate_bin_dirs(),
            crate::browser::chrome_executable().is_ok(),
        )
    })
    .await
    .map_err(|_| AppError::InvalidInput("Falha ao verificar o ambiente.".into()))??;
    Ok(report(tools, created, engines, PROBE_TIMEOUT).await)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::path::Path;

    const LIMIT: Duration = Duration::from_secs(20);

    struct Fixture {
        temp: tempfile::TempDir,
        repo: PathBuf,
        bin: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let base = temp.path().canonicalize().unwrap();
            let repo = base.join("repo");
            let bin = base.join("bin");
            fs::create_dir_all(repo.join("bin")).unwrap();
            fs::create_dir_all(&bin).unwrap();
            Self { temp, repo, bin }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.temp.path().canonicalize().unwrap().join(name)
        }

        async fn report(
            &self,
            dirs: &[PathBuf],
            created: bool,
            engines: Option<&str>,
        ) -> EnvironmentReport {
            let tools = locate(&self.repo, PackageManager::Npm, dirs, true);
            report(tools, created, engines.map(str::to_owned), LIMIT).await
        }
    }

    fn script(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn prints(path: &Path, output: &str) {
        script(path, &format!("#!/bin/sh\necho '{output}'\n"));
    }

    fn alive(pid: &str) -> bool {
        std::process::Command::new("/bin/kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    /// Probes a program that never answers and then expects the two processes it recorded to be
    /// gone. A freshly written script can take seconds to start on a loaded machine, so the
    /// deadline grows until it got that far.
    async fn assert_timeout_leaves_nothing(node: &Path, path: &OsStr, pids: &Path) {
        for seconds in [2, 8, 30] {
            assert_eq!(
                probe_version(node, path, Duration::from_secs(seconds)).await,
                None
            );
            let recorded = fs::read_to_string(pids).unwrap_or_default();
            if recorded.split_whitespace().count() == 2 {
                return assert_all_gone(pids).await;
            }
        }
        panic!("the program never started");
    }

    async fn assert_all_gone(pids: &Path) {
        let pids = fs::read_to_string(pids).unwrap();
        for pid in pids.split_whitespace() {
            // An orphaned grandchild is reaped by the system a moment after the signal.
            for _ in 0..100 {
                if !alive(pid) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(!alive(pid), "process {pid} survived");
        }
    }

    #[tokio::test]
    async fn old_node_blocks_created_projects_only() {
        let fixture = Fixture::new();
        prints(&fixture.bin.join("node"), "v20.19.0");
        prints(&fixture.bin.join("npm"), "10.9.0");
        let dirs = [fixture.bin.clone()];

        let created = fixture.report(&dirs, true, Some("not a range")).await;
        assert!(!created.node.ok);
        assert_eq!(created.node.version.as_deref(), Some("20.19.0"));
        assert_eq!(created.node.required.as_deref(), Some("22.12.0"));
        assert!(created.manager.ok);
        assert_eq!(created.manager.version.as_deref(), Some("10.9.0"));
        assert_eq!(created.manager.required, None);

        let external = fixture.report(&dirs, false, Some(">=22")).await;
        assert!(external.node.ok);
        assert_eq!(external.node.required.as_deref(), Some(">=22"));
    }

    #[tokio::test]
    async fn minimum_node_satisfies_created_projects() {
        let fixture = Fixture::new();
        prints(&fixture.bin.join("node"), "v22.12.0");
        let report = fixture.report(&[fixture.bin.clone()], true, None).await;
        assert!(report.node.ok);
        // Nothing provides npm here.
        assert!(!report.manager.ok);
        assert_eq!(report.manager.version, None);
    }

    #[tokio::test]
    async fn node_inside_the_repository_is_never_used() {
        let fixture = Fixture::new();
        let marker = fixture.file("ran");
        let inside = fixture.repo.join("bin");
        script(
            &inside.join("node"),
            &format!("#!/bin/sh\n: > '{}'\necho v99.0.0\n", marker.display()),
        );

        let missing = fixture.report(&[inside.clone()], false, None).await;
        assert!(!missing.node.ok);
        assert_eq!(missing.node.version, None);

        symlink(inside.join("node"), fixture.bin.join("node")).unwrap();
        let linked = fixture.report(&[fixture.bin.clone()], false, None).await;
        assert!(!linked.node.ok);
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn manager_shebang_cannot_reach_a_repository_node() {
        let fixture = Fixture::new();
        let marker = fixture.file("ran");
        let inside = fixture.repo.join("bin");
        script(
            &inside.join("node"),
            &format!("#!/bin/sh\n: > '{}'\necho 1.0.0\n", marker.display()),
        );
        prints(&fixture.bin.join("node"), "v24.1.0");
        script(&fixture.bin.join("npm"), "#!/usr/bin/env node\n");

        let report = fixture
            .report(&[inside, fixture.bin.clone()], false, None)
            .await;
        assert_eq!(report.node.version.as_deref(), Some("24.1.0"));
        assert_eq!(report.manager.version.as_deref(), Some("24.1.0"));
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn linked_repository_node_in_an_outside_folder_is_not_on_the_path() {
        let fixture = Fixture::new();
        let marker = fixture.file("ran");
        let inside = fixture.repo.join("bin/node");
        script(
            &inside,
            &format!("#!/bin/sh\n: > '{}'\necho 1.0.0\n", marker.display()),
        );
        let linking = fixture.file("linking");
        fs::create_dir(&linking).unwrap();
        symlink(inside, linking.join("node")).unwrap();
        prints(&fixture.bin.join("node"), "v24.1.0");
        script(&fixture.bin.join("npm"), "#!/usr/bin/env node\n");

        let report = fixture
            .report(&[linking, fixture.bin.clone()], false, None)
            .await;

        assert!(!marker.exists());
        assert_eq!(report.manager.version.as_deref(), Some("24.1.0"));
    }

    #[tokio::test]
    async fn unexpected_version_output_is_unknown_without_failing() {
        let fixture = Fixture::new();
        prints(&fixture.bin.join("node"), "node, but not a version");
        script(&fixture.bin.join("npm"), "#!/bin/sh\necho 10.9.0\nexit 1\n");

        let report = fixture.report(&[fixture.bin.clone()], true, None).await;
        assert!(report.node.ok && report.manager.ok);
        assert_eq!(report.node.version, None);
        assert_eq!(report.manager.version, None);
    }

    #[tokio::test]
    async fn version_probe_runs_outside_the_repository_without_corepack_downloads() {
        let fixture = Fixture::new();
        let seen = fixture.file("seen");
        script(
            &fixture.bin.join("node"),
            &format!(
                "#!/bin/sh\n{{ /bin/pwd -P; echo \"$COREPACK_ENABLE_NETWORK $COREPACK_ENV_FILE\"; }} > '{}'\necho v24.1.0\n",
                seen.display()
            ),
        );
        fixture.report(&[fixture.bin.clone()], false, None).await;

        let seen = fs::read_to_string(seen).unwrap();
        let mut lines = seen.lines();
        let cwd = PathBuf::from(lines.next().unwrap());
        assert_eq!(cwd, std::env::temp_dir().canonicalize().unwrap());
        assert!(!cwd.starts_with(&fixture.repo));
        assert_eq!(lines.next(), Some("0 0"));
    }

    #[tokio::test]
    async fn hanging_probe_is_killed_with_its_children() {
        let fixture = Fixture::new();
        let pids = fixture.file("pids");
        script(
            &fixture.bin.join("node"),
            &format!(
                "#!/bin/sh\n/bin/sleep 30 &\necho \"$$ $!\" > '{}'\nwait\n",
                pids.display()
            ),
        );
        let path = std::env::join_paths([&fixture.bin]).unwrap();

        assert_timeout_leaves_nothing(&fixture.bin.join("node"), &path, &pids).await;
    }

    #[tokio::test]
    async fn output_that_is_not_utf8_at_the_cap_still_kills_the_group() {
        let fixture = Fixture::new();
        let pids = fixture.file("pids");
        script(
            &fixture.bin.join("node"),
            &format!(
                "#!/bin/sh\n/bin/sleep 30 &\necho \"$$ $!\" > '{}'\nprintf 'a{}'\nwait\n",
                pids.display(),
                "é".repeat(200)
            ),
        );
        let path = std::env::join_paths([&fixture.bin]).unwrap();

        assert_timeout_leaves_nothing(&fixture.bin.join("node"), &path, &pids).await;
    }

    #[tokio::test]
    async fn very_chatty_executable_is_cut_off() {
        let fixture = Fixture::new();
        script(
            &fixture.bin.join("node"),
            "#!/bin/sh\nexec /usr/bin/yes 1.0.0\n",
        );
        let path = std::env::join_paths([&fixture.bin]).unwrap();
        let node = fixture.bin.join("node");
        let probe = probe_version(&node, &path, LIMIT);
        let version = tokio::time::timeout(Duration::from_secs(10), probe)
            .await
            .unwrap();
        assert_eq!(version, None);
    }

    #[test]
    fn inspection_reads_the_created_mark_and_the_chrome_flag() {
        let fixture = Fixture::new();
        fs::write(
            fixture.repo.join("package.json"),
            r#"{"scripts":{"dev":"vite"}}"#,
        )
        .unwrap();
        let ledger = fixture.file("install.json");
        let inspect = |target: &str, chrome: bool| {
            let installs = InstallStore::at(ledger.clone());
            inspect_in(&fixture.repo, target, Some(&installs), &[], chrome)
        };

        let missing = inspect("root:gone", true).err().unwrap();
        assert!(missing.to_string().contains("O script selecionado mudou"));

        let (tools, created, _) = inspect("root:dev", false).unwrap();
        assert!(!created && !tools.chrome);

        InstallStore::at(ledger.clone())
            .approve_created(&fixture.repo, "revision")
            .unwrap();
        let (tools, created, _) = inspect("root:dev", true).unwrap();
        assert!(created && tools.chrome);
    }

    #[test]
    fn required_engine_prefers_the_script_package_and_is_bounded() {
        let fixture = Fixture::new();
        let put = |relative: &str, text: String| {
            let path = fixture.repo.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        assert_eq!(required_engine(&fixture.repo, ""), None);
        put("package.json", r#"{"engines":{"node":">=18"}}"#.into());
        put("apps/web/package.json", "{}".into());
        assert_eq!(
            required_engine(&fixture.repo, "apps/web").as_deref(),
            Some(">=18")
        );
        put(
            "apps/web/package.json",
            r#"{"engines":{"node":" ^24\n"}}"#.into(),
        );
        assert_eq!(
            required_engine(&fixture.repo, "apps/web").as_deref(),
            Some("^24")
        );
        put(
            "package.json",
            format!(r#"{{"engines":{{"node":"{}"}}}}"#, "é".repeat(500)),
        );
        assert_eq!(
            required_engine(&fixture.repo, "").unwrap().chars().count(),
            100
        );
        put("package.json", r#"{"engines":{"node":22}}"#.into());
        assert_eq!(required_engine(&fixture.repo, ""), None);
    }

    #[tokio::test]
    async fn report_serializes_like_the_typescript_contract() {
        let fixture = Fixture::new();
        let tools = locate(&fixture.repo, PackageManager::Pnpm, &[], false);
        let report = serde_json::to_value(report(tools, false, None, LIMIT).await).unwrap();
        assert_eq!(
            report,
            serde_json::json!({
                "node": { "name": "Node.js", "ok": false, "version": null, "required": null,
                    "helpUrl": "https://nodejs.org/pt-br/download" },
                "manager": { "name": "pnpm", "ok": false, "version": null, "required": null,
                    "helpUrl": "https://pnpm.io/installation" },
                "chrome": { "name": "Google Chrome", "ok": false, "version": null, "required": null,
                    "helpUrl": "https://www.google.com/chrome/" },
            })
        );
    }

    #[test]
    fn each_manager_has_a_fixed_help_page() {
        assert_eq!(manager_help(PackageManager::Npm), NODE_HELP);
        assert_eq!(
            manager_help(PackageManager::Yarn),
            "https://yarnpkg.com/getting-started/install"
        );
        assert_eq!(
            manager_help(PackageManager::Bun),
            "https://bun.sh/docs/installation"
        );
    }
}
