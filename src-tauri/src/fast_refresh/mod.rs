//! A read-only plan for the selected repository. The webview can approve a
//! revision, never supply a path, command or JavaScript to write.
mod config;
mod install;

use crate::acp::files::{scoped_entry, write_scoped_file};
use crate::ManagedAppState;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use config::Config;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::State;

const REACT: &str = "@vitejs/plugin-react";
const SWC: &str = "@vitejs/plugin-react-swc";
const CHANGED: &str = "O projeto mudou. Confira a configuração novamente.";
const MANUAL: &str =
    "O projeto usa uma configuração personalizada do Vite. Revise o Fast Refresh manualmente.";
const CONFIG_FILES: &[&str] = &[
    "vite.config.js",
    "vite.config.mjs",
    "vite.config.ts",
    "vite.config.mts",
    "vite.config.cjs",
    "vite.config.cts",
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    config_file: &'static str,
    create_config: bool,
    plugin: &'static str,
    revision: String,
    command: Option<String>,
    lock_file: Option<&'static str>,
    #[serde(skip)]
    source: String,
    #[serde(skip)]
    install: Option<install::Install>,
}

fn file(root: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let path = scoped_entry(root, name).map_err(|_| {
        format!("Confira {name}. Links e arquivos especiais impedem a configuração automática.")
    })?;
    if path.parent() != Some(root) {
        return Err(CHANGED.into());
    }
    if !path.try_exists().map_err(|_| CHANGED)? {
        return Ok(None);
    }
    if !path.is_file() {
        return Err(format!("Esperava um arquivo em {name}."));
    }
    Ok(Some(path))
}

fn read(path: &Path) -> Result<String, String> {
    const LIMIT: u64 = 512 * 1024;
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_string(&mut text))
        .map_err(|_| "Não foi possível ler a configuração do projeto em UTF-8.")?;
    if text.len() as u64 > LIMIT {
        return Err("Configuração acima de 512 KiB. Revise o Fast Refresh manualmente.".into());
    }
    Ok(text)
}

fn dependency<'a>(pkg: &'a Value, name: &str) -> Option<&'a str> {
    ["dependencies", "devDependencies"]
        .iter()
        .find_map(|group| pkg[group][name].as_str())
}

// Vite can also be installed just for tests or Storybook. If a dev script
// names another server, don't assume it serves this repository via Vite.
fn uses_root_vite(pkg: &Value) -> Result<bool, String> {
    let mut has_server = false;
    let mut vite = false;
    for key in ["dev", "start", "serve", "develop"] {
        let Some(script) = pkg["scripts"][key].as_str() else {
            continue;
        };
        has_server = true;
        let mut words = script.split_whitespace();
        if !words.any(|word| word == "vite" || word.ends_with("/vite")) {
            continue;
        }
        let mut args = words.peekable();
        match args.peek() {
            Some(&"dev" | &"serve") => {
                args.next();
            }
            Some(&"preview" | &"build") => continue,
            _ => (),
        }
        if args.peek().is_some_and(|word| !word.starts_with('-'))
            || args.any(|word| {
                matches!(word, "-c" | "--config")
                    || word.starts_with("--config=")
                    || word.starts_with("-c=")
            })
        {
            return Err(MANUAL.into());
        }
        vite = true;
    }
    Ok(!has_server || vite)
}

pub(crate) fn inspect(root: &Path) -> Result<Option<Plan>, String> {
    let Some(path) = file(root, "package.json")? else {
        return Ok(None);
    };
    let manifest = read(&path)?;
    let pkg: Value =
        serde_json::from_str(&manifest).map_err(|_| "Não foi possível analisar o package.json.")?;
    let (Some(_), Some(vite)) = (dependency(&pkg, "react"), dependency(&pkg, "vite")) else {
        return Ok(None);
    };
    if !uses_root_vite(&pkg)? {
        return Ok(None);
    }
    let mut existing = None;
    for &name in CONFIG_FILES {
        if let Some(path) = file(root, name)? {
            if existing.is_some() || name.ends_with(".cjs") || name.ends_with(".cts") {
                return Err(MANUAL.into());
            }
            existing = Some((name, read(&path)?));
        }
    }
    let create_config = existing.is_none();
    // ESM works with both types of package.json, including Vite's ESM-only releases.
    let (config_file, original) = existing.unwrap_or(("vite.config.mjs", String::new()));
    let preferred = if dependency(&pkg, SWC).is_some() && dependency(&pkg, REACT).is_none() {
        SWC
    } else {
        REACT
    };
    let (plugin, source) = if create_config {
        let source = format!(
            r#"import {{ defineConfig }} from "vite";
import react from "{preferred}";

export default defineConfig({{
  plugins: [react()],
}});
"#
        );
        (preferred, source)
    } else {
        match config::analyze(&original, preferred)? {
            Config::Active(name) if dependency(&pkg, name).is_some() => return Ok(None),
            Config::Active(name) => {
                return Err(format!(
                    "O Vite já usa {name}. Confira a dependência no projeto."
                ));
            }
            Config::Change { plugin, source } => (plugin, source),
        }
    };
    let mut hash = Sha256::new();
    hash.update(root.as_os_str().as_encoded_bytes());
    for input in [&manifest[..], config_file, &original, &source] {
        hash.update((input.len() as u64).to_le_bytes());
        hash.update(input.as_bytes());
    }
    let install = if dependency(&pkg, plugin).is_some() {
        None
    } else if plugin == SWC || preferred == SWC {
        return Err(
            "Confira a dependência do plugin React importado na configuração do Vite.".into(),
        );
    } else {
        Some(install::plan(root, &pkg, vite, &mut hash)?)
    };
    let command = install.as_ref().map(install::Install::command);
    if let Some(cmd) = &command {
        hash.update(cmd);
    }
    Ok(Some(Plan {
        config_file,
        create_config,
        plugin,
        revision: URL_SAFE_NO_PAD.encode(hash.finalize()),
        command,
        lock_file: install.as_ref().map(|i| i.lock_file),
        source,
        install,
    }))
}

async fn configure(root: &Path, revision: &str) -> Result<(), String> {
    let plan = inspect(root)?
        .filter(|p| p.revision == revision)
        .ok_or(CHANGED)?;
    if let Some(install) = &plan.install {
        install.run(root).await?;
        // A package manager can take a while. Refuse to touch an intervening
        // edit or a newly created config, even if installation succeeded.
        let current = inspect(root)?.ok_or(CHANGED)?;
        if current.install.is_some()
            || current.config_file != plan.config_file
            || current.create_config != plan.create_config
            || current.source != plan.source
        {
            return Err("A instalação terminou, mas o projeto mudou ou o plugin não foi registrado. Confira os arquivos antes de continuar.".into());
        }
    }
    write_scoped_file(root, plan.config_file, &plan.source).map_err(|_| {
        format!(
            "Não foi possível gravar {}. Confira as permissões e as dependências do projeto.",
            plan.config_file
        )
    })?;
    Ok(())
}

fn selected(state: &ManagedAppState) -> Result<PathBuf, String> {
    state
        .workspace
        .lock()
        .target_repo_path
        .clone()
        .ok_or_else(|| "Selecione a pasta do projeto.".into())
}

#[tauri::command]
pub(crate) async fn inspect_fast_refresh(
    state: State<'_, ManagedAppState>,
) -> Result<Option<Plan>, String> {
    let root = selected(&state)?;
    let repo = root.clone();
    let result = tokio::task::spawn_blocking(move || inspect(&repo))
        .await
        .map_err(|_| "Não foi possível verificar o Fast Refresh.")?;
    if selected(&state)? != root {
        return Err(CHANGED.into());
    }
    result
}

#[tauri::command]
pub(crate) async fn configure_fast_refresh(
    revision: String,
    state: State<'_, ManagedAppState>,
) -> Result<(), String> {
    let _turn = state
        .reserve_turn()
        .map_err(|_| "Aguarde a execução atual para configurar o Fast Refresh.")?;
    let _node_modules = state
        .node_modules
        .try_lock()
        .map_err(|_| "Aguarde a instalação das dependências para configurar o Fast Refresh.")?;
    configure(&selected(&state)?, &revision).await
}

#[cfg(test)]
mod tests;
