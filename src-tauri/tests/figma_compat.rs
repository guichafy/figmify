//! Explicit checks against the user's local Figma exports. Never fall back to samples.
#[path = "support/figma.rs"]
mod figma;
use std::{env, path::PathBuf};

fn file(variable: &str, expected: &str) -> figma::Check<PathBuf> {
    let path = env::var_os(variable)
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!("Defina {variable} com o caminho absoluto de {expected}. Consulte o README.")
        })?;
    if !path.is_file() {
        return Err(format!(
            "{variable} precisa apontar para um arquivo acessível. Esperado {expected}."
        )
        .into());
    }
    Ok(path)
}

#[test]
#[ignore = "VIBE_WEB_FIG"]
fn external_fig_round_trip() -> figma::Check {
    let input = file("VIBE_WEB_FIG", "uma cópia local .fig do Figma")?;
    figma::round_trip(&input)?;
    Ok(())
}

#[test]
#[ignore = "VIBE_WEB_SELECTION_FIG and VIBE_WEB_SOURCE_FIG"]
fn local_fig_image_recovery() -> figma::Check {
    let selection = file(
        "VIBE_WEB_SELECTION_FIG",
        "uma seleção .fig com imagens ausentes",
    )?;
    let source = file(
        "VIBE_WEB_SOURCE_FIG",
        "um arquivo .fig original com as imagens da seleção",
    )?;
    figma::recover_images(&selection, &source)?;
    Ok(())
}

#[test]
#[ignore = "VIBE_WEB_CLIPBOARD"]
fn external_clipboard() -> figma::Check {
    let path = file("VIBE_WEB_CLIPBOARD", "um arquivo HTML copiado do Figma")?;
    figma::clipboard(&path)?;
    Ok(())
}
