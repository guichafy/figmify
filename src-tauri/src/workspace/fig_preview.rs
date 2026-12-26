//! What a `.fig` shows about itself before anything is imported. A `.fig` is a ZIP, so the list of
//! entries and the thumbnail are read without touching the layers, which can be hundreds of megabytes.
use super::project::invalid;
use crate::error::AppResult;
use crate::figma::parser::detect_image_mime;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Figma writes thumbnails of 400 px. Anything much larger is not one.
const MAX_THUMBNAIL: u64 = 4 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FigPreview {
    bytes: u64,
    images: usize,
    thumbnail: Option<String>,
}

pub(crate) fn read(path: &Path) -> AppResult<FigPreview> {
    let not_a_copy = || invalid("Escolha uma cópia local do Figma com extensão .fig.");
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("fig")) || !path.is_file() {
        return Err(not_a_copy());
    }
    let unreadable = |err: std::io::Error| invalid(format!("Não foi possível ler o arquivo .fig escolhido. {err}"));
    let mut file = File::open(path).map_err(unreadable)?;
    let bytes = file.metadata().map_err(unreadable)?.len();
    let mut start = [0; 8];
    file.read_exact(&mut start).map_err(|_| not_a_copy())?;
    // Older copies have only the layers, without the ZIP around them.
    if start == *b"fig-kiwi" {
        return Ok(FigPreview { bytes, images: 0, thumbnail: None });
    }
    let mut zip = zip::ZipArchive::new(file).map_err(|_| not_a_copy())?;
    if zip.index_for_name("canvas.fig").is_none() {
        return Err(not_a_copy());
    }
    let images = zip.file_names().filter(|name| name.starts_with("images/") && !name.ends_with('/')).count();
    let thumbnail = zip.by_name("thumbnail.png").ok().and_then(|entry| {
        let mut content = Vec::new();
        entry.take(MAX_THUMBNAIL + 1).read_to_end(&mut content).ok()?;
        let mime = detect_image_mime(&content);
        let shown = content.len() as u64 <= MAX_THUMBNAIL && matches!(mime, "image/png" | "image/jpeg" | "image/webp");
        shown.then(|| format!("data:{mime};base64,{}", STANDARD.encode(&content)))
    });
    Ok(FigPreview { bytes, images, thumbnail })
}

#[tauri::command]
pub(crate) async fn preview_fig_file(path: PathBuf) -> AppResult<FigPreview> {
    tokio::task::spawn_blocking(move || read(&path)).await.map_err(|error| invalid(error.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn fig(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join(name);
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn shows_the_thumbnail_and_the_size_without_reading_the_layers() {
        let dir = tempfile::tempdir().unwrap();
        let png = b"\x89PNG\r\n\x1a\nthumb";
        // The layers are not valid, so a preview that read them would fail.
        let path = fig(dir.path(), "Loja.fig", &[
            ("canvas.fig", b"broken"), ("thumbnail.png", png), ("images/abc", b"1"), ("images/def", b"2"),
        ]);
        let preview = read(&path).unwrap();
        assert_eq!(preview.bytes, std::fs::metadata(&path).unwrap().len());
        assert_eq!(preview.images, 2);
        assert_eq!(preview.thumbnail, Some(format!("data:image/png;base64,{}", STANDARD.encode(png))));
    }

    #[test]
    fn a_thumbnail_that_is_not_a_picture_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let svg = fig(dir.path(), "a.fig", &[("canvas.fig", b""), ("thumbnail.png", b"<svg onload='x'/>")]);
        assert!(read(&svg).unwrap().thumbnail.is_none());
        let huge = vec![0x89, b'P', b'N', b'G'].into_iter().chain(vec![0; MAX_THUMBNAIL as usize]).collect::<Vec<_>>();
        let large = fig(dir.path(), "b.fig", &[("canvas.fig", b""), ("thumbnail.png", &huge)]);
        assert!(read(&large).unwrap().thumbnail.is_none());
        let old = dir.path().join("old.fig");
        std::fs::write(&old, b"fig-kiwi and the layers").unwrap();
        assert!(read(&old).unwrap().thumbnail.is_none());
    }

    #[test]
    fn other_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.fig");
        std::fs::write(&text, "not a design").unwrap();
        let zip = fig(dir.path(), "photos.fig", &[("images/a", b"1")]);
        let renamed = fig(dir.path(), "Loja.zip", &[("canvas.fig", b"")]);
        for path in [text, zip, renamed, dir.path().join("missing.fig")] {
            assert!(read(&path).unwrap_err().to_string().contains("cópia local"), "{path:?}");
        }
    }
}
