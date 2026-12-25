//! Only the native plan chooses an executable, flags and a compatible plugin.
//! Do not pass a script, a version range from the project, or UI input to a shell.
use super::{file, read, scoped_entry};
use crate::dev_server::runner::{candidate_bin_dirs, manager_command, resolve_manager_in};
use crate::dev_server::PackageManager;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::time::timeout;

const MANUAL: &str = "Instale @vitejs/plugin-react com o gerenciador do projeto e verifique novamente para configurar o Vite.";
const MANAGERS: &str = "Há indicações de gerenciadores diferentes no projeto. Confira o package.json e os arquivos de dependências.";

#[derive(Debug)]
pub(super) struct Install {
    manager: PackageManager,
    args: Vec<&'static str>,
    pub lock_file: &'static str,
}

pub(super) fn plan(
    root: &Path,
    pkg: &Value,
    vite: &str,
    hash: &mut Sha256,
) -> Result<Install, String> {
    let spec = vite.trim_start_matches(['~', '^']);
    let mut parts = spec.split('.');
    let major = parts.next();
    let minor = parts.next();
    let plugin = match (major, minor) {
        (Some("4"), Some(m)) if m.parse::<u32>().is_ok_and(|n| n >= 2) => {
            "@vitejs/plugin-react@4.7.0"
        }
        (Some("5" | "6" | "7"), _) => "@vitejs/plugin-react@4.7.0",
        (Some("8"), _) => "@vitejs/plugin-react@6.0.1",
        _ => return Err(MANUAL.into()),
    };
    if !spec
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == 'x')
        || pkg.get("workspaces").is_some()
        || scoped_entry(root, "node_modules").is_err()
    {
        return Err(MANUAL.into());
    }

    let mut manager = pkg.get("packageManager").map(|value| {
        value
            .as_str()
            .unwrap_or_default()
            .split('@')
            .next()
            .unwrap_or_default()
    });
    for (name, expected) in [
        ("package-lock.json", "npm"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("npm-shrinkwrap.json", "shrinkwrap"),
    ] {
        if let Some(path) = file(root, name)? {
            if manager.replace(expected).is_some_and(|m| m != expected) {
                return Err(MANAGERS.into());
            }
            let meta = path.metadata().map_err(|_| MANUAL)?;
            hash.update(name);
            hash.update(meta.len().to_le_bytes());
            hash.update(format!("{:?}", meta.modified().ok()));
        }
    }
    if let Some(path) = file(root, "pnpm-workspace.yaml")? {
        let text = read(&path)?;
        if text.contains("packages:") || manager.is_some_and(|m| m != "pnpm") {
            return Err(MANUAL.into());
        }
        hash.update(text);
        manager = Some("pnpm");
    }
    let (manager, lock_file, mut args) = match manager.unwrap_or("npm") {
        "npm" => (
            PackageManager::Npm,
            "package-lock.json",
            vec!["install", "--workspaces=false", "--no-audit", "--no-fund"],
        ),
        "pnpm" => (
            PackageManager::Pnpm,
            "pnpm-lock.yaml",
            vec!["add", "--ignore-workspace", "--ignore-pnpmfile"],
        ),
        _ => return Err(MANUAL.into()),
    };
    args.extend(["--save-dev", "--save-exact", "--ignore-scripts", plugin]);
    Ok(Install {
        manager,
        args,
        lock_file,
    })
}

impl Install {
    pub fn command(&self) -> String {
        format!("{} {}", self.manager.binary_name(), self.args.join(" "))
    }

    pub async fn run(&self, root: &Path) -> Result<(), String> {
        self.run_from(&candidate_bin_dirs(), root).await
    }

    pub(super) async fn run_from(&self, dirs: &[PathBuf], root: &Path) -> Result<(), String> {
        let name = self.manager.binary_name();
        let (binary, path) = resolve_manager_in(dirs, self.manager, root)?;
        let mut cmd = manager_command(&binary);
        cmd.args(&self.args)
            .current_dir(root)
            .env("PATH", path)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = timeout(Duration::from_secs(120), cmd.status()).await
            .map_err(|_| "A instalação excedeu dois minutos. Confira as dependências antes de tentar novamente.")?
            .map_err(|_| format!("Não foi possível iniciar {name}. Confira o PATH."))?;
        if !status.success() {
            return Err(format!("O {name} não concluiu a instalação. Confira a rede, o Node.js e as dependências do projeto. A configuração do Vite foi preservada."));
        }
        Ok(())
    }
}
