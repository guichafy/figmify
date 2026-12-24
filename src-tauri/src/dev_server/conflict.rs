//! Log messages are hints only. A retry must identify the same local listener twice.
use super::detect::{DevServerTarget, FrameworkKind};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hint {
    port: Option<u16>,
    vite_lock: bool,
    pid: Option<u32>,
}

impl Hint {
    pub(super) fn has_port(self) -> bool {
        self.port.is_some()
    }

    pub(super) fn parse(line: &str) -> Option<Self> {
        static LOCK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"Found another Vite dev process for this project at https?://(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0|\[::\]):(\d{1,5})(?:/\S*)? \(PID (\d+)\)"
            ).unwrap()
        });
        static BUSY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?i)\bport (\d{1,5}) is already in use\b|(?:EADDRINUSE|address already in use).*?:(\d{1,5})(?:\s|$)"
            ).unwrap()
        });
        if line.contains("Found another Vite dev process for this project") {
            let pair = LOCK
                .captures(line)
                .and_then(|c| Some((c[1].parse().ok()?, c[2].parse().ok()?)));
            return Some(Self {
                port: pair.map(|p| p.0),
                pid: pair.map(|p| p.1),
                vite_lock: true,
            });
        }
        let lower = line.to_ascii_lowercase();
        let port = BUSY
            .captures(line)
            .and_then(|c| c.get(1).or(c.get(2))?.as_str().parse().ok());
        (port.is_some() || lower.contains("eaddrinuse") || lower.contains("address already in use"))
            .then_some(Self {
                port,
                pid: None,
                vite_lock: false,
            })
    }

    pub(super) fn message(self, verified: bool) -> String {
        let mut text = match (self.vite_lock, self.port) {
            (true, Some(port)) => {
                format!("O Vite deste projeto já está em execução na porta {port}.")
            }
            (true, None) => "O Vite deste projeto já está em execução.".into(),
            (false, Some(port)) => format!("A porta {port} já está em uso."),
            (false, None) => "A porta configurada já está em uso.".into(),
        };
        if !verified {
            text.push_str(" Encerre o servidor no terminal de origem e tente novamente.");
        }
        text
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Conflict {
    pub id: String,
    pub port: u16,
    pub pid: u32,
    pub url: Option<String>,
    #[serde(skip)]
    host: &'static str,
    #[serde(skip)]
    pub revision: String,
    #[serde(skip)]
    started: String,
}

// Do not use addresses supplied by the script. Only contact the loopback socket
// identified by the OS and allow a local Vite base-path redirect.
async fn vite_url(ticket: &Conflict) -> Option<String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_millis(1500))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() == 1
                && attempt.url().origin() == attempt.previous()[0].origin()
                && attempt.url().username().is_empty()
                && attempt.url().password().is_none()
                && attempt.url().query().is_none()
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .ok()?;
    let url = format!("http://{}:{}/", ticket.host, ticket.port);
    let response = client
        .get(&url)
        .header("Accept", "text/x-vite-ping")
        .send()
        .await
        .ok()?;
    (response.status() == reqwest::StatusCode::NO_CONTENT).then_some(url)
}

pub(super) async fn find(target: &DevServerTarget, hint: Option<Hint>) -> Option<Conflict> {
    let hint = match hint {
        Some(hint) => hint,
        None if target.framework == FrameworkKind::Vite => Hint {
            port: Some(target.default_port?),
            vite_lock: false,
            pid: None,
        },
        None => return None,
    };
    let checked = target.clone();
    let mut ticket = tokio::task::spawn_blocking(move || inspect(hint, &checked))
        .await
        .ok()??;
    if target.framework == FrameworkKind::Vite {
        ticket.url = vite_url(&ticket).await;
    }
    Some(ticket)
}

pub(super) async fn still_listening(ticket: &Conflict, target: &DevServerTarget) -> bool {
    let ticket = ticket.clone();
    let target = target.clone();
    tokio::task::spawn_blocking(move || matches_listener(&ticket, &target))
        .await
        .unwrap_or(false)
}

pub(super) async fn connect(
    ticket: &Conflict,
    target: &DevServerTarget,
) -> Result<String, &'static str> {
    let url = ticket.url.as_ref().ok_or(STALE)?;
    if target.framework != FrameworkKind::Vite
        || !still_listening(ticket, target).await
        || vite_url(ticket).await.as_ref() != Some(url)
    {
        return Err(STALE);
    }
    Ok(url.clone())
}

pub(super) const STALE: &str =
    "O processo ou o projeto mudou. Tente iniciar novamente para verificar a porta.";

#[cfg(unix)]
mod local {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[cfg(target_os = "macos")]
    const LSOF: &str = "/usr/sbin/lsof";
    #[cfg(not(target_os = "macos"))]
    const LSOF: &str = "/usr/bin/lsof";

    extern "C" {
        fn geteuid() -> u32;
    }

    fn read(program: &str, args: &[&str]) -> Option<String> {
        let result = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .ok()?;
        if !result.status.success() {
            return None;
        }
        String::from_utf8(result.stdout).ok()
    }

    fn listener(port: u16, target: &DevServerTarget) -> Option<(u32, String, &'static str)> {
        if port < 1024 || matches!(port, 1420 | 9222) {
            return None;
        }
        let listing = read(
            LSOF,
            &[
                "-nP",
                "-a",
                &format!("-iTCP:{port}"),
                "-sTCP:LISTEN",
                "-Fpcun",
            ],
        )?;
        let mut pids = listing.lines().filter_map(|s| s.strip_prefix('p'));
        let pid: u32 = pids.next()?.parse().ok()?;
        // SAFETY: geteuid has no arguments or failure mode.
        let uid = unsafe { geteuid() };
        if pids.next().is_some()
            || !(2..=i32::MAX as u32).contains(&pid)
            || pid == std::process::id()
            || !listing.lines().any(|s| s == format!("u{uid}"))
            || !listing.lines().any(|s| s == "cnode")
        {
            return None;
        }
        let host = if listing
            .lines()
            .any(|s| s == format!("n127.0.0.1:{port}") || s == format!("n*:{port}"))
        {
            "127.0.0.1"
        } else if listing.lines().any(|s| s == format!("n[::1]:{port}")) {
            "[::1]"
        } else {
            return None;
        };
        let id = pid.to_string();
        let cwd = read(LSOF, &["-nP", "-a", "-p", &id, "-d", "cwd", "-Fn"])?;
        if cwd.lines().find_map(|line| line.strip_prefix('n'))? != target.working_dir.to_str()? {
            return None;
        }
        if target.framework == FrameworkKind::Vite {
            static VITE: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?:^|/)(?:vite/bin/vite\.js|\.bin/vite)(?:\s|$)").unwrap()
            });
            // Only test the CLI identity. Never retain or forward arguments.
            if !VITE.is_match(&read("/bin/ps", &["-ww", "-p", &id, "-o", "args="])?) {
                return None;
            }
        }
        let started = read("/bin/ps", &["-p", &id, "-o", "lstart="])?;
        (!started.trim().is_empty()).then_some((pid, started, host))
    }

    pub(in crate::dev_server) fn inspect(hint: Hint, target: &DevServerTarget) -> Option<Conflict> {
        let port = hint.port?;
        if hint.vite_lock {
            if target.framework != FrameworkKind::Vite || hint.pid.is_none() {
                return None;
            }
        } else if target.default_port != Some(port) {
            return None;
        }
        let (pid, started, host) = listener(port, target)?;
        if hint.pid.is_some_and(|expected| expected != pid) {
            return None;
        }
        Some(Conflict {
            id: uuid::Uuid::new_v4().to_string(),
            port,
            pid,
            started,
            host,
            url: None,
            revision: target.revision.clone(),
        })
    }

    pub(in crate::dev_server) fn matches_listener(
        ticket: &Conflict,
        target: &DevServerTarget,
    ) -> bool {
        ticket.revision == target.revision
            && listener(ticket.port, target).is_some_and(|(pid, started, host)| {
                pid == ticket.pid && started == ticket.started && host == ticket.host
            })
    }

    pub(in crate::dev_server) fn release(
        conflict: Conflict,
        target: &DevServerTarget,
    ) -> Result<(), &'static str> {
        if !matches_listener(&conflict, target) {
            return Err(STALE);
        }
        if !super::super::runner::terminate_listener(conflict.pid) {
            return Err("Não foi possível encerrar o processo. Encerre-o no terminal de origem.");
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            if std::net::TcpListener::bind(("127.0.0.1", conflict.port)).is_ok()
                && read(
                    LSOF,
                    &[
                        "-nP",
                        "-a",
                        &format!("-iTCP:{}", conflict.port),
                        "-sTCP:LISTEN",
                        "-t",
                    ],
                )
                .is_none()
            {
                return Ok(());
            }
        }
        Err("A porta continua ocupada. Confira o processo no terminal e tente novamente.")
    }
}

#[cfg(unix)]
pub(super) use local::{inspect, matches_listener, release};

#[cfg(not(unix))]
fn matches_listener(_: &Conflict, _: &DevServerTarget) -> bool {
    false
}

#[cfg(not(unix))]
pub(super) fn inspect(_: Hint, _: &DevServerTarget) -> Option<Conflict> {
    None
}

#[cfg(not(unix))]
pub(super) fn release(_: Conflict, _: &DevServerTarget) -> Result<(), &'static str> {
    Err(STALE)
}
