//! Resolve missing Figma assets from local .fig archives only.
//! Never persist image bytes outside the document or reuse a previous paste.
use super::{
    compat::{bytes_to_hex, sha1_bytes},
    parser::{detect_image_mime, ParsedFigDocument, RawFigArchive},
};
use crate::error::{AppError, AppResult};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::Path,
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn matches_hash(hash: &str, bytes: &[u8]) -> bool {
    bytes.len() as u64 <= MAX_BYTES
        && matches!(
            detect_image_mime(bytes),
            "image/png" | "image/gif" | "image/webp" | "image/jpeg"
        )
        && bytes_to_hex(&sha1_bytes(bytes)) == hash
}

pub(crate) fn references(doc: &ParsedFigDocument) -> HashSet<String> {
    let mut refs = HashSet::new();
    let mut nodes: Vec<_> = doc.pages.iter().chain(&doc.internal_sets).collect();
    while let Some(node) = nodes.pop() {
        nodes.extend(&node.children);
        for hash in node
            .fills
            .iter()
            .chain(&node.strokes)
            .filter_map(|p| p.image_hash.as_ref())
        {
            if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                refs.insert(hash.clone());
            }
        }
    }
    refs
}

/// Unique image IDs still needed by visible layers or native component variants.
pub fn missing(doc: &ParsedFigDocument) -> HashSet<String> {
    let mut hashes = references(doc);
    hashes.retain(|hash| !doc.images.contains_key(hash));
    hashes
}

fn image_uri(bytes: &[u8]) -> String {
    let mime = detect_image_mime(bytes);
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

/// Read only requested assets from a local Figma archive. Never extract
/// archive paths to disk or trust the archive's filenames as image IDs.
pub fn read_fig_images(
    path: &Path,
    hashes: &HashSet<String>,
) -> AppResult<HashMap<String, String>> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("fig"))
    {
        return Err(AppError::InvalidInput("Escolha um arquivo .fig.".into()));
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    if zip.index_for_name("canvas.fig").is_none() {
        return Err(AppError::InvalidInput(
            "Escolha uma cópia local do Figma com canvas.fig.".into(),
        ));
    }
    let mut images = HashMap::new();
    for hash in hashes {
        let Some(index) = zip.index_for_name(&format!("images/{hash}")) else {
            continue;
        };
        let file = zip.by_index(index)?;
        if file.size() > MAX_BYTES {
            continue;
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if matches_hash(hash, &bytes) {
            images.insert(hash.clone(), image_uri(&bytes));
        }
    }
    Ok(images)
}

/// An explicitly selected source is exclusive. Resolve before adding anything
/// to the workspace so another open document cannot silently fill in gaps.
pub(crate) fn recover_from_source(
    doc: &mut ParsedFigDocument,
    archive: &mut RawFigArchive,
    path: &Path,
) -> AppResult<usize> {
    let required = missing(doc);
    if !required.is_empty() {
        let images = read_fig_images(path, &required)?;
        if images.len() != required.len() {
            return Err(AppError::InvalidInput(format!(
                "O .fig escolhido contém {} de {} imagens necessárias. Selecione outra cópia local do projeto.",
                images.len(), required.len()
            )));
        }
        doc.images.extend(images);
    }
    archive.file_only = true;
    Ok(required.len())
}

/// An open file is a source path, not a source of in-memory edits. Read the
/// archive again on each paste, even if another document has the same hash.
pub(crate) fn recover_from_files(doc: &mut ParsedFigDocument, paths: &[String]) -> usize {
    let mut pending = missing(doc);
    let total = pending.len();
    for path in paths {
        if pending.is_empty() {
            break;
        }
        if let Ok(images) = read_fig_images(Path::new(path), &pending) {
            for (id, uri) in images {
                pending.remove(&id);
                doc.images.insert(id, uri);
            }
        }
    }
    total - pending.len()
}

/// The newly opened archive can also complete a selection pasted before it.
/// Only freshly read .fig data can supply missing images, never edit history.
pub(crate) fn supply_from_opened_fig(doc: &mut ParsedFigDocument, source: &ParsedFigDocument) {
    for id in missing(doc) {
        let Some((_, data)) = source
            .images
            .get(&id)
            .and_then(|s| s.split_once(";base64,"))
        else {
            continue;
        };
        if data.len() as u64 > MAX_BYTES * 4 / 3 + 4 {
            continue;
        }
        if let Ok(bytes) = STANDARD.decode(data) {
            if matches_hash(&id, &bytes) {
                doc.images.insert(id, image_uri(&bytes));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::{
        parser::*, roundtrip::export_nodes_to_figma_clipboard, showcase::generate_showcase_app_fig,
    };
    use base64::{engine::general_purpose::STANDARD, Engine};

    #[test]
    fn automatic_recovery_requires_an_existing_fig_and_never_uses_sibling_pngs() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("source.fig");
        fs::write(&path, generate_showcase_app_fig().unwrap()).unwrap();
        let (mut app, raw) = parse_fig_file_with_archive(&path, DocumentRole::Screen).unwrap();
        let expected = std::mem::take(&mut app.images);
        let html = export_nodes_to_figma_clipboard(&app, &["20:100".into()], Some(&raw))
            .unwrap()
            .html;
        let (mut pasted, _) = parse_figma_clipboard_with_archive(&html, None).unwrap();
        let bytes = STANDARD
            .decode(expected.values().next().unwrap().split_once(',').unwrap().1)
            .unwrap();
        fs::write(tmp.path().join("Avatar.png"), &bytes).unwrap();
        let files = [path.display().to_string()];
        assert_eq!(recover_from_files(&mut pasted, &files), 1);
        assert_eq!(pasted.images, expected);
        fs::remove_file(path).unwrap();
        pasted.images.clear();
        assert_eq!(recover_from_files(&mut pasted, &files), 0);
        assert!(pasted.images.is_empty());
    }

    #[test]
    fn explicit_source_rejects_other_files_and_retains_embedded_bytes_on_copy() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.fig");
        fs::write(&path, generate_showcase_app_fig().unwrap()).unwrap();
        let (mut app, raw) = parse_fig_file_with_archive(&path, DocumentRole::Screen).unwrap();
        let expected = app.images.clone();
        app.images.clear();
        let ids = ["20:100".to_string()];
        let html = export_nodes_to_figma_clipboard(&app, &ids, Some(&raw))
            .unwrap()
            .html;
        let (mut pasted, mut archive) = parse_figma_clipboard_with_archive(&html, None).unwrap();
        let wrong = temp.path().join("other.fig");
        let empty = HashSet::new();
        crate::figma::roundtrip::save_document_to_fig_file(
            &pasted,
            &wrong,
            Some(&archive),
            &empty,
            &empty,
        )
        .unwrap();
        assert_eq!(missing(&pasted).len(), 1);
        recover_from_source(&mut pasted, &mut archive, &wrong).unwrap_err();
        assert!(!archive.file_only);
        assert!(pasted.images.is_empty());
        assert_eq!(
            recover_from_source(&mut pasted, &mut archive, &path).unwrap(),
            1
        );
        assert!(archive.file_only);
        assert_eq!(pasted.images, expected);
        fs::remove_file(path).unwrap();
        let data = export_nodes_to_figma_clipboard(&pasted, &ids, Some(&archive)).unwrap();
        assert_eq!(
            parse_figma_clipboard(&data.html, None).unwrap().images,
            expected
        );
    }

    #[test]
    fn repair_from_selected_fig_survives_save_and_another_paste() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("original.fig");
        fs::write(&source, generate_showcase_app_fig().unwrap()).unwrap();
        let (mut app, raw) = parse_fig_file_with_archive(&source, DocumentRole::Screen).unwrap();
        let expected = std::mem::take(&mut app.images);
        let ids = ["20:100".to_string()];
        let clip = export_nodes_to_figma_clipboard(&app, &ids, Some(&raw)).unwrap();
        let (mut doc, archive) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        assert!(doc.images.is_empty());
        assert_eq!(missing(&doc).len(), 1);
        let images = read_fig_images(&source, &missing(&doc)).unwrap();
        doc.images.extend(images);
        assert_eq!(doc.images, expected);
        assert!(missing(&doc).is_empty());

        let saved = tmp.path().join("repaired.fig");
        let empty = HashSet::new();
        crate::figma::roundtrip::save_document_to_fig_file(
            &doc,
            &saved,
            Some(&archive),
            &empty,
            &empty,
        )
        .unwrap();
        fs::remove_file(source).unwrap();
        let (reopened, raw) = parse_fig_file_with_archive(&saved, DocumentRole::Screen).unwrap();
        assert_eq!(reopened.images, expected);
        let clip = export_nodes_to_figma_clipboard(&reopened, &ids, Some(&raw)).unwrap();
        assert_eq!(
            parse_figma_clipboard(&clip.html, None).unwrap().images,
            expected
        );
    }

    #[test]
    fn mismatched_image_entry_is_never_used_as_an_original() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("wrong.fig");
        let hash = "a".repeat(40);
        let mut zip = zip::ZipWriter::new(fs::File::create(&source).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("canvas.fig", opts).unwrap();
        zip.start_file(format!("images/{hash}"), opts).unwrap();
        zip.write_all(&crate::figma::compat::encode_png_rgba(1, 1, &[1, 2, 3, 255]).unwrap())
            .unwrap();
        zip.finish().unwrap();
        assert!(read_fig_images(&source, &HashSet::from([hash]))
            .unwrap()
            .is_empty());
    }
}
