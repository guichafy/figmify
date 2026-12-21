//! Authentic Figma `.fig` binary compatibility helpers:
//! - Pure-Rust SHA-1 (FIPS 180-4) for Figma `images/<40-hex-sha1>` asset hashing
//! - Pure-Rust RGBA PNG encoder (IHDR + zlib IDAT + IEND + CRC32) for embedded images & `thumbnail.png`
//! - Real-Figma `meta.json` generator (`client_meta`, `background_color`, `thumbnail_size`, `render_coordinates`)
//! - `NodeChange` normalizer ensuring every synthetic / Camadigo-authored `.fig` satisfies
//!   real Figma Desktop & Web import validation (`MessageType::NODE_CHANGES`, `NodePhase::CREATED`,
//!   3-field `FontName`, 2-field `Number`, `Struct ColorStop`, `Enum` types, `Internal Only Canvas`,
//!   and safe standalone serialization of cross-file `INSTANCE`s).

use crate::error::AppResult;
use base64::Engine;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;

/// Pure-Rust SHA-1 (FIPS 180-4) returning raw 20-byte digest (used by Figma for `Image.hash`).
pub fn sha1_bytes(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

pub fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    let clean = hex.trim();
    if clean.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let byte = u8::from_str_radix(&clean[i..i + 2], 16).ok()?;
        out.push(byte);
    }
    Some(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(payload);
    let checksum = crc32(&out[start..]);
    out.extend_from_slice(&checksum.to_be_bytes());
}

/// Encode raw RGBA8888 pixels (`width * height * 4` bytes) into a standard PNG byte vector.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> AppResult<Vec<u8>> {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    let row_bytes = width as usize * 4;
    for y in 0..height as usize {
        raw.push(0); // filter type 0 (None)
        let row_start = y * row_bytes;
        let row_end = (row_start + row_bytes).min(rgba.len());
        raw.extend_from_slice(&rgba[row_start..row_end]);
    }

    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
    zlib.write_all(&raw)?;
    let idat = zlib.finish()?;

    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    // Generated graphics use sRGB. Imported files retain their original bytes
    // and profiles, as Figma identifies each asset by its exact file contents.
    write_png_chunk(&mut png, b"sRGB", &[0]);
    write_png_chunk(&mut png, b"IDAT", &idat);
    write_png_chunk(&mut png, b"IEND", &[]);
    Ok(png)
}

/// Generate a crisp 80×80 PNG avatar for LaranjaPay Showcase (orange gradient + light silhouette)
/// along with its Figma 20-byte SHA-1 hash (both raw bytes -> base64 for Kiwi `Image.hash`
/// and 40-char lowercase hex for `images/<hex>`).
pub fn generate_laranja_avatar_png() -> (Vec<u8>, String, String) {
    let w = 80u32;
    let h = 80u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx_c = fx - 40.0;
            let dy_c = fy - 40.0;
            let dist_c = (dx_c * dx_c + dy_c * dy_c).sqrt();

            // Diagonal orange gradient (#EC7000 -> #7C2D12)
            let t = ((fx + fy) / 160.0).clamp(0.0, 1.0);
            let mut r = 236.0 * (1.0 - t) + 124.0 * t;
            let mut g = 112.0 * (1.0 - t) + 45.0 * t;
            let mut b = 0.0 * (1.0 - t) + 18.0 * t;
            let a = (40.5 - dist_c).clamp(0.0, 1.0) * 255.0;

            // Head circle at (40, 31) radius 14 (#FFF7ED)
            let head_d = ((fx - 40.0).powi(2) + (fy - 31.0).powi(2)).sqrt();
            if head_d < 14.5 {
                let blend = (14.5 - head_d).clamp(0.0, 1.0);
                r = r * (1.0 - blend) + 255.0 * blend;
                g = g * (1.0 - blend) + 247.0 * blend;
                b = b * (1.0 - blend) + 237.0 * blend;
            }

            // Shoulders ellipse at (40, 74) rx=24 ry=22 (#FED7AA)
            let sh_d = (((fx - 40.0) / 24.0).powi(2) + ((fy - 72.0) / 20.0).powi(2)).sqrt();
            if fy > 50.0 && sh_d < 1.04 {
                let blend = ((1.04 - sh_d) * 14.0).clamp(0.0, 1.0);
                r = r * (1.0 - blend) + 254.0 * blend;
                g = g * (1.0 - blend) + 215.0 * blend;
                b = b * (1.0 - blend) + 170.0 * blend;
            }

            let idx = ((y * w + x) * 4) as usize;
            rgba[idx] = r.round() as u8;
            rgba[idx + 1] = g.round() as u8;
            rgba[idx + 2] = b.round() as u8;
            rgba[idx + 3] = a.round() as u8;
        }
    }

    let png = encode_png_rgba(w, h, &rgba).unwrap_or_default();
    let sha = sha1_bytes(&png);
    let hex = bytes_to_hex(&sha);
    let b64 = base64::engine::general_purpose::STANDARD.encode(sha);
    (png, hex, b64)
}

/// Generate a lightweight 400×240 dark-canvas fallback `thumbnail.png` so every `.fig` archive
/// always includes a valid PNG thumbnail expected by Figma's importer.
pub fn generate_fallback_thumbnail_png() -> Vec<u8> {
    let w = 400u32;
    let h = 240u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let in_card = x >= 48 && x < 352 && y >= 32 && y < 208;
            let in_accent = x >= 68 && x < 210 && y >= 56 && y < 74;
            if in_accent {
                rgba[idx] = 236;
                rgba[idx + 1] = 112;
                rgba[idx + 2] = 0;
                rgba[idx + 3] = 255;
            } else if in_card {
                rgba[idx] = 31;
                rgba[idx + 1] = 27;
                rgba[idx + 2] = 24;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 20;
                rgba[idx + 1] = 18;
                rgba[idx + 2] = 16;
                rgba[idx + 3] = 255;
            }
        }
    }
    encode_png_rgba(w, h, &rgba).unwrap_or_default()
}

/// Authentic Figma `meta.json` structure matching real Figma Desktop exports.
pub fn build_figma_meta_json(file_name: &str) -> Vec<u8> {
    let clean_name = file_name.trim_end_matches(".fig");
    let meta = json!({
        "client_meta": {
            "background_color": {
                "r": 0.11764705882352941,
                "g": 0.11764705882352941,
                "b": 0.11764705882352941,
                "a": 1.0
            },
            "thumbnail_size": {
                "width": 400,
                "height": 240
            },
            "render_coordinates": {
                "x": 0,
                "y": 0,
                "width": 400,
                "height": 240
            }
        },
        "file_name": clean_name,
        "developer_related_links": [],
        "exported_at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    });
    serde_json::to_vec(&meta).unwrap_or_else(|_| b"{}".to_vec())
}

/// Build an authentic PostScript font name (e.g. `"Inter"`, `"SemiBold"` -> `"Inter-SemiBold"`).
pub fn postscript_for_font(family: &str, style: &str) -> String {
    let fam = family.trim().replace(' ', "");
    let sty = style.trim().replace(' ', "");
    if fam.is_empty() {
        return "Inter-Regular".into();
    }
    if sty.is_empty() {
        format!("{}-Regular", fam)
    } else {
        format!("{}-{}", fam, sty)
    }
}

fn identity_matrix() -> Value {
    json!({ "m00": 1.0, "m01": 0.0, "m02": 0.0, "m10": 0.0, "m11": 1.0, "m12": 0.0 })
}

fn guid_key(v: &Value) -> Option<String> {
    let obj = v.as_object()?;
    let s = obj.get("sessionID")?.as_u64()?;
    let l = obj.get("localID")?.as_u64()?;
    Some(format!("{}:{}", s, l))
}

fn ensure_font_name(obj: &mut Map<String, Value>) {
    if let Some(fn_val) = obj.get_mut("fontName") {
        if let Some(fn_obj) = fn_val.as_object_mut() {
            let family = fn_obj
                .get("family")
                .and_then(|v| v.as_str())
                .unwrap_or("Inter")
                .to_string();
            let mut style = fn_obj
                .get("style")
                .and_then(|v| v.as_str())
                .unwrap_or("Regular")
                .to_string();
            // Inter's Figma style is "Semi Bold", while its PostScript name
            // is "Inter-SemiBold". An unspaced style triggers Missing fonts.
            if family == "Inter" {
                for (alias, canonical) in [
                    ("SemiBold", "Semi Bold"),
                    ("ExtraBold", "Extra Bold"),
                    ("ExtraLight", "Extra Light"),
                ] {
                    if style == alias || style == format!("{alias} Italic") {
                        style = style.replacen(alias, canonical, 1);
                        fn_obj.insert("style".into(), Value::String(style.clone()));
                        break;
                    }
                }
            }
            fn_obj
                .entry("family")
                .or_insert(Value::String(family.clone()));
            fn_obj
                .entry("style")
                .or_insert(Value::String(style.clone()));
            if !fn_obj.contains_key("postscript") {
                fn_obj.insert(
                    "postscript".into(),
                    Value::String(postscript_for_font(&family, &style)),
                );
            }
        }
    }
}

fn ensure_line_height(obj: &mut Map<String, Value>) {
    if let Some(lh_val) = obj.get_mut("lineHeight") {
        if let Some(lh_obj) = lh_val.as_object_mut() {
            if !lh_obj.contains_key("units") {
                lh_obj.insert("units".into(), Value::String("PIXELS".into()));
            }
        }
    }
}

/// Preserve only user-visible strings when a detached instance loses symbolData.
pub(crate) fn symbol_text_overrides(symbol_data: &Value) -> BTreeMap<String, String> {
    let mut text = BTreeMap::new();
    if let Some(overrides) = symbol_data["symbolOverrides"].as_array() {
        for (index, entry) in overrides.iter().enumerate() {
            if let Some(value) = entry["textData"]["characters"].as_str() {
                let key = entry["name"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("text_{index}"));
                text.insert(key, value.to_owned());
            }
        }
    }
    text
}

pub(crate) fn get_figforge_plugin_data<'a>(nc: &'a Value, key: &str) -> Option<&'a str> {
    nc.get("pluginData")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|item| {
                if item.get("pluginID").and_then(|v| v.as_str()) == Some("figforge")
                    && item.get("key").and_then(|v| v.as_str()) == Some(key)
                {
                    item.get("value").and_then(|v| v.as_str())
                } else {
                    None
                }
            })
        })
}

/// Append or update a Camadigo entry inside real Figma's official `NodeChange.pluginData` array.
pub fn set_figforge_plugin_data(obj: &mut Map<String, Value>, key: &str, value: &str) {
    let entries = obj
        .entry("pluginData")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(arr) = entries.as_array_mut() else {
        return;
    };
    if let Some(existing) = arr.iter_mut().find(|item| {
        item.get("pluginID").and_then(|v| v.as_str()) == Some("figforge")
            && item.get("key").and_then(|v| v.as_str()) == Some(key)
    }) {
        if let Some(eo) = existing.as_object_mut() {
            eo.insert("value".into(), Value::String(value.to_string()));
        }
    } else {
        arr.push(json!({
            "pluginID": "figforge",
            "key": key,
            "value": value
        }));
    }
}

fn normalize_paints(val: &mut Value) -> Option<String> {
    let arr = val.as_array_mut()?;
    let mut first_bound_var: Option<String> = None;
    for p in arr.iter_mut() {
        if let Some(obj) = p.as_object_mut() {
            if let Some(bv) = obj
                .remove("boundVariable")
                .and_then(|v| v.as_str().map(|s| s.to_string()))
            {
                if first_bound_var.is_none() && !bv.is_empty() {
                    first_bound_var = Some(bv);
                }
            }
            if !obj.contains_key("blendMode") {
                obj.insert("blendMode".into(), Value::String("NORMAL".into()));
            }
            if !obj.contains_key("visible") {
                obj.insert("visible".into(), Value::Bool(true));
            }
            if !obj.contains_key("opacity") {
                obj.insert("opacity".into(), json!(1.0));
            }
            let ptype = obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("SOLID")
                .to_string();
            // Desktop resets the alpha of solid RGB colors on paste. Express
            // their combined alpha in the paint, leaving gradient stops alone.
            if ptype == "SOLID" {
                if let Some(alpha) = obj.get("color").and_then(|c| c["a"].as_f64()) {
                    let opacity = obj["opacity"].as_f64().unwrap_or(1.0);
                    obj["opacity"] = json!((alpha * opacity).clamp(0.0, 1.0));
                    obj["color"]["a"] = json!(1.0);
                }
            }
            if ptype.starts_with("GRADIENT_") && !obj.contains_key("transform") {
                obj.insert("transform".into(), identity_matrix());
            }
            if ptype == "IMAGE" {
                obj.entry("transform").or_insert_with(identity_matrix);
                obj.entry("scale").or_insert(json!(1.0));
            }
        }
    }
    first_bound_var
}

fn normalize_effects(val: &mut Value) {
    let Some(arr) = val.as_array_mut() else {
        return;
    };
    for e in arr.iter_mut() {
        if let Some(obj) = e.as_object_mut() {
            if obj.get("type").and_then(|v| v.as_str()) == Some("LAYER_BLUR") {
                obj.insert("type".into(), Value::String("FOREGROUND_BLUR".into()));
            }
            if !obj.contains_key("blendMode") {
                obj.insert("blendMode".into(), Value::String("NORMAL".into()));
            }
            if !obj.contains_key("showShadowBehindNode") {
                obj.insert("showShadowBehindNode".into(), Value::Bool(false));
            }
            if !obj.contains_key("visible") {
                obj.insert("visible".into(), Value::Bool(true));
            }
        }
    }
}

fn normalize_geometry(val: &mut Value) {
    let Some(arr) = val.as_array_mut() else {
        return;
    };
    for g in arr.iter_mut() {
        if let Some(obj) = g.as_object_mut() {
            let wr = obj
                .get("windingRule")
                .and_then(|v| v.as_str())
                .unwrap_or("NONZERO");
            let normalized = if wr.eq_ignore_ascii_case("EVENODD") || wr.eq_ignore_ascii_case("ODD") {
                "ODD"
            } else {
                "NONZERO"
            };
            obj.insert("windingRule".into(), Value::String(normalized.into()));
            if !obj.contains_key("styleID") {
                obj.insert("styleID".into(), json!(0));
            }
        }
    }
}

fn normalize_stack_size(obj: &mut Map<String, Value>, field: &str) {
    if let Some(s) = obj.get(field).and_then(|v| v.as_str()).map(|s| s.to_string()) {
        let mapped = match s.as_str() {
            "FIXED" => "FIXED",
            "RESIZE_TO_FIT" | "AUTO" | "HUG" | "FILL" => "RESIZE_TO_FIT",
            "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE" => "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE",
            _ => "FIXED",
        };
        obj.insert(field.into(), Value::String(mapped.into()));
    }
}

fn mode_string_to_guid(mode_id: &str, mode_map: &mut HashMap<String, Value>) -> Value {
    if let Some(existing) = mode_map.get(mode_id) {
        return existing.clone();
    }
    let local_id = match mode_id.to_lowercase().as_str() {
        "dark" => 1u64,
        "light" => 2u64,
        "high-contrast" | "high contrast" => 3u64,
        _ => (mode_map.len() as u64) + 10,
    };
    let g = json!({ "sessionID": 10, "localID": local_id });
    mode_map.insert(mode_id.to_string(), g.clone());
    g
}

fn infer_var_data_types(vd: &mut Map<String, Value>) {
    let Some(val) = vd.get("value").and_then(|v| v.as_object()) else {
        return;
    };
    let (dt, rdt) = if val.contains_key("colorValue") {
        ("COLOR", "COLOR")
    } else if val.contains_key("floatValue") {
        ("FLOAT", "FLOAT")
    } else if val.contains_key("boolValue") {
        ("BOOLEAN", "BOOLEAN")
    } else {
        ("STRING", "STRING")
    };
    vd.entry("dataType").or_insert(Value::String(dt.into()));
    vd.entry("resolvedDataType").or_insert(Value::String(rdt.into()));
}

/// Sort a slice of `NodeChange`s by `(guid.sessionID, guid.localID)` to strictly satisfy
/// Figma's `Message.nodeChangeOrder = "GUID"` invariant.
pub fn sort_node_changes_by_guid(nodes: &mut [Value]) {
    nodes.sort_by_key(|nc| {
        let s = nc
            .get("guid")
            .and_then(|g| g.get("sessionID"))
            .and_then(|v| v.as_u64())
            .unwrap_or(u64::MAX);
        let l = nc
            .get("guid")
            .and_then(|g| g.get("localID"))
            .and_then(|v| v.as_u64())
            .unwrap_or(u64::MAX);
        (s, l)
    });
}

// Detached inputs no longer inherit their component's text. Emit the same
// placeholder as the canvas preview, including for older Camadigo documents.
fn input_placeholder(node: &Value, local_symbols: &HashSet<String>) -> Option<Value> {
    let text = if node["type"] == "INSTANCE" {
        let data = &node["symbolData"];
        if guid_key(&data["symbolID"]).is_some_and(|id| local_symbols.contains(&id)) {
            return None;
        }
        symbol_text_overrides(data).remove("placeholder")?
    } else if node["type"] == "FRAME" && get_figforge_plugin_data(node, "role") == Some("INSTANCE") {
        let raw = get_figforge_plugin_data(node, "textOverrides")?;
        serde_json::from_str::<Value>(raw).ok()?["placeholder"].as_str()?.to_owned()
    } else {
        return None;
    };
    let width = node["size"]["x"].as_f64()?;
    let height = node["size"]["y"].as_f64()?;
    if text.is_empty() || width <= 28. || height <= 0. {
        return None;
    }
    Some(json!({
        "type": "TEXT", "name": "placeholder", "visible": true, "opacity": 1.,
        "parentIndex": { "guid": node["guid"], "position": "!" },
        "size": { "x": width - 28., "y": 20. },
        "transform": { "m00": 1., "m01": 0., "m02": 14., "m10": 0., "m11": 1., "m12": (height - 20.) / 2. },
        "fillPaints": [{ "type": "SOLID", "visible": true, "opacity": 1.,
            "color": { "r": 148./255., "g": 163./255., "b": 184./255., "a": 1. } }],
        "fontName": { "family": "Inter", "style": "Regular" },
        "fontSize": 12., "lineHeight": { "value": 20. },
        "textData": { "characters": text }
    }))
}

/// Normalize a stream of synthetic / Camadigo `NodeChange`s so the resulting `canvas.fig`
/// strictly adheres to real Figma v101 Desktop & Web import invariants while preserving full
/// Camadigo semantic metadata inside official Figma `NodeChange.pluginData`.
pub fn normalize_node_changes_for_real_figma(nodes: &[Value]) -> Vec<Value> {
    let mut local_symbols: HashSet<String> = HashSet::new();
    let mut parents_with_children: HashSet<String> = HashSet::new();
    let mut used_guids: HashSet<String> = HashSet::new();
    let mut has_internal_canvas = false;
    let mut old_doc_guid: Option<String> = None;

    for nc in nodes {
        let ntype = nc.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(gid) = nc.get("guid").and_then(guid_key) {
            used_guids.insert(gid.clone());
            if ntype == "DOCUMENT" {
                old_doc_guid = Some(gid.clone());
            }
            if ntype == "SYMBOL" {
                local_symbols.insert(gid);
            }
        }
        if ntype == "CANVAS" && nc.get("internalOnly").and_then(|v| v.as_bool()).unwrap_or(false) {
            has_internal_canvas = true;
        }
        if let Some(pid) = nc
            .get("parentIndex")
            .and_then(|pi| pi.get("guid"))
            .and_then(guid_key)
        {
            parents_with_children.insert(pid);
        }
    }

    let doc_zero_guid = json!({ "sessionID": 0, "localID": 0 });
    let internal_canvas_guid = if !used_guids.contains("0:2") {
        json!({ "sessionID": 0, "localID": 2 })
    } else {
        json!({ "sessionID": 0, "localID": 9999 })
    };
    let mut internal_child_counter: usize = 0;
    let mut mode_guid_map: HashMap<String, Value> = HashMap::new();
    let mut out: Vec<Value> = Vec::with_capacity(nodes.len() + 1);

    let mut labels = Vec::new();
    let mut next_local = 1;
    for node in nodes {
        let Some(id) = guid_key(&node["guid"]) else { continue };
        if parents_with_children.contains(&id) {
            continue;
        }
        if let Some(mut label) = input_placeholder(node, &local_symbols) {
            while !used_guids.insert(format!("1:{next_local}")) {
                next_local += 1;
            }
            label["guid"] = json!({ "sessionID": 1, "localID": next_local });
            labels.push(label);
        }
    }

    for raw in nodes.iter().chain(&labels) {
        let mut nc = raw.clone();
        let Some(obj) = nc.as_object_mut() else {
            out.push(nc);
            continue;
        };

        // 1. Every NodeChange MUST have phase = CREATED
        obj.entry("phase").or_insert(Value::String("CREATED".into()));

        let ntype = obj
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("FRAME")
            .to_string();
        let gid = obj.get("guid").and_then(guid_key).unwrap_or_default();

        // 2. Real Figma ALWAYS requires DOCUMENT at GUID 0:0 (remap children referencing old doc GUID)
        if ntype == "DOCUMENT" {
            obj.insert("guid".into(), doc_zero_guid.clone());
            obj.remove("parentIndex");
            obj.entry("visible").or_insert(Value::Bool(true));
            obj.entry("opacity").or_insert(json!(1.0));
            obj.entry("transform").or_insert_with(identity_matrix);
            obj.entry("strokeWeight").or_insert(json!(0.0));
            obj.entry("strokeAlign").or_insert(Value::String("CENTER".into()));
            obj.entry("strokeJoin").or_insert(Value::String("BEVEL".into()));
        } else {
            if let Some(ref old_doc) = old_doc_guid {
                if old_doc != "0:0" {
                    if let Some(pi) = obj.get_mut("parentIndex").and_then(|v| v.as_object_mut()) {
                        if pi.get("guid").and_then(guid_key).as_deref() == Some(old_doc.as_str()) {
                            pi.insert("guid".into(), doc_zero_guid.clone());
                        }
                    }
                }
            }
            if ntype == "CANVAS" {
                obj.entry("visible").or_insert(Value::Bool(true));
                obj.entry("opacity").or_insert(json!(1.0));
                obj.entry("transform").or_insert_with(identity_matrix);
                obj.entry("backgroundOpacity").or_insert(json!(1.0));
                obj.entry("strokeWeight").or_insert(json!(0.0));
                obj.entry("strokeAlign").or_insert(Value::String("CENTER".into()));
                obj.entry("strokeJoin").or_insert(Value::String("BEVEL".into()));
                obj.entry("backgroundColor").or_insert_with(|| {
                    json!({ "r": 0.117647, "g": 0.117647, "b": 0.117647, "a": 1.0 })
                });
                obj.entry("backgroundEnabled").or_insert(Value::Bool(true));
            }
        }

        // 3. Re-parent VARIABLE / VARIABLE_SET under Internal Only Canvas with unique fractional positions
        if (ntype == "VARIABLE" || ntype == "VARIABLE_SET") && !has_internal_canvas {
            let pos = format!("!{:03}", internal_child_counter);
            internal_child_counter += 1;
            obj.insert(
                "parentIndex".into(),
                json!({ "guid": internal_canvas_guid, "position": pos }),
            );
        }

        // Normalize VariableSetID -> { guid: GUID }
        if let Some(vsid) = obj.get("variableSetID").cloned() {
            if vsid.get("sessionID").is_some() && vsid.get("guid").is_none() {
                obj.insert("variableSetID".into(), json!({ "guid": vsid }));
            }
        }

        // Normalize variableSetModes[].id -> GUID + sortPosition
        if let Some(modes) = obj.get_mut("variableSetModes").and_then(|v| v.as_array_mut()) {
            for (idx, m) in modes.iter_mut().enumerate() {
                if let Some(mo) = m.as_object_mut() {
                    if let Some(id_str) = mo.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()) {
                        let g = mode_string_to_guid(&id_str, &mut mode_guid_map);
                        mo.insert("id".into(), g);
                    }
                    mo.entry("sortPosition")
                        .or_insert_with(|| Value::String(format!("!{:03}", idx)));
                }
            }
        }

        // Normalize variableDataValues.entries[].modeID -> GUID & VariableData types
        if let Some(entries) = obj
            .get_mut("variableDataValues")
            .and_then(|v| v.get_mut("entries"))
            .and_then(|e| e.as_array_mut())
        {
            for entry in entries.iter_mut() {
                if let Some(eo) = entry.as_object_mut() {
                    if let Some(mid_str) = eo
                        .get("modeID")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                    {
                        let g = mode_string_to_guid(&mid_str, &mut mode_guid_map);
                        eo.insert("modeID".into(), g);
                    }
                    if let Some(vd) = eo.get_mut("variableData").and_then(|v| v.as_object_mut()) {
                        infer_var_data_types(vd);
                    }
                }
            }
        }

        if let Some(vd) = obj.get_mut("variableData").and_then(|v| v.as_object_mut()) {
            infer_var_data_types(vd);
        }

        // Migrate any legacy non-schema Camadigo fields into official Figma `pluginData`
        if let Some(r) = obj
            .remove("figforgeRole")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
        {
            set_figforge_plugin_data(obj, "role", &r);
        }
        if let Some(sid) = obj
            .remove("figforgeSymbolId")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
        {
            set_figforge_plugin_data(obj, "symbolId", &sid);
        }

        // 4. Safe standalone serialization for cross-file or direct-child INSTANCEs:
        //    Emit as valid native Figma FRAMEs on the wire while storing role/symbolId in official `pluginData`.
        if ntype == "INSTANCE" {
            let sym_id = obj
                .get("symbolData")
                .and_then(|sd| sd.get("symbolID"))
                .and_then(guid_key);
            let is_local_symbol = sym_id
                .as_deref()
                .map(|sid| local_symbols.contains(sid))
                .unwrap_or(false);
            let has_direct_children = parents_with_children.contains(&gid);

            if !is_local_symbol || has_direct_children {
                obj.insert("type".into(), Value::String("FRAME".into()));
                set_figforge_plugin_data(obj, "role", "INSTANCE");
                if let Some(sid) = sym_id {
                    set_figforge_plugin_data(obj, "symbolId", &sid);
                }
                if !obj.contains_key("componentKey") {
                    if let Some(ck) = obj
                        .get("symbolData")
                        .and_then(|sd| sd.get("componentKey"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                    {
                        obj.insert("componentKey".into(), Value::String(ck));
                    }
                }
                if let Some(symbol_data) = obj.remove("symbolData") {
                    let text = symbol_text_overrides(&symbol_data);
                    if !text.is_empty() {
                        set_figforge_plugin_data(obj, "textOverrides", &json!(text).to_string());
                    }
                }
            } else if let Some(sd) = obj.get_mut("symbolData").and_then(|v| v.as_object_mut()) {
                sd.remove("componentKey");
            }
        }

        // 4b. Move synthetic non-40-hex `componentKey`s (or any `componentKey` on a regular FRAME)
        //     into official Figma `pluginData` so Figma's server importer never rejects synthetic keys!
        if let Some(ck) = obj
            .get("componentKey")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
        {
            let is_figma_sha1_hex =
                ck.len() == 40 && ck.chars().all(|c| c.is_ascii_hexdigit());
            let current_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let is_state_group = obj
                .get("isStateGroup")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let allowed_on_node = current_type == "SYMBOL" || is_state_group;
            if !is_figma_sha1_hex || !allowed_on_node {
                obj.remove("componentKey");
                set_figforge_plugin_data(obj, "componentKey", &ck);
            }
        }
        ensure_font_name(obj);
        ensure_line_height(obj);

        if ntype == "TEXT" {
            obj.remove("cornerRadius");
            obj.entry("textAlignHorizontal")
                .or_insert(Value::String("LEFT".into()));
            obj.entry("textAlignVertical")
                .or_insert(Value::String("TOP".into()));
            obj.entry("textAutoResize")
                .or_insert(Value::String("NONE".into()));
            obj.entry("textCase")
                .or_insert(Value::String("ORIGINAL".into()));
            obj.entry("textDecoration")
                .or_insert(Value::String("NONE".into()));
            obj.entry("letterSpacing")
                .or_insert_with(|| json!({ "value": 0.0, "units": "PERCENT" }));
            obj.entry("strokeWeight").or_insert(json!(0.0));
            obj.entry("strokeAlign")
                .or_insert(Value::String("OUTSIDE".into()));
            obj.entry("strokeJoin")
                .or_insert(Value::String("MITER".into()));
            if let Some(td) = obj.get_mut("textData").and_then(|v| v.as_object_mut()) {
                if !td.contains_key("lines") {
                    let chars = td
                        .get("characters")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let line_count = chars.split('\n').count().max(1);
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
                }
                if let Some(table) = td
                    .get_mut("styleOverrideTable")
                    .and_then(|v| v.as_array_mut())
                {
                    for ov in table.iter_mut() {
                        if let Some(ov_obj) = ov.as_object_mut() {
                            ensure_font_name(ov_obj);
                            ensure_line_height(ov_obj);
                            if let Some(fp) = ov_obj.get_mut("fillPaints") {
                                let _ = normalize_paints(fp);
                            }
                        }
                    }
                }
            }
        }

        if ntype == "ELLIPSE" {
            obj.remove("cornerRadius");
            obj.entry("arcData").or_insert_with(|| {
                json!({
                    "startingAngle": 0.0,
                    "endingAngle": 6.2831855,
                    "innerRadius": 0.0
                })
            });
        }

        if ntype == "VECTOR" || ntype == "CANVAS" || ntype == "DOCUMENT" {
            obj.remove("cornerRadius");
        }

        if let Some(fp) = obj.get_mut("fillPaints") {
            if let Some(tok) = normalize_paints(fp) {
                set_figforge_plugin_data(obj, "fillToken", &tok);
            }
        }
        if let Some(sp) = obj.get_mut("strokePaints") {
            if let Some(tok) = normalize_paints(sp) {
                set_figforge_plugin_data(obj, "strokeToken", &tok);
            }
        }
        if let Some(ef) = obj.get_mut("effects") {
            normalize_effects(ef);
        }
        if let Some(fg) = obj.get_mut("fillGeometry") {
            normalize_geometry(fg);
        }
        if let Some(sg) = obj.get_mut("strokeGeometry") {
            normalize_geometry(sg);
        }

        normalize_stack_size(obj, "stackPrimarySizing");
        normalize_stack_size(obj, "stackCounterSizing");

        obj.entry("strokeWeight").or_insert(json!(0.0));
        obj.entry("strokeAlign").or_insert(Value::String("INSIDE".into()));
        obj.entry("strokeJoin").or_insert(Value::String("MITER".into()));

        out.push(nc);
    }

    // Real Figma Desktop ALWAYS includes an Internal Only Canvas (0:2, visible=false, internalOnly=true)
    if !has_internal_canvas {
        out.push(json!({
            "guid": internal_canvas_guid,
            "parentIndex": { "guid": doc_zero_guid, "position": " ~" },
            "phase": "CREATED",
            "type": "CANVAS",
            "name": "Internal Only Canvas",
            "visible": false,
            "opacity": 1.0,
            "internalOnly": true,
            "transform": identity_matrix(),
            "strokeWeight": 0.0,
            "strokeAlign": "CENTER",
            "strokeJoin": "BEVEL"
        }));
    }

    // Sort by (sessionID, localID) to strictly match `nodeChangeOrder: "GUID"`
    sort_node_changes_by_guid(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha1_and_png_encoding() {
        // Standard FIPS 180-4 test vector: SHA-1("abc") = a9993e364706816aba3e25717850c26c9cd0d89d
        let digest = sha1_bytes(b"abc");
        assert_eq!(
            bytes_to_hex(&digest),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );

        let (png, hex, b64) = generate_laranja_avatar_png();
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert!(png.windows(5).any(|part| part == b"sRGB\0"));
        assert_eq!(hex.len(), 40);
        let decoded = base64::engine::general_purpose::STANDARD.decode(&b64).unwrap();
        assert_eq!(decoded.len(), 20);
        assert_eq!(bytes_to_hex(&decoded), hex);

        let thumb = generate_fallback_thumbnail_png();
        assert_eq!(&thumb[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
