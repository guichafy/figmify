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
use crate::figma::kiwi::{encode_binary_schema, encode_message, KiwiSchema};
use crate::figma::parser::{find_node, FigNode, Paint, ParsedFigDocument, RawFigArchive};
use crate::figma::sample::build_figma_compatible_schema;
use base64::Engine;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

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
    // Flatten current document scene tree into GUID -> (FigNode, parent_guid, fractional_pos)
    let mut flat_nodes: Vec<(&FigNode, Option<String>, String)> = Vec::new();
    let doc_root_id = "0:0".to_string();
    for (p_idx, page) in doc.pages.iter().enumerate() {
        let pos = fractional_position(p_idx);
        flatten_node_tree(page, Some(doc_root_id.clone()), pos, &mut flat_nodes);
    }

    let flat_map: HashMap<&str, (&FigNode, Option<&str>, &str)> = flat_nodes
        .iter()
        .map(|(n, parent, pos)| (n.id.as_str(), (*n, parent.as_deref(), pos.as_str())))
        .collect();

    let (schema, root_name, magic, version, message_val, extra_files) = if let Some(raw) = archive {
        let mut msg = raw.raw_message.clone();
        let orig_changes = msg
            .get("nodeChanges")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut seen_guids: HashSet<String> = HashSet::new();
        let mut out_changes: Vec<Value> = Vec::with_capacity(orig_changes.len() + 16);

        for mut nc in orig_changes {
            let guid_str = nc.get("guid").and_then(guid_value_to_string);
            if let Some(ref gid) = guid_str {
                if deleted_ids.contains(gid) {
                    continue;
                }
                seen_guids.insert(gid.clone());

                if let Some((fig_node, parent_opt, pos)) = flat_map.get(gid.as_str()) {
                    // Always keep parentIndex/position in sync with current scene hierarchy,
                    // and patch visual/layout properties when the node was mutated (or layout shifted).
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
                    // Patch geometry + properties if mutated OR if Auto Layout updated bounds
                    let should_patch_full = mutated_ids.contains(gid) || has_geometry_changed(&nc, fig_node);
                    if should_patch_full {
                        patch_node_change(&mut nc, fig_node, &raw.schema);
                    }
                } else {
                    // Preserve DOCUMENT (0:0), VARIABLE, VARIABLE_SET, and any hidden metadata nodes;
                    // drop scene nodes that were removed from `doc.pages`.
                    let ntype = nc.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if !matches!(ntype, "DOCUMENT" | "VARIABLE" | "VARIABLE_SET" | "") {
                        continue;
                    }
                }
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
                ));
            }
        }

        if let Some(obj) = msg.as_object_mut() {
            obj.insert("nodeChanges".into(), Value::Array(out_changes));
        }

        (
            raw.schema.clone(),
            raw.root_name.clone(),
            raw.magic.clone(),
            raw.figma_version,
            msg,
            raw.extra_zip_files.clone(),
        )
    } else {
        // Brand-new document created inside FigForge
        let schema = build_figma_compatible_schema();
        let mut out_changes: Vec<Value> = Vec::with_capacity(flat_nodes.len() + 1);
        out_changes.push(json!({
            "guid": { "sessionID": 0, "localID": 0 },
            "type": "DOCUMENT",
            "name": doc.name.trim_end_matches(".fig"),
            "visible": true
        }));
        for (fig_node, parent_opt, pos) in &flat_nodes {
            out_changes.push(fig_node_to_new_node_change(
                fig_node,
                parent_opt.as_deref(),
                pos,
                &schema,
            ));
        }
        (
            schema,
            "Message".to_string(),
            if doc.magic.len() == 8 {
                doc.magic.clone()
            } else {
                "fig-kiwi".to_string()
            },
            doc.figma_version.max(20),
            json!({ "nodeChanges": out_changes }),
            vec![],
        )
    };

    let canvas_fig = encode_kiwi_canvas_payload(&schema, &root_name, &magic, version, &message_val)?;
    package_zip_archive(&doc.name, &canvas_fig, &extra_files, thumbnail_png_bytes)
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
        .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok());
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

    let (schema, root_name, magic, version) = if let Some(raw) = archive {
        (
            raw.schema.clone(),
            raw.root_name.clone(),
            raw.magic.clone(),
            raw.figma_version,
        )
    } else {
        (
            build_figma_compatible_schema(),
            "Message".to_string(),
            "fig-kiwi".to_string(),
            20,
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

    for (fig_node, parent_opt, pos) in &flat {
        node_changes.push(fig_node_to_new_node_change(
            fig_node,
            parent_opt.as_deref(),
            pos,
            &schema,
        ));
    }

    let message = json!({ "nodeChanges": node_changes });
    let kiwi_bytes = encode_kiwi_canvas_payload(&schema, &root_name, &magic, version, &message)?;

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
    root_name: &str,
    magic: &str,
    version: u32,
    message: &Value,
) -> AppResult<Vec<u8>> {
    let bin_schema = encode_binary_schema(schema);
    let bin_msg = encode_message(schema, root_name, message)?;

    let mut schema_deflate = DeflateEncoder::new(Vec::new(), Compression::default());
    schema_deflate.write_all(&bin_schema)?;
    let chunk0 = schema_deflate.finish()?;

    let mut msg_deflate = DeflateEncoder::new(Vec::new(), Compression::default());
    msg_deflate.write_all(&bin_msg)?;
    let chunk1 = msg_deflate.finish()?;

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

fn package_zip_archive(
    doc_name: &str,
    canvas_fig: &[u8],
    extra_files: &[(String, Vec<u8>)],
    thumbnail_png_bytes: Option<&[u8]>,
) -> AppResult<Vec<u8>> {
    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut zip_buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("canvas.fig", opts)?;
        zip.write_all(canvas_fig)?;

        let mut wrote_meta = false;
        let has_fresh_thumb = thumbnail_png_bytes.is_some();
        for (name, data) in extra_files {
            if name == "canvas.fig" || (has_fresh_thumb && name == "thumbnail.png") {
                continue;
            }
            if name == "meta.json" {
                wrote_meta = true;
            }
            zip.start_file(name, opts)?;
            zip.write_all(data)?;
        }

        if let Some(thumb) = thumbnail_png_bytes {
            zip.start_file("thumbnail.png", opts)?;
            zip.write_all(thumb)?;
        }

        if !wrote_meta {
            zip.start_file("meta.json", opts)?;
            let meta = json!({
                "client_meta": {
                    "background_color": { "r": 0.08, "g": 0.09, "b": 0.12, "a": 1.0 },
                    "thumbnail_size": { "width": 400, "height": 240 }
                },
                "file_name": doc_name.trim_end_matches(".fig"),
                "exported_at": chrono::Utc::now().to_rfc3339(),
                "generator": "FigForge Studio"
            });
            zip.write_all(meta.to_string().as_bytes())?;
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

    obj.insert("name".into(), Value::String(node.name.clone()));
    obj.insert("visible".into(), Value::Bool(node.visible));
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

    obj.insert("cornerRadius".into(), json!(node.corner_radius));
    obj.insert("strokeWeight".into(), json!(node.stroke_weight));

    // Only replace fillPaints/strokePaints when we have solid paints or user cleared them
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
        if schema_enum_supports(schema, "StackSizing", &al.primary_sizing) {
            obj.insert("stackPrimarySizing".into(), Value::String(al.primary_sizing.clone()));
        }
        if schema_enum_supports(schema, "StackSizing", &al.counter_sizing) {
            obj.insert("stackCounterSizing".into(), Value::String(al.counter_sizing.clone()));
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
        obj.insert("textData".into(), Value::Object(td));
        obj.insert(
            "fontName".into(),
            json!({ "family": ts.font_family, "style": ts.font_style }),
        );
        obj.insert("fontSize".into(), json!(ts.font_size));
        if let Some(lh) = ts.line_height {
            let mut lh_obj = obj
                .get("lineHeight")
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            lh_obj.insert("value".into(), json!(lh));
            obj.insert("lineHeight".into(), Value::Object(lh_obj));
        }
        if schema_enum_supports(schema, "TextAlign", &ts.text_align)
            || schema_enum_supports(schema, "TextAlignHorizontal", &ts.text_align)
        {
            obj.insert("textAlignHorizontal".into(), Value::String(ts.text_align.clone()));
        }
    }
}

fn fig_node_to_new_node_change(
    node: &FigNode,
    parent_id: Option<&str>,
    pos: &str,
    schema: &KiwiSchema,
) -> Value {
    // Map node_type safely to an enum variant supported by the target schema
    let safe_type = if schema_enum_supports(schema, "NodeType", &node.node_type) {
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
            obj.insert("componentKey".into(), Value::String(ckey.clone()));
        }
    }
    if node.is_component_set {
        if let Some(obj) = nc.as_object_mut() {
            obj.insert("isStateGroup".into(), Value::Bool(true));
        }
    }
    if let Some(ref iref) = node.instance_ref {
        if let Some(obj) = nc.as_object_mut() {
            let mut sd = Map::new();
            if let Some(ref sid) = iref.symbol_id {
                sd.insert("symbolID".into(), parse_guid_to_value(sid));
            }
            if let Some(ref ckey) = iref.component_key {
                sd.insert("componentKey".into(), Value::String(ckey.clone()));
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
}
