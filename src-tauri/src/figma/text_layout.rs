//! One shaping pass for the native metrics used by the Canvas and for the
//! outlines that make pasted Figma text visible before the first edit.
use super::{
    fonts::{Font, Fonts, Resolution},
    parser::{text_style, TextStyle},
};
use crate::error::{AppError, AppResult};
use base64::{engine::general_purpose::STANDARD, Engine};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Direction, UnicodeBuffer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, ops::Range};
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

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

#[derive(Deserialize)]
pub(crate) struct TextBox {
    text: TextStyle,
    width: f64,
}

#[derive(Serialize)]
pub(crate) struct Typography {
    families: Vec<Resolution>,
    layouts: Vec<Vec<Line>>,
}

// Offsets count Unicode characters, not UTF-8 bytes or UTF-16 code units.
// The runs are already in visual order. The original string stays editable.
#[derive(Serialize)]
struct Line {
    first: usize,
    end: usize,
    width: f64,
    rtl: bool,
    runs: Vec<Run>,
}

#[derive(Serialize)]
struct Run {
    start: usize,
    end: usize,
    width: f64,
    rtl: bool,
    style: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<String>,
    ellipsis: bool,
    #[serde(skip)]
    font: Font,
    #[serde(skip)]
    size: f64,
    #[serde(skip)]
    glyphs: Vec<Glyph>,
}

struct Glyph {
    id: GlyphId,
    index: usize,
    advance: f64,
    pixels: f64,
    dx: f64,
    dy: f64,
}

struct Paragraph<'a> {
    style: &'a TextStyle,
    first: usize,
    chars: Vec<char>,
    level: Level,
}

fn script_fallback(c: char) -> &'static [&'static str] {
    match c as u32 {
        0x590..=0x5ff => &["Noto Sans Hebrew", "Arial Hebrew", "Arial", "DejaVu Sans"],
        0x600..=0x8ff => &["Noto Sans Arabic", "Geeza Pro", "Arial", "DejaVu Sans"],
        0x3040..=0x30ff => &[
            "Noto Sans JP",
            "Noto Sans CJK JP",
            "Hiragino Sans",
            "Yu Gothic",
        ],
        0x3400..=0x9fff => &[
            "Noto Sans SC",
            "Noto Sans CJK SC",
            "PingFang SC",
            "Microsoft YaHei",
        ],
        0xac00..=0xd7af => &["Noto Sans KR", "Apple SD Gothic Neo", "Malgun Gothic"],
        _ => &[],
    }
}

impl Paragraph<'_> {
    fn run(
        &self,
        fonts: &mut Fonts,
        range: Range<usize>,
        style: Option<usize>,
        rtl: bool,
        ellipsis: bool,
    ) -> Run {
        let base = self.style;
        let segment = style.map(|i| &base.styled_segments[i]);
        let size = segment
            .and_then(|s| s.font_size)
            .unwrap_or(base.font_size)
            .max(1.);
        let mut font = Font {
            family: segment
                .and_then(|s| s.font_family.as_ref())
                .unwrap_or(&base.font_family)
                .clone(),
            weight: segment
                .and_then(|s| s.font_weight)
                .unwrap_or(base.font_weight),
            italic: segment
                .and_then(|s| s.italic)
                .unwrap_or_else(|| base.font_style.to_lowercase().contains("italic")),
        };
        let mut fallback = None;
        let chars = &self.chars[range.clone()];
        if let Some(&sample) = chars.iter().find(|c| !script_fallback(**c).is_empty()) {
            if fonts.face(&font).glyph_index(sample).is_none() {
                for candidate in script_fallback(sample) {
                    let alt = Font {
                        family: candidate.to_string(),
                        ..font.clone()
                    };
                    if !fonts.resolve(candidate).missing
                        && fonts.face(&alt).glyph_index(sample).is_some()
                    {
                        fallback = Some(candidate.to_string());
                        font = alt;
                        break;
                    }
                }
            }
        }
        let face = fonts.face(&font);
        let em = face.units_per_em() as f64;
        let scale = size / em;
        let spacing = base
            .letter_spacing_ratio
            .map(|ratio| ratio * size)
            .or(base.letter_spacing)
            .unwrap_or_default();
        let start = self.first + range.start;
        let end = self.first + range.end;
        let mut buf = UnicodeBuffer::new();
        if ellipsis {
            buf.add('…', start as u32);
        } else {
            for (at, c) in chars.iter().enumerate() {
                buf.add(*c, (start + at) as u32);
            }
        }
        buf.set_direction(if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        buf.guess_segment_properties();
        let result = rustybuzz::shape(&face, &[], buf);
        let mut width = 0.;
        let mut previous = None;
        let glyphs = result
            .glyph_infos()
            .iter()
            .zip(result.glyph_positions())
            .map(|(info, pos)| {
                let index = info.cluster as usize;
                let pixels = pos.x_advance as f64 * scale
                    + if previous == Some(index) { 0. } else { spacing };
                previous = Some(index);
                width += pixels;
                Glyph {
                    id: GlyphId(info.glyph_id as u16),
                    index,
                    advance: pos.x_advance as f64 / em,
                    pixels,
                    dx: pos.x_offset as f64 * scale,
                    dy: pos.y_offset as f64 * scale,
                }
            })
            .collect();
        Run {
            start,
            end,
            width,
            style,
            rtl,
            font,
            size,
            glyphs,
            fallback,
            ellipsis,
        }
    }

    fn line(&self, fonts: &mut Fonts, range: Range<usize>) -> Line {
        let text: String = self.chars[range.clone()].iter().collect();
        let bidi = ParagraphBidiInfo::new(&text, Some(self.level));
        let mut runs = vec![];
        let mut trimmed = range.end;
        while trimmed > range.start && matches!(self.chars[trimmed - 1], ' ' | '\t') {
            trimmed -= 1;
        }
        if !text.is_empty() {
            let (levels, visual) = bidi.visual_runs(0..text.len());
            let bytes: Vec<_> = text.char_indices().map(|(offset, _)| offset).collect();
            for part in visual {
                let rtl = levels[part.start].is_rtl();
                let start = range.start + bytes.partition_point(|b| *b < part.start);
                let end = range.start + bytes.partition_point(|b| *b < part.end);
                let mut logical = vec![];
                let mut at = start;
                while at < end {
                    let segments = &self.style.styled_segments;
                    let i = segments.partition_point(|s| s.end <= self.first + at);
                    let segment = segments.get(i);
                    let styled = segment.is_some_and(|s| s.start <= self.first + at);
                    let limit = segment
                        .map(|s| if styled { s.end } else { s.start })
                        .map(|n| n.saturating_sub(self.first).clamp(at + 1, end))
                        .unwrap_or(end);
                    // Split CJK fallback from the Latin text that surrounds it.
                    let script = script_fallback(self.chars[at]);
                    let limit = (at + 1..limit)
                        .find(|i| script_fallback(self.chars[*i]) != script)
                        .unwrap_or(limit);
                    logical.push(self.run(fonts, at..limit, styled.then_some(i), rtl, false));
                    at = limit;
                }
                if rtl {
                    logical.reverse();
                }
                runs.extend(logical);
            }
        }
        let width = runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .filter(|g| g.index < self.first + trimmed)
            .map(|g| g.pixels)
            .sum();
        Line {
            first: self.first + range.start,
            end: self.first + range.end,
            width,
            rtl: self.level.is_rtl(),
            runs,
        }
    }

    fn wrap(&self, fonts: &mut Fonts, width: f64, text: &str) -> Vec<Line> {
        let whole = self.line(fonts, 0..self.chars.len());
        if self.style.auto_width || whole.width <= width + 1. / 64. || self.chars.is_empty() {
            return vec![whole];
        }
        // Measure once, then reshape the final lines so kerning and contextual
        // forms at their edges do not depend on text on the previous line.
        let mut advances = vec![0.; self.chars.len()];
        for g in whole.runs.iter().flat_map(|r| &r.glyphs) {
            advances[g.index - self.first] += g.pixels;
        }
        let mut boundaries = vec![];
        let mut at = 0;
        for cluster in text.graphemes(true) {
            at += cluster.chars().count();
            boundaries.push(at);
        }
        let mut lines = vec![];
        let mut start = 0;
        let mut last_break = 0;
        let mut pen = 0.;
        let mut before = 0;
        for end in boundaries {
            let advance: f64 = advances[before..end].iter().sum();
            let ch = self.chars[before];
            if before > start && pen + advance > width + 1. / 64. && !matches!(ch, ' ' | '\t') {
                let cut = if last_break > start {
                    last_break
                } else {
                    before
                };
                lines.push(self.line(fonts, start..cut));
                start = cut;
                pen = advances[start..before].iter().sum();
                if start < before && pen + advance > width + 1. / 64. {
                    lines.push(self.line(fonts, start..before));
                    start = before;
                    pen = 0.;
                }
            }
            pen += advance;
            let next = self.chars.get(end).copied().unwrap_or(' ');
            let ideograph =
                |c: char| matches!(c as u32,0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af);
            if matches!(ch, ' ' | '\t' | '–' | '—')
                || (ch == '-' && next.is_alphabetic())
                || ((ideograph(ch) || ideograph(next))
                    && !matches!(next, '。' | '、' | '，' | '！' | '？' | '」' | 'ー'))
            {
                last_break = end;
            }
            before = end;
        }
        lines.push(self.line(fonts, start..self.chars.len()));
        lines
    }

    fn truncate(&self, fonts: &mut Fonts, line: &mut Line, width: f64) {
        let start = line.first - self.first;
        let mut end = line.end - self.first;
        let dots = self.run(fonts, end..end, None, line.rtl, true);
        let mut widths = vec![0.; end - start];
        for glyph in line.runs.iter().flat_map(|run| &run.glyphs) {
            widths[glyph.index - line.first] += glyph.pixels;
        }
        let mut pen: f64 = widths.iter().sum();
        let tail: String = self.chars[start..end].iter().collect();
        for cluster in tail.graphemes(true).rev() {
            if pen + dots.width <= width && !cluster.trim().is_empty() {
                break;
            }
            for _ in cluster.chars() {
                end -= 1;
                pen -= widths[end - start];
            }
        }
        *line = self.line(fonts, start..end);
        let dots = self.run(fonts, end..end, None, line.rtl, true);
        line.width += dots.width;
        if line.rtl {
            line.runs.insert(0, dots)
        } else {
            line.runs.push(dots)
        }
    }
}

fn layout(fonts: &mut Fonts, style: &TextStyle, width: f64) -> Vec<Line> {
    let mut lines = vec![];
    let mut first = 0;
    let mut paragraphs = style.characters.split('\n').peekable();
    while let Some(text) = paragraphs.next() {
        let paragraph = Paragraph {
            style,
            first,
            chars: text.chars().collect(),
            level: ParagraphBidiInfo::new(text, None).paragraph_level,
        };
        let wrapped = paragraph.wrap(fonts, width, text);
        for mut line in wrapped {
            let more = line.end < first + paragraph.chars.len() || paragraphs.peek().is_some();
            if more && style.max_lines.is_some_and(|n| lines.len() + 1 >= n.max(1)) {
                paragraph.truncate(fonts, &mut line, width);
                lines.push(line);
                return lines;
            }
            lines.push(line);
        }
        first += paragraph.chars.len() + 1;
    }
    lines
}

impl Line {
    fn origin(&self, style: &TextStyle, width: f64, top: f64, height: f64) -> (f64, f64) {
        let x = match style.text_align.as_str() {
            "CENTER" => (width - self.width) / 2.,
            "RIGHT" => width - self.width,
            _ => 0.,
        };
        (x, top + height / 2. + style.font_size * 0.36)
    }
}

/// The CLI and the MCP preview keep text selectable and use the same visual
/// runs, alignment and breakpoints as the canvas and the Kiwi writer.
pub(super) fn svg_text(
    fonts: &mut Fonts,
    style: &TextStyle,
    width: f64,
    fill: &str,
    escape: fn(&str) -> String,
) -> String {
    use std::fmt::Write;
    let chars: Vec<_> = style.characters.chars().collect();
    let mut out = String::new();
    let height = style.line_height.unwrap_or(style.font_size * 1.21).max(1.);
    for (row, line) in layout(fonts, style, width).iter().enumerate() {
        let (mut pen, y) = line.origin(style, width, row as f64 * height, height);
        for run in &line.runs {
            let text = if run.ellipsis {
                "…".to_owned()
            } else {
                chars[run.start..run.end].iter().collect()
            };
            let family = fonts.resolve(&run.font.family).resolved;
            let color = run
                .style
                .and_then(|index| style.styled_segments[index].color.as_ref())
                .map(|c| c.to_css());
            let (x, direction) = if run.rtl {
                (pen + run.width, "rtl")
            } else {
                (pen, "ltr")
            };
            let italic = if run.font.italic { "italic" } else { "normal" };
            let _ = write!(
                out,
                r#"<text xml:space="preserve" x="{x:.3}" y="{y:.3}" direction="{direction}" fill="{}" font-family="{}, sans-serif" font-size="{}" font-weight="{}" font-style="{italic}" letter-spacing="{}">{}</text>"#,
                color.as_deref().unwrap_or(fill),
                escape(&family),
                run.size,
                run.font.weight,
                style.letter_spacing.unwrap_or_default(),
                escape(&text)
            );
            pen += run.width;
        }
    }
    fonts.trim();
    out
}

#[tauri::command]
pub(crate) async fn layout_canvas_text(boxes: Vec<TextBox>) -> AppResult<Typography> {
    if boxes.len() > 128
        || boxes.iter().map(|b| b.text.characters.len()).sum::<usize>() > 1024 * 1024
    {
        return Err(AppError::InvalidInput(
            "Lote de texto grande demais.".into(),
        ));
    }
    tokio::task::spawn_blocking(move || canvas_metrics(&boxes))
        .await
        .map_err(|_| AppError::InvalidInput("Não foi possível medir os textos locais.".into()))
}

fn canvas_metrics(boxes: &[TextBox]) -> Typography {
    let mut fonts = Fonts::default();
    let mut names = std::collections::BTreeSet::new();
    let mut layouts = vec![];
    for item in boxes {
        names.insert(&item.text.font_family);
        names.extend(
            item.text
                .styled_segments
                .iter()
                .filter_map(|seg| seg.font_family.as_ref()),
        );
        let mut lines = layout(&mut fonts, &item.text, item.width);
        // The window needs cluster ranges and advances only. Do not retain
        // glyph buffers for a full IPC batch.
        for run in lines.iter_mut().flat_map(|line| &mut line.runs) {
            run.glyphs = Vec::new();
        }
        layouts.push(lines);
        fonts.trim();
    }
    Typography {
        families: names
            .into_iter()
            .map(|family| fonts.resolve(family))
            .collect(),
        layouts,
    }
}
#[derive(Default)]
struct Writer {
    fonts: Fonts,
    outlines: HashMap<Font, HashMap<u16, usize>>,
}

pub(super) fn add_text_layout<'a>(
    nodes: impl IntoIterator<Item = &'a mut Value>,
    blobs: &mut Vec<Value>,
) {
    let mut writer = Writer::default();
    for node in nodes {
        if node["type"] != "TEXT"
            || node["derivedTextData"]["glyphs"]
                .as_array()
                .is_some_and(|g| !g.is_empty())
        {
            continue;
        }
        if let Some(layout) = writer.derived(node, blobs) {
            node["derivedTextData"] = layout;
            node["textBidiVersion"] = json!(1);
        }
        writer.fonts.trim();
    }
}

impl Writer {
    fn derived(&mut self, node: &Value, blobs: &mut Vec<Value>) -> Option<Value> {
        let style = text_style(node, &HashMap::new());
        if style.characters.is_empty() {
            return None;
        }
        let width = node["size"]["x"].as_f64()?;
        let lines = layout(&mut self.fonts, &style, width);
        let line_height = style.line_height.unwrap_or(style.font_size * 1.21).max(1.);
        let mut offsets = vec![0.; style.characters.chars().count()];
        let mut glyphs = vec![];
        let mut metadata = vec![];
        let mut baselines = vec![];
        let mut directions = vec![];
        let mut truncated = None;
        let data = &node["textData"];
        for (row, line) in lines.iter().enumerate() {
            let top = row as f64 * line_height;
            let (x, baseline) = line.origin(&style, width, top, line_height);
            let mut pen = 0.;
            for run in &line.runs {
                let face = self.fonts.face(&run.font);
                let outlines = self.outlines.entry(run.font.clone()).or_default();
                let em = face.units_per_em() as f64;
                let id = data["characterStyleIDs"][run.start]
                    .as_u64()
                    .unwrap_or_default();
                let font = data["styleOverrideTable"]
                    .as_array()
                    .and_then(|table| table.iter().find(|s| s["styleID"].as_u64() == Some(id)))
                    .and_then(|s| s.get("fontName"))
                    .unwrap_or(&node["fontName"]);
                if !metadata.iter().any(|entry: &Value| entry["key"] == *font) {
                    metadata.push(json!({"key":font,"fontWeight":run.font.weight,
                        "fontStyle":if run.font.italic {"ITALIC"} else {"NORMAL"},
                        "fontLineHeight":(face.ascender() as f64-face.descender() as f64)/em}));
                }
                if run.ellipsis {
                    truncated = Some(run.start);
                }
                for g in &run.glyphs {
                    let blob = outlines.entry(g.id.0).or_insert_with(|| {
                        let mut path = Outline {
                            bytes: vec![0],
                            em: em as f32,
                        };
                        face.outline_glyph(g.id, &mut path);
                        blobs.push(json!({"bytes":STANDARD.encode(path.bytes)}));
                        blobs.len() - 1
                    });
                    if let Some(offset) = offsets.get_mut(g.index) {
                        *offset = pen;
                    }
                    let mut shape = json!({"commandsBlob":*blob, "fontSize":run.size,
                        "firstCharacter":g.index, "rotation":0., "advance":g.advance,
                        "position":{"x":x + pen + g.dx,"y":baseline-g.dy}});
                    if id != 0 {
                        shape["styleID"] = json!(id);
                    }
                    glyphs.push(shape);
                    pen += g.pixels;
                }
            }
            baselines.push(json!({"position":{"x":x,"y":baseline},"lineY":top,
                "firstCharacter":line.first,"endCharacter":line.end,"lineAscent":(baseline-top).floor(),
                "lineHeight":line_height,"width":line.width}));
            directions.push(json!({"directionality":if line.rtl {"RTL"} else {"LTR"}}));
        }
        Some(json!({
            "layoutSize":node["size"],"baselines":baselines,"glyphs":glyphs,
            "logicalIndexToCharacterOffsetMap":offsets,"fontMetaData":metadata,
            "derivedLines":directions,"truncatedHeight":if truncated.is_some(){lines.len() as f64*line_height}else{-1.},
            "truncationStartIndex":truncated.map(|i|i as i64).unwrap_or(-1)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(text: &str, width: f64) -> Value {
        json!({"type":"TEXT","fontSize":16.,"fontName":{"family":"Missing Typeface","style":"Regular"},
            "lineHeight":{"value":21.,"units":"PIXELS"},"letterSpacing":{"value":5.,"units":"PERCENT"},
            "size":{"x":width,"y":42.},"textAlignHorizontal":"RIGHT","textData":{"characters":text}})
    }

    #[tokio::test]
    async fn typography_ipc_is_bounded_and_exposes_only_metrics_and_families() {
        let item = || TextBox {
            text: text_style(&node("Teste", 100.), &HashMap::new()),
            width: 100.,
        };
        let oversized = (0..129).map(|_| item()).collect();
        assert!(layout_canvas_text(oversized).await.is_err());
        let response =
            serde_json::to_value(layout_canvas_text(vec![item()]).await.unwrap()).unwrap();
        assert_eq!(
            response["families"][0],
            json!({
                "family":"Missing Typeface","resolved":"Inter","missing":true,"bundled":true
            })
        );
        let run = &response["layouts"][0][0]["runs"][0];
        assert_eq!(run["end"], 5);
        assert!(run["width"].as_f64().unwrap() > 0.);
        for key in ["font", "glyphs", "characters", "path", "bytes"] {
            assert!(run.get(key).is_none());
        }
    }

    #[test]
    fn canvas_and_kiwi_share_visual_runs_widths_and_offsets() {
        let mut text = node("Dois textos e uma palavra\nשלום 123", 80.);
        text["textData"]["characterStyleIDs"] = json!([1, 1, 1, 1]);
        text["textData"]["styleOverrideTable"] = json!([{"styleID":1,"fontName":{"family":"Inter","style":"Bold Italic"},"fontSize":18.}]);
        let original = text.clone();
        let canvas = canvas_metrics(&[TextBox {
            text: text_style(&text, &HashMap::new()),
            width: 80.,
        }]);
        let lines = &canvas.layouts[0];
        assert!(lines.len() > 2);
        assert!(lines[0].runs[0].font.italic);
        assert_eq!(lines[0].runs[0].font.weight, 700);
        assert!(lines.last().unwrap().rtl);
        let mut blobs = vec![];
        add_text_layout([&mut text], &mut blobs);
        let derived = &text["derivedTextData"];
        for (i, line) in lines.iter().enumerate() {
            let baseline = &derived["baselines"][i];
            assert_eq!(baseline["firstCharacter"], line.first);
            assert_eq!(baseline["endCharacter"], line.end);
            assert_eq!(baseline["width"], line.width);
            assert_eq!(baseline["lineY"], i as f64 * 21.);
            assert_eq!(baseline["position"]["x"], 80. - line.width);
        }
        assert_eq!(
            derived["derivedLines"][lines.len() - 1]["directionality"],
            "RTL"
        );
        assert_eq!(text["fontName"], original["fontName"]);
        assert_eq!(text["textData"], original["textData"]);
        assert!(!blobs.is_empty());
        let before = text.clone();
        add_text_layout([&mut text], &mut vec![]);
        assert_eq!(text, before);
    }

    #[test]
    fn respects_intrinsic_width_graphemes_and_explicit_truncation() {
        let mut text = node("A\u{301}rvore alta e verde", 24.);
        text["textAutoResize"] = json!("WIDTH_AND_HEIGHT");
        let mut writer = Writer::default();
        let layout = writer.derived(&text, &mut vec![]).unwrap();
        assert_eq!(layout["baselines"].as_array().unwrap().len(), 1);
        text["textAutoResize"] = json!("NONE");
        text["textTruncation"] = json!("ENDING");
        let layout = writer.derived(&text, &mut vec![]).unwrap();
        assert_eq!(layout["baselines"].as_array().unwrap().len(), 2);
        assert!(layout["baselines"][0]["endCharacter"].as_u64().unwrap() >= 2);
        assert!(layout["truncationStartIndex"].as_i64().unwrap() > 0);
        assert_eq!(layout["truncatedHeight"], 42.);
    }
}
