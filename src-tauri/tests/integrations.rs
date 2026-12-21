//! Optional checks with real inputs. Read-only outside a fresh temp directory.
use figforge_lib::figma::parser::{
    parse_fig_file_with_archive, parse_figma_clipboard, DocumentRole, FigNode,
};
use figforge_lib::figma::roundtrip::save_document_to_fig_file;
use figforge_lib::storybook::{fetch_storybook_index, scan_repository_components};
use figforge_lib::workspace::WorkspaceState;
use std::{collections::HashSet, env, path::PathBuf};

#[test]
#[ignore = "set CAMADIGO_FIG to an external .fig file"]
fn external_fig_round_trip() {
    let input = PathBuf::from(env::var_os("CAMADIGO_FIG").expect("CAMADIGO_FIG"));
    let tmp = tempfile::tempdir().unwrap();
    let output = tmp.path().join("reopened.fig");
    let (doc, archive) = parse_fig_file_with_archive(&input, DocumentRole::Screen).unwrap();
    assert!(!doc.pages.is_empty());
    let changes = HashSet::new();
    save_document_to_fig_file(&doc, &output, Some(&archive), &changes, &changes).unwrap();
    let (mut reopened, _) = parse_fig_file_with_archive(&output, DocumentRole::Screen).unwrap();
    // Each parse allocates a new workspace ID. The node IDs and all visual
    // properties should be identical after saving an unedited file.
    fn normalize_doc(nodes: &mut [FigNode], current: &str, original: &str) {
        for node in nodes {
            assert_eq!(node.doc_id, current);
            node.doc_id = original.to_owned();
            if let Some(instance) = &mut node.instance_ref {
                if instance.source_doc_id.as_deref() == Some(current) {
                    instance.source_doc_id = Some(original.to_owned());
                }
            }
            normalize_doc(&mut node.children, current, original);
        }
    }
    normalize_doc(&mut reopened.pages, &reopened.id, &doc.id);
    assert_eq!(doc.node_count, reopened.node_count);
    assert_eq!(doc.components.len(), reopened.components.len());
    assert_eq!(doc.images.len(), reopened.images.len());
    assert_eq!(
        serde_json::to_value(&doc.pages).unwrap(),
        serde_json::to_value(&reopened.pages).unwrap()
    );
}

#[test]
#[ignore = "set CAMADIGO_SELECTION_FIG and CAMADIGO_SOURCE_FIG to a hash-only selection and its local source"]
fn local_fig_image_recovery() {
    use figforge_lib::figma::image_recovery::{missing, read_fig_images};
    use figforge_lib::figma::roundtrip::export_nodes_to_figma_clipboard;

    let selection = PathBuf::from(env::var_os("CAMADIGO_SELECTION_FIG").unwrap());
    let source = PathBuf::from(env::var_os("CAMADIGO_SOURCE_FIG").unwrap());
    let (mut doc, archive) = parse_fig_file_with_archive(&selection, DocumentRole::Screen).unwrap();
    let required = missing(&doc);
    assert!(!required.is_empty());
    let images = read_fig_images(&source, &required).unwrap();
    assert_eq!(images.keys().cloned().collect::<HashSet<_>>(), required);
    doc.images.extend(images);
    assert!(missing(&doc).is_empty());

    let tmp = tempfile::tempdir().unwrap();
    let output = tmp.path().join("repaired.fig");
    let empty = HashSet::new();
    save_document_to_fig_file(&doc, &output, Some(&archive), &empty, &empty).unwrap();
    let (saved, raw) = parse_fig_file_with_archive(&output, DocumentRole::Screen).unwrap();
    let ids = saved
        .pages
        .iter()
        .flat_map(|p| &p.children)
        .map(|frame| frame.id.clone())
        .collect::<Vec<_>>();
    let clipboard = export_nodes_to_figma_clipboard(&saved, &ids, Some(&raw)).unwrap();
    let pasted = parse_figma_clipboard(&clipboard.html, None).unwrap();
    for hash in &required {
        assert_eq!(doc.images[hash], saved.images[hash]);
        assert_eq!(doc.images[hash], pasted.images[hash]);
    }
    assert!(missing(&pasted).is_empty());
    eprintln!(
        "{} images restored across {} frames",
        required.len(),
        ids.len()
    );
}

#[test]
#[ignore = "set CAMADIGO_CLIPBOARD to HTML copied from Figma"]
fn external_clipboard() {
    let path = env::var_os("CAMADIGO_CLIPBOARD").expect("CAMADIGO_CLIPBOARD");
    let html = std::fs::read_to_string(path).unwrap();
    let doc = parse_figma_clipboard(&html, None).unwrap();
    assert!(doc.pages.iter().any(|page| !page.children.is_empty()));
}

#[tokio::test]
#[ignore = "set CAMADIGO_STORYBOOK and CAMADIGO_REPO to a running Storybook and its source"]
async fn published_story_matches_local_component() {
    let url = env::var("CAMADIGO_STORYBOOK").expect("CAMADIGO_STORYBOOK");
    let repo = PathBuf::from(env::var_os("CAMADIGO_REPO").expect("CAMADIGO_REPO"));
    let mut ws = WorkspaceState::initialize_with_sample();
    ws.repo_scanned_components = scan_repository_components(&repo).unwrap();
    ws.external_stories = fetch_storybook_index(&url).await.unwrap();
    let catalog = ws.merged_storybook_catalog();
    let story = catalog
        .local_components
        .iter()
        .filter(|component| component.id.starts_with("repo-"))
        .filter_map(|component| component.storybook_id.as_deref())
        .find_map(|id| catalog.external_stories.iter().find(|s| s.id == id))
        .expect("No published story matched a local component");
    let response = reqwest::Client::new()
        .get(&story.iframe_url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert!(response.text().await.unwrap().contains("storybook-root"));
}
