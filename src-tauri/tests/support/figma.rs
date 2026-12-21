//! Both suites exercise the same parser, export and re-import paths.
use figforge_lib::figma::{
    image_recovery::{missing, read_fig_images},
    parser::{
        parse_fig_file_with_archive, parse_figma_clipboard, DocumentRole, FigNode,
        ParsedFigDocument, RawFigArchive,
    },
    roundtrip::{export_nodes_to_figma_clipboard, save_document_to_fig_file},
};
use std::{collections::HashSet, error::Error, path::Path};

pub type Check<T = ()> = Result<T, Box<dyn Error>>;

fn read(path: &Path) -> Check<(ParsedFigDocument, RawFigArchive)> {
    parse_fig_file_with_archive(path, DocumentRole::Screen)
        .map_err(|e| format!("Falha ao abrir {}. {e}", path.display()).into())
}

// Each parse allocates a document ID. Only normalize this runtime identity.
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

pub fn round_trip(input: &Path) -> Check<ParsedFigDocument> {
    let tmp = tempfile::tempdir()?;
    let output = tmp.path().join("reopened.fig");
    let (doc, archive) = read(input)?;
    if doc.pages.is_empty() {
        return Err("O arquivo .fig precisa conter uma página.".into());
    }
    let empty = HashSet::new();
    save_document_to_fig_file(&doc, &output, Some(&archive), &empty, &empty)?;
    let (mut reopened, _) = read(&output)?;
    normalize_doc(&mut reopened.pages, &reopened.id, &doc.id);
    assert_eq!(doc.node_count, reopened.node_count);
    assert_eq!(doc.components.len(), reopened.components.len());
    // Don't dump real images or the contents of private files on a mismatch.
    assert!(
        doc.images == reopened.images,
        "As imagens mudaram após salvar e reabrir."
    );
    assert!(
        serde_json::to_value(&doc.pages)? == serde_json::to_value(&reopened.pages)?,
        "As camadas mudaram após salvar e reabrir."
    );
    Ok(reopened)
}

pub fn recover_images(selection: &Path, source: &Path) -> Check<(usize, usize)> {
    let (mut doc, archive) = read(selection)?;
    let required = missing(&doc);
    if required.is_empty() {
        return Err("Escolha uma seleção .fig que contenha referências a imagens ausentes.".into());
    }
    let images = read_fig_images(source, &required)?;
    if images.len() != required.len() || !required.iter().all(|id| images.contains_key(id)) {
        return Err(format!("O arquivo de origem forneceu {} de {} imagens necessárias. Confira se a seleção veio desse arquivo.", images.len(), required.len()).into());
    }
    doc.images.extend(images);
    assert!(missing(&doc).is_empty());

    let tmp = tempfile::tempdir()?;
    let output = tmp.path().join("repaired.fig");
    let empty = HashSet::new();
    save_document_to_fig_file(&doc, &output, Some(&archive), &empty, &empty)?;
    let (saved, raw) = read(&output)?;
    let ids = saved
        .pages
        .iter()
        .flat_map(|p| &p.children)
        .map(|frame| frame.id.clone())
        .collect::<Vec<_>>();
    let clipboard = export_nodes_to_figma_clipboard(&saved, &ids, Some(&raw))?;
    let pasted = parse_figma_clipboard(&clipboard.html, None)?;
    for hash in &required {
        let expected = doc.images.get(hash);
        assert!(
            expected.is_some() && expected == saved.images.get(hash),
            "A imagem recuperada mudou ao salvar."
        );
        assert!(
            expected == pasted.images.get(hash),
            "A imagem recuperada mudou ao copiar e colar."
        );
    }
    assert!(missing(&pasted).is_empty());
    Ok((required.len(), ids.len()))
}

pub fn clipboard(path: &Path) -> Check<ParsedFigDocument> {
    let html = std::fs::read_to_string(path)
        .map_err(|e| format!("Falha ao ler o HTML de {}. {e}", path.display()))?;
    let doc = parse_figma_clipboard(&html, None)?;
    assert!(doc.pages.iter().any(|page| !page.children.is_empty()));
    Ok(doc)
}
