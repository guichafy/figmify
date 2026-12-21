//! Explicit maintenance command. Tests always read the committed bytes.
use base64::{engine::general_purpose::STANDARD, Engine};
use figforge_lib::figma::{
    kiwi::extract_figma_clipboard_bytes,
    parser::{parse_fig_bytes_with_archive, DocumentRole},
    roundtrip::export_nodes_to_figma_clipboard,
    showcase::generate_showcase_app_fig,
};
use std::{
    error::Error,
    fs,
    io::{Cursor, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn main() -> Result<(), Box<dyn Error>> {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figma");
    fs::create_dir_all(&output)?;
    let bytes = generate_showcase_app_fig()?;
    let (mut document, archive) =
        parse_fig_bytes_with_archive(&bytes, None, "LaranjaPay.fig".into(), DocumentRole::Screen)?;

    // Keep the original Kiwi data, thumbnail and assets. Freeze the export clock.
    let mut input = ZipArchive::new(Cursor::new(&bytes))?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..input.len() {
        let entry = input.by_index(index)?;
        if entry.name() == "meta.json" {
            let mut metadata: serde_json::Value = serde_json::from_reader(entry)?;
            metadata["exported_at"] = "2025-01-01T00:00:00.000Z".into();
            zip.start_file("meta.json", SimpleFileOptions::default())?;
            zip.write_all(&serde_json::to_vec(&metadata)?)?;
        } else {
            zip.raw_copy_file(entry)?;
        }
    }
    fs::write(output.join("laranjapay.fig"), zip.finish()?.into_inner())?;

    let ids = ["20:100".into(), "20:200".into(), "20:300".into()];
    let clip = export_nodes_to_figma_clipboard(&document, &ids, Some(&archive))?;
    // Replace the random file key and time-based paste ID, leaving the payload intact.
    let (prefix, rest) = clip
        .html
        .split_once("<!--(figmeta)")
        .ok_or("Missing figmeta")?;
    let (_, suffix) = rest
        .split_once("(/figmeta)-->")
        .ok_or("Incomplete figmeta")?;
    let metadata =
        STANDARD.encode(br#"{"fileKey":"vibe-web-fixture","pasteID":1,"dataType":"scene"}"#);
    let html = format!("{prefix}<!--(figmeta){metadata}(/figmeta)-->{suffix}\n");
    fs::write(output.join("selection.clipboard.html"), html)?;

    // The raw Kiwi selection has only the image reference. Its original is in the ZIP.
    document.images.clear();
    let selection = export_nodes_to_figma_clipboard(&document, &ids, Some(&archive))?;
    let (_, raw) = extract_figma_clipboard_bytes(&selection.html)?;
    fs::write(output.join("selection.fig"), raw)?;
    Ok(())
}
