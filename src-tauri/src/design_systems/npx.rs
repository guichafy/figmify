//! Runs a program from npm in a version fixed by Figmify, away from what the repository configures.

use super::shadcn_cli::refuse;
use crate::dev_server::runner::{
    binary_names, find_outside_repo, manager_command, path_outside_repo, sanitize_log_line,
    terminate_child,
};
use crate::error::{AppError, AppResult};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_OUTPUT_BYTES: u64 = 8 * 1024 * 1024;

pub(super) struct Run<'a> {
    /// Subject of the error messages.
    pub label: &'static str,
    pub package: &'static str,
    pub args: Vec<OsString>,
    pub root: &'a Path,
    pub folder: &'a Path,
    /// Refuses every question, instead of leaving the program without an answer.
    pub answer_no: bool,
    pub limit: Duration,
}

/// `npx` obeys the `.npmrc` and the `node_modules` of the folder where it starts, or of the closest
/// parent that has a `package.json`, and the repository must not choose which program runs.
pub(super) fn neutral_folder() -> AppResult<tempfile::TempDir> {
    let folder = tempfile::tempdir()?;
    std::fs::write(folder.path().join("package.json"), "{}")?;
    Ok(folder)
}

/// The reason that the CLI printed, without the addresses of private registries.
fn reason(output: &str) -> String {
    static ADDRESS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"https?://\S+").unwrap());
    let lines: Vec<String> = output
        .lines()
        .map(|line| sanitize_log_line(line).trim().to_owned())
        .filter(|line| !line.is_empty() && !line.starts_with("npm notice"))
        .collect();
    let start = lines.iter().position(|line| line == "Message:").map_or(0, |index| index + 1);
    let end = lines[start..]
        .iter()
        .position(|line| line == "Suggestion:" || line.starts_with("You can also try"))
        .map_or(lines.len(), |length| start + length);
    let message = &lines[start..end];
    // Only an explained failure is worth its first lines. Otherwise the last ones say more.
    let message = if start > 0 { &message[..message.len().min(3)] } else { &message[message.len().saturating_sub(3)..] };
    ADDRESS.replace_all(&message.join(" "), "[endereço]").into_owned()
}

/// Returns what the program printed. `run.root` only keeps the programs of the repository out.
pub(super) async fn run(dirs: &[PathBuf], run: Run<'_>) -> AppResult<String> {
    let npx = find_outside_repo(&binary_names("npx"), dirs, run.root).ok_or_else(|| {
        AppError::InvalidInput("Não encontrei o npx. Instale o Node.js e tente novamente.".into())
    })?;
    let mut cmd = manager_command(&npx);
    cmd.args(["--yes", run.package])
        .args(&run.args)
        .current_dir(run.folder)
        .env("PATH", path_outside_repo(dirs, run.root))
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("DISABLE_TELEMETRY", "1")
        .stdin(if run.answer_no { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .spawn()
        .map_err(|_| AppError::InvalidInput("Não foi possível iniciar o npx.".into()))?;
    let pid = child.id();
    // Each question discards what was already typed, so the answer has to keep coming.
    let typing = child.stdin.take().map(|mut stdin| {
        tokio::spawn(async move {
            let no = "n\n".repeat(4096);
            while stdin.write_all(no.as_bytes()).await.is_ok() {}
        })
    });
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let stdout = child.stdout.take().map(|pipe| pipe.take(MAX_OUTPUT_BYTES));
    let stderr = child.stderr.take().map(|pipe| pipe.take(MAX_OUTPUT_BYTES));
    let finished = tokio::time::timeout(run.limit, async {
        let read_out = async {
            if let Some(mut pipe) = stdout {
                let _ = pipe.read_to_end(&mut out).await;
            }
        };
        let read_err = async {
            if let Some(mut pipe) = stderr {
                let _ = pipe.read_to_end(&mut err).await;
            }
        };
        tokio::join!(child.wait(), read_out, read_err).0
    })
    .await;
    if let Some(typing) = typing {
        typing.abort();
    }
    let Ok(status) = finished else {
        terminate_child(child, pid).await;
        return refuse(format!(
            "{} demorou demais e foi encerrada. Confira a rede e as mudanças no projeto antes de tentar novamente.",
            run.label
        ));
    };
    let out = String::from_utf8_lossy(&out).into_owned();
    if !status?.success() {
        let reason = reason(&format!("{}\n{out}", String::from_utf8_lossy(&err)));
        return refuse(format!("{} não concluiu: {reason}", run.label));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::reason;

    #[test]
    fn a_failure_keeps_the_reason_and_hides_private_addresses() {
        let output = "npm notice new version\n\nSomething went wrong.\n\nMessage:\nThe item at https://private.example/r/x.json was not found.\n\nSuggestion:\nCheck the name.";
        assert_eq!(reason(output), "The item at [endereço] was not found.");
        assert_eq!(reason("one\ntwo\nthree\nfour"), "two three four");
        assert_eq!(reason("Message:"), "");
    }
}
