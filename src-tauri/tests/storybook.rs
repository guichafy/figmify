//! Live checks, run by Playwright on loopback or explicitly against an external repository.
use figforge_lib::storybook::{
    fetch_storybook_index, scan_repository_components, StorybookStoryEntry,
};
use figforge_lib::workspace::WorkspaceState;
use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    time::Duration,
};

type Check<T = ()> = Result<T, Box<dyn Error>>;

async fn matched_stories(repo: &Path, url: &str) -> Check<Vec<(String, StorybookStoryEntry)>> {
    let mut ws = WorkspaceState::empty();
    ws.repo_scanned_components = scan_repository_components(repo)?;
    if ws.repo_scanned_components.is_empty() {
        return Err("O repositório precisa exportar ao menos um componente React .tsx.".into());
    }
    ws.external_stories = fetch_storybook_index(url).await?;
    let catalog = ws.merged_storybook_catalog();
    let matches: Vec<_> = catalog
        .local_components
        .into_iter()
        .filter(|component| component.id.starts_with("repo-"))
        .filter_map(|component| {
            let id = component.storybook_id?;
            let story = catalog
                .external_stories
                .iter()
                .find(|s| s.id == id && s.entry_type == "story")?;
            Some((component.name, story.clone()))
        })
        .collect();
    if matches.is_empty() {
        return Err(
            "Nenhuma story publicada corresponde aos componentes .tsx do repositório.".into(),
        );
    }
    Ok(matches)
}

#[tokio::test]
#[ignore = "started by pnpm test:storybook"]
async fn fixture_storybook() -> Check {
    let url = env::var("VIBE_WEB_TEST_STORYBOOK")
        .map_err(|_| "Execute pnpm test:storybook para iniciar o servidor local.")?;
    let stories = matched_stories(Path::new("../tests/storybook"), &url).await?;
    let mut previews = std::collections::BTreeMap::new();
    for (name, id) in [
        ("Button", "acme-button--primary"),
        ("LaranjaKpiCard", "banco-laranja-laranjakpicard--default"),
    ] {
        let (_, story) = stories
            .iter()
            .find(|(component, _)| component == name)
            .ok_or_else(|| format!("Faltou a story de {name} no catálogo."))?;
        assert_eq!(story.id, id);
        assert_eq!(
            story.iframe_url,
            format!("{url}/iframe.html?id={id}&viewMode=story")
        );
        previews.insert(name, &story.iframe_url);
    }
    println!("VIBE_WEB_PREVIEWS={}", serde_json::to_string(&previews)?);
    Ok(())
}

#[tokio::test]
#[ignore = "VIBE_WEB_STORYBOOK and VIBE_WEB_REPO"]
async fn published_story_matches_local_component() -> Check {
    let url = env::var("VIBE_WEB_STORYBOOK")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Defina VIBE_WEB_STORYBOOK com a URL de um Storybook em execução.")?;
    let repo = env::var_os("VIBE_WEB_REPO")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .ok_or(
            "Defina VIBE_WEB_REPO com o caminho da pasta do projeto React que gerou o Storybook.",
        )?;
    let matches = matched_stories(&repo, &url).await?;
    let (_, story) = &matches[0];
    let html = reqwest::Client::new()
        .get(&story.iframe_url)
        .timeout(Duration::from_secs(10))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    if !html.contains("storybook-root") {
        return Err("A página da story não contém a raiz do Storybook.".into());
    }
    Ok(())
}
