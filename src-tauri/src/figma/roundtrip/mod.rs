//! Lossless Round-Trip `.fig` serializer & Figma Clipboard (`fig-kiwi`) exporter.
//!
//! - When saving a `.fig` originally imported from Figma, preserves the original `KiwiSchema`,
//!   top-level `Message` fields (`blobs`, `sessionID`, etc.), untouched `NodeChange`s, `images/*`,
//!   and `thumbnail.png`, patching only mutated/created/deleted nodes.
//! - When saving a brand-new document created inside Figmify, serializes using our
//!   Figma-compatible Kiwi schema + ZIP container (`canvas.fig` + `meta.json`).
//! - Also exports selected nodes as official Figma Clipboard HTML (`<!--(figmeta)...-->` +
//!   `<!--(figma)...-->`) for copy/paste interoperability with Figma and Figmify.

use crate::error::{AppError, AppResult};
use crate::figma::compat::{
    build_figma_meta_json, generate_fallback_thumbnail_png, hex_to_bytes,
    normalize_node_changes_for_real_figma, postscript_for_font, set_figmify_plugin_data,
    sort_node_changes_by_guid,
};
use crate::figma::kiwi::{encode_binary_schema, encode_message, KiwiSchema};
use crate::figma::parser::{
    find_node, letter_spacing_px, line_height_px, parse_arc, parse_effects, AutoLayout, Effect, EllipseArc, FigNode, Paint, ParsedFigDocument, Placement, RawFigArchive,
};
use crate::figma::prototype;
use crate::figma::sample::{
    build_figma_compatible_schema, FIGMA_SCHEMA_V101_DEFLATED, FIGMA_VERSION_V101,
};
use base64::Engine;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub(super) mod variants;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FigmaClipboardExport {
    pub html: String,
    pub plain_text: String,
    pub node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFigResult {
    pub path: String,
    pub bytes_written: usize,
    pub roundtrip_preserved: bool,
}

/// Serialize `doc` to binary `.fig` ZIP bytes.
/// If `archive` is provided, performs non-destructive Round-Trip Patching on top of the
/// original Kiwi schema and `NodeChange` stream.
pub fn serialize_document_to_fig_bytes(
    doc: &ParsedFigDocument,
    archive: Option<&RawFigArchive>,
    mutated_ids: &HashSet<String>,
    deleted_ids: &HashSet<String>,
) -> AppResult<Vec<u8>> {
    serialize_document_to_fig_bytes_with_thumbnail(doc, archive, mutated_ids, deleted_ids, None)
}

/// Serialize `doc` to binary `.fig` ZIP bytes, optionally embedding a fresh rendered `thumbnail.png`.
pub fn serialize_document_to_fig_bytes_with_thumbnail(
    doc: &ParsedFigDocument,
    archive: Option<&RawFigArchive>,
    mutated_ids: &HashSet<String>,
    deleted_ids: &HashSet<String>,
    thumbnail_png_bytes: Option<&[u8]>,
) -> AppResult<Vec<u8>> {
    // Determine the actual DOCUMENT root GUID (real Figma always uses 0:0; legacy archives may differ)
    let doc_root_id = archive
        .and_then(|raw| {
            raw.raw_message
                .get("nodeChanges")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|nc| nc.get("type").and_then(|t| t.as_str()) == Some("DOCUMENT"))
                        .and_then(|nc| nc.get("guid"))
                        .and_then(guid_value_to_string)
                })
        })
        .unwrap_or_else(|| "0:0".to_string());

    // Flatten current document scene tree into GUID -> (FigNode, parent_guid, fractional_pos)
    let mut flat_nodes: Vec<(&FigNode, Option<String>, String)> = Vec::new();
    for (p_idx, page) in doc.pages.iter().enumerate() {
        let pos = fractional_position(p_idx);
        flatten_node_tree(page, Some(doc_root_id.clone()), pos, &mut flat_nodes);
    }

    let flat_map: HashMap<&str, (&FigNode, Option<&str>, &str)> = flat_nodes
        .iter()
        .map(|(n, parent, pos)| (n.id.as_str(), (*n, parent.as_deref(), pos.as_str())))
        .collect();

    let (schema, raw_schema_opt, root_name, magic, version, use_zstd, message_val, extra_files) =
        if let Some(raw) = archive {
            let mut msg = raw.raw_message.clone();
            let orig_changes = msg
                .get("nodeChanges")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            // Collect all local SYMBOL GUIDs so newly inserted cross-file INSTANCEs are serialized safely
            let local_symbols: HashSet<String> = orig_changes
                .iter()
                .filter(|nc| nc.get("type").and_then(|t| t.as_str()) == Some("SYMBOL"))
                .filter_map(|nc| nc.get("guid").and_then(guid_value_to_string))
                .collect();

            // Expand deleted_ids to include descendants of any deleted node
            let mut expanded_deleted = deleted_ids.clone();
            // A variant swap keeps the instance ID but replaces its descendants.
            // Only retire absent children of an edited, expanded instance.
            for change in &orig_changes {
                let Some(parent) = guid_value_to_string(&change["parentIndex"]["guid"]) else { continue };
                if mutated_ids.contains(&parent)
                    && flat_map.get(parent.as_str()).is_some_and(|(n, _, _)| n.node_type == "INSTANCE")
                {
                    if let Some(id) = guid_value_to_string(&change["guid"]) {
                        if !flat_map.contains_key(id.as_str()) {
                            expanded_deleted.insert(id);
                        }
                    }
                }
            }
            if !expanded_deleted.is_empty() {
                loop {
                    let before = expanded_deleted.len();
                    for nc in &orig_changes {
                        let gid = nc.get("guid").and_then(guid_value_to_string);
                        let pid = nc
                            .get("parentIndex")
                            .and_then(|pi| pi.get("guid"))
                            .and_then(guid_value_to_string);
                        if let (Some(g), Some(p)) = (gid, pid) {
                            if expanded_deleted.contains(&p) {
                                expanded_deleted.insert(g);
                            }
                        }
                    }
                    if expanded_deleted.len() == before {
                        break;
                    }
                }
            }

            let mut seen_guids: HashSet<String> = HashSet::new();
            let mut out_changes: Vec<Value> = Vec::with_capacity(orig_changes.len() + 16);

            for mut nc in orig_changes {
                let guid_str = nc.get("guid").and_then(guid_value_to_string);
                if let Some(ref gid) = guid_str {
                    if expanded_deleted.contains(gid) {
                        continue;
                    }
                    seen_guids.insert(gid.clone());

                    if let Some((fig_node, parent_opt, pos)) = flat_map.get(gid.as_str()) {
                        if let Some(parent_id) = parent_opt {
                            if let Some(obj) = nc.as_object_mut() {
                                obj.insert(
                                    "parentIndex".into(),
                                    json!({
                                        "guid": parse_guid_to_value(parent_id),
                                        "position": pos,
                                    }),
                                );
                            }
                        }
                        let should_patch_full =
                            mutated_ids.contains(gid) || has_geometry_changed(&nc, fig_node);
                        if should_patch_full {
                            change_type(&mut nc, fig_node, &raw.schema);
                            patch_node_change(&mut nc, fig_node, &raw.schema);
                        }
                    } else if nc.get("type").and_then(|t| t.as_str()) == Some("VARIABLE")
                        && mutated_ids.contains(gid)
                    {
                        if let Some(var) = doc.variables.iter().find(|v| v.id == *gid) {
                            patch_variable_node_change(&mut nc, var);
                        }
                    } else if nc.get("type").and_then(|t| t.as_str()) == Some("VARIABLE_SET")
                        && mutated_ids.contains(gid)
                    {
                        if let Some(col) = doc.variable_collections.iter().find(|c| c.id == *gid) {
                            patch_variable_set_node_change(&mut nc, col);
                        }
                    }
                    // Preserve untouched nodes (DOCUMENT, Internal Only Canvas, SYMBOLs, STYLEs, VARIABLEs, etc.)!
                }
                out_changes.push(nc);
            }

            // Append newly created variable collections & variables (attached to Internal Only Canvas)
            append_missing_variable_nodes(doc, &seen_guids, &mut out_changes);

            // Append newly created nodes that weren't in the original archive
            for (fig_node, parent_opt, pos) in &flat_nodes {
                if !seen_guids.contains(&fig_node.id) {
                    out_changes.push(fig_node_to_new_node_change(
                        fig_node,
                        parent_opt.as_deref(),
                        pos,
                        &raw.schema,
                        &local_symbols,
                    ));
                }
            }

            let mut blobs = msg["blobs"].as_array_mut().map(std::mem::take).unwrap_or_default();
            place_blobs(&mut out_changes, &mut blobs);
            if !blobs.is_empty() {
                msg["blobs"] = Value::Array(blobs);
            }
            // Copies are new to the archive, so their instances need their overrides as well.
            variants::update_saved_instances(doc, &mut out_changes, mutated_ids, &seen_guids, &raw.schema);
            prototype::sync_root_overrides(&mut out_changes, |id| {
                mutated_ids.contains(id) || !seen_guids.contains(id)
            });
            if schema_message_has_field(&raw.schema, "NodeChange", "derivedTextData") {
                let mut blobs = msg["blobs"].as_array_mut().map(std::mem::take).unwrap_or_default();
                super::text_layout::add_text_layout(out_changes.iter_mut().filter(|n| {
                    n["type"] == "TEXT" && guid_value_to_string(&n["guid"]).is_some_and(|id| {
                        mutated_ids.contains(&id) || !seen_guids.contains(&id)
                    })
                }), &mut blobs);
                if !blobs.is_empty() {
                    msg["blobs"] = Value::Array(blobs);
                }
            }
            if msg.get("nodeChangeOrder").and_then(|v| v.as_str()) == Some("GUID") {
                sort_node_changes_by_guid(&mut out_changes);
            }

            if let Some(obj) = msg.as_object_mut() {
                if schema_message_has_field(&raw.schema, &raw.root_name, "type")
                    && !obj.contains_key("type")
                    && schema_enum_supports(&raw.schema, "MessageType", "NODE_CHANGES")
                {
                    obj.insert("type".into(), Value::String("NODE_CHANGES".into()));
                }
                if schema_message_has_field(&raw.schema, &raw.root_name, "sessionID")
                    && !obj.contains_key("sessionID")
                {
                    obj.insert("sessionID".into(), json!(0));
                }
                if schema_message_has_field(&raw.schema, &raw.root_name, "ackID")
                    && !obj.contains_key("ackID")
                {
                    obj.insert("ackID".into(), json!(0));
                }
                obj.insert("nodeChanges".into(), Value::Array(out_changes));
            }

            let raw_schema_chunk = if !raw.raw_schema_deflated.is_empty() {
                Some(raw.raw_schema_deflated.clone())
            } else {
                None
            };

            (
                raw.schema.clone(),
                raw_schema_chunk,
                raw.root_name.clone(),
                raw.magic.clone(),
                raw.figma_version,
                raw.chunk1_is_zstd,
                msg,
                raw.extra_zip_files.clone(),
            )
        } else {
            // Brand-new document created inside Figmify — emit 100% real-Figma v101 Kiwi binary!
            let schema = build_figma_compatible_schema();
            let local_symbols: HashSet<String> = flat_nodes
                .iter()
                .filter(|(n, _, _)| n.node_type == "SYMBOL")
                .map(|(n, _, _)| n.id.clone())
                .collect();
            let mut out_changes: Vec<Value> = Vec::with_capacity(flat_nodes.len() + 1);
            out_changes.push(json!({
                "guid": { "sessionID": 0, "localID": 0 },
                "phase": "CREATED",
                "type": "DOCUMENT",
                "name": "Document",
                "visible": true,
                "opacity": 1.0,
                "transform": { "m00": 1.0, "m01": 0.0, "m02": 0.0, "m10": 0.0, "m11": 1.0, "m12": 0.0 },
                "strokeWeight": 0.0,
                "strokeAlign": "CENTER",
                "strokeJoin": "BEVEL"
            }));
            for (fig_node, parent_opt, pos) in &flat_nodes {
                out_changes.push(fig_node_to_new_node_change(
                    fig_node,
                    parent_opt.as_deref(),
                    pos,
                    &schema,
                    &local_symbols,
                ));
            }
            append_missing_variable_nodes(doc, &HashSet::new(), &mut out_changes);
            let mut blobs = Vec::new();
            place_blobs(&mut out_changes, &mut blobs);
            let mut normalized = normalize_node_changes_for_real_figma(&out_changes);
            prototype::sync_root_overrides(&mut normalized, |_| true);
            (
                schema,
                Some(FIGMA_SCHEMA_V101_DEFLATED.to_vec()),
                "Message".to_string(),
                if doc.magic.len() == 8 {
                    doc.magic.clone()
                } else {
                    "fig-kiwi".to_string()
                },
                FIGMA_VERSION_V101,
                true,
                json!({
                    "type": "NODE_CHANGES",
                    "sessionID": 0,
                    "ackID": 0,
                    "nodeChangeOrder": "GUID",
                    "nodeChanges": normalized,
                    "blobs": blobs
                }),
                vec![],
            )
        };

    // Preserve the source archive. Only add assets used by current paints,
    // never extra images kept in memory exclusively for undo/redo.
    let mut all_extra_files = extra_files;
    let used_images = super::image_recovery::references(doc);
    for (hash, data_uri) in &doc.images {
        if !used_images.contains(hash.as_str()) {
            continue;
        }
        let entry_path = format!("images/{}", hash);
        if !all_extra_files.iter().any(|(n, _)| n == &entry_path) {
            if let Some((_, b64)) = data_uri.split_once(";base64,") {
                if let Ok(raw_img) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                    all_extra_files.push((entry_path, raw_img));
                }
            }
        }
    }

    let canvas_fig = encode_kiwi_canvas_payload(
        &schema,
        raw_schema_opt.as_deref(),
        &root_name,
        &magic,
        version,
        use_zstd,
        &message_val,
    )?;
    package_zip_archive(&doc.name, &canvas_fig, &all_extra_files, thumbnail_png_bytes)
}

/// Write serialized `.fig` bytes to disk (with optional freshly rendered `thumbnail.png`) and return metadata.
pub fn save_document_to_fig_file(
    doc: &ParsedFigDocument,
    path: &Path,
    archive: Option<&RawFigArchive>,
    mutated_ids: &HashSet<String>,
    deleted_ids: &HashSet<String>,
) -> AppResult<SaveFigResult> {
    save_document_to_fig_file_with_thumbnail(doc, path, archive, mutated_ids, deleted_ids, None)
}

pub fn save_document_to_fig_file_with_thumbnail(
    doc: &ParsedFigDocument,
    path: &Path,
    archive: Option<&RawFigArchive>,
    mutated_ids: &HashSet<String>,
    deleted_ids: &HashSet<String>,
    thumbnail_png_base64: Option<&str>,
) -> AppResult<SaveFigResult> {
    let thumb_bytes = thumbnail_png_base64
        .filter(|s| !s.trim().is_empty())
        .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok())
        .filter(|raw| raw.len() >= 24 && &raw[0..8] == b"\x89PNG\r\n\x1a\n");
    let bytes = serialize_document_to_fig_bytes_with_thumbnail(
        doc,
        archive,
        mutated_ids,
        deleted_ids,
        thumb_bytes.as_deref(),
    )?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    crate::fs_atomic::write_atomic(path, &bytes)?;
    Ok(SaveFigResult {
        path: path.to_string_lossy().into_owned(),
        bytes_written: bytes.len(),
        roundtrip_preserved: archive.is_some(),
    })
}

/// Export selected nodes from `doc` into official Figma Clipboard HTML (`<!--(figma)...(/figma)-->`)
/// so users can Copy in Figmify and Paste directly into Figma or back into Figmify!
pub fn export_nodes_to_figma_clipboard(
    doc: &ParsedFigDocument,
    node_ids: &[String],
    archive: Option<&RawFigArchive>,
) -> AppResult<FigmaClipboardExport> {
    export_workspace_clipboard(doc, node_ids, archive, &[])
}

pub fn export_workspace_clipboard(
    doc: &ParsedFigDocument,
    node_ids: &[String],
    archive: Option<&RawFigArchive>,
    documents: &[ParsedFigDocument],
) -> AppResult<FigmaClipboardExport> {
    if node_ids.is_empty() {
        return Err(AppError::InvalidInput(
            "Select at least one node to copy as Figma Clipboard".into(),
        ));
    }

    let mut roots: Vec<&FigNode> = Vec::new();
    for nid in node_ids {
        if let Some(node) = find_node(doc, nid) {
            roots.push(node);
        }
    }
    if roots.is_empty() {
        return Err(AppError::NotFound(
            "None of the selected nodes were found in the document".into(),
        ));
    }

    let (schema, raw_schema_opt, root_name, magic, version) = if let Some(raw) = archive {
        let raw_chunk = if !raw.raw_schema_deflated.is_empty() {
            Some(raw.raw_schema_deflated.clone())
        } else {
            None
        };
        (
            raw.schema.clone(),
            raw_chunk,
            raw.root_name.clone(),
            raw.magic.clone(),
            raw.figma_version,
        )
    } else {
        (
            build_figma_compatible_schema(),
            Some(FIGMA_SCHEMA_V101_DEFLATED.to_vec()),
            "Message".to_string(),
            "fig-kiwi".to_string(),
            FIGMA_VERSION_V101,
        )
    };

    let mut flat: Vec<(&FigNode, Option<String>, String)> = Vec::new();
    let canvas_id = "0:1".to_string();
    for (idx, root) in roots.iter().enumerate() {
        flatten_node_tree(
            root,
            Some(canvas_id.clone()),
            fractional_position(idx),
            &mut flat,
        );
    }

    let mut node_changes: Vec<Value> = Vec::with_capacity(flat.len() + 2);
    let mut doc_nc = json!({
        "guid": { "sessionID": 0, "localID": 0 },
        "type": "DOCUMENT",
        "name": "Document",
        "visible": true
    });
    maybe_set_phase(&mut doc_nc, &schema);
    node_changes.push(doc_nc);

    let mut canvas_nc = json!({
        "guid": { "sessionID": 0, "localID": 1 },
        "parentIndex": { "guid": { "sessionID": 0, "localID": 0 }, "position": "!" },
        "type": "CANVAS",
        "name": "Internal Only Canvas",
        "visible": true
    });
    maybe_set_phase(&mut canvas_nc, &schema);
    node_changes.push(canvas_nc);

    let originals: HashMap<_, _> = archive
        .and_then(|raw| raw.raw_message["nodeChanges"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|change| Some((guid_value_to_string(&change["guid"])?, change)))
        .collect();
    let empty_symbols = HashSet::new();
    for (fig_node, parent_opt, pos) in &flat {
        let mut change = fig_node_to_new_node_change(
            fig_node,
            parent_opt.as_deref(),
            pos,
            &schema,
            &empty_symbols,
        );
        if let Some(original) = originals.get(&fig_node.id) {
            keep_source_details(&mut change, original);
        }
        node_changes.push(change);
    }

    let mut normalized = normalize_node_changes_for_real_figma(&node_changes);
    let node_count = normalized.iter()
        .filter(|n| n["type"] != "DOCUMENT" && n["type"] != "CANVAS")
        .count();
    let mut assets = ClipboardAssets::new(doc, documents, archive);
    normalized.iter_mut().for_each(|change| assets.take(change));
    if schema_message_has_field(&schema, "NodeChange", "derivedTextData") {
        super::text_layout::add_text_layout(&mut normalized, &mut assets.blobs);
    }
    variants::attach_components(doc, documents, &flat, &originals, &schema, &mut normalized, &mut assets);
    prototype::keep_copied_destinations(&mut normalized);
    let mut message = json!({ "nodeChanges": normalized, "blobs": assets.blobs });
    if let Some(obj) = message.as_object_mut() {
        if schema_message_has_field(&schema, &root_name, "type")
            && schema_enum_supports(&schema, "MessageType", "NODE_CHANGES")
        {
            obj.insert("type".into(), Value::String("NODE_CHANGES".into()));
        }
        if schema_message_has_field(&schema, &root_name, "sessionID") {
            obj.insert("sessionID".into(), json!(0));
        }
        if schema_message_has_field(&schema, &root_name, "ackID") {
            obj.insert("ackID".into(), json!(0));
        }
    }
    let kiwi_bytes = encode_kiwi_canvas_payload(
        &schema,
        raw_schema_opt.as_deref(),
        &root_name,
        &magic,
        version,
        false,
        &message,
    )?;

    let paste_id = chrono::Utc::now().timestamp_millis() as u64 % 1_000_000_000;
    let meta_json = json!({
        "fileKey": format!("figmify-{}", doc.id.chars().take(8).collect::<String>()),
        "pasteID": paste_id,
        "dataType": "scene"
    })
    .to_string();

    let meta_b64 = base64::engine::general_purpose::STANDARD.encode(meta_json.as_bytes());
    let buf_b64 = base64::engine::general_purpose::STANDARD.encode(&kiwi_bytes);

    let names: Vec<&str> = roots.iter().map(|n| n.name.as_str()).collect();
    let plain_text = names.join(", ");
    let escaped = plain_text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let html = format!(
        "<meta charset='utf-8'><div><span data-metadata=\"<!--(figmeta){}(/figmeta)-->\"></span><span data-buffer=\"<!--(figma){}(/figma)-->\"></span></div><span style=\"white-space:pre-wrap;\">{}</span>",
        meta_b64, buf_b64, escaped
    );

    Ok(FigmaClipboardExport {
        html,
        plain_text,
        node_count,
    })
}

/// Complete a rebuilt layer with what its original change has and the editor does not represent.
fn keep_source_details(change: &mut Value, original: &Value) {
    if change["type"] == "SYMBOL" {
        if let Some(flag) = original.get("isSymbolPublishable") {
            change["isSymbolPublishable"] = flag.clone();
        }
    }
    for key in ["fillPaints", "strokePaints"] {
        preserve_image_settings(&mut change[key], &original[key]);
    }
    // Rebuild editable properties from the current document, keeping
    // geometry and rich text that are not represented in the editor.
    for key in [
        "vectorData",
        "fillGeometry",
        "strokeGeometry",
        "strokeCap",
        "strokeJoin",
        "strokeAlign",
        "strokeMiterLimit",
        "dashPattern",
        "arcData",
        "maskType",
    ] {
        if let Some(value) = original.get(key) {
            change[key] = value.clone();
        }
    }
    if parse_effects(change.get("effects")) == parse_effects(original.get("effects")) {
        if let Some(value) = original.get("effects") {
            change["effects"] = value.clone();
        }
    }
    if change["textData"]["characters"].is_string()
        && change["textData"]["characters"] == original["textData"]["characters"]
    {
        for key in ["styleOverrideTable", "characterStyleIDs"] {
            if let Some(value) = original["textData"].get(key) {
                change["textData"][key] = value.clone();
            }
        }
        // Preserve Figma's original shaping for untouched text, including
        // fonts unavailable on this computer. Edited runs are laid out below.
        let spacing = |text: &Value| {
            letter_spacing_px(&text["letterSpacing"], text["fontSize"].as_f64().unwrap_or(14.0)).unwrap_or(0.0)
        };
        let same_metrics = ["fontName", "fontSize", "size", "lineHeight", "textAlignHorizontal", "textAutoResize", "textTruncation", "maxLines"]
            .iter().all(|key| change[*key] == original[*key])
            && spacing(change) == spacing(original);
        if same_metrics && original["derivedTextData"]["glyphs"].is_array() {
            change["derivedTextData"] = original["derivedTextData"].clone();
            if let Some(v) = original.get("textBidiVersion") {
                change["textBidiVersion"] = v.clone();
            }
        }
    }
}

/// Copies only the assets in use and rebases their indices.
/// A .fig stores images in the zip, but Figma's pasteboard expects dataBlob.
struct ClipboardAssets<'a> {
    source: Option<&'a Vec<Value>>,
    /// Images of the copied document first, then of the ones that provide components.
    images: Vec<&'a HashMap<String, String>>,
    blobs: Vec<Value>,
    remapped: HashMap<u64, usize>,
    placed: HashMap<String, usize>,
}

impl<'a> ClipboardAssets<'a> {
    fn new(doc: &'a ParsedFigDocument, documents: &'a [ParsedFigDocument], archive: Option<&'a RawFigArchive>) -> Self {
        Self {
            source: archive.and_then(|raw| raw.raw_message["blobs"].as_array()),
            images: std::iter::once(&doc.images).chain(documents.iter().map(|d| &d.images)).collect(),
            blobs: Vec::new(),
            remapped: HashMap::new(),
            placed: HashMap::new(),
        }
    }

    /// Call it once for each change, because it replaces indices of the file with the ones of the copy.
    fn take(&mut self, change: &mut Value) {
        if let Some(glyphs) = change.get_mut("derivedTextData")
            .and_then(|data| data["glyphs"].as_array_mut()) {
            for glyph in glyphs {
                if let Some(index) = glyph.get_mut("commandsBlob") {
                    self.rebase(index);
                }
            }
        }
        for key in ["fillGeometry", "strokeGeometry"] {
            let Some(paths) = change.get_mut(key).and_then(Value::as_array_mut) else {
                continue;
            };
            for path in paths {
                if let Some(index) = path.get_mut("commandsBlob") {
                    self.rebase(index);
                }
            }
        }
        if let Some(index) = change
            .get_mut("vectorData")
            .and_then(|v| v.get_mut("vectorNetworkBlob"))
        {
            self.rebase(index);
        }
        self.take_images(change);
    }

    fn rebase(&mut self, index: &mut Value) {
        if index.is_string() {
            return place_blob(index, &mut self.blobs);
        }
        let Some(old) = index.as_u64() else { return };
        let Some(blob) = self.source.and_then(|arr| arr.get(old as usize)) else {
            return;
        };
        let blobs = &mut self.blobs;
        let new = self.remapped.entry(old).or_insert_with(|| {
            blobs.push(blob.clone());
            blobs.len() - 1
        });
        *index = json!(*new);
    }

    fn take_images(&mut self, change: &mut Value) {
        for key in ["fillPaints", "strokePaints"] {
            let Some(paints) = change.get_mut(key).and_then(Value::as_array_mut) else {
                continue;
            };
            for paint in paints {
                let Some(image) = paint.get_mut("image") else {
                    continue;
                };
                let Some(hash) = image["hash"]
                    .as_str()
                    .and_then(|v| base64::engine::general_purpose::STANDARD.decode(v).ok())
                    .map(|bytes| crate::figma::compat::bytes_to_hex(&bytes))
                else {
                    continue;
                };
                let Some((_, data)) = self.images.iter()
                    .find_map(|images| images.get(&hash))
                    .and_then(|uri| uri.split_once(";base64,"))
                else {
                    continue;
                };
                let blobs = &mut self.blobs;
                let index = self.placed.entry(hash).or_insert_with(|| {
                    blobs.push(json!({ "bytes": data }));
                    blobs.len() - 1
                });
                image["dataBlob"] = json!(*index);
            }
        }
    }
}

fn encode_kiwi_canvas_payload(
    schema: &KiwiSchema,
    raw_schema_deflated: Option<&[u8]>,
    root_name: &str,
    magic: &str,
    version: u32,
    use_zstd_for_data: bool,
    message: &Value,
) -> AppResult<Vec<u8>> {
    let chunk0: Vec<u8> = if let Some(verbatim) = raw_schema_deflated {
        verbatim.to_vec()
    } else {
        let bin_schema = encode_binary_schema(schema);
        let mut schema_deflate = DeflateEncoder::new(Vec::new(), Compression::default());
        schema_deflate.write_all(&bin_schema)?;
        schema_deflate.finish()?
    };

    let bin_msg = encode_message(schema, root_name, message)?;
    let chunk1 = if use_zstd_for_data {
        // Use single-shot `zstd::bulk::compress` so the Zstd frame header ALWAYS includes
        // Single_Segment_flag + exact Frame_Content_Size (matching Figma Desktop's `ZSTD_compress`).
        zstd::bulk::compress(&bin_msg, 3)?
    } else {
        let mut msg_deflate = DeflateEncoder::new(Vec::new(), Compression::default());
        msg_deflate.write_all(&bin_msg)?;
        msg_deflate.finish()?
    };

    let mut out = Vec::with_capacity(20 + chunk0.len() + chunk1.len());
    let magic_bytes = if magic.len() == 8 {
        magic.as_bytes()
    } else {
        b"fig-kiwi"
    };
    out.extend_from_slice(magic_bytes);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(chunk0.len() as u32).to_le_bytes());
    out.extend_from_slice(&chunk0);
    out.extend_from_slice(&(chunk1.len() as u32).to_le_bytes());
    out.extend_from_slice(&chunk1);
    Ok(out)
}

fn has_valid_figma_meta(raw: &[u8]) -> bool {
    serde_json::from_slice::<Value>(raw)
        .ok()
        .and_then(|v| {
            let cm = v.get("client_meta")?;
            if cm.get("background_color").is_some()
                && cm.get("render_coordinates").is_some()
                && v.get("exported_at").is_some()
            {
                Some(true)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

fn package_zip_archive(
    doc_name: &str,
    canvas_fig: &[u8],
    extra_files: &[(String, Vec<u8>)],
    thumbnail_png_bytes: Option<&[u8]>,
) -> AppResult<Vec<u8>> {
    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut zip_buf);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // Exact Figma Desktop ZIP compression profile:
        // canvas.fig, thumbnail.png, images/, images/* -> Stored (0); meta.json -> Deflated (8)
        zip.start_file("canvas.fig", stored)?;
        zip.write_all(canvas_fig)?;

        let mut wrote_meta = false;
        let mut wrote_thumb = false;

        // Write thumbnail.png second (matching Figma Desktop entry order)
        if let Some(thumb) = thumbnail_png_bytes {
            zip.start_file("thumbnail.png", stored)?;
            zip.write_all(thumb)?;
            wrote_thumb = true;
        } else if let Some((_, data)) = extra_files.iter().find(|(n, _)| n == "thumbnail.png") {
            zip.start_file("thumbnail.png", stored)?;
            zip.write_all(data)?;
            wrote_thumb = true;
        }
        if !wrote_thumb {
            zip.start_file("thumbnail.png", stored)?;
            zip.write_all(&generate_fallback_thumbnail_png())?;
        }

        // Write meta.json third (Deflated)
        if let Some((_, data)) = extra_files.iter().find(|(n, _)| n == "meta.json") {
            if has_valid_figma_meta(data) {
                zip.start_file("meta.json", deflated)?;
                zip.write_all(data)?;
                wrote_meta = true;
            }
        }
        if !wrote_meta {
            zip.start_file("meta.json", deflated)?;
            zip.write_all(&build_figma_meta_json(doc_name))?;
        }

        // Always include `images/` directory entry (Stored) + any extra assets
        zip.add_directory("images/", stored)?;

        for (name, data) in extra_files {
            if name == "canvas.fig"
                || name == "meta.json"
                || name == "thumbnail.png"
                || name == "images/"
            {
                continue;
            }
            zip.start_file(name, stored)?;
            zip.write_all(data)?;
        }
        zip.finish()?;
    }
    Ok(zip_buf.into_inner())
}

fn flatten_node_tree<'a>(
    node: &'a FigNode,
    parent_id: Option<String>,
    pos: String,
    out: &mut Vec<(&'a FigNode, Option<String>, String)>,
) {
    out.push((node, parent_id, pos));
    for (idx, child) in node.children.iter().enumerate() {
        flatten_node_tree(child, Some(node.id.clone()), fractional_position(idx), out);
    }
}

/// Lexicographically ordered Figma-style fractional index string supporting thousands of siblings.
pub fn fractional_position(index: usize) -> String {
    // Prefix '!' followed by zero-padded base-36 keeps strict ASCII lexical order
    // ('!000' < '!001' < ... < '!zzz', up to 46,655 siblings).
    const CHARS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let d2 = CHARS[(index / (36 * 36)) % 36] as char;
    let d1 = CHARS[(index / 36) % 36] as char;
    let d0 = CHARS[index % 36] as char;
    format!("!{}{}{}", d2, d1, d0)
}

pub(super) fn parse_guid_to_value(id: &str) -> Value {
    if let Some((s, l)) = id.split_once(':') {
        let session = s.parse::<u64>().unwrap_or(1);
        let local = l.parse::<u64>().unwrap_or(1);
        json!({ "sessionID": session, "localID": local })
    } else {
        let hash = id.bytes().fold(1u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
        json!({ "sessionID": 1, "localID": (hash % 10_000_000) + 1 })
    }
}

pub(super) fn guid_value_to_string(v: &Value) -> Option<String> {
    let obj = v.as_object()?;
    let s = obj.get("sessionID")?.as_u64()?;
    let l = obj.get("localID")?.as_u64()?;
    Some(format!("{}:{}", s, l))
}

fn has_geometry_changed(nc: &Value, node: &FigNode) -> bool {
    let old_w = nc.get("size").and_then(|s| s.get("x")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let old_h = nc.get("size").and_then(|s| s.get("y")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let old = Placement::read(nc.get("transform"), old_w, old_h);
    (old.x - node.x).abs() > 0.05
        || (old.y - node.y).abs() > 0.05
        || (old_w - node.width).abs() > 0.05
        || (old_h - node.height).abs() > 0.05
}

fn schema_enum_supports(schema: &KiwiSchema, def_name: &str, variant: &str) -> bool {
    schema
        .definitions
        .iter()
        .find(|d| d.name == def_name)
        .map(|d| d.fields.iter().any(|f| f.name == variant))
        .unwrap_or(false)
}

fn schema_message_has_field(schema: &KiwiSchema, def_name: &str, field_name: &str) -> bool {
    schema
        .definitions
        .iter()
        .find(|d| d.name == def_name)
        .map(|d| d.fields.iter().any(|f| f.name == field_name))
        .unwrap_or(false)
}

fn maybe_set_phase(nc: &mut Value, schema: &KiwiSchema) {
    if schema_message_has_field(schema, "NodeChange", "phase")
        && schema_enum_supports(schema, "NodePhase", "CREATED")
    {
        if let Some(obj) = nc.as_object_mut() {
            obj.insert("phase".into(), Value::String("CREATED".into()));
        }
    }
}

/// Kiwi fields of an Auto Layout, or the one that turns it off.
fn stack_fields(layout: Option<&AutoLayout>, schema: &KiwiSchema) -> Map<String, Value> {
    let mut obj = Map::new();
    if let Some(al) = layout {
        if schema_enum_supports(schema, "StackMode", &al.mode) {
            obj.insert("stackMode".into(), Value::String(al.mode.clone()));
        }
        obj.insert("stackSpacing".into(), json!(al.spacing));
        obj.insert("stackHorizontalPadding".into(), json!(al.padding_left));
        obj.insert("stackVerticalPadding".into(), json!(al.padding_top));
        obj.insert("stackPaddingRight".into(), json!(al.padding_right));
        obj.insert("stackPaddingBottom".into(), json!(al.padding_bottom));
        if schema_enum_supports(schema, "StackAlign", &al.primary_align)
            || schema_enum_supports(schema, "StackJustify", &al.primary_align)
        {
            obj.insert("stackPrimaryAlignItems".into(), Value::String(al.primary_align.clone()));
        }
        if schema_enum_supports(schema, "StackAlign", &al.counter_align) {
            obj.insert("stackCounterAlignItems".into(), Value::String(al.counter_align.clone()));
        }
        let map_sizing = |sz: &str| -> Option<String> {
            if schema_enum_supports(schema, "StackSize", sz)
                || schema_enum_supports(schema, "StackSizing", sz)
            {
                Some(sz.to_string())
            } else if matches!(sz, "AUTO" | "HUG" | "FILL")
                && schema_enum_supports(schema, "StackSize", "RESIZE_TO_FIT")
            {
                Some("RESIZE_TO_FIT".to_string())
            } else if schema_enum_supports(schema, "StackSize", "FIXED") {
                Some("FIXED".to_string())
            } else {
                None
            }
        };
        if let Some(ps) = map_sizing(&al.primary_sizing) {
            obj.insert("stackPrimarySizing".into(), Value::String(ps));
        }
        if let Some(cs) = map_sizing(&al.counter_sizing) {
            obj.insert("stackCounterSizing".into(), Value::String(cs));
        }
        let wrap = if al.wrap { "WRAP" } else { "NO_WRAP" };
        if schema_enum_supports(schema, "StackWrap", wrap) {
            obj.insert("stackWrap".into(), json!(wrap));
        }
    } else if schema_enum_supports(schema, "StackMode", "NONE") {
        obj.insert("stackMode".into(), Value::String("NONE".into()));
    }
    obj
}

fn effects_to_kiwi(effects: &[Effect]) -> Value {
    effects.iter().map(|effect| {
        let kind = if effect.effect_type == "LAYER_BLUR" { "FOREGROUND_BLUR" } else { &effect.effect_type };
        let mut out = json!({ "type": kind, "visible": effect.visible, "radius": effect.radius, "blendMode": "NORMAL" });
        if let Some(c) = &effect.color {
            out["color"] = json!({ "r": c.r, "g": c.g, "b": c.b, "a": c.a });
            out["offset"] = json!({ "x": effect.offset_x, "y": effect.offset_y });
            out["spread"] = json!(effect.spread);
        }
        out
    }).collect()
}

/// Corners set one by one. A single radius also has to turn off the ones saved before.
fn corner_fields(node: &FigNode) -> Map<String, Value> {
    let [top_left, top_right, bottom_right, bottom_left] = node.corner_radii.unwrap_or([node.corner_radius; 4]);
    let fields = json!({
        "rectangleCornerRadiiIndependent": node.corner_radii.is_some(),
        "rectangleTopLeftCornerRadius": top_left, "rectangleTopRightCornerRadius": top_right,
        "rectangleBottomRightCornerRadius": bottom_right, "rectangleBottomLeftCornerRadius": bottom_left,
    });
    fields.as_object().cloned().unwrap_or_default()
}

/// What the editor shows of a new layer and has no original change to come from: a copy, a layer
/// of a detached instance or one that belongs to another file. The drawings go inline until
/// `place_blob` moves them to the list of the message.
fn write_new_details(nc: &mut Value, node: &FigNode, schema: &KiwiSchema) {
    use super::vectors::{encode_commands_blob_from_svg_commands, encode_vector_network_blob, parse_path_data, vector_network_to_svg_paths};
    let encode = |bytes: Vec<u8>| base64::engine::general_purpose::STANDARD.encode(bytes);
    let supports = |field: &str| schema_message_has_field(schema, "NodeChange", field);
    // Figma derives the outline of the other layers from their size and corners.
    let drawn = matches!(
        node.node_type.as_str(),
        "VECTOR" | "BOOLEAN_OPERATION" | "STAR" | "REGULAR_POLYGON"
    ) || (matches!(node.node_type.as_str(), "SYMBOL" | "INSTANCE") && node.children.is_empty());
    if drawn && !node.vector_paths.is_empty() && supports("vectorData") {
        // Paths read from the network are read from it again. Saved as an outline, an open line
        // would be filled, and a scaled drawing would keep its old size.
        let mut from_network = false;
        if let Some(network) = &node.vector_network {
            let size = [node.width, node.height];
            let drawn_size = network.drawn_size.unwrap_or(size);
            let same = |a: &[super::vectors::VectorPathData], b: &[super::vectors::VectorPathData]| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.data == b.data && a.is_stroke == b.is_stroke)
            };
            from_network = same(&node.vector_paths, &vector_network_to_svg_paths(network))
                && (network.regions.is_empty() || drawn_size != size);
            nc["vectorData"] = json!({ "vectorNetworkBlob": encode(encode_vector_network_blob(network)),
                "normalizedSize": { "x": drawn_size[0], "y": drawn_size[1] } });
        }
        for (field, stroke) in [("fillGeometry", false), ("strokeGeometry", true)] {
            if from_network {
                continue;
            }
            let paths: Vec<_> = node.vector_paths.iter().filter(|path| path.is_stroke == stroke).map(|path| json!({
                "windingRule": if path.winding_rule == "evenodd" { "ODD" } else { "NONZERO" },
                "commandsBlob": encode(encode_commands_blob_from_svg_commands(&parse_path_data(&path.data))),
            })).collect();
            if !paths.is_empty() {
                nc[field] = json!(paths);
            }
        }
        for (field, value) in [
            ("strokeCap", node.vector_paths.iter().find_map(|path| path.stroke_cap.as_ref())),
            ("strokeJoin", node.vector_paths.iter().find_map(|path| path.stroke_join.as_ref())),
        ] {
            if let Some(value) = value {
                nc[field] = json!(value);
            }
        }
    }
    if let Some(text) = node.text.as_ref().filter(|text| !text.styled_segments.is_empty()) {
        let mut ids = vec![0; text.characters.chars().count()];
        let mut table = Vec::new();
        for (i, part) in text.styled_segments.iter().enumerate() {
            let mut style = json!({ "styleID": i + 1 });
            if part.font_family.is_some() || part.font_weight.is_some() || part.italic.is_some() {
                let family = part.font_family.as_ref().unwrap_or(&text.font_family);
                let italic = text.font_style.to_lowercase().contains("italic");
                let weight = part.font_weight.unwrap_or(text.font_weight);
                let name = if weight == text.font_weight && part.italic.unwrap_or(italic) == italic {
                    text.font_style.clone()
                } else if part.italic.unwrap_or(italic) {
                    if weight == 400 { "Italic".into() } else { format!("{} Italic", font_style_of(weight)) }
                } else {
                    font_style_of(weight).into()
                };
                style["fontName"] = json!({ "family": family, "style": name, "postscript": postscript_for_font(family, &name) });
            }
            if let Some(size) = part.font_size {
                style["fontSize"] = json!(size);
            }
            if let Some(c) = &part.color {
                style["fillPaints"] = json!([{ "type": "SOLID", "visible": true, "opacity": 1.0, "blendMode": "NORMAL",
                    "color": { "r": c.r, "g": c.g, "b": c.b, "a": c.a } }]);
            }
            ids.iter_mut().take(part.end).skip(part.start).for_each(|id| *id = i + 1);
            table.push(style);
        }
        nc["textData"]["characterStyleIDs"] = json!(ids);
        nc["textData"]["styleOverrideTable"] = json!(table);
    }
}

fn font_style_of(weight: u32) -> &'static str {
    match weight {
        0..=100 => "Thin",
        101..=200 => "Extra Light",
        201..=300 => "Light",
        301..=400 => "Regular",
        401..=500 => "Medium",
        501..=600 => "Semi Bold",
        601..=700 => "Bold",
        701..=800 => "Extra Bold",
        _ => "Black",
    }
}

/// Move a drawing written inline to the blobs of the message.
fn place_blob(index: &mut Value, blobs: &mut Vec<Value>) {
    if let Some(bytes) = index.as_str() {
        blobs.push(json!({ "bytes": bytes }));
        *index = json!(blobs.len() - 1);
    }
}

fn place_blobs(changes: &mut [Value], blobs: &mut Vec<Value>) {
    for change in changes {
        for field in ["fillGeometry", "strokeGeometry"] {
            for path in change.get_mut(field).and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(index) = path.get_mut("commandsBlob") {
                    place_blob(index, blobs);
                }
            }
        }
        if let Some(index) = change.pointer_mut("/vectorData/vectorNetworkBlob") {
            place_blob(index, blobs);
        }
    }
}

/// Components keep the key of Figma. The ones created here keep theirs apart, which Figma ignores.
fn write_component_key(obj: &mut Map<String, Value>, node: &FigNode, kind: &str, schema: &KiwiSchema) {
    let Some(key) = &node.component_key else { return };
    let is_figma_sha1 = key.len() == 40 && key.chars().all(|c| c.is_ascii_hexdigit());
    if !(is_figma_sha1 && (kind == "SYMBOL" || node.is_component_set)) && schema_message_has_field(schema, "NodeChange", "pluginData") {
        set_figmify_plugin_data(obj, "componentKey", key);
    } else {
        obj.insert("componentKey".into(), json!(key));
    }
}

/// A layer of the file that became a component or stopped being an instance.
fn change_type(nc: &mut Value, node: &FigNode, schema: &KiwiSchema) {
    let was = nc["type"].as_str().unwrap_or_default().to_owned();
    let Some(obj) = nc.as_object_mut() else { return };
    let from_box = matches!(was.as_str(), "FRAME" | "INSTANCE" | "RECTANGLE" | "ROUNDED_RECTANGLE");
    if !from_box || !matches!(node.node_type.as_str(), "FRAME" | "SYMBOL") {
        return;
    }
    // Instances that the file keeps as frames are recognized by these entries.
    if let Some(entries) = obj.get_mut("pluginData").and_then(Value::as_array_mut) {
        entries.retain(|e| e["pluginID"] != "figmify"
            || !matches!(e["key"].as_str(), Some("role" | "symbolId" | "componentKey" | "textOverrides")));
    }
    if was != node.node_type {
        for field in ["symbolData", "derivedSymbolData", "derivedSymbolDataLayoutVersion"] {
            obj.remove(field);
        }
        obj.insert("type".into(), json!(node.node_type));
    }
    write_component_key(obj, node, &node.node_type, schema);
}

fn patch_node_change(nc: &mut Value, node: &FigNode, schema: &KiwiSchema) {
    let Some(obj) = nc.as_object_mut() else {
        return;
    };

    let curr_type = obj
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    obj.insert("name".into(), Value::String(node.name.clone()));
    obj.insert("visible".into(), Value::Bool(node.visible));
    if curr_type == "CANVAS" && schema_message_has_field(schema, "NodeChange", "pluginData") {
        if let Some(records) = &node.conversions {
            set_figmify_plugin_data(obj, "conversions", &json!(records).to_string());
        }
    }
    if curr_type == "CANVAS" || curr_type == "DOCUMENT" {
        return;
    }

    obj.insert("locked".into(), Value::Bool(node.locked));
    obj.insert("frameMaskDisabled".into(), Value::Bool(!node.clips_content));
    if node.layout_positioning == "ABSOLUTE"
        && schema_message_has_field(schema, "NodeChange", "stackPositioning")
    {
        obj.insert("stackPositioning".into(), Value::String("ABSOLUTE".into()));
    } else if obj.contains_key("stackPositioning") {
        obj.insert("stackPositioning".into(), Value::String("AUTO".into()));
    }
    obj.insert("opacity".into(), json!(node.opacity));
    if schema_message_has_field(schema, "NodeChange", "blendMode")
        && schema_enum_supports(schema, "BlendMode", &node.blend_mode)
    {
        obj.insert("blendMode".into(), json!(node.blend_mode));
    }
    obj.insert("size".into(), json!({ "x": node.width, "y": node.height }));

    let matrix = Placement::of(node).matrix(node.width, node.height);
    obj.insert("transform".into(), matrix.into_iter().map(|(key, value)| (key.to_string(), json!(value))).collect::<Map<_, _>>().into());

    if matches!(
        curr_type.as_str(),
        "FRAME" | "RECTANGLE" | "ROUNDED_RECTANGLE" | "SYMBOL" | "INSTANCE" | "COMPONENT"
    ) {
        obj.insert("cornerRadius".into(), json!(node.corner_radius));
    } else {
        obj.remove("cornerRadius");
    }
    let independent = obj.get("rectangleCornerRadiiIndependent") == Some(&json!(true));
    if (independent || node.corner_radii.is_some()) && schema_message_has_field(schema, "NodeChange", "rectangleCornerRadiiIndependent") {
        obj.extend(corner_fields(node));
    }
    // An instance without this field shows the effects of its component.
    let inherits = node.node_type == "INSTANCE" && !obj.contains_key("effects");
    if (inherits || parse_effects(obj.get("effects")) != node.effects) && schema_message_has_field(schema, "NodeChange", "effects") {
        obj.insert("effects".into(), effects_to_kiwi(&node.effects));
    }
    if curr_type == "ELLIPSE" && schema_message_has_field(schema, "NodeChange", "arcData") {
        let full = EllipseArc { start: 0.0, end: std::f64::consts::TAU, inner_radius: 0.0 };
        if !obj.contains_key("arcData") || parse_arc(&Value::Object(obj.clone())) != node.arc {
            let arc = node.arc.as_ref().unwrap_or(&full);
            obj.insert("arcData".into(), json!({
                "startingAngle": arc.start, "endingAngle": arc.end, "innerRadius": arc.inner_radius,
            }));
        }
    }
    obj.insert("strokeWeight".into(), json!(node.stroke_weight));
    if schema_message_has_field(schema, "NodeChange", "strokeAlign")
        && schema_enum_supports(schema, "StrokeAlign", "INSIDE")
        && !obj.contains_key("strokeAlign")
    {
        obj.insert("strokeAlign".into(), Value::String("INSIDE".into()));
    }
    if schema_message_has_field(schema, "NodeChange", "strokeJoin")
        && schema_enum_supports(schema, "StrokeJoin", "MITER")
        && !obj.contains_key("strokeJoin")
    {
        obj.insert("strokeJoin".into(), Value::String("MITER".into()));
    }

    prototype::write(obj, node, schema);

    // Reconcile bindings on saved frames as well as on newly copied instances.
    if let Some(entries) = obj.get_mut("pluginData").and_then(Value::as_array_mut) {
        entries.retain(|e| {
            e["pluginID"] != "figmify"
                || !matches!(
                    e["key"].as_str(),
                    Some(
                        "fillToken"
                            | "strokeToken"
                            | "boundVariables"
                            | "activeModes"
                            | "componentPropDefs"
                            | "componentPropRefs"
                            | "componentPropValues"
                    )
                )
        });
    }
    if curr_type == "FRAME" && node.node_type == "INSTANCE"
        && schema_message_has_field(schema, "NodeChange", "pluginData")
    {
        set_figmify_plugin_data(obj, "role", "INSTANCE");
        if let Some(link) = &node.instance_ref {
            if let Some(id) = &link.symbol_id {
                set_figmify_plugin_data(obj, "symbolId", id);
            }
            if let Some(key) = &link.component_key {
                set_figmify_plugin_data(obj, "componentKey", key);
            }
            if !link.overrides.is_empty() {
                set_figmify_plugin_data(obj, "textOverrides", &json!(link.overrides).to_string());
            }
        }
    }
    if let Some(link) = &node.instance_ref {
        if !link.component_prop_values.is_empty()
            && schema_message_has_field(schema, "NodeChange", "pluginData")
        {
            set_figmify_plugin_data(
                obj,
                "componentPropValues",
                &json!(link.component_prop_values).to_string(),
            );
        }
    }
    if !node.component_prop_defs.is_empty()
        && schema_message_has_field(schema, "NodeChange", "pluginData")
    {
        set_figmify_plugin_data(
            obj,
            "componentPropDefs",
            &json!(node.component_prop_defs).to_string(),
        );
    }
    if !node.component_prop_refs.is_empty()
        && schema_message_has_field(schema, "NodeChange", "pluginData")
    {
        set_figmify_plugin_data(
            obj,
            "componentPropRefs",
            &json!(node.component_prop_refs).to_string(),
        );
    }
    // Persist fill/stroke/dimension/font token bindings and active modes inside real Figma's official `pluginData`
    if let Some(tok) = node.fills.first().and_then(|f| f.bound_variable.as_deref()) {
        if !tok.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
            set_figmify_plugin_data(obj, "fillToken", tok);
        }
    }
    if let Some(tok) = node.strokes.first().and_then(|s| s.bound_variable.as_deref()) {
        if !tok.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
            set_figmify_plugin_data(obj, "strokeToken", tok);
        }
    }
    if !node.bound_variables.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
        set_figmify_plugin_data(obj, "boundVariables", &json!(node.bound_variables).to_string());
    }
    if !node.active_modes.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
        set_figmify_plugin_data(obj, "activeModes", &json!(node.active_modes).to_string());
    }

    for (key, paints) in [("fillPaints", &node.fills), ("strokePaints", &node.strokes)] {
        let mut value = paints_to_kiwi(paints, schema);
        if let Some(original) = obj.get(key) {
            preserve_image_settings(&mut value, original);
        }
        obj.insert(key.into(), value);
    }

    obj.extend(stack_fields(node.auto_layout.as_ref(), schema));
    write_grid_and_control(obj, node, None, schema);

    if let Some(ref ts) = node.text {
        let mut td = obj
            .get("textData")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        // The old glyphs and per-character indices describe the old string.
        if td.get("characters").and_then(Value::as_str) != Some(&ts.characters) {
            td.remove("characterStyleIDs");
            td.remove("styleOverrideTable");
            obj.remove("derivedTextData");
        }
        td.insert("characters".into(), Value::String(ts.characters.clone()));
        let line_count = ts.characters.split('\n').count().max(1);
        let lines: Vec<Value> = (0..line_count)
            .map(|_| {
                json!({
                    "lineType": "PLAIN",
                    "styleId": 0,
                    "indentationLevel": 0,
                    "sourceDirectionality": "AUTO",
                    "directionality": "LTR",
                    "directionalityIntent": "IMPLICIT",
                    "downgradeStyleId": 0,
                    "consistencyStyleId": 0,
                    "listStartOffset": 0,
                    "isFirstLineOfList": false
                })
            })
            .collect();
        td.insert("lines".into(), Value::Array(lines));
        obj.insert("textData".into(), Value::Object(td));
        if schema_message_has_field(schema, "NodeChange", "letterSpacing") {
            let saved = obj.entry("letterSpacing")
                .or_insert_with(|| json!({ "value": 0.0, "units": "PERCENT" }));
            if let Some(pixels) = ts.letter_spacing.filter(|px| letter_spacing_px(saved, ts.font_size) != Some(*px)) {
                *saved = json!({ "value": pixels, "units": "PIXELS" });
            }
        }
        if schema_enum_supports(schema, "TextCase", "ORIGINAL") {
            obj.entry("textCase")
                .or_insert_with(|| Value::String("ORIGINAL".into()));
        }
        if schema_enum_supports(schema, "TextDecoration", "NONE") {
            obj.entry("textDecoration")
                .or_insert_with(|| Value::String("NONE".into()));
        }
        // Figma draws the style, whatever the layer says, so own typography must let go of it.
        if ts.shared_style.is_none() {
            obj.remove("styleIdForText");
        }
        obj.insert(
            "fontName".into(),
            json!({
                "family": ts.font_family,
                "style": ts.font_style,
                "postscript": postscript_for_font(&ts.font_family, &ts.font_style)
            }),
        );
        obj.insert("fontSize".into(), json!(ts.font_size));
        let saved = obj.get("lineHeight").and_then(|v| line_height_px(v, ts.font_size));
        if let Some(lh) = ts.line_height.filter(|lh| saved != Some(*lh)) {
            let mut lh_obj = obj
                .get("lineHeight")
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            lh_obj.insert("value".into(), json!(lh));
            lh_obj.insert("units".into(), Value::String("PIXELS".into()));
            obj.insert("lineHeight".into(), Value::Object(lh_obj));
        }
        if schema_enum_supports(schema, "TextAlign", &ts.text_align)
            || schema_enum_supports(schema, "TextAlignHorizontal", &ts.text_align)
        {
            obj.insert("textAlignHorizontal".into(), Value::String(ts.text_align.clone()));
        }
        if schema_enum_supports(schema, "TextAlignVertical", "TOP")
            && !obj.contains_key("textAlignVertical")
        {
            obj.insert("textAlignVertical".into(), Value::String("TOP".into()));
        }
        if schema_enum_supports(schema, "TextAutoResize", "NONE") {
            let sizing = obj.get("textAutoResize").and_then(Value::as_str);
            if sizing.is_none() || (sizing == Some("WIDTH_AND_HEIGHT")) != ts.auto_width {
                // As in Figma, a text with a chosen width keeps growing downwards.
                let kept = if ts.auto_width { "WIDTH_AND_HEIGHT" } else if sizing.is_some() { "HEIGHT" } else { "NONE" };
                obj.insert("textAutoResize".into(), kept.into());
            }
        }
    }
}

fn write_grid_and_control(obj: &mut Map<String, Value>, node: &FigNode, base: Option<&FigNode>, schema: &KiwiSchema) {
    let container = |n: &FigNode| n.auto_layout.as_ref().is_some_and(|al| al.mode == "GRID");
    let follows_grid = base.is_some_and(|b| b.grid == node.grid && container(b) == container(node));
    let follows_control = base.is_some_and(|b| b.live_control == node.live_control);
    if let Some(entries) = obj.get_mut("pluginData").and_then(Value::as_array_mut) {
        entries.retain(|e| e["pluginID"] != "figmify" || match e["key"].as_str() {
            Some("grid" | "gridContainer") => !follows_grid,
            Some("liveControl") => !follows_control
                || e["value"].as_str().and_then(|value| value.parse().ok()) == node.live_control,
            _ => true,
        });
        if entries.is_empty() {
            obj.remove("pluginData");
        }
    }
    if let Some(grid) = node.grid.as_deref() {
        let native = schema_enum_supports(schema, "StackMode", "GRID") && schema_message_has_field(schema, "NodeChange", "gridColumnsSizing");
        if !follows_grid || native {
            super::grid::write_with_base(obj, grid, container(node), native, base.and_then(|b| b.grid.as_deref()));
        }
    }
    if let Some(live) = node.live_control.filter(|_| !follows_control) {
        set_figmify_plugin_data(obj, "liveControl", if live { "true" } else { "false" });
    }
}

fn variable_value_to_kiwi(value_type: &str, val: &Value) -> Value {
    if let Some(alias_id) = crate::figma::parser::extract_variable_alias_guid(val) {
        return json!({
            "dataType": "ALIAS",
            "resolvedDataType": value_type,
            "value": { "alias": { "guid": parse_guid_to_value(&alias_id) } }
        });
    }
    match value_type {
        "COLOR" => {
            if let Some(c) = val.as_str().and_then(crate::editor::ops::parse_hex_color) {
                json!({
                    "dataType": "COLOR",
                    "resolvedDataType": "COLOR",
                    "value": { "colorValue": { "r": c.r, "g": c.g, "b": c.b, "a": c.a } }
                })
            } else {
                json!({
                    "dataType": "COLOR",
                    "resolvedDataType": "COLOR",
                    "value": { "colorValue": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 } }
                })
            }
        }
        "FLOAT" => json!({
            "dataType": "FLOAT",
            "resolvedDataType": "FLOAT",
            "value": { "floatValue": val.as_f64().unwrap_or(0.0) }
        }),
        "BOOLEAN" => json!({
            "dataType": "BOOLEAN",
            "resolvedDataType": "BOOLEAN",
            "value": { "boolValue": val.as_bool().unwrap_or(false) }
        }),
        _ => json!({
            "dataType": "STRING",
            "resolvedDataType": "STRING",
            "value": { "textValue": val.as_str().unwrap_or("") }
        }),
    }
}

fn patch_variable_set_node_change(nc: &mut Value, col: &crate::figma::parser::VariableCollection) {
    let Some(obj) = nc.as_object_mut() else { return };
    obj.insert("name".into(), json!(col.name));
    let modes: Vec<Value> = col
        .modes
        .iter()
        .enumerate()
        .map(|(i, m)| {
            json!({
                "id": parse_guid_to_value(&m.mode_id),
                "name": m.name,
                "sortPosition": format!("!{:03}", i)
            })
        })
        .collect();
    obj.insert("variableSetModes".into(), Value::Array(modes));
    if !col.default_mode_id.is_empty() {
        obj.insert(
            "defaultModeID".into(),
            parse_guid_to_value(&col.default_mode_id),
        );
    }
}

fn patch_variable_node_change(nc: &mut Value, var: &crate::figma::parser::RawFigmaVariable) {
    let Some(obj) = nc.as_object_mut() else { return };
    obj.insert("name".into(), json!(var.name));
    obj.insert("variableResolvedType".into(), json!(var.value_type));
    if let Some(entries) = obj.get_mut("pluginData").and_then(Value::as_array_mut) {
        entries.retain(|e| e["pluginID"] != "figmify" || e["key"] != "colorFormulas");
    }
    // Newly authored collections can still use symbolic mode IDs. Store the exact
    // GUID used by variableDataValues so the formula remains resolvable on import.
    let formulas: std::collections::BTreeMap<_, _> = var.color_formulas.iter()
        .filter(|(_, f)| !matches!(f, crate::editor::color_formulas::ColorFormula::Alias { .. }))
        .filter_map(|(mode, formula)| Some((guid_value_to_string(&parse_guid_to_value(mode))?, formula)))
        .collect();
    if !formulas.is_empty() {
        set_figmify_plugin_data(obj, "colorFormulas", &json!(formulas).to_string());
    }
    let mut keys: Vec<&String> = var.mode_values.keys().collect();
    keys.sort();
    if !keys.is_empty() {
        let entries: Vec<Value> = keys
            .into_iter()
            .map(|mid| {
                let alias;
                let raw_val = if let Some(crate::editor::color_formulas::ColorFormula::Alias { base }) = var.color_formulas.get(mid) {
                    alias = json!({ "alias": base });
                    &alias
                } else { &var.mode_values[mid] };
                json!({
                    "modeID": parse_guid_to_value(mid),
                    "variableData": variable_value_to_kiwi(&var.value_type, raw_val)
                })
            })
            .collect();
        obj.insert("variableDataValues".into(), json!({ "entries": entries }));
    }
    obj.insert("variableData".into(), variable_value_to_kiwi(&var.value_type, &var.value));
}

fn append_missing_variable_nodes(
    doc: &ParsedFigDocument,
    seen_guids: &HashSet<String>,
    out_changes: &mut Vec<Value>,
) {
    let missing_cols: Vec<_> = doc
        .variable_collections
        .iter()
        .filter(|c| !seen_guids.contains(&c.id))
        .collect();
    let missing_vars: Vec<_> = doc
        .variables
        .iter()
        .filter(|v| !seen_guids.contains(&v.id))
        .collect();
    if missing_cols.is_empty() && missing_vars.is_empty() {
        return;
    }

    // Ensure variables & sets live inside an Internal Only Canvas (never colliding with user page GUIDs)
    let internal_canvas_guid = out_changes
        .iter()
        .find(|nc| {
            nc.get("type").and_then(Value::as_str) == Some("CANVAS")
                && nc.get("internalOnly").and_then(Value::as_bool) == Some(true)
        })
        .and_then(|nc| nc.get("guid").cloned())
        .unwrap_or_else(|| {
            let used_zero_locals: HashSet<u64> = out_changes
                .iter()
                .filter_map(|nc| nc.get("guid"))
                .filter(|g| g.get("sessionID").and_then(Value::as_u64) == Some(0))
                .filter_map(|g| g.get("localID").and_then(Value::as_u64))
                .collect();
            let free_local = (2u64..).find(|l| !used_zero_locals.contains(l)).unwrap_or(99);
            let guid = json!({ "sessionID": 0, "localID": free_local });
            out_changes.push(json!({
                "guid": guid,
                "parentIndex": { "guid": { "sessionID": 0, "localID": 0 }, "position": "!" },
                "phase": "CREATED",
                "type": "CANVAS",
                "name": "Internal Only Canvas",
                "internalOnly": true,
                "visible": false
            }));
            guid
        });

    let mut pos_idx = 0usize;
    for col in missing_cols {
        let mut nc = json!({
            "guid": parse_guid_to_value(&col.id),
            "parentIndex": { "guid": internal_canvas_guid, "position": fractional_position(pos_idx) },
            "phase": "CREATED",
            "type": "VARIABLE_SET",
            "name": col.name,
            "visible": true
        });
        patch_variable_set_node_change(&mut nc, col);
        out_changes.push(nc);
        pos_idx += 1;
    }
    for var in missing_vars {
        let set_guid = if !var.collection_id.is_empty() {
            parse_guid_to_value(&var.collection_id)
        } else {
            doc.variable_collections
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(&var.collection_name))
                .map(|c| parse_guid_to_value(&c.id))
                .unwrap_or_else(|| json!({ "sessionID": 10, "localID": 1 }))
        };
        let mut nc = json!({
            "guid": parse_guid_to_value(&var.id),
            "parentIndex": { "guid": internal_canvas_guid, "position": fractional_position(pos_idx) },
            "phase": "CREATED",
            "type": "VARIABLE",
            "name": var.name,
            "visible": true,
            "variableSetID": { "guid": set_guid },
            "variableResolvedType": var.value_type
        });
        patch_variable_node_change(&mut nc, var);
        out_changes.push(nc);
        pos_idx += 1;
    }
}

fn fig_node_to_new_node_change(
    node: &FigNode,
    parent_id: Option<&str>,
    pos: &str,
    schema: &KiwiSchema,
    local_symbols: &HashSet<String>,
) -> Value {
    // Real Figma rejects standalone INSTANCE nodes whose symbolID is external/missing or that
    // own direct non-override child NodeChanges. Emit them as valid FRAMEs on the wire while
    // preserving Figmify instance metadata (`role`, `symbolId`, `componentKey`).
    let is_external_or_nested_instance = node.node_type == "INSTANCE"
        && (!node.children.is_empty()
            || node
                .instance_ref
                .as_ref()
                .and_then(|ir| ir.symbol_id.as_deref())
                .map(|sid| !local_symbols.contains(sid))
                .unwrap_or(true));

    // Map node_type safely to an enum variant supported by the target schema
    let safe_type = if is_external_or_nested_instance {
        "FRAME"
    } else if schema_enum_supports(schema, "NodeType", &node.node_type) {
        node.node_type.as_str()
    } else if node.node_type == "LINE" && schema_enum_supports(schema, "NodeType", "RECTANGLE") {
        "RECTANGLE"
    } else {
        "FRAME"
    };

    let mut nc = json!({
        "guid": parse_guid_to_value(&node.id),
        "type": safe_type,
        "name": node.name,
        "visible": node.visible,
        "locked": node.locked,
        "frameMaskDisabled": !node.clips_content,
        "opacity": node.opacity,
        "size": { "x": node.width, "y": node.height },
        "transform": {
            "m00": 1.0, "m01": 0.0, "m02": node.x,
            "m10": 0.0, "m11": 1.0, "m12": node.y
        },
        "cornerRadius": node.corner_radius,
        "strokeWeight": node.stroke_weight
    });
    maybe_set_phase(&mut nc, schema);

    if let Some(pid) = parent_id {
        if let Some(obj) = nc.as_object_mut() {
            obj.insert(
                "parentIndex".into(),
                json!({ "guid": parse_guid_to_value(pid), "position": pos }),
            );
        }
    }

    if let Some(obj) = nc.as_object_mut() {
        write_component_key(obj, node, safe_type, schema);
    }
    if node.is_component_set {
        if let Some(obj) = nc.as_object_mut() {
            obj.insert("isStateGroup".into(), Value::Bool(true));
        }
    }
    if let Some(iref) = node.instance_ref.as_ref().filter(|_| !is_external_or_nested_instance) {
        if let Some(obj) = nc.as_object_mut() {
            let mut sd = Map::new();
            if let Some(ref sid) = iref.symbol_id {
                sd.insert("symbolID".into(), parse_guid_to_value(sid));
            }
            if !sd.is_empty() {
                obj.insert("symbolData".into(), Value::Object(sd));
            }
        }
    }

    // A new layer has no saved line height, and pixels would stop following the font size.
    if let Some(ratio) = node.text.as_ref().and_then(|text| text.line_height_ratio) {
        nc["lineHeight"] = json!({ "value": ratio, "units": "RAW" });
    }
    if let Some(ratio) = node.text.as_ref().and_then(|text| text.letter_spacing_ratio) {
        nc["letterSpacing"] = json!({ "value": ratio * 100.0, "units": "PERCENT" });
    }
    if node.is_mask && schema_message_has_field(schema, "NodeChange", "mask") {
        nc["mask"] = json!(true);
    }
    if let Some(constraints) = &node.constraints {
        for (key, value) in [("horizontalConstraint", &constraints.horizontal), ("verticalConstraint", &constraints.vertical)] {
            if schema_message_has_field(schema, "NodeChange", key) && schema_enum_supports(schema, "ConstraintType", value) {
                nc[key] = json!(value);
            }
        }
    }

    patch_node_change(&mut nc, node, schema);
    write_new_details(&mut nc, node, schema);
    nc
}

/// Retain image-specific properties outside the editor model. Never reuse
/// a source blob index: the pasteboard has its own selection-local table.
fn preserve_image_settings(paints: &mut Value, source: &Value) {
    let (Some(paints), Some(source)) = (paints.as_array_mut(), source.as_array()) else {
        return;
    };
    for (paint, original) in paints.iter_mut().zip(source) {
        if paint["type"] != "IMAGE"
            || !paint["image"]["hash"].is_string()
            || paint["image"]["hash"] != original["image"]["hash"]
        {
            continue;
        }
        for key in [
            "originalImageWidth",
            "originalImageHeight",
            "scale",
            "rotation",
            "blendMode",
            "imageShouldColorManage",
            "filterColorAdjust",
            "paintFilter",
            "altText",
        ] {
            if let Some(value) = original.get(key) {
                paint[key] = value.clone();
            }
        }
        if let Some(name) = original["image"].get("name") {
            paint["image"]["name"] = name.clone();
        }
    }
}

fn paints_to_kiwi(paints: &[Paint], schema: &KiwiSchema) -> Value {
    let arr: Vec<Value> = paints
        .iter()
        .filter_map(|p| {
            let ptype = if schema_enum_supports(schema, "PaintType", &p.paint_type) {
                p.paint_type.as_str()
            } else {
                "SOLID"
            };
            let mut obj = Map::new();
            obj.insert("type".into(), Value::String(ptype.into()));
            obj.insert("visible".into(), Value::Bool(p.visible));
            obj.insert("opacity".into(), json!(p.opacity));
            if schema_message_has_field(schema, "Paint", "blendMode")
                && schema_enum_supports(schema, "BlendMode", "NORMAL")
            {
                obj.insert("blendMode".into(), Value::String("NORMAL".into()));
            }
            if let Some(ref c) = p.color {
                obj.insert("color".into(), json!({ "r": c.r, "g": c.g, "b": c.b, "a": c.a }));
            }
            if !p.gradient_stops.is_empty() && schema_message_has_field(schema, "Paint", "stops") {
                let stops: Vec<Value> = p
                    .gradient_stops
                    .iter()
                    .map(|s| {
                        json!({
                            "position": s.position,
                            "color": { "r": s.color.r, "g": s.color.g, "b": s.color.b, "a": s.color.a }
                        })
                    })
                    .collect();
                obj.insert("stops".into(), Value::Array(stops));
            }
            if let Some(tf) = p.gradient_transform {
                if schema_message_has_field(schema, "Paint", "transform") {
                    obj.insert(
                        "transform".into(),
                        json!({
                            "m00": tf[0], "m01": tf[1], "m02": tf[2],
                            "m10": tf[3], "m11": tf[4], "m12": tf[5]
                        }),
                    );
                }
            } else if ptype.starts_with("GRADIENT_")
                && schema_message_has_field(schema, "Paint", "transform")
            {
                obj.insert(
                    "transform".into(),
                    json!({ "m00": 1.0, "m01": 0.0, "m02": 0.0, "m10": 0.0, "m11": 1.0, "m12": 0.0 }),
                );
            }
            if let Some(ref ih) = p.image_hash {
                if schema_message_has_field(schema, "Paint", "image") {
                    let hash_val = if let Some(raw) = hex_to_bytes(ih) {
                        base64::engine::general_purpose::STANDARD.encode(raw)
                    } else {
                        ih.clone()
                    };
                    obj.insert("image".into(), json!({ "hash": hash_val, "name": ih }));
                }
                if schema_message_has_field(schema, "Paint", "transform") && !obj.contains_key("transform") {
                    obj.insert(
                        "transform".into(),
                        json!({ "m00": 1.0, "m01": 0.0, "m02": 0.0, "m10": 0.0, "m11": 1.0, "m12": 0.0 }),
                    );
                }
                if schema_message_has_field(schema, "Paint", "scale") {
                    obj.entry("scale").or_insert(json!(1.0));
                }
            }
            if let Some(ref sm) = p.image_scale_mode {
                if schema_message_has_field(schema, "Paint", "imageScaleMode")
                    && (schema_enum_supports(schema, "ImageScaleMode", sm)
                        || !schema
                            .definitions
                            .iter()
                            .any(|d| d.name == "ImageScaleMode"))
                {
                    obj.insert("imageScaleMode".into(), Value::String(sm.clone()));
                }
            }
            if let Some(ref bv) = p.bound_variable {
                if schema_message_has_field(schema, "Paint", "boundVariable") {
                    obj.insert("boundVariable".into(), Value::String(bv.clone()));
                }
            }
            Some(Value::Object(obj))
        })
        .collect();
    Value::Array(arr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::ops::{apply_ops_to_document, EditorOp, NodePatch};
    use crate::figma::parser::{
        parse_fig_bytes_with_archive, parse_figma_clipboard, DocumentRole,
    };
    use crate::figma::sample::generate_sample_screen_fig;

    fn clipboard_source() -> (ParsedFigDocument, RawFigArchive) {
        let bytes = crate::figma::showcase::generate_showcase_app_fig().unwrap();
        parse_fig_bytes_with_archive(&bytes, None, "App".into(), DocumentRole::Screen).unwrap()
    }

    #[test]
    fn native_clipboard_keeps_the_whole_variant_set_and_instance_overrides() {
        use crate::editor::components::{list_component_sets, switch_instance_variant};
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let (mut app, raw) = clipboard_source();
        crate::editor::ops::find_node_mut(&mut app, "20:210").unwrap().corner_radius = 22.;
        let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
        let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
        let ids = ["20:200".into(), "20:300".into(), "20:500".into()];
        let clip = export_workspace_clipboard(&app, &ids, Some(&raw), &[library]).unwrap();
        let (mut pasted, archive) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let changes = archive.raw_message["nodeChanges"].as_array().unwrap();
        let sets: Vec<_> = changes.iter().filter(|c| c["isStateGroup"] == true).collect();
        assert_eq!(sets.len(), 1);
        let set = sets[0];
        assert_eq!(set["componentPropDefs"].as_array().unwrap().len(), 2);
        assert!(changes.iter().any(|c| c["internalOnly"] == true && c["guid"] == set["parentIndex"]["guid"]));
        assert_eq!(changes.iter().filter(|c| c["type"] == "SYMBOL" && c["variantPropSpecs"].as_array().is_some_and(|v|v.len()==2)).count(), 5);
        let instances: Vec<_> = changes.iter().filter(|c| c["type"] == "INSTANCE").collect();
        assert_eq!(instances.len(), 4);
        // A fixed master label clips longer overrides in Desktop, which
        // ignores size overrides on individual Auto Layout text children.
        assert_eq!(changes.iter().filter(|n| n["name"] == "Label"
            && n["stackChildPrimaryGrow"].as_f64() == Some(1.)).count(), 5);
        for i in instances {
            assert!(!changes.iter().any(|c| c["parentIndex"]["guid"] == i["guid"]));
            assert!(changes.iter().any(|c| c["type"] == "SYMBOL" && c["guid"] == i["symbolData"]["symbolID"]));
            if i["guid"] == parse_guid_to_value("20:210") {
                let root = &i["symbolData"]["symbolOverrides"][0];
                // Desktop remaps master GUIDs when the paste crosses files.
                // Override paths must remain stable across that remap.
                let master = changes.iter().find(|c| c["guid"] == i["symbolData"]["symbolID"]).unwrap();
                assert_eq!(root["guidPath"]["guids"][0], master["overrideKey"]);
                assert!(!changes.iter().any(|c| c["guid"] == master["overrideKey"]));
                assert_eq!(root["size"], json!({"x":208.,"y":44.}));
                assert_eq!(root["cornerRadius"], json!(22.));
            }
        }
        assert_eq!(pasted.pages.len(), 1);
        assert_eq!(pasted.pages[0].children.len(), 3);
        for (id, frame) in ids.iter().zip(&pasted.pages[0].children) {
            let original = find_node(&app, id).unwrap();
            assert_eq!((&frame.id, frame.x, frame.y), (id, original.x, original.y));
        }
        assert_eq!(list_component_sets(std::slice::from_ref(&pasted))[0].variants.len(), 5);
        let label = |d: &ParsedFigDocument| find_node(d, "20:210").unwrap().children[0].text.as_ref().unwrap().characters.clone();
        assert_eq!(label(&pasted), "Confirmar Pix");
        let button = crate::editor::ops::find_node_mut(&mut pasted, "20:210").unwrap();
        assert_eq!(button.name, "LaranjaButton");
        button.name = "Ação · Confirmar Pix".into();
        switch_instance_variant(std::slice::from_mut(&mut pasted), 0, "20:210", &HashMap::from([
            ("variant".into(), "Danger".into()), ("size".into(), "md".into())
        ])).unwrap();
        assert_eq!(label(&pasted), "Confirmar Pix");
        let saved = serialize_document_to_fig_bytes(&pasted, Some(&archive), &HashSet::from(["20:210".into()]), &HashSet::new()).unwrap();
        let (opened, raw) = parse_fig_bytes_with_archive(&saved, None, "Reopen".into(), DocumentRole::Screen).unwrap();
        let again = export_nodes_to_figma_clipboard(&opened, &ids, Some(&raw)).unwrap();
        let back = parse_figma_clipboard(&again.html, None).unwrap();
        assert_eq!(find_node(&back,"20:210").unwrap().variant_properties["variant"], "Danger");
        assert_eq!(label(&back), "Confirmar Pix");
        for doc in [&pasted, &opened, &back] {
            assert_eq!(find_node(doc, "20:210").unwrap().name, "Ação · Confirmar Pix");
        }
        assert_eq!(list_component_sets(&[back])[0].variants.len(), 5);
    }

    #[test]
    fn editing_a_title_does_not_snap_the_other_dashboard_cards() {
        use crate::editor::ops::{apply_ops_to_document, EditorOp, NodePatch, TextPatch};
        let (mut app, _) = clipboard_source();
        apply_ops_to_document(&mut app, &[EditorOp::UpdateNode {
            node_id: "20:201".into(),
            patch: NodePatch {
                text: Some(TextPatch { characters: Some("Enviar".into()), ..Default::default() }),
                ..Default::default()
            },
        }]).unwrap();
        assert_eq!(find_node(&app, "20:352").unwrap().x, 331.5);
    }

    #[test]
    fn edited_clipboard_style_swap_preserves_button_bounds_and_radius_but_allows_resizing() {
        use crate::editor::{components::switch_instance_variant, ops::find_node_mut};
        let (app, _) = clipboard_source();
        let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
        let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
        let mut docs = [app, library];
        find_node_mut(&mut docs[0], "20:506").unwrap().corner_radius = 19.0;
        switch_instance_variant(&mut docs, 0, "20:506", &HashMap::from([
            ("variant".into(), "Danger".into()), ("size".into(), "md".into())
        ])).unwrap();
        crate::editor::layout::recompute_document_layouts(&mut docs[0]);
        let button = find_node(&docs[0], "20:506").unwrap();
        assert_eq!((button.width, button.height, button.corner_radius), (210., 46., 19.));
        assert_eq!(button.children[0].width, 170.);
        assert_eq!(button.children[0].doc_id, docs[0].id);
        assert_eq!(button.children[0].text.as_ref().unwrap().characters, "Arraste-me livremente!");
        switch_instance_variant(&mut docs, 0, "20:506", &HashMap::from([
            ("variant".into(), "Primary".into()), ("size".into(), "lg".into())
        ])).unwrap();
        let button = find_node(&docs[0], "20:506").unwrap();
        assert_eq!((button.width, button.height), (196., 50.));
    }

    #[test]
    fn edited_clipboard_variant_keeps_one_label_and_the_new_key_after_save() {
        use crate::editor::components::switch_instance_variant;
        let (app, source) = clipboard_source();
        let clip = export_nodes_to_figma_clipboard(&app, &["20:200".into()], Some(&source)).unwrap();
        let (doc, raw) = crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
        let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
        let mut docs = [doc, library];
        switch_instance_variant(&mut docs, 0, "20:210", &HashMap::from([
            ("variant".into(), "Secondary".into()), ("size".into(), "md".into())
        ])).unwrap();
        let clip = export_nodes_to_figma_clipboard(&docs[0], &["20:200".into()], Some(&raw)).unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        let saved = serialize_document_to_fig_bytes_with_thumbnail(&docs[0], Some(&raw),
            &HashSet::from(["20:210".into()]), &HashSet::new(), None).unwrap();
        let (reopened, _) = parse_fig_bytes_with_archive(&saved, None, "Edited".into(), DocumentRole::Screen).unwrap();
        for target in [&pasted, &reopened] {
            let btn = find_node(target, "20:210").unwrap();
            assert_eq!(btn.children.len(), 1);
            assert_eq!(btn.children[0].text.as_ref().unwrap().characters, "Confirmar Pix");
            let link = btn.instance_ref.as_ref().unwrap();
            assert_eq!(link.component_key.as_deref(), Some("bl:btn:secondary-md"));
            assert_eq!(link.symbol_id.as_deref(), Some("10:202"));
        }
    }

    #[test]
    fn figma_promoted_component_beats_old_instance_metadata_on_import_and_recopy() {
        let (app, source) = clipboard_source();
        let clip = export_nodes_to_figma_clipboard(&app, &["20:200".into()], Some(&source)).unwrap();
        let (_, mut raw) = crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let changes = raw.raw_message["nodeChanges"].as_array_mut().unwrap();
        let button = changes.iter_mut().find(|n| n["guid"]["localID"] == 210).unwrap();
        assert_eq!(button["type"], "FRAME");
        button["type"] = json!("SYMBOL");
        button["isSymbolPublishable"] = json!(true);
        let (doc, raw) = decode_clipboard_message(&raw);
        let clip = export_nodes_to_figma_clipboard(&doc, &["20:200".into()], Some(&raw)).unwrap();
        let (back, out) = crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        for target in [&doc, &back] {
            let master = find_node(target, "20:210").unwrap();
            assert_eq!(master.node_type, "SYMBOL");
            assert!(master.instance_ref.is_none());
            assert!(master.component_key.is_none());
            assert!(target.components.iter().any(|c| c.node_id == "20:210"));
            assert_eq!(find_node(target, "20:211").unwrap().text.as_ref().unwrap().characters, "Confirmar Pix");
        }
        let master = out.raw_message["nodeChanges"].as_array().unwrap().iter()
            .find(|n| n["guid"]["localID"] == 210).unwrap();
        assert_eq!(master["isSymbolPublishable"], true);
    }

    #[test]
    fn edited_clipboard_title_rebuilds_glyphs_after_save_and_recopy() {
        let (app, source) = clipboard_source();
        let clip = export_nodes_to_figma_clipboard(&app, &["20:200".into()], Some(&source)).unwrap();
        let (mut doc, raw) = crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let title = crate::editor::ops::find_node_mut(&mut doc, "20:201").unwrap();
        title.text.as_mut().unwrap().characters = "Olá".into();
        let saved = serialize_document_to_fig_bytes_with_thumbnail(&doc, Some(&raw),
            &HashSet::from(["20:201".into()]), &HashSet::new(), None).unwrap();
        let (again, archive) = parse_fig_bytes_with_archive(&saved, None, "Edited".into(), DocumentRole::Screen).unwrap();
        let recopy = export_nodes_to_figma_clipboard(&again, &["20:200".into()], Some(&archive)).unwrap();
        let (_, out) = crate::figma::parser::parse_figma_clipboard_with_archive(&recopy.html, None).unwrap();
        let t = out.raw_message["nodeChanges"].as_array().unwrap().iter().find(|n| n["name"] == "PixTitle").unwrap();
        assert_eq!(t["textData"]["characters"], "Olá");
        assert_eq!(t["derivedTextData"]["glyphs"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn clipboard_complex_selection_preserves_all_three_roots_and_text_layouts() {
        let (doc, archive) = clipboard_source();
        let ids = ["20:200".to_owned(), "20:300".to_owned(), "20:500".to_owned()];
        let clip = export_nodes_to_figma_clipboard(&doc, &ids, Some(&archive)).unwrap();
        assert_eq!(clip.node_count, 69);
        let (pasted, raw) =
            crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        assert_eq!(pasted.pages[0].children.len(), 3);
        assert_eq!(pasted.name, "Fluxo Pix · Transferência +2");
        let changes = raw.raw_message["nodeChanges"].as_array().unwrap();
        let texts: Vec<_> = changes.iter().filter(|n| n["type"] == "TEXT").collect();
        assert_eq!(texts.len(), 29);
        for text in texts {
            let glyphs = text["derivedTextData"]["glyphs"].as_array().unwrap();
            assert!(!glyphs.is_empty(), "{}", text["name"]);
            for glyph in glyphs {
                if let Some(index) = glyph["commandsBlob"].as_u64() {
                    assert!(raw.raw_message["blobs"][index as usize]["bytes"].is_string());
                }
            }
        }
    }

    #[test]
    fn clipboard_complex_legacy_input_gets_one_text_layer_without_id_collisions() {
        let (mut doc, raw) = clipboard_source();
        let pix = doc.pages[0].children.iter_mut().find(|n| n.id == "20:200").unwrap();
        let input = pix.children.iter_mut().find(|n| n.id == "20:203").unwrap();
        input.children.clear();
        let clip = export_nodes_to_figma_clipboard(&doc, &["20:200".into()], Some(&raw)).unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        assert_eq!(clip.node_count, 14);
        let first = &find_node(&pasted, "20:202").unwrap().children[0];
        let second = &find_node(&pasted, "20:203").unwrap().children[0];
        assert_ne!(first.id, second.id);
        assert_eq!(second.text.as_ref().unwrap().characters, "Valor · R$ 450,00");
    }

    #[test]
    fn clipboard_complex_pix_preserves_editable_placeholders_on_recopy() {
        let (mut doc, mut archive) = clipboard_source();
        for _ in 0..2 {
            let clip =
                export_nodes_to_figma_clipboard(&doc, &["20:200".into()], Some(&archive)).unwrap();
            (doc, archive) = crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
            for (id, expected) in [
                ("20:202", "Chave Pix (CPF, e-mail ou celular)"),
                ("20:203", "Valor · R$ 450,00"),
            ] {
                let field = find_node(&doc, id).unwrap();
                assert_eq!(field.children.len(), 1);
                let label = &field.children[0];
                assert_eq!(label.text.as_ref().unwrap().characters, expected);
                assert_eq!(field.instance_ref.as_ref().unwrap().overrides["placeholder"], expected);
                assert_eq!((label.x, label.y, label.width), (14., 14., 322.));
            }
        }
    }

    #[test]
    fn clipboard_complex_edited_placeholder_takes_priority_over_old_metadata() {
        let (_, mut raw) = clipboard_source();
        let n = raw.raw_message["nodeChanges"].as_array_mut().unwrap().iter_mut()
            .find(|n| n["name"] == "placeholder" && n["parentIndex"]["guid"]["localID"] == 203)
            .unwrap();
        n["textData"]["characters"] = json!("Valor · R$ 475,00");
        let (doc, _) = decode_clipboard_message(&raw);
        let input = find_node(&doc, "20:203").unwrap();
        assert_eq!(input.instance_ref.as_ref().unwrap().overrides["placeholder"], "Valor · R$ 475,00");
    }

    #[test]
    fn clipboard_complex_canvas_preserves_blending_rotation_and_gradient() {
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:500".into()], Some(&archive)).unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        for id in ["20:502", "20:503"] {
            assert_eq!(find_node(&pasted, id).unwrap().blend_mode, "SCREEN");
        }
        let card = find_node(&pasted, "20:504").unwrap();
        assert_eq!((card.x, card.y, card.rotation), (420., 130., 12.));
        let wheel = find_node(&pasted, "20:505").unwrap();
        assert_eq!(wheel.fills[0].paint_type, "GRADIENT_ANGULAR");
    }

    #[test]
    fn clipboard_complex_figma_omits_fixed_counter_sizing() {
        let (_, mut archive) = clipboard_source();
        for n in archive.raw_message["nodeChanges"].as_array_mut().unwrap() {
            n.as_object_mut().unwrap().remove("stackCounterSizing");
        }
        let (doc, raw) = decode_clipboard_message(&archive);
        let clip = export_nodes_to_figma_clipboard(&doc, &["20:300".into()], Some(&raw)).unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        let root = find_node(&pasted, "20:300").unwrap();
        assert_eq!(root.auto_layout.as_ref().unwrap().counter_sizing, "FIXED");
    }

    #[test]
    fn clipboard_complex_dashboard_coordinates_follow_auto_layout() {
        let (doc, _) = clipboard_source();
        let sidebar = find_node(&doc, "20:300").unwrap().children.first().unwrap();
        for pair in sidebar.children.windows(2) {
            let gap = sidebar.auto_layout.as_ref().unwrap().spacing;
            assert_eq!(pair[1].y, pair[0].y + pair[0].height + gap);
        }
        for i in 0..3 {
            let card = find_node(&doc, &format!("20:{}", 351 + i)).unwrap();
            assert_eq!(card.x, 331.5 * i as f64);
            let value = &card.children[1];
            assert_eq!(card.children[2].y, value.y + value.height + card.auto_layout.as_ref().unwrap().spacing);
        }
    }

    #[test]
    fn clipboard_complex_open_curve_matches_figma_saved_stroke_outline() {
        let (doc, mut raw) = clipboard_source();
        let curve = find_node(&doc, "20:410").unwrap();
        // The saved .fig has a filled outline in addition to the centerline.
        // Reuse a closed commands blob to stand in for that derived geometry.
        let changes = raw.raw_message["nodeChanges"].as_array_mut().unwrap();
        let outline = changes.iter().find(|n| n["name"] == "BrandMark").unwrap()["fillGeometry"].clone();
        assert!(outline[0]["commandsBlob"].is_number());
        let n = changes.iter_mut().find(|n| n["name"] == "TrendCurveVector").unwrap();
        n["strokeGeometry"] = outline;
        let (saved, _) = decode_clipboard_message(&raw);
        let path = &find_node(&saved, "20:410").unwrap().vector_paths[0];
        assert_eq!(path.data, curve.vector_paths[0].data);
        assert_eq!(path.stroke_cap.as_deref(), Some("ROUND"));
        assert_eq!(path.stroke_join.as_deref(), Some("ROUND"));
        assert!(path.is_stroke);
    }

    #[test]
    fn clipboard_complex_dashboard_keeps_open_curve_and_rotated_card() {
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:300".into()], Some(&archive)).unwrap();
        let (pasted, raw) =
            crate::figma::parser::parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let curve = find_node(&pasted, "20:410").unwrap();
        assert!(curve.vector_paths[0].is_stroke);
        assert_eq!(curve.vector_paths[0].data, find_node(&doc, "20:410").unwrap().vector_paths[0].data);
        let wire = raw.raw_message["nodeChanges"].as_array().unwrap().iter()
            .find(|n| n["name"] == "TrendCurveVector").unwrap();
        assert_eq!(wire["strokeCap"], "ROUND");
        assert_eq!(wire["strokeJoin"], "ROUND");
        assert_eq!(find_node(&pasted, "20:421").unwrap().rotation, -3.5);
        let number = find_node(&pasted, "20:423").unwrap().text.as_ref().unwrap();
        assert_eq!((&*number.font_family, &*number.font_style), ("Inter", "Semi Bold"));
    }

    #[test]
    fn new_text_preserves_the_weight_and_italic_of_the_same_run() {
        let (doc, _) = clipboard_source();
        let mut greeting = find_node(&doc, "20:113").unwrap().clone();
        greeting.text.as_mut().unwrap().styled_segments[0].italic = Some(true);
        let mut change = json!({"textData":{"characters":greeting.text.as_ref().unwrap().characters}});
        write_new_details(&mut change, &greeting, &build_figma_compatible_schema());
        let parsed = crate::figma::parser::text_style(&change, &HashMap::new());
        let part = &parsed.styled_segments[0];
        assert_eq!((part.font_weight, part.italic), (Some(700), Some(true)));
    }

    #[test]
    fn clipboard_keeps_rich_text_images_fonts_and_vector_geometry() {
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:100".into()], Some(&archive)).unwrap();
        let (meta, _) = crate::figma::kiwi::extract_figma_clipboard_bytes(&clip.html).unwrap();
        assert!(meta.unwrap()["fileKey"]
            .as_str()
            .unwrap()
            .starts_with("figmify-"));
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        assert_eq!(pasted.name, "Home · Conta Digital");
        assert_eq!(pasted.pages[0].children.len(), 1);
        let avatar = find_node(&pasted, "20:112").unwrap();
        let hash = avatar.fills[0].image_hash.as_ref().unwrap();
        assert_eq!(pasted.images[hash], doc.images[hash]);
        let title = find_node(&pasted, "20:160").unwrap().text.as_ref().unwrap();
        assert_eq!(title.font_style, "Semi Bold");
        assert_eq!(title.font_weight, 600);
        assert_eq!(title.characters, "Últimas movimentações");
        let greeting = find_node(&pasted, "20:113").unwrap().text.as_ref().unwrap();
        // Base style applies to “Olá, ”. Only “Guilherme” has an override.
        assert_eq!(greeting.styled_segments.len(), 1);
        let emphasis = &greeting.styled_segments[0];
        assert_eq!((emphasis.start, emphasis.end), (5, 14));
        assert_eq!(emphasis.font_weight, Some(700));
        assert_eq!(emphasis.color.as_ref().unwrap().to_hex(), "#EC7000");
        let icon = find_node(&pasted, "20:125").unwrap();
        assert!(icon.vector_network.is_some());
        assert!(!icon.vector_paths.is_empty());
    }

    #[test]
    fn clipboard_preserves_icon_cutout_and_quick_action_layout() {
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:100".into()], Some(&archive)).unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        let pix = find_node(&pasted, "20:141").unwrap();
        let net = pix.vector_network.as_ref().unwrap();
        let loops = &net.regions[0].loops;
        assert_eq!(loops.len(), 2);
        let signed_area = |indices: &[usize]| {
            indices
                .iter()
                .map(|&i| {
                    let edge = &net.segments[i];
                    let a = &net.vertices[edge.start];
                    let b = &net.vertices[edge.end];
                    a.x * b.y - a.y * b.x
                })
                .sum::<f64>()
        };
        assert!(signed_area(&loops[0]) * signed_area(&loops[1]) < 0.0);
        let row = find_node(&pasted, "20:130").unwrap();
        for (i, tile) in row.children.iter().enumerate() {
            let expected_x = i as f64 * (row.width - tile.width) / 3.0;
            assert!((tile.x - expected_x).abs() < 0.001);
            let icon = &tile.children[0];
            let label = &tile.children[1];
            assert_eq!(label.y - icon.y - icon.height, 8.0);
            assert_eq!(icon.y, tile.height - label.y - label.height);
        }
    }

    #[test]
    fn clipboard_keeps_translucent_fills_strokes_and_embedded_images() {
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let (doc, source) = clipboard_source();
        let clip = export_nodes_to_figma_clipboard(
            &doc,
            &["20:114".into(), "20:112".into()],
            Some(&source),
        )
        .unwrap();
        let (pasted, raw) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let badge = find_node(&pasted, "20:114").unwrap();
        for (paint, opacity) in [(&badge.fills[0], 0.18), (&badge.strokes[0], 0.45)] {
            assert_eq!(paint.color.as_ref().unwrap().a, 1.0);
            assert!((paint.opacity - opacity).abs() < 1e-6);
        }
        let avatar = raw.raw_message["nodeChanges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == "UserAvatar")
            .unwrap();
        let paint = &avatar["fillPaints"][0];
        let index = paint["image"]["dataBlob"].as_u64().unwrap() as usize;
        let png = base64::engine::general_purpose::STANDARD
            .decode(raw.raw_message["blobs"][index]["bytes"].as_str().unwrap())
            .unwrap();
        let digest = crate::figma::compat::sha1_bytes(&png);
        assert_eq!(
            paint["image"]["hash"],
            base64::engine::general_purpose::STANDARD.encode(digest)
        );
    }

    #[test]
    fn clipboard_full_frame_preserves_landscape_image_and_crop_after_recopy() {
        use crate::figma::compat::{encode_png_rgba, sha1_bytes};
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        use base64::engine::general_purpose::STANDARD;

        let (_, mut archive) = clipboard_source();
        let png = encode_png_rgba(160, 96, &[10, 40, 220, 255].repeat(160 * 96)).unwrap();
        let blobs = archive.raw_message["blobs"].as_array_mut().unwrap();
        let index = blobs.len();
        blobs.push(json!({"bytes":STANDARD.encode(&png)}));
        let image =
            json!({"name":"foto.png", "hash":STANDARD.encode(sha1_bytes(&png)), "dataBlob":index});
        let avatar = archive.raw_message["nodeChanges"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|n| n["name"] == "UserAvatar")
            .unwrap();
        avatar["fillPaints"][0] = json!({
            "type":"IMAGE", "image":image, "visible":true, "opacity":0.625,
            "imageScaleMode":"FIT", "originalImageWidth":160, "originalImageHeight":96,
            "scale":0.75, "rotation":0.5,
            "transform":{"m00":0.5,"m01":0.,"m02":0.25,"m10":0.,"m11":1.,"m12":0.}
        });
        let (mut doc, mut archive) = decode_clipboard_message(&archive);
        for _ in 0..2 {
            let clip =
                export_nodes_to_figma_clipboard(&doc, &["20:100".into()], Some(&archive)).unwrap();
            assert_eq!(clip.node_count, 43);
            (doc, archive) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
            let raw = &archive.raw_message;
            let avatar = raw["nodeChanges"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["name"] == "UserAvatar")
                .unwrap();
            let paint = &avatar["fillPaints"][0];
            assert_eq!(paint["originalImageWidth"], 160);
            assert_eq!(paint["originalImageHeight"], 96);
            assert_eq!(paint["image"]["name"], "foto.png");
            assert_eq!(paint["scale"], 0.75);
            assert_eq!(paint["rotation"], 0.5);
            assert_eq!(paint["opacity"], 0.625);
            assert_eq!(paint["imageScaleMode"], "FIT");
            assert_eq!(paint["transform"]["m02"], 0.25);
            let i = paint["image"]["dataBlob"].as_u64().unwrap() as usize;
            assert_eq!(raw["blobs"][i]["bytes"], STANDARD.encode(&png));
        }
    }

    fn decode_clipboard_message(raw: &RawFigArchive) -> (ParsedFigDocument, RawFigArchive) {
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let payload = encode_kiwi_canvas_payload(
            &raw.schema,
            Some(&raw.raw_schema_deflated),
            &raw.root_name,
            &raw.magic,
            raw.figma_version,
            false,
            &raw.raw_message,
        )
        .unwrap();
        let html = format!(
            "<!--(figma){}(/figma)-->",
            base64::engine::general_purpose::STANDARD.encode(payload)
        );
        parse_figma_clipboard_with_archive(&html, None).unwrap()
    }

    #[test]
    fn clipboard_embedded_image_without_hash_stays_linked_to_its_layer() {
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:112".into()], Some(&archive)).unwrap();
        let (_, mut raw) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
        let avatar = raw.raw_message["nodeChanges"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|n| n["name"] == "UserAvatar")
            .unwrap();
        avatar["fillPaints"][0]["image"]
            .as_object_mut()
            .unwrap()
            .remove("hash");
        let (incoming, original) = decode_clipboard_message(&raw);
        let expected = find_node(&doc, "20:112").unwrap().fills[0]
            .image_hash
            .as_ref()
            .unwrap();
        assert_eq!(
            find_node(&incoming, "20:112").unwrap().fills[0]
                .image_hash
                .as_ref(),
            Some(expected)
        );
        let clip = export_nodes_to_figma_clipboard(&incoming, &["20:112".into()], Some(&original))
            .unwrap();
        let pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        assert_eq!(pasted.images[expected], doc.images[expected]);
    }

    #[test]
    fn clipboard_text_is_editable_and_has_renderable_glyphs_after_recopy() {
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let (mut doc, mut archive) = clipboard_source();
        for _ in 0..2 {
            let clip =
                export_nodes_to_figma_clipboard(&doc, &["20:160".into()], Some(&archive)).unwrap();
            (doc, archive) = parse_figma_clipboard_with_archive(&clip.html, None).unwrap();
            let raw = &archive.raw_message;
            let title = raw["nodeChanges"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["name"] == "SectionTitle")
                .unwrap();
            assert_eq!(title["type"], "TEXT");
            assert_eq!(title["textData"]["characters"], "Últimas movimentações");
            let layout = &title["derivedTextData"];
            let glyphs = layout["glyphs"].as_array().unwrap();
            assert_eq!(glyphs.len(), "Últimas movimentações".chars().count());
            assert!(layout["baselines"][0]["width"].as_f64().unwrap() > 100.);
            for glyph in glyphs {
                let index = glyph["commandsBlob"].as_u64().unwrap() as usize;
                let commands = raw["blobs"][index]["bytes"].as_str().unwrap();
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(commands)
                    .unwrap();
                if glyph["firstCharacter"] != 7 {
                    assert!(bytes.contains(&1) && bytes.len() > 20);
                }
            }
        }
    }

    #[test]
    fn copying_one_vector_rebases_only_its_two_blobs() {
        use crate::figma::parser::parse_figma_clipboard_with_archive;
        let (doc, archive) = clipboard_source();
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:125".into()], Some(&archive)).unwrap();
        let (pasted, raw) =
            parse_figma_clipboard_with_archive(&clip.html, Some("Ícone".into())).unwrap();
        assert_eq!(pasted.name, "Ícone");
        assert!(pasted.images.is_empty());
        assert_eq!(raw.raw_message["blobs"].as_array().unwrap().len(), 2);
        let icon = find_node(&pasted, "20:125").unwrap();
        assert!(icon.vector_network.is_some());
        assert_eq!(
            icon.vector_paths[0].data,
            find_node(&doc, "20:125").unwrap().vector_paths[0].data
        );
    }

    #[test]
    fn desktop_hash_only_clipboard_resolves_just_the_matching_open_image() {
        use crate::figma::image_recovery::supply_from_opened_fig;
        let (mut doc, archive) = clipboard_source();
        let bytes = std::mem::take(&mut doc.images);
        let clip =
            export_nodes_to_figma_clipboard(&doc, &["20:112".into()], Some(&archive)).unwrap();
        let mut pasted = parse_figma_clipboard(&clip.html, None).unwrap();
        assert!(pasted.images.is_empty());
        doc.images = bytes;
        doc.images.insert("not-selected".into(), "ignored".into());
        supply_from_opened_fig(&mut pasted, &doc);
        let hash = pasted.pages[0].children[0].fills[0]
            .image_hash
            .as_ref()
            .unwrap();
        assert_eq!(pasted.images.len(), 1);
        assert_eq!(pasted.images[hash], doc.images[hash]);

        // A hash-only selection saved as a .fig may be reopened before its source.
        pasted.role = DocumentRole::Screen;
        pasted.images.clear();
        supply_from_opened_fig(&mut pasted, &doc);
        assert_eq!(pasted.images.len(), 1);
    }

    #[test]
    fn test_roundtrip_fig_patch_and_clipboard_export() {
        let orig_bytes = generate_sample_screen_fig().unwrap();
        let (mut doc, archive) = parse_fig_bytes_with_archive(
            &orig_bytes,
            None,
            "CheckoutDashboard.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();

        let root_frame_id = doc.pages[0].children[0].id.clone();
        let orig_child_count = doc.pages[0].children[0].children.len();

        // Edit existing frame name and add a brand-new DS Button instance
        let outcome = apply_ops_to_document(
            &mut doc,
            &[
                EditorOp::UpdateNode {
                    node_id: root_frame_id.clone(),
                    patch: NodePatch {
                        name: Some("CheckoutDashboard / Edited".into()),
                        ..Default::default()
                    },
                },
                EditorOp::InsertDsComponent {
                    parent_id: root_frame_id.clone(),
                    component_name: "LaranjaButton".into(),
                    figma_name: "Button/LaranjaPrimary".into(),
                    component_key: Some("bl:button-primary".into()),
                    x: 40.0,
                    y: 40.0,
                    width: Some(200.0),
                    height: Some(44.0),
                    primary_hex: Some("#EC7000".into()),
                    label_text: Some("Pagar com Pix".into()),
                    token_name: Some("brand/orange-500".into()),
                },
            ],
        )
        .unwrap();

        let mutated: HashSet<String> = outcome.mutated_node_ids.into_iter().collect();
        let deleted: HashSet<String> = outcome.deleted_node_ids.into_iter().collect();

        // 1. Round-Trip save to .fig bytes and re-parse!
        let saved_bytes =
            serialize_document_to_fig_bytes(&doc, Some(&archive), &mutated, &deleted).unwrap();
        let (reparsed, _) = parse_fig_bytes_with_archive(
            &saved_bytes,
            None,
            "CheckoutDashboard.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();

        let reparsed_root = &reparsed.pages[0].children[0];
        assert_eq!(reparsed_root.name, "CheckoutDashboard / Edited");
        assert_eq!(reparsed_root.children.len(), orig_child_count + 1);
        assert!(reparsed_root
            .children
            .iter()
            .any(|c| c.name == "Button/LaranjaPrimary"));

        // 2. Export the new DS button to official Figma Clipboard HTML & decode it right back!
        let new_btn_id = outcome.created_node_ids[0].clone();
        let clip = export_nodes_to_figma_clipboard(&doc, &[new_btn_id], Some(&archive)).unwrap();
        assert!(clip.html.contains("<!--(figma)"));
        assert!(clip.html.contains("<!--(figmeta)"));

        let pasted_doc = parse_figma_clipboard(&clip.html, Some("Pasted".into())).unwrap();
        assert_eq!(pasted_doc.pages[0].children.len(), 1);
        assert_eq!(pasted_doc.pages[0].children[0].name, "Button/LaranjaPrimary");
    }

    #[test]
    fn undone_edits_save_the_file_as_if_they_never_happened() {
        use crate::editor::history::EditorHistoryStore;
        use crate::editor::{execute_transaction, redo_document, undo_document, TransactionRequest};
        use crate::figma::showcase::generate_showcase_app_fig;
        use serde_json::json;

        let bytes = generate_showcase_app_fig().unwrap();
        let (original, mut archive) =
            parse_fig_bytes_with_archive(&bytes, None, "App.fig".into(), DocumentRole::Screen).unwrap();
        // Fields of the Figma schema that FigNode does not model.
        for change in archive.raw_message["nodeChanges"].as_array_mut().unwrap() {
            change["miterLimit"] = json!(7.0);
            change["exportContentsOnly"] = json!(true);
        }
        let frame = &original.pages[0].children[0];
        let (frame_id, layer_id) = (frame.id.clone(), frame.children[0].id.clone());

        let saved = |doc: &ParsedFigDocument, history: &mut EditorHistoryStore| {
            let state = history.get_or_create(&doc.id);
            let bytes = serialize_document_to_fig_bytes(
                doc, Some(&archive), &state.mutated_node_ids, &state.deleted_node_ids,
            )
            .unwrap();
            let (_, saved) = parse_fig_bytes_with_archive(&bytes, None, "App.fig".into(), DocumentRole::Screen).unwrap();
            saved.raw_message["nodeChanges"].clone()
        };
        let run = |doc: &mut ParsedFigDocument, history: &mut EditorHistoryStore, key: Option<&str>, op: serde_json::Value| {
            let request = TransactionRequest {
                doc_id: doc.id.clone(),
                label: "edit".into(),
                source: "user".into(),
                coalesce_key: key.map(str::to_owned),
                ops: vec![serde_json::from_value(op).unwrap()],
            };
            execute_transaction(doc, history, &request).unwrap();
        };
        let untouched = saved(&original, &mut EditorHistoryStore::default());

        let rename = |name: &str| json!({ "op": "update_node", "nodeId": layer_id, "patch": { "name": name } });
        let cases = [
            ("delete", vec![json!({ "op": "delete_nodes", "nodeIds": [frame_id] })], None),
            ("edit", vec![rename("Renamed")], None),
            ("duplicate", vec![json!({ "op": "duplicate_nodes", "nodeIds": [layer_id] })], None),
            ("coalesced edit", vec![rename("R"), rename("Re")], Some("name")),
        ];
        for (case, ops, key) in cases {
            let (mut doc, mut history) = (original.clone(), EditorHistoryStore::default());
            for op in ops {
                run(&mut doc, &mut history, key, op);
            }
            let edited = saved(&doc, &mut history);
            assert!(edited != untouched, "{case}: the edit must reach the file");

            undo_document(&mut doc, &mut history).unwrap();
            assert!(saved(&doc, &mut history) == untouched, "{case}: undo left traces in the file");

            redo_document(&mut doc, &mut history).unwrap();
            assert!(saved(&doc, &mut history) == edited, "{case}: redo lost the edit");
        }
    }

    #[test]
    fn test_saved_fig_satisfies_real_figma_binary_spec() {
        use crate::editor::create_blank_document;
        use crate::figma::kiwi::DefKind;
        use crate::figma::showcase::{generate_showcase_app_fig, generate_showcase_ds_fig};
        use std::io::Read;

        // Test 1: Showcase LaranjaPayApp.fig edited + inserted DS Button + saved
        let orig_app = generate_showcase_app_fig().unwrap();
        let (mut app_doc, app_archive) = parse_fig_bytes_with_archive(
            &orig_app,
            None,
            "LaranjaPayApp.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();
        let home_id = app_doc.pages[0].children[0].id.clone();
        let outcome = apply_ops_to_document(
            &mut app_doc,
            &[EditorOp::InsertDsComponent {
                parent_id: home_id.clone(),
                component_name: "LaranjaButton".into(),
                figma_name: "LaranjaButton/Extra".into(),
                component_key: Some("bl:btn:primary-md".into()),
                x: 20.0,
                y: 20.0,
                width: Some(180.0),
                height: Some(44.0),
                primary_hex: Some("#EC7000".into()),
                label_text: Some("Botão Novo".into()),
                token_name: Some("color/brand/primary".into()),
            }],
        )
        .unwrap();
        let mutated: HashSet<String> = outcome.mutated_node_ids.into_iter().collect();
        let deleted: HashSet<String> = outcome.deleted_node_ids.into_iter().collect();
        let saved_app =
            serialize_document_to_fig_bytes(&app_doc, Some(&app_archive), &mutated, &deleted)
                .unwrap();

        // Test 2: Brand-new document created from scratch
        let blank_doc = create_blank_document("FreshDesign.fig".into(), DocumentRole::Screen, Some("mobile"));
        let saved_blank =
            serialize_document_to_fig_bytes(&blank_doc, None, &HashSet::new(), &HashSet::new())
                .unwrap();

        // Test 3: Design System LaranjaPayDS.fig (with Variables & Component Sets)
        let saved_ds = generate_showcase_ds_fig().unwrap();

        for (label, bytes) in [
            ("LaranjaPayApp.fig", &saved_app),
            ("FreshDesign.fig", &saved_blank),
            ("LaranjaPayDS.fig", &saved_ds),
        ] {
            // 1. Inspect raw ZIP structure
            let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
            let mut has_canvas = false;
            let mut has_meta = false;
            let mut has_thumb = false;
            for i in 0..zip.len() {
                let mut f = zip.by_index(i).unwrap();
                let name = f.name().to_string();
                let mut buf = Vec::new();
                f.read_to_end(&mut buf).unwrap();
                if name == "canvas.fig" {
                    has_canvas = true;
                    assert_eq!(&buf[0..8], b"fig-kiwi", "{}: bad magic", label);
                    let ver = u32::from_le_bytes(buf[8..12].try_into().unwrap());
                    assert_eq!(ver, FIGMA_VERSION_V101, "{}: expected version 101", label);
                    // Chunk 0 must be exact embedded Figma v101 schema
                    let c0_len = u32::from_le_bytes(buf[12..16].try_into().unwrap()) as usize;
                    assert_eq!(
                        &buf[16..16 + c0_len],
                        FIGMA_SCHEMA_V101_DEFLATED,
                        "{}: Chunk 0 must match authentic Figma v101 schema verbatim",
                        label
                    );
                    // Chunk 1 must be valid single-shot Zstandard WITH Frame_Content_Size
                    // (required by Figma Desktop's `ZSTD_getFrameContentSize()` importer!)
                    let c1_off = 16 + c0_len + 4;
                    assert_eq!(
                        &buf[c1_off..c1_off + 4],
                        &[0x28, 0xB5, 0x2F, 0xFD],
                        "{}: Chunk 1 must be zstd",
                        label
                    );
                    let fhd = buf[c1_off + 4];
                    let has_fcs = (fhd & 0x20) != 0 || (fhd >> 6) != 0;
                    assert!(
                        has_fcs,
                        "{}: Chunk 1 zstd Frame_Header_Descriptor {:#x} missing Frame_Content_Size!",
                        label,
                        fhd
                    );
                } else if name == "meta.json" {
                    has_meta = true;
                    let m: Value = serde_json::from_slice(&buf).unwrap();
                    assert!(m["client_meta"]["background_color"].is_object(), "{}", label);
                    assert!(m["client_meta"]["thumbnail_size"].is_object(), "{}", label);
                    assert!(m["client_meta"]["render_coordinates"].is_object(), "{}", label);
                    assert!(m["developer_related_links"].is_array(), "{}", label);
                    assert!(m["exported_at"].is_string(), "{}", label);
                } else if name == "thumbnail.png" {
                    has_thumb = true;
                    assert_eq!(&buf[0..8], &[137, 80, 78, 71, 13, 10, 26, 10], "{}", label);
                } else if name.starts_with("images/") && !f.is_dir() {
                    assert!(!name.ends_with(".svg"), "{}: SVG not allowed in images/", label);
                    let hash_part = name.trim_start_matches("images/");
                    assert_eq!(hash_part.len(), 40, "{}: image hash must be 40-char sha1", label);
                    assert_eq!(&buf[0..8], &[137, 80, 78, 71, 13, 10, 26, 10], "{}", label);
                }
            }
            assert!(has_canvas && has_meta && has_thumb, "{}: missing required ZIP entry", label);

            // 2. Inspect decoded Kiwi Schema & Message invariants
            let (reparsed, arch) = parse_fig_bytes_with_archive(
                bytes,
                None,
                label.into(),
                DocumentRole::Screen,
            )
            .unwrap();

            // Verify critical real-Figma Struct layouts
            let font_def = arch.schema.definitions.iter().find(|d| d.name == "FontName").unwrap();
            assert_eq!(font_def.kind, DefKind::Struct);
            assert_eq!(font_def.fields.len(), 3); // family, style, postscript

            let num_def = arch.schema.definitions.iter().find(|d| d.name == "Number").unwrap();
            assert_eq!(num_def.kind, DefKind::Struct);
            assert_eq!(num_def.fields.len(), 2); // value, units

            let cs_def = arch.schema.definitions.iter().find(|d| d.name == "ColorStop").unwrap();
            assert_eq!(cs_def.kind, DefKind::Struct);

            let img_def = arch.schema.definitions.iter().find(|d| d.name == "Image").unwrap();
            assert_eq!(img_def.fields[0].type_id, -2); // byte[]
            assert!(img_def.fields[0].is_array);

            // Verify root Message fields
            assert_eq!(arch.raw_message["type"], "NODE_CHANGES", "{}", label);
            assert_eq!(arch.raw_message["sessionID"], 0, "{}", label);

            // Verify EVERY NodeChange has phase == CREATED, DOCUMENT is at 0:0,
            // and ZERO dangling INSTANCE nodes exist on the wire
            let ncs = arch.raw_message["nodeChanges"].as_array().unwrap();
            let doc_node = ncs.iter().find(|n| n["type"] == "DOCUMENT").unwrap();
            assert_eq!(doc_node["guid"]["sessionID"], 0, "{}", label);
            assert_eq!(doc_node["guid"]["localID"], 0, "{}", label);

            let local_syms: HashSet<String> = ncs
                .iter()
                .filter(|n| n["type"] == "SYMBOL")
                .filter_map(|n| guid_value_to_string(&n["guid"]))
                .collect();

            let mut seen_parent_pos: HashSet<(String, String)> = HashSet::new();
            for nc in ncs {
                assert_eq!(nc["phase"], "CREATED", "{}: node missing phase=CREATED", label);
                if let Some(pi) = nc.get("parentIndex") {
                    let pid = guid_value_to_string(&pi["guid"]).unwrap();
                    let pos = pi["position"].as_str().unwrap().to_string();
                    assert!(
                        seen_parent_pos.insert((pid.clone(), pos.clone())),
                        "{}: duplicate sibling position '{}' under parent {}",
                        label,
                        pos,
                        pid
                    );
                }
                if let Some(ck) = nc.get("componentKey").and_then(|v| v.as_str()) {
                    assert!(
                        ck.len() == 40 && ck.chars().all(|c| c.is_ascii_hexdigit()),
                        "{}: non-40-hex synthetic componentKey '{}' leaked onto NodeChange wire",
                        label,
                        ck
                    );
                }
                if nc["type"] == "CANVAS" {
                    assert_eq!(nc["parentIndex"]["guid"]["sessionID"], 0, "{}", label);
                    assert_eq!(nc["parentIndex"]["guid"]["localID"], 0, "{}", label);
                }
                if nc["type"] == "INSTANCE" {
                    let sid = guid_value_to_string(&nc["symbolData"]["symbolID"]).unwrap();
                    assert!(local_syms.contains(&sid), "{}: dangling INSTANCE symbolID {}", label, sid);
                }
                if nc["type"] == "ELLIPSE" {
                    assert!(
                        nc.get("cornerRadius").is_none(),
                        "{}: ELLIPSE should not emit cornerRadius",
                        label
                    );
                    assert!(
                        nc.get("arcData").is_some(),
                        "{}: ELLIPSE must include arcData",
                        label
                    );
                }
                if nc["type"] == "VECTOR" {
                    assert!(
                        nc.get("vectorData")
                            .and_then(|vd| vd.get("vectorNetworkBlob"))
                            .is_some(),
                        "{}: VECTOR '{}' must include vectorData.vectorNetworkBlob",
                        label,
                        nc["name"]
                    );
                }
                if nc["type"] == "VARIABLE" || nc["type"] == "VARIABLE_SET" {
                    // Must live inside Internal Only Canvas, NEVER directly under DOCUMENT (0:0)
                    let pid = guid_value_to_string(&nc["parentIndex"]["guid"]).unwrap();
                    assert_ne!(pid, "0:0", "{}: VARIABLE directly under 0:0", label);
                }
            }

            // Confirm Figmify still sees clean visible pages (Internal Only Canvas filtered out!)
            assert!(!reparsed.pages.is_empty());
            assert!(reparsed.pages.iter().all(|p| p.name != "Internal Only Canvas"));
        }

        // Confirm Figmify restored the newly inserted DS button as a real INSTANCE on reload!
        let (reloaded_app, _) = parse_fig_bytes_with_archive(
            &saved_app,
            None,
            "LaranjaPayApp.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();
        assert_eq!(reloaded_app.pages.len(), 3);
        let extra_btn = reloaded_app.pages[0].children[0]
            .children
            .iter()
            .find(|c| c.name == "LaranjaButton/Extra")
            .unwrap();
        assert_eq!(extra_btn.node_type, "INSTANCE");
        assert_eq!(
            extra_btn.component_key.as_deref(),
            Some("bl:btn:primary-md")
        );

        // Verify exact WorkspaceState -> save_document_to_fig_file path for a multi-page archive
        let ws = crate::workspace::WorkspaceState::legacy_fixture();
        let default_app = ws
            .documents
            .iter()
            .find(|d| d.role == DocumentRole::Screen)
            .expect("fixture screen document must exist");
        let default_arch = ws.raw_archives.get(&default_app.id);
        let ws_saved = serialize_document_to_fig_bytes_with_thumbnail(
            default_app,
            default_arch,
            &HashSet::new(),
            &HashSet::new(),
            None,
        )
        .unwrap();
        let (ws_reparsed, _) = parse_fig_bytes_with_archive(
            &ws_saved,
            None,
            "LaranjaPayApp.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();
        assert_eq!(ws_reparsed.pages.len(), 3);
    }

    #[test]
    fn roundtrip_preserves_new_and_mutated_variables_and_consumption_map() {
        use crate::editor::create_blank_document;
        use crate::figma::parser::{RawFigmaVariable, VariableCollection, VariableMode};

        // 1. Brand-new document (no archive) with 2 collections + bound_variables + active_modes
        let mut doc = create_blank_document("Vars.fig".into(), DocumentRole::DesignSystem, Some("desktop"));
        doc.variable_collections = vec![
            VariableCollection {
                id: "10:1".into(),
                name: "Theme".into(),
                default_mode_id: "10:11".into(),
                modes: vec![
                    VariableMode { mode_id: "10:11".into(), name: "Light".into() },
                    VariableMode { mode_id: "10:12".into(), name: "Dark".into() },
                ],
            },
            VariableCollection {
                id: "10:2".into(),
                name: "Style".into(),
                default_mode_id: "10:21".into(),
                modes: vec![
                    VariableMode { mode_id: "10:21".into(), name: "Vega".into() },
                    VariableMode { mode_id: "10:22".into(), name: "Lyra".into() },
                ],
            },
        ];
        doc.variables = vec![
            RawFigmaVariable {
                id: "10:101".into(),
                doc_id: doc.id.clone(),
                name: "color/background".into(),
                collection_id: "10:1".into(),
                collection_name: "Theme".into(),
                value_type: "COLOR".into(),
                value: json!("#FFFFFF"),
                mode_values: HashMap::from([
                    ("10:11".into(), json!("#FFFFFF")),
                    ("10:12".into(), json!("#09090B")),
                ]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "10:201".into(),
                doc_id: doc.id.clone(),
                name: "radius/control".into(),
                collection_id: "10:2".into(),
                collection_name: "Style".into(),
                value_type: "FLOAT".into(),
                value: json!(8.0),
                mode_values: HashMap::from([
                    ("10:21".into(), json!(8.0)),
                    ("10:22".into(), json!(0.0)),
                ]),
                color_formulas: Default::default(),
                alias_target: None,
            },
        ];
        let frame = &mut doc.pages[0].children[0];
        frame.bound_variables.insert("cornerRadius".into(), "radius/control".into());
        frame.active_modes.insert("10:1".into(), "10:12".into());
        frame.active_modes.insert("10:2".into(), "10:22".into());

        let bytes = serialize_document_to_fig_bytes(&doc, None, &HashSet::new(), &HashSet::new()).unwrap();
        let (mut parsed, archive) =
            parse_fig_bytes_with_archive(&bytes, None, "Vars.fig".into(), DocumentRole::DesignSystem).unwrap();

        assert_eq!(parsed.variable_collections.len(), 2);
        assert_eq!(parsed.variables.len(), 2);
        let parsed_frame = &parsed.pages[0].children[0];
        assert_eq!(parsed_frame.bound_variables.get("cornerRadius").map(String::as_str), Some("radius/control"));
        assert_eq!(parsed_frame.active_modes.len(), 2);

        // 2. Archived document: mutate one variable color & save losslessly
        let var_id = parsed.variables.iter().find(|v| v.name == "color/background").unwrap().id.clone();
        let bg = parsed.variables.iter_mut().find(|v| v.id == var_id).unwrap();
        bg.value = json!("#F4F4F5");
        for val in bg.mode_values.values_mut() {
            *val = json!("#F4F4F5");
        }
        let mutated = HashSet::from([var_id]);
        let resaved = serialize_document_to_fig_bytes(&parsed, Some(&archive), &mutated, &HashSet::new()).unwrap();
        let (reparsed, _) =
            parse_fig_bytes_with_archive(&resaved, None, "Vars.fig".into(), DocumentRole::DesignSystem).unwrap();
        let reparsed_bg = reparsed.variables.iter().find(|v| v.name == "color/background").unwrap();
        assert_eq!(reparsed_bg.value.as_str(), Some("#F4F4F5"));
    }

    #[test]
    fn variable_value_to_kiwi_preserves_variable_alias_instead_of_black() {
        let alias = json!({ "alias": { "guid": { "sessionID": 10, "localID": 200 } } });
        let encoded = variable_value_to_kiwi("COLOR", &alias);
        assert_eq!(encoded["dataType"], "ALIAS");
        assert_eq!(encoded["resolvedDataType"], "COLOR");
        assert_eq!(encoded["value"]["alias"]["guid"]["sessionID"], 10);
        assert_eq!(encoded["value"]["alias"]["guid"]["localID"], 200);
    }
}
