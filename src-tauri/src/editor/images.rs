use super::{EditorHistoryStore, Paint, ParsedFigDocument};
use crate::error::{AppError, AppResult};
use crate::figma::compat::{bytes_to_hex, sha1_bytes};
use crate::figma::parser::detect_image_mime;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::HashMap;

pub fn import_images(
    doc: &mut ParsedFigDocument,
    history: &mut EditorHistoryStore,
    node_id: Option<&str>,
    files: Vec<Vec<u8>>,
) -> AppResult<usize> {
    if files.is_empty() || (node_id.is_some() && files.len() != 1) {
        return Err(AppError::InvalidInput(
            "Escolha uma imagem para esta camada.".into(),
        ));
    }
    let mut assets = HashMap::new();
    for data in files {
        let mime = detect_image_mime(&data);
        if !matches!(
            mime,
            "image/png" | "image/jpeg" | "image/webp" | "image/gif"
        ) {
            return Err(AppError::InvalidInput(
                "Use uma imagem PNG, JPEG, WebP ou GIF.".into(),
            ));
        }
        let hash = bytes_to_hex(&sha1_bytes(&data));
        assets
            .entry(hash)
            .or_insert_with(|| format!("data:{mime};base64,{}", STANDARD.encode(data)));
    }

    if let Some(id) = node_id {
        let before = doc.pages.clone();
        let node = super::ops::find_node_mut(doc, id)
            .ok_or_else(|| AppError::NotFound("Camada não encontrada".into()))?;
        if node.locked {
            return Err(AppError::InvalidInput(
                "Desbloqueie a camada para trocar a imagem.".into(),
            ));
        }
        let old = node.fills.first();
        let paint = Paint {
            paint_type: "IMAGE".into(),
            visible: true,
            opacity: old.map_or(1.0, |p| p.opacity),
            color: None,
            image_hash: assets.keys().next().cloned(),
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: old
                .filter(|p| p.paint_type == "IMAGE")
                .and_then(|p| p.gradient_transform),
            image_scale_mode: Some(
                old.and_then(|p| p.image_scale_mode.clone())
                    .unwrap_or_else(|| "FILL".into()),
            ),
        };
        let end = node.fills.len().min(1);
        node.fills.splice(..end, [paint]);
        node.bound_variables.remove("fill");
        // History holds the paint references. Retain both assets for undo and redo.
        history.get_or_create(&doc.id).record(
            "Alterar imagem".into(),
            "user".into(),
            None,
            before,
            doc.pages.clone(),
            &[id.into()],
            &[],
        );
    } else {
        // Figma Desktop may copy hashes without dataBlob. Match the original
        // bytes, never a filename or selection order. Linking changes no paint.
        let missing = crate::figma::image_recovery::missing(doc);
        assets.retain(|hash, _| missing.contains(hash));
    }
    let count = assets.len();
    doc.images.extend(assets);
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{redo_document, undo_document};
    use crate::figma::compat::encode_png_rgba;
    use crate::figma::parser::DocumentRole;
    use crate::figma::parser::{
        find_node, parse_fig_bytes_with_archive, parse_figma_clipboard,
        resolve_cross_file_references,
    };
    use crate::figma::roundtrip::export_nodes_to_figma_clipboard;
    use std::collections::HashSet;

    fn paste_avatar() -> ParsedFigDocument {
        let bytes = crate::figma::showcase::generate_showcase_app_fig().unwrap();
        let (doc, raw) =
            parse_fig_bytes_with_archive(&bytes, None, "App".into(), DocumentRole::Screen).unwrap();
        let data = export_nodes_to_figma_clipboard(&doc, &["20:100".into()], Some(&raw)).unwrap();
        parse_figma_clipboard(&data.html, None).unwrap()
    }

    #[test]
    fn manual_image_edits_never_supply_images_to_another_paste() {
        let mut doc = paste_avatar();
        let assets = std::mem::take(&mut doc.images);
        let mut later = doc.clone();
        later.id = "second".into();
        let mut history = EditorHistoryStore::default();
        let png = STANDARD
            .decode(assets.values().next().unwrap().split_once(',').unwrap().1)
            .unwrap();
        let unrelated = encode_png_rgba(1, 1, &[1, 2, 3, 255]).unwrap();
        let count = import_images(
            &mut doc,
            &mut history,
            None,
            vec![unrelated, png.clone(), png],
        )
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(doc.images, assets);
        let mut docs = [doc, later];
        resolve_cross_file_references(&mut docs);
        assert!(docs[1].images.is_empty());
    }

    #[test]
    fn replace_fill_preserves_opacity_and_fit_and_can_undo_and_recopy() {
        let mut doc = paste_avatar();
        let paint = &mut super::super::ops::find_node_mut(&mut doc, "20:112")
            .unwrap()
            .fills[0];
        paint.opacity = 0.5;
        paint.image_scale_mode = Some("FIT".into());
        let old = paint.image_hash.clone();
        let mut history = EditorHistoryStore::default();
        let png = encode_png_rgba(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        let expected = format!("data:image/png;base64,{}", STANDARD.encode(&png));
        import_images(&mut doc, &mut history, Some("20:112"), vec![png]).unwrap();
        assert_ne!(find_node(&doc, "20:112").unwrap().fills[0].image_hash, old);
        undo_document(&mut doc, &mut history).unwrap();
        assert_eq!(find_node(&doc, "20:112").unwrap().fills[0].image_hash, old);
        redo_document(&mut doc, &mut history).unwrap();
        let clip = export_nodes_to_figma_clipboard(&doc, &["20:100".into()], None).unwrap();
        let back = parse_figma_clipboard(&clip.html, None).unwrap();
        let p = &find_node(&back, "20:112").unwrap().fills[0];
        assert_eq!(p.opacity, 0.5);
        assert_eq!(p.image_scale_mode.as_deref(), Some("FIT"));
        assert_eq!(back.images.len(), 1);
        assert_eq!(back.images[p.image_hash.as_ref().unwrap()], expected);
    }

    #[test]
    fn saving_an_edited_clipboard_does_not_embed_the_undo_image() {
        let mut doc = paste_avatar();
        let mut history = EditorHistoryStore::default();
        let png = encode_png_rgba(1, 1, &[3, 8, 5, 255]).unwrap();
        import_images(&mut doc, &mut history, Some("20:112"), vec![png]).unwrap();
        let bytes = crate::figma::roundtrip::serialize_document_to_fig_bytes_with_thumbnail(
            &doc,
            None,
            &HashSet::new(),
            &HashSet::new(),
            None,
        )
        .unwrap();
        let (saved, _) =
            parse_fig_bytes_with_archive(&bytes, None, "Copy".into(), DocumentRole::Screen)
                .unwrap();
        assert_eq!(saved.images.len(), 1);
        assert!(saved.images.contains_key(
            find_node(&saved, "20:112").unwrap().fills[0]
                .image_hash
                .as_ref()
                .unwrap()
        ));
    }

    #[test]
    fn invalid_image_does_not_change_the_layer_or_history() {
        let mut doc = paste_avatar();
        let mut history = EditorHistoryStore::default();
        let before = doc.images.clone();
        assert!(import_images(
            &mut doc,
            &mut history,
            Some("20:112"),
            vec![b"invalid".to_vec()]
        )
        .is_err());
        assert_eq!(doc.images, before);
        assert!(!history.get_or_create(&doc.id).status().can_undo);
    }
}
