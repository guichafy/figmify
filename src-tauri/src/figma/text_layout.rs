//! Figma Desktop paints pasted TEXT from derivedTextData. Without glyphs
//! even a valid, editable text layer can stay invisible until the first edit.
use super::parser::infer_font_weight;
use base64::{engine::general_purpose::STANDARD, Engine};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, Tag};
use rustybuzz::{Face, UnicodeBuffer, Variation};
use serde_json::{json, Value};
use std::collections::HashMap;

const INTER: &[u8] = include_bytes!("../../fonts/Inter.ttf");

/// Glyph paths use em coordinates with positive Y up and a close opcode
/// before the first contour, unlike pixel coordinates on the canvas.
struct Outline {
    bytes: Vec<u8>,
    em: f32,
}

impl Outline {
    fn command(&mut self, op: u8, coords: &[f32]) {
        self.bytes.push(op);
        for coord in coords {
            self.bytes
                .extend_from_slice(&(coord / self.em).to_le_bytes());
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.command(1, &[x, y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.command(2, &[x, y]);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.command(3, &[a, b, x, y]);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.command(4, &[a, b, c, d, x, y]);
    }
    fn close(&mut self) {
        self.bytes.push(0);
    }
}

type Style = (u32, bool);

#[derive(Default)]
struct Fonts {
    faces: HashMap<Style, Face<'static>>,
    outlines: HashMap<(Style, u16), usize>,
}

fn inter((weight, italic): Style) -> Face<'static> {
    let mut face = Face::from_slice(INTER, 0).expect("bundled Inter font");
    face.set_variations(&[
        Variation {
            tag: Tag::from_bytes(b"wght"),
            value: weight as f32,
        },
        Variation {
            tag: Tag::from_bytes(b"slnt"),
            value: if italic { -10.0 } else { 0.0 },
        },
    ]);
    face
}

pub(super) fn add_text_layout<'a>(nodes: impl IntoIterator<Item = &'a mut Value>, blobs: &mut Vec<Value>) {
    let mut fonts = Fonts::default();
    for node in nodes {
        if node["type"] != "TEXT"
            || node["derivedTextData"]["glyphs"]
                .as_array()
                .is_some_and(|g| !g.is_empty())
        {
            continue;
        }
        if let Some(layout) = fonts.layout(node, blobs) {
            node["derivedTextData"] = layout;
            node["textBidiVersion"] = json!(1);
        }
    }
}

impl Fonts {
    fn layout(&mut self, node: &Value, blobs: &mut Vec<Value>) -> Option<Value> {
        let data = &node["textData"];
        let text = data["characters"].as_str()?;
        if text.is_empty() {
            return None;
        }
        let size = node["fontSize"].as_f64()?.max(1.);
        let width = node["size"]["x"].as_f64()?;
        let line_height = match node["lineHeight"]["units"].as_str() {
            Some("PIXELS") => node["lineHeight"]["value"].as_f64()?,
            Some("PERCENT") => size * node["lineHeight"]["value"].as_f64()? / 100.,
            _ => size * 1.21,
        }
        .max(1.);
        let letter = node["letterSpacing"]["value"].as_f64().unwrap_or(0.);
        let spacing = if node["letterSpacing"]["units"] == "PERCENT" {
            size * letter / 100.
        } else {
            letter
        };
        let chars: Vec<char> = text.chars().collect();
        let style_at = |i: usize| data["characterStyleIDs"][i].as_u64().unwrap_or(0);
        let mut glyphs = Vec::new();
        let mut offsets = vec![0.; chars.len()];
        let mut baselines = Vec::new();
        let mut metadata = Vec::<Value>::new();
        let mut first = 0;
        for (row, line) in text.split('\n').enumerate() {
            let end = first + line.chars().count();
            let top = row as f64 * line_height;
            let baseline = top + line_height / 2. + size * 0.36;
            let first_glyph = glyphs.len();
            let mut pen = 0.;
            let mut i = first;
            while i < end {
                let id = style_at(i);
                let mut limit = i + 1;
                while limit < end && style_at(limit) == id {
                    limit += 1;
                }
                let run = data["styleOverrideTable"]
                    .as_array()
                    .and_then(|table| table.iter().find(|s| s["styleID"].as_u64() == Some(id)))
                    .unwrap_or(node);
                let font = run.get("fontName").unwrap_or(&node["fontName"]);
                let px = run["fontSize"].as_f64().unwrap_or(size);
                let name = font["style"].as_str().unwrap_or("Regular");
                let style = (infer_font_weight(name), name.contains("Italic"));
                let face = self.faces.entry(style).or_insert_with(|| inter(style));
                let em = face.units_per_em() as f64;
                let scale = px / em;
                if !metadata.iter().any(|entry| entry["key"] == *font) {
                    metadata.push(json!({"key":font, "fontWeight":style.0,
                        "fontStyle": if style.1 {"ITALIC"} else {"NORMAL"},
                        "fontLineHeight": (face.ascender() as f64-face.descender() as f64)/em}));
                }
                let mut buf = UnicodeBuffer::new();
                for (idx, ch) in chars[i..limit].iter().enumerate() {
                    buf.add(*ch, (i + idx) as u32);
                }
                buf.guess_segment_properties();
                let result = rustybuzz::shape(face, &[], buf);
                for (info, pos) in result.glyph_infos().iter().zip(result.glyph_positions()) {
                    let index = info.cluster as usize;
                    let glyph = GlyphId(info.glyph_id as u16);
                    let blob = self.outlines.entry((style, glyph.0)).or_insert_with(|| {
                        let mut path = Outline {
                            bytes: vec![0],
                            em: em as f32,
                        };
                        face.outline_glyph(glyph, &mut path);
                        blobs.push(json!({"bytes":STANDARD.encode(path.bytes)}));
                        blobs.len() - 1
                    });
                    offsets[index] = pen;
                    let mut shape = json!({"commandsBlob":*blob, "fontSize":px,
                        "firstCharacter":index, "rotation":0.,
                        "advance":pos.x_advance as f64/em,
                        "position":{"x":pen + pos.x_offset as f64*scale,
                                    "y":baseline - pos.y_offset as f64*scale}});
                    if id != 0 {
                        shape["styleID"] = json!(id);
                    }
                    glyphs.push(shape);
                    pen += pos.x_advance as f64 * scale + spacing;
                }
                i = limit;
            }
            let x = match node["textAlignHorizontal"].as_str() {
                Some("CENTER") => (width - pen) / 2.,
                Some("RIGHT") => width - pen,
                _ => 0.,
            };
            for glyph in &mut glyphs[first_glyph..] {
                glyph["position"]["x"] = json!(glyph["position"]["x"].as_f64()? + x);
            }
            baselines.push(json!({"position":{"x":x,"y":baseline}, "lineY":top,
                "firstCharacter":first,"endCharacter":end,"lineAscent":(baseline-top).floor(),
                "lineHeight":line_height, "width":pen}));
            first = end + 1;
        }
        Some(json!({
            "layoutSize":node["size"],"baselines":baselines,"glyphs":glyphs,
            "logicalIndexToCharacterOffsetMap":offsets,"fontMetaData":metadata,
            "derivedLines":vec![json!({"directionality":"LTR"});baselines.len()],
            "truncatedHeight":-1.0,"truncationStartIndex":-1
        }))
    }
}
