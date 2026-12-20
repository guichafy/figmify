//! Lossless Round-Trip `.fig` serializer & Figma Clipboard (`fig-kiwi`) exporter.
//!
//! - When saving a `.fig` originally imported from Figma, preserves the original `KiwiSchema`,
//!   top-level `Message` fields (`blobs`, `sessionID`, etc.), untouched `NodeChange`s, `images/*`,
//!   and `thumbnail.png`, patching only mutated/created/deleted nodes.
//! - When saving a brand-new document created inside FigForge, serializes using our
//!   Figma-compatible Kiwi schema + ZIP container (`canvas.fig` + `meta.json`).
//! - Also exports selected nodes as official Figma Clipboard HTML (`<!--(figmeta)...-->` +
//!   `<!--(figma)...-->`) for copy/paste interoperability with Figma and FigForge.

use crate::error::{AppError, AppResult};
use crate::figma::compat::{
    build_figma_meta_json, generate_fallback_thumbnail_png, hex_to_bytes,
    normalize_node_changes_for_real_figma, postscript_for_font, set_figforge_plugin_data,
    sort_node_changes_by_guid,
};
use crate::figma::kiwi::{encode_binary_schema, encode_message, KiwiSchema};
use crate::figma::parser::{find_node, FigNode, Paint, ParsedFigDocument, RawFigArchive};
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
                            patch_node_change(&mut nc, fig_node, &raw.schema);
                        }
                    }
                    // Preserve untouched nodes (DOCUMENT, Internal Only Canvas, SYMBOLs, STYLEs, VARIABLEs, etc.)!
                }
                out_changes.push(nc);
            }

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
            // Brand-new document created inside FigForge — emit 100% real-Figma v101 Kiwi binary!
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
            let normalized = normalize_node_changes_for_real_figma(&out_changes);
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
                    "nodeChanges": normalized
                }),
                vec![],
            )
        };

    // Also ensure any embedded `doc.images` (data URIs) are included in `images/<hash>` even when archive is None
    let mut all_extra_files = extra_files;
    for (hash, data_uri) in &doc.images {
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
    std::fs::write(path, &bytes)?;
    Ok(SaveFigResult {
        path: path.to_string_lossy().into_owned(),
        bytes_written: bytes.len(),
        roundtrip_preserved: archive.is_some(),
    })
}

/// Export selected nodes from `doc` into official Figma Clipboard HTML (`<!--(figma)...(/figma)-->`)
/// so users can Copy in FigForge and Paste directly into Figma or back into FigForge!
pub fn export_nodes_to_figma_clipboard(
    doc: &ParsedFigDocument,
    node_ids: &[String],
    archive: Option<&RawFigArchive>,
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
        flatten_node_tree(root, Some(canvas_id.clone()), fractional_position(idx), &mut flat);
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

    let empty_symbols = HashSet::new();
    for (fig_node, parent_opt, pos) in &flat {
        node_changes.push(fig_node_to_new_node_change(
            fig_node,
            parent_opt.as_deref(),
            pos,
            &schema,
            &empty_symbols,
        ));
    }

    let normalized = normalize_node_changes_for_real_figma(&node_changes);
    let mut message = json!({ "nodeChanges": normalized });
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
        "fileKey": format!("figforge-{}", &doc.id[..doc.id.len().min(8)]),
        "pasteID": paste_id,
        "dataType": "scene"
    })
    .to_string();

    let meta_b64 = base64::engine::general_purpose::STANDARD.encode(meta_json.as_bytes());
    let buf_b64 = base64::engine::general_purpose::STANDARD.encode(&kiwi_bytes);

    let names: Vec<&str> = roots.iter().map(|n| n.name.as_str()).collect();
    let plain_text = names.join(", ");
    let html = format!(
        "<meta charset='utf-8'><div><span data-metadata=\"<!--(figmeta){}(/figmeta)-->\"></span><span data-buffer=\"<!--(figma){}(/figma)-->\"></span></div><span style=\"white-space:pre-wrap;\">{}</span>",
        meta_b64, buf_b64, plain_text
    );

    Ok(FigmaClipboardExport {
        html,
        plain_text,
        node_count: flat.len(),
    })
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
        let has_fresh_thumb = thumbnail_png_bytes.is_some();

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
                || (has_fresh_thumb && name == "thumbnail.png")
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

fn parse_guid_to_value(id: &str) -> Value {
    if let Some((s, l)) = id.split_once(':') {
        let session = s.parse::<u64>().unwrap_or(1);
        let local = l.parse::<u64>().unwrap_or(1);
        json!({ "sessionID": session, "localID": local })
    } else {
        let hash = id.bytes().fold(1u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
        json!({ "sessionID": 1, "localID": (hash % 10_000_000) + 1 })
    }
}

fn guid_value_to_string(v: &Value) -> Option<String> {
    let obj = v.as_object()?;
    let s = obj.get("sessionID")?.as_u64()?;
    let l = obj.get("localID")?.as_u64()?;
    Some(format!("{}:{}", s, l))
}

fn has_geometry_changed(nc: &Value, node: &FigNode) -> bool {
    let old_x = nc.get("transform").and_then(|t| t.get("m02")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let old_y = nc.get("transform").and_then(|t| t.get("m12")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let old_w = nc.get("size").and_then(|s| s.get("x")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let old_h = nc.get("size").and_then(|s| s.get("y")).and_then(|v| v.as_f64()).unwrap_or(0.0);
    (old_x - node.x).abs() > 0.05
        || (old_y - node.y).abs() > 0.05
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
    if curr_type == "CANVAS" || curr_type == "DOCUMENT" {
        return;
    }

    obj.insert("locked".into(), Value::Bool(node.locked));
    obj.insert("frameMaskDisabled".into(), Value::Bool(!node.clips_content));
    if node.layout_positioning == "ABSOLUTE"
        && schema_message_has_field(schema, "NodeChange", "stackPositioning")
    {
        obj.insert("stackPositioning".into(), Value::String("ABSOLUTE".into()));
    }
    obj.insert("opacity".into(), json!(node.opacity));
    obj.insert("size".into(), json!({ "x": node.width, "y": node.height }));

    // Write 2D affine transform (rotation + translation)
    let rad = node.rotation.to_radians();
    let (cos_r, sin_r) = (rad.cos(), rad.sin());
    let mut tf = Map::new();
    tf.insert("m00".into(), json!(cos_r));
    tf.insert("m01".into(), json!(-sin_r));
    tf.insert("m02".into(), json!(node.x));
    tf.insert("m10".into(), json!(sin_r));
    tf.insert("m11".into(), json!(cos_r));
    tf.insert("m12".into(), json!(node.y));
    obj.insert("transform".into(), Value::Object(tf));

    if matches!(
        curr_type.as_str(),
        "FRAME" | "RECTANGLE" | "ROUNDED_RECTANGLE" | "SYMBOL" | "INSTANCE" | "COMPONENT"
    ) {
        obj.insert("cornerRadius".into(), json!(node.corner_radius));
    } else {
        obj.remove("cornerRadius");
    }
    if curr_type == "ELLIPSE" && schema_message_has_field(schema, "NodeChange", "arcData") {
        obj.entry("arcData").or_insert_with(|| {
            json!({
                "startingAngle": 0.0,
                "endingAngle": 6.2831855,
                "innerRadius": 0.0
            })
        });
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

    // Persist fill/stroke token bindings inside real Figma's official `pluginData`
    if let Some(tok) = node.fills.first().and_then(|f| f.bound_variable.as_deref()) {
        if !tok.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
            set_figforge_plugin_data(obj, "fillToken", tok);
        }
    }
    if let Some(tok) = node.strokes.first().and_then(|s| s.bound_variable.as_deref()) {
        if !tok.is_empty() && schema_message_has_field(schema, "NodeChange", "pluginData") {
            set_figforge_plugin_data(obj, "strokeToken", tok);
        }
    }

    let fills_val = paints_to_kiwi(&node.fills, schema);
    obj.insert("fillPaints".into(), fills_val);

    let strokes_val = paints_to_kiwi(&node.strokes, schema);
    obj.insert("strokePaints".into(), strokes_val);

    if let Some(ref al) = node.auto_layout {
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
    } else if schema_enum_supports(schema, "StackMode", "NONE") {
        obj.insert("stackMode".into(), Value::String("NONE".into()));
    }

    if let Some(ref ts) = node.text {
        let mut td = obj
            .get("textData")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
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
            obj.entry("letterSpacing")
                .or_insert_with(|| json!({ "value": 0.0, "units": "PERCENT" }));
        }
        if schema_enum_supports(schema, "TextCase", "ORIGINAL") {
            obj.entry("textCase")
                .or_insert_with(|| Value::String("ORIGINAL".into()));
        }
        if schema_enum_supports(schema, "TextDecoration", "NONE") {
            obj.entry("textDecoration")
                .or_insert_with(|| Value::String("NONE".into()));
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
        if let Some(lh) = ts.line_height {
            let mut lh_obj = obj
                .get("lineHeight")
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            lh_obj.insert("value".into(), json!(lh));
            lh_obj
                .entry("units")
                .or_insert_with(|| Value::String("PIXELS".into()));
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
        if schema_enum_supports(schema, "TextAutoResize", "NONE")
            && !obj.contains_key("textAutoResize")
        {
            obj.insert("textAutoResize".into(), Value::String("NONE".into()));
        }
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
    // preserving FigForge instance metadata (`figforgeRole`, `figforgeSymbolId`, `componentKey`).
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

    if let Some(ref ckey) = node.component_key {
        if let Some(obj) = nc.as_object_mut() {
            let is_figma_sha1 = ckey.len() == 40 && ckey.chars().all(|c| c.is_ascii_hexdigit());
            if is_figma_sha1 && (safe_type == "SYMBOL" || node.is_component_set) {
                obj.insert("componentKey".into(), Value::String(ckey.clone()));
            } else if schema_message_has_field(schema, "NodeChange", "pluginData") {
                set_figforge_plugin_data(obj, "componentKey", ckey);
            } else {
                obj.insert("componentKey".into(), Value::String(ckey.clone()));
            }
        }
    }
    if node.is_component_set {
        if let Some(obj) = nc.as_object_mut() {
            obj.insert("isStateGroup".into(), Value::Bool(true));
        }
    }
    if is_external_or_nested_instance {
        if let Some(obj) = nc.as_object_mut() {
            if schema_message_has_field(schema, "NodeChange", "pluginData") {
                set_figforge_plugin_data(obj, "role", "INSTANCE");
            }
            if let Some(ref iref) = node.instance_ref {
                if let Some(ref sid) = iref.symbol_id {
                    if schema_message_has_field(schema, "NodeChange", "pluginData") {
                        set_figforge_plugin_data(obj, "symbolId", sid);
                    }
                }
                if let Some(ref ckey) = iref.component_key {
                    if schema_message_has_field(schema, "NodeChange", "pluginData") {
                        set_figforge_plugin_data(obj, "componentKey", ckey);
                    }
                }
            }
        }
    } else if let Some(ref iref) = node.instance_ref {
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

    patch_node_change(&mut nc, node, schema);
    nc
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
                if schema_message_has_field(schema, "Paint", "originalImageWidth") {
                    obj.entry("originalImageWidth").or_insert(json!(80));
                }
                if schema_message_has_field(schema, "Paint", "originalImageHeight") {
                    obj.entry("originalImageHeight").or_insert(json!(80));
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

            // Confirm FigForge still sees clean visible pages (Internal Only Canvas filtered out!)
            assert!(!reparsed.pages.is_empty());
            assert!(reparsed.pages.iter().all(|p| p.name != "Internal Only Canvas"));
        }

        // Confirm FigForge restored the newly inserted DS button as a real INSTANCE on reload!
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

        // Verify exact WorkspaceState -> save_document_to_fig_file path for default LaranjaPayApp.fig
        let ws = crate::workspace::WorkspaceState::initialize_with_showcase("laranjapay");
        let default_app = ws
            .documents
            .iter()
            .find(|d| d.role == DocumentRole::Screen)
            .expect("default LaranjaPayApp screen document must exist");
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
}
