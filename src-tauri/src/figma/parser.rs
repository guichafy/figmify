//! Offline `.fig` (ZIP + Kiwi binary) & Figma Clipboard parser with multi-document
//! cross-file Design System resolution.

use crate::error::{AppError, AppResult};
use crate::figma::compat::get_figmify_plugin_data;
use crate::figma::prototype::{read_flow, read_instance_links, read_links, FlowStart, PrototypeLink};
use crate::figma::kiwi::{
    decode_binary_schema, decode_message_within, extract_figma_clipboard_bytes, KiwiSchema,
};
use crate::figma::vectors::{
    decode_blob_base64, decode_commands_blob, decode_vector_network_blob,
    vector_network_to_svg_paths, VectorNetwork, VectorPathData,
};
use base64::Engine;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;
use uuid::Uuid;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocumentRole {
    Screen,
    DesignSystem,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbaColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl RgbaColor {
    pub fn to_hex(&self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        if (self.a * 255.0).round() < 255.0 {
            let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
            format!("#{:02X}{:02X}{:02X}{:02X}", r, g, b, a)
        } else {
            format!("#{:02X}{:02X}{:02X}", r, g, b)
        }
    }

    pub fn to_css(&self) -> String {
        if (self.a * 255.0).round() < 255.0 {
            format!(
                "rgba({}, {}, {}, {:.2})",
                (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
                self.a.clamp(0.0, 1.0)
            )
        } else {
            self.to_hex()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientStop {
    pub position: f64,
    pub color: RgbaColor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paint {
    pub paint_type: String,
    pub visible: bool,
    pub opacity: f64,
    pub color: Option<RgbaColor>,
    pub image_hash: Option<String>,
    pub bound_variable: Option<String>,
    #[serde(default)]
    pub gradient_stops: Vec<GradientStop>,
    /// 2x3 Figma gradient transform matrix [m00, m01, m02, m10, m11, m12]
    #[serde(default)]
    pub gradient_transform: Option<[f64; 6]>,
    /// FILL | FIT | CROP | TILE
    #[serde(default)]
    pub image_scale_mode: Option<String>,
}

/// The solid paints of a layer that show something, from the bottom to the top.
pub fn visible_solids(paints: &[Paint]) -> impl DoubleEndedIterator<Item = (&Paint, &RgbaColor)> {
    paints.iter().filter(|p| p.visible && p.opacity > 0.0 && p.paint_type == "SOLID")
        .filter_map(|p| Some((p, p.color.as_ref()?)))
}

/// One color for the solid paints of a layer laid over each other. `flattenSolids` in
/// `figmaGeometry.ts` does the same.
pub fn flat_color(paints: &[Paint]) -> Option<RgbaColor> {
    visible_solids(paints).fold(None, |below: Option<RgbaColor>, (paint, color)| {
        let top = RgbaColor { a: color.a * paint.opacity, ..color.clone() };
        let Some(below) = below.filter(|_| top.a < 1.0) else { return Some(top) };
        let rest = below.a * (1.0 - top.a);
        let a = top.a + rest;
        let mix = |over: f64, under: f64| if a > 0.0 { (over * top.a + under * rest) / a } else { 0.0 };
        Some(RgbaColor { r: mix(top.r, below.r), g: mix(top.g, below.g), b: mix(top.b, below.b), a })
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub effect_type: String,
    pub visible: bool,
    pub radius: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub spread: f64,
    pub color: Option<RgbaColor>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLayout {
    /// NONE | HORIZONTAL | VERTICAL
    pub mode: String,
    pub spacing: f64,
    pub padding_top: f64,
    pub padding_right: f64,
    pub padding_bottom: f64,
    pub padding_left: f64,
    pub primary_align: String,
    pub counter_align: String,
    pub primary_sizing: String,
    pub counter_sizing: String,
    pub wrap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyledTextSegment {
    pub start: usize,
    pub end: usize,
    pub font_family: Option<String>,
    pub font_weight: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    pub font_size: Option<f64>,
    pub color: Option<RgbaColor>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStyle {
    pub characters: String,
    pub font_family: String,
    pub font_style: String,
    pub font_weight: u32,
    pub font_size: f64,
    pub line_height: Option<f64>,
    /// Multiple of the font size, when Figma saved the line height that way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height_ratio: Option<f64>,
    pub letter_spacing: Option<f64>,
    /// Multiple of the font size, when Figma saved the letter spacing as a percentage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing_ratio: Option<f64>,
    pub text_align: String,
    #[serde(default)]
    pub styled_segments: Vec<StyledTextSegment>,
    /// The shared style this text follows. Changing the typography lets go of it, as Figma does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_style: Option<SharedTextStyle>,
    /// The box follows the text, so only the typed breaks start a new line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_width: bool,
    /// Only set for boxes with explicit end truncation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lines: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedTextStyle {
    pub id: String,
    /// Such as `text-3xl/font-bold`. Unknown when the style is in another file.
    pub name: Option<String>,
}

/// The style a text or a part of it follows, and its layer when the file has it.
fn shared_text_style<'a>(text: &Value, raw_nodes: &HashMap<String, &'a Value>) -> Option<(SharedTextStyle, Option<&'a Value>)> {
    let reference = text.get("styleIdForText")?;
    let id = match reference.get("guid") {
        // Figma writes the largest ID when an instance lets go of the style of its component.
        Some(guid) if guid["sessionID"].as_u64() == Some(u64::from(u32::MAX)) => return None,
        Some(guid) => guid_to_string(guid)?,
        None => reference["assetRef"]["key"].as_str()?.to_owned(),
    };
    let style = raw_nodes.get(&id).copied().filter(|style| style["styleType"] == "TEXT");
    let name = style.and_then(|style| style["name"].as_str()).map(str::to_owned);
    Some((SharedTextStyle { id, name }, style))
}

fn color_styles(node: &Value, raw_nodes: &HashMap<String, &Value>) -> Vec<String> {
    let mut names: Vec<String> = ["styleIdForFill", "styleIdForStrokeFill"].iter()
        .filter_map(|field| raw_nodes.get(&guid_to_string(node.get(*field)?.get("guid")?)?).copied())
        .filter(|style| style["styleType"] == "FILL")
        .filter_map(|style| style["name"].as_str().map(str::to_owned))
        .collect();
    names.dedup();
    names
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeConstraints {
    /// MIN | MAX | CENTER | STRETCH | SCALE
    pub horizontal: String,
    pub vertical: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentPropDef {
    pub id: String,
    /// Display name with Figma's `#session:local` suffix stripped.
    pub name: String,
    /// "VARIANT" | "BOOLEAN" | "TEXT" | "INSTANCE_SWAP"
    pub prop_type: String,
    pub default_value: Value,
    #[serde(default)]
    pub preferred_values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceRef {
    pub symbol_id: Option<String>,
    pub component_key: Option<String>,
    /// The main component. In a set, this is the variant ("Style=Text, Icon=On").
    pub component_name: Option<String>,
    /// The set of the variant, which is the name people know ("Button").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_name: Option<String>,
    /// local | cross_file_ds | code_connect_only | unresolved_external
    pub resolution: String,
    pub source_doc_id: Option<String>,
    pub overrides: HashMap<String, Value>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub component_prop_values: HashMap<String, Value>,
}

impl InstanceRef {
    /// Imported components can capitalize Figma property names differently
    /// from Code Connect. An exact match always has priority.
    pub(crate) fn override_for(&self, name: &str) -> Option<&Value> {
        self.overrides.get(name).or_else(|| {
            self.overrides
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
    }

    pub(crate) fn component_prop_for(&self, name: &str) -> Option<&Value> {
        self.component_prop_values.get(name).or_else(|| {
            self.component_prop_values
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
    }
}

pub type FigNode = super::shared::Shared<Layer>;
pub type Pages = super::shared::Shared<Vec<FigNode>>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
    pub kind: String,
    pub source_path: String,
    pub source_hash: String,
    pub node_id: Option<String>,
    #[serde(default)]
    pub variables: Vec<String>,
}

impl Conversion {
    // Validate the same metadata both on ingestion and when reopening a local file.
    // The existence check belongs to the caller, since a source may have been removed.
    pub(crate) fn validate_source<'a>(
        kind: &str,
        key: &'a str,
        path: &str,
        hash: &str,
    ) -> Result<Option<&'a str>, &'static str> {
        if [key, path, hash].iter().any(|s| {
            s.trim().is_empty() || s.len() > 240 || s.chars().any(char::is_control)
        }) || Path::new(path).is_absolute()
            || path.contains(['\\', '?', '#', ':'])
            || path.split('/').any(|s| s.is_empty() || s.starts_with('.'))
            || !hash.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':'))
        {
            return Err("Use a project-relative path and compact source hash");
        }
        match kind {
            "upsert_screen" if key.starts_with("route:/") && !key.contains(['?', '#', '\\'])
                && !key.contains("//") => Ok(None),
            "upsert_variables" if key == format!("tokens:{path}") => Ok(None),
            "upsert_component" if path.ends_with(".tsx") || path.ends_with(".jsx") => key
                .strip_prefix(path)
                .and_then(|suffix| suffix.strip_prefix('#'))
                .filter(|name| {
                    name.starts_with(|c: char| c.is_ascii_uppercase())
                        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
                .map(Some)
                .ok_or("Expected sourcePath#ExportName"),
            _ => Err("Use route:/path, tokens:sourcePath or sourcePath#ExportName"),
        }
    }
}

fn read_conversions(nc: &Value) -> Option<Box<HashMap<String, Conversion>>> {
    if nc["type"] != "CANVAS" {
        return None;
    }
    let data = get_figmify_plugin_data(nc, "conversions").filter(|s| s.len() <= 512 * 1024)?;
    let mut records: HashMap<String, Conversion> = serde_json::from_str(data).ok()?;
    records.retain(|key, r| {
        Conversion::validate_source(&r.kind, key, &r.source_path, &r.source_hash).is_ok()
            && match r.node_id.as_deref() {
                None => r.kind == "upsert_variables" && (1..=128).contains(&r.variables.len()),
                Some(id) => r.kind != "upsert_variables" && r.variables.is_empty()
                    && id.split_once(':').is_some_and(|(a, b)| {
                        a.parse::<u64>().is_ok() && b.parse::<u64>().is_ok()
                    }),
            }
    });
    (!records.is_empty()).then(|| Box::new(records))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: String,
    pub doc_id: String,
    pub name: String,
    pub node_type: String,
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub clips_content: bool,
    #[serde(default = "default_layout_positioning")]
    pub layout_positioning: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Box<crate::figma::grid::Grid>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_control: Option<bool>,
    pub opacity: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_blend_mode")]
    pub blend_mode: String,
    #[serde(default)]
    pub is_mask: bool,
    #[serde(default)]
    pub constraints: Option<NodeConstraints>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub corner_radius: f64,
    pub corner_radii: Option<[f64; 4]>,
    pub fills: Vec<Paint>,
    pub strokes: Vec<Paint>,
    pub stroke_weight: f64,
    pub effects: Vec<Effect>,
    pub auto_layout: Option<AutoLayout>,
    pub text: Option<TextStyle>,
    pub component_key: Option<String>,
    pub is_component_set: bool,
    pub instance_ref: Option<InstanceRef>,
    pub bound_variables: HashMap<String, String>,
    #[serde(default)]
    pub vector_paths: Vec<VectorPathData>,
    #[serde(default)]
    pub vector_network: Option<VectorNetwork>,
    #[serde(default)]
    pub active_mode_id: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub active_modes: HashMap<String, String>,
    #[serde(default)]
    pub variant_properties: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component_prop_defs: Vec<ComponentPropDef>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub component_prop_refs: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<PrototypeLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_start: Option<FlowStart>,
    /// Only when the ellipse is a ring, a slice or an open arc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<EllipseArc>,
    /// Flip inside the box of the layer, applied before the rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Mirror>,
    /// Only pages carry conversion records, including records for deleted roots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversions: Option<Box<HashMap<String, Conversion>>>,
    /// Names of the shared color styles of the fills and strokes. Their paints are already in the layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_styles: Vec<String>,
    pub children: Vec<FigNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mirror {
    Horizontal,
    Vertical,
}

/// Where a layer stands in its parent. `x` and `y` are the corner of the box before it is
/// flipped, so a mirrored layer moves and resizes like any other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub mirror: Option<Mirror>,
}

impl Placement {
    pub(super) fn read(transform: Option<&Value>, width: f64, height: f64) -> Self {
        let m = |key: &str, default: f64| transform.and_then(|t| t[key].as_f64()).unwrap_or(default);
        let (m00, m10) = (m("m00", 1.0), m("m10", 0.0));
        let flipped = m00 * m("m11", 1.0) - m("m01", 0.0) * m10 < 0.0;
        // A flip on one axis is a flip on the other one turned upside down. Keep the smaller angle.
        let (mirror, radians) = match flipped {
            false => (None, m10.atan2(m00)),
            true if m00 > 0.0 => (Some(Mirror::Vertical), m10.atan2(m00)),
            true => (Some(Mirror::Horizontal), (-m10).atan2(-m00)),
        };
        let degrees = radians.to_degrees();
        let rotation = if degrees.abs() < 0.01 { 0.0 } else { (degrees * 100.0).round() / 100.0 };
        let (dx, dy) = Self::corner(mirror, radians, width, height);
        Self { x: m("m02", 0.0) - dx, y: m("m12", 0.0) - dy, rotation, mirror }
    }

    pub(super) fn of(node: &FigNode) -> Self {
        Self { x: node.x, y: node.y, rotation: node.rotation, mirror: node.mirror }
    }

    /// Distance from the corner of the box to the point the matrix of the Figma starts from.
    fn corner(mirror: Option<Mirror>, radians: f64, width: f64, height: f64) -> (f64, f64) {
        let (sin, cos) = radians.sin_cos();
        match mirror {
            None => (0.0, 0.0),
            Some(Mirror::Horizontal) => (width * cos, width * sin),
            Some(Mirror::Vertical) => (-height * sin, height * cos),
        }
    }

    pub(super) fn matrix(&self, width: f64, height: f64) -> [(&'static str, f64); 6] {
        let radians = self.rotation.to_radians();
        let (sin, cos) = radians.sin_cos();
        let (dx, dy) = Self::corner(self.mirror, radians, width, height);
        let across = if self.mirror == Some(Mirror::Horizontal) { -1.0 } else { 1.0 };
        let down = if self.mirror == Some(Mirror::Vertical) { -1.0 } else { 1.0 };
        [
            ("m00", cos * across), ("m01", -sin * down), ("m02", self.x + dx),
            ("m10", sin * across), ("m11", cos * down), ("m12", self.y + dy),
        ]
    }
}

/// Part of an ellipse. The angles are in radians, clockwise from the right side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EllipseArc {
    pub start: f64,
    pub end: f64,
    /// Size of the hole in relation to the ellipse, from 0 to 1.
    pub inner_radius: f64,
}

pub(super) fn parse_arc(nc: &Value) -> Option<EllipseArc> {
    let data = nc.get("arcData")?;
    let number = |key: &str, default: f64| data[key].as_f64().filter(|n| n.is_finite()).unwrap_or(default);
    let arc = EllipseArc {
        start: number("startingAngle", 0.0),
        end: number("endingAngle", std::f64::consts::TAU),
        inner_radius: number("innerRadius", 0.0).clamp(0.0, 1.0),
    };
    let whole = (arc.end - arc.start).abs() >= std::f64::consts::TAU - 0.001;
    (nc["type"] == "ELLIPSE" && !(whole && arc.inner_radius == 0.0)).then_some(arc)
}

pub fn default_layout_positioning() -> String {
    "AUTO".to_string()
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

pub fn default_blend_mode() -> String {
    "NORMAL".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableMode {
    pub mode_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableCollection {
    pub id: String,
    pub name: String,
    pub default_mode_id: String,
    pub modes: Vec<VariableMode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentCatalogEntry {
    pub doc_id: String,
    pub doc_name: String,
    pub node_id: String,
    pub name: String,
    pub component_key: Option<String>,
    pub is_component_set: bool,
    pub width: f64,
    pub height: f64,
    pub description: Option<String>,
    pub variant_properties: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFigmaVariable {
    pub id: String,
    pub doc_id: String,
    pub name: String,
    #[serde(default)]
    pub collection_id: String,
    pub collection_name: String,
    /// COLOR | FLOAT | STRING | BOOLEAN
    pub value_type: String,
    pub value: Value,
    pub mode_values: HashMap<String, Value>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub color_formulas: HashMap<String, crate::editor::color_formulas::ColorFormula>,
    /// Target variable name when this variable aliases another Figma variable.
    #[serde(default)]
    pub alias_target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFigmaStyle {
    pub id: String,
    pub doc_id: String,
    pub name: String,
    /// FILL | TEXT
    pub style_type: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedFigDocument {
    pub id: String,
    pub name: String,
    pub file_path: Option<String>,
    pub role: DocumentRole,
    pub figma_version: u32,
    pub magic: String,
    pub node_count: usize,
    pub pages: Pages,
    /// Native components and variant sets carried on the internal Figma canvas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) internal_sets: Vec<FigNode>,
    pub components: Vec<ComponentCatalogEntry>,
    pub variables: Vec<RawFigmaVariable>,
    #[serde(default)]
    pub styles: Vec<RawFigmaStyle>,
    #[serde(default)]
    pub variable_collections: Vec<VariableCollection>,
    /// Instances of the pages shown without layers, because the file has more of them than the editor opens.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub closed_instances: usize,
    /// Image hash -> data URI (for preview / asset export)
    pub images: HashMap<String, String>,
    pub thumbnail_data_uri: Option<String>,
}

/// Preserved original `.fig` archive data kept in Rust memory (never sent over IPC)
/// so saving edited files performs lossless Round-Trip Patching using the original Kiwi schema.
#[derive(Debug, Clone)]
pub struct RawFigArchive {
    /// A paste with an explicit source is self-contained. Session only, never serialized.
    pub(crate) file_only: bool,
    pub magic: String,
    pub figma_version: u32,
    pub chunk1_is_zstd: bool,
    pub raw_schema_deflated: Vec<u8>,
    pub schema: KiwiSchema,
    pub root_name: String,
    pub raw_message: Value,
    pub extra_zip_files: Vec<(String, Vec<u8>)>,
}

/// Parse a `.fig` file from disk (ZIP archive or raw `canvas.fig`).
pub fn parse_fig_file(path: &Path, role: DocumentRole) -> AppResult<ParsedFigDocument> {
    let (doc, _) = parse_fig_file_with_archive(path, role)?;
    Ok(doc)
}

/// Parse a `.fig` file from disk and preserve its `RawFigArchive` for lossless round-trip saves.
pub fn parse_fig_file_with_archive(
    path: &Path,
    role: DocumentRole,
) -> AppResult<(ParsedFigDocument, RawFigArchive)> {
    let bytes = std::fs::read(path)?;
    let default_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();
    parse_fig_bytes_with_archive(
        &bytes,
        Some(path.to_string_lossy().into_owned()),
        default_name,
        role,
    )
}

/// Parse a Figma clipboard string (`<!--(figma)...(/figma)-->` HTML or base64).
pub fn parse_figma_clipboard(payload: &str, name: Option<String>) -> AppResult<ParsedFigDocument> {
    let (doc, _) = parse_figma_clipboard_with_archive(payload, name)?;
    Ok(doc)
}

/// Parse a Figma clipboard string and preserve its `RawFigArchive`.
pub fn parse_figma_clipboard_with_archive(
    payload: &str,
    name: Option<String>,
) -> AppResult<(ParsedFigDocument, RawFigArchive)> {
    let (_, bytes) = extract_figma_clipboard_bytes(payload)?;
    let (mut doc, archive) = parse_fig_bytes_with_archive(
        &bytes,
        None,
        "Seleção do Figma".into(),
        DocumentRole::Clipboard,
    )?;
    let mut roots = doc.pages.iter().flat_map(|page| &page.children);
    let first = roots.next().ok_or_else(|| {
        AppError::FigmaParse(
            "A seleção não contém camadas visíveis. Copie um frame ou uma camada no Figma.".into(),
        )
    })?;
    let other_count = roots.count();
    if let Some(custom) = name.filter(|n| !n.trim().is_empty()) {
        doc.name = custom;
    } else if !first.name.trim().is_empty() {
        let title = first.name.replace(['/', '\\', ':'], " · ");
        doc.name = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if other_count > 0 {
            doc.name.push_str(&format!(" +{other_count}"));
        }
    }
    Ok((doc, archive))
}

/// Parse raw `.fig` bytes (auto-detects ZIP archive vs raw `fig-kiwi` / `fig-jam.`).
pub fn parse_fig_bytes(
    bytes: &[u8],
    file_path: Option<String>,
    default_name: String,
    role: DocumentRole,
) -> AppResult<ParsedFigDocument> {
    let (doc, _) = parse_fig_bytes_with_archive(bytes, file_path, default_name, role)?;
    Ok(doc)
}

/// Ceilings for what a `.fig` may expand to. They are far above real files; they exist so that a
/// small hostile file or clipboard cannot exhaust the memory.
#[derive(Clone, Copy)]
struct Limits {
    /// All entries of the ZIP, together.
    archive: u64,
    /// The schema chunk, decompressed. Figma's is far under 1 MB.
    schema: u64,
    /// The message chunk, decompressed.
    chunk: u64,
    /// Estimated memory of the decoded message, which is many times its size in bytes.
    decoded: usize,
}

const LIMITS: Limits = Limits {
    archive: 1 << 30,
    schema: 16 << 20,
    chunk: 512 << 20,
    decoded: 2 << 30,
};

/// Parse raw `.fig` bytes and return both `ParsedFigDocument` and `RawFigArchive`.
pub fn parse_fig_bytes_with_archive(
    bytes: &[u8],
    file_path: Option<String>,
    default_name: String,
    role: DocumentRole,
) -> AppResult<(ParsedFigDocument, RawFigArchive)> {
    parse_within(bytes, file_path, default_name, role, LIMITS)
}

fn parse_within(
    bytes: &[u8],
    file_path: Option<String>,
    default_name: String,
    role: DocumentRole,
    limits: Limits,
) -> AppResult<(ParsedFigDocument, RawFigArchive)> {
    let mut images: HashMap<String, String> = HashMap::new();
    let mut thumbnail_data_uri: Option<String> = None;
    let mut doc_name = default_name;
    let mut extra_zip_files: Vec<(String, Vec<u8>)> = Vec::new();

    let canvas_bytes = if bytes.len() >= 2 && &bytes[0..2] == b"PK" {
        let cursor = Cursor::new(bytes);
        let mut archive = ZipArchive::new(cursor)?;
        let mut canvas_data: Option<Vec<u8>> = None;
        let mut budget = limits.archive;

        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let entry_name = file.name().to_string();
            if entry_name == "canvas.fig" || (canvas_data.is_none() && entry_name.ends_with(".fig"))
            {
                canvas_data = Some(read_entry(&mut file, &mut budget, limits.archive)??);
            } else if entry_name == "meta.json" {
                if let Ok(buf) = read_entry(&mut file, &mut budget, limits.archive)? {
                    if let Ok(text) = std::str::from_utf8(&buf) {
                        if let Ok(meta) = serde_json::from_str::<Value>(text) {
                            if let Some(n) = meta.get("file_name").and_then(|v| v.as_str()) {
                                if !n.is_empty() {
                                    doc_name = n.to_string();
                                }
                            }
                        }
                    }
                    extra_zip_files.push((entry_name, buf));
                }
            } else if entry_name == "thumbnail.png" {
                if let Ok(buf) = read_entry(&mut file, &mut budget, limits.archive)? {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
                    thumbnail_data_uri = Some(format!("data:image/png;base64,{}", b64));
                    extra_zip_files.push((entry_name, buf));
                }
            } else if entry_name.starts_with("images/") && !file.is_dir() {
                let hash = entry_name.trim_start_matches("images/").to_string();
                if let Ok(buf) = read_entry(&mut file, &mut budget, limits.archive)? {
                    if !buf.is_empty() {
                        let mime = detect_image_mime(&buf);
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
                        images.insert(hash, format!("data:{};base64,{}", mime, b64));
                        extra_zip_files.push((entry_name, buf));
                    }
                }
            } else if !file.is_dir() {
                if let Ok(buf) = read_entry(&mut file, &mut budget, limits.archive)? {
                    extra_zip_files.push((entry_name, buf));
                }
            }
        }

        canvas_data.ok_or_else(|| {
            AppError::FigmaParse("ZIP archive does not contain a canvas.fig entry".into())
        })?
    } else {
        bytes.to_vec()
    };

    parse_canvas_kiwi(
        &canvas_bytes,
        doc_name,
        file_path,
        role,
        images,
        thumbnail_data_uri,
        extra_zip_files,
        limits,
    )
}

fn too_large(limit: u64) -> AppError {
    AppError::FigTooLarge(limit >> 20)
}

/// Read one ZIP entry out of what is left of the archive's budget. The outer error stops the load;
/// the inner one is a damaged entry, which the caller may skip.
fn read_entry(
    entry: &mut impl Read,
    budget: &mut u64,
    limit: u64,
) -> AppResult<std::io::Result<Vec<u8>>> {
    let mut buf = Vec::new();
    let read = entry.take(*budget + 1).read_to_end(&mut buf);
    if buf.len() as u64 > *budget {
        return Err(too_large(limit));
    }
    *budget -= buf.len() as u64;
    Ok(read.map(|_| buf))
}

/// Read a compressed stream up to `limit`. `None` means the stream is damaged or empty.
fn inflate(stream: impl Read, limit: u64) -> AppResult<Option<Vec<u8>>> {
    let mut out = Vec::new();
    let read = stream.take(limit + 1).read_to_end(&mut out);
    if out.len() as u64 > limit {
        return Err(too_large(limit));
    }
    Ok((read.is_ok() && !out.is_empty()).then_some(out))
}

pub(crate) fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        "image/svg+xml"
    } else {
        "application/octet-stream"
    }
}

fn decompress_chunk(chunk: &[u8], limit: u64) -> AppResult<Vec<u8>> {
    let damaged = || AppError::FigmaParse("Damaged or unsupported compressed chunk".into());
    // Zstandard magic number.
    if chunk.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        let stream = zstd::stream::read::Decoder::new(Cursor::new(chunk))?;
        return inflate(stream, limit)?.ok_or_else(damaged);
    }
    // Raw DEFLATE is Figma's usual chunk compression; some writers add the zlib wrapper.
    if let Some(out) = inflate(DeflateDecoder::new(chunk), limit)? {
        return Ok(out);
    }
    inflate(ZlibDecoder::new(chunk), limit)?.ok_or_else(damaged)
}

#[allow(clippy::too_many_arguments)]
fn parse_canvas_kiwi(
    data: &[u8],
    doc_name: String,
    file_path: Option<String>,
    role: DocumentRole,
    images: HashMap<String, String>,
    thumbnail_data_uri: Option<String>,
    extra_zip_files: Vec<(String, Vec<u8>)>,
    limits: Limits,
) -> AppResult<(ParsedFigDocument, RawFigArchive)> {
    if data.len() < 16 {
        return Err(AppError::FigmaParse(
            "File too small to be a valid Figma Kiwi payload".into(),
        ));
    }

    let magic = String::from_utf8_lossy(&data[0..8]).to_string();
    if magic != "fig-kiwi" && magic != "fig-jam." {
        return Err(AppError::FigmaParse(format!(
            "Unsupported Figma magic header '{}' (expected 'fig-kiwi' or 'fig-jam.')",
            magic
        )));
    }

    let version = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let mut offset = 12usize;
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut raw_schema_deflated: Vec<u8> = Vec::new();
    let mut chunk1_is_zstd = false;

    while offset + 4 <= data.len() {
        let chunk_len = u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        if offset + chunk_len > data.len() {
            break;
        }
        let raw_chunk = &data[offset..offset + chunk_len];
        offset += chunk_len;
        if chunks.is_empty() {
            raw_schema_deflated = raw_chunk.to_vec();
        }
        if chunks.len() == 1 && raw_chunk.len() >= 4 && raw_chunk[0..4] == [0x28, 0xB5, 0x2F, 0xFD] {
            chunk1_is_zstd = true;
        }
        chunks.push(decompress_chunk(raw_chunk, if chunks.is_empty() { limits.schema } else { limits.chunk })?);
        if chunks.len() >= 2 {
            break;
        }
    }

    if chunks.len() < 2 {
        return Err(AppError::FigmaParse(format!(
            "Expected at least 2 Kiwi chunks (schema + message), found {}",
            chunks.len()
        )));
    }

    let schema = decode_binary_schema(&chunks[0])?;
    let root_name = if schema.find_definition_index("Message").is_some() {
        "Message".to_string()
    } else {
        schema
            .definitions
            .last()
            .map(|d| d.name.clone())
            .ok_or_else(|| AppError::FigmaParse("Empty Kiwi schema".into()))?
    };

    let mut message = decode_message_within(&schema, &root_name, &chunks[1], limits.decoded)?;
    let doc_id = Uuid::new_v4().to_string();
    let doc = build_document_from_message(
        doc_id,
        doc_name,
        file_path,
        role,
        version,
        magic.clone(),
        &mut message,
        images,
        thumbnail_data_uri,
    )?;
    let archive = RawFigArchive {
        file_only: false,
        magic,
        figma_version: version,
        chunk1_is_zstd,
        raw_schema_deflated,
        schema,
        root_name,
        raw_message: message,
        extra_zip_files,
    };
    Ok((doc, archive))
}

fn guid_to_string(v: &Value) -> Option<String> {
    let obj = v.as_object()?;
    let session = obj.get("sessionID")?.as_u64().or_else(|| obj.get("sessionID")?.as_i64().map(|x| x as u64))?;
    let local = obj.get("localID")?.as_u64().or_else(|| obj.get("localID")?.as_i64().map(|x| x as u64))?;
    Some(format!("{}:{}", session, local))
}

fn parse_color(v: &Value) -> Option<RgbaColor> {
    let obj = v.as_object()?;
    Some(RgbaColor {
        r: obj.get("r").and_then(|x| x.as_f64()).unwrap_or(0.0),
        g: obj.get("g").and_then(|x| x.as_f64()).unwrap_or(0.0),
        b: obj.get("b").and_then(|x| x.as_f64()).unwrap_or(0.0),
        a: obj.get("a").and_then(|x| x.as_f64()).unwrap_or(1.0),
    })
}

pub(super) fn parse_paints(v: Option<&Value>) -> Vec<Paint> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let obj = p.as_object()?;
            let paint_type = obj
                .get("type")
                .and_then(|x| x.as_str())
                .unwrap_or("SOLID")
                .to_string();
            let visible = obj.get("visible").and_then(|x| x.as_bool()).unwrap_or(true);
            let opacity = obj.get("opacity").and_then(|x| x.as_f64()).unwrap_or(1.0);
            let color = obj.get("color").and_then(parse_color);
            let image_hash = obj
                .get("image")
                .and_then(|img| img.get("hash"))
                .and_then(|h| {
                    if let Some(s) = h.as_str() {
                        // Real Figma encodes `Image.hash` as `byte[]` (20-byte SHA-1 -> base64 in our Kiwi codec);
                        // convert 20-byte base64 into lowercase 40-char hex matching `images/<hex>`.
                        if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(s) {
                            if raw.len() == 20 {
                                return Some(crate::figma::compat::bytes_to_hex(&raw));
                            }
                        }
                        Some(s.to_string())
                    } else if let Some(arr) = h.as_array() {
                        let bytes: Vec<u8> = arr
                            .iter()
                            .filter_map(|x| x.as_u64().map(|b| b as u8))
                            .collect();
                        if !bytes.is_empty() {
                            Some(crate::figma::compat::bytes_to_hex(&bytes))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });
            let bound_variable = obj
                .get("colorVar")
                .and_then(|cv| cv.get("value"))
                .and_then(|vv| vv.get("alias"))
                .and_then(|a| a.get("guid"))
                .and_then(guid_to_string)
                .or_else(|| {
                    obj.get("boundVariable")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                });
            let gradient_stops: Vec<GradientStop> = obj
                .get("stops")
                .and_then(|s| s.as_array())
                .map(|stops| {
                    stops
                        .iter()
                        .filter_map(|st| {
                            let color = st.get("color").and_then(parse_color)?;
                            let position = st
                                .get("position")
                                .and_then(|x| x.as_f64())
                                .unwrap_or(0.0);
                            Some(GradientStop { position, color })
                        })
                        .collect()
                })
                .unwrap_or_default();

            let gradient_transform = obj.get("transform").and_then(|tf| {
                Some([
                    tf.get("m00")?.as_f64().unwrap_or(1.0),
                    tf.get("m01")?.as_f64().unwrap_or(0.0),
                    tf.get("m02")?.as_f64().unwrap_or(0.0),
                    tf.get("m10")?.as_f64().unwrap_or(0.0),
                    tf.get("m11")?.as_f64().unwrap_or(1.0),
                    tf.get("m12")?.as_f64().unwrap_or(0.0),
                ])
            });

            let image_scale_mode = obj
                .get("imageScaleMode")
                .and_then(|s| s.as_str())
                .map(|s| s.to_string());

            Some(Paint {
                paint_type,
                visible,
                opacity,
                color,
                image_hash,
                bound_variable,
                gradient_stops,
                gradient_transform,
                image_scale_mode,
            })
        })
        .collect()
}

pub(super) fn parse_effects(v: Option<&Value>) -> Vec<Effect> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|e| {
            let obj = e.as_object()?;
            let raw_effect_type = obj
                .get("type")
                .and_then(|x| x.as_str())
                .unwrap_or("DROP_SHADOW");
            let effect_type = if raw_effect_type == "FOREGROUND_BLUR" {
                "LAYER_BLUR".to_string()
            } else {
                raw_effect_type.to_string()
            };
            let visible = obj.get("visible").and_then(|x| x.as_bool()).unwrap_or(true);
            let radius = obj.get("radius").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let offset_x = obj
                .get("offset")
                .and_then(|o| o.get("x"))
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0);
            let offset_y = obj
                .get("offset")
                .and_then(|o| o.get("y"))
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0);
            let spread = obj.get("spread").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let color = obj.get("color").and_then(parse_color);
            Some(Effect {
                effect_type,
                visible,
                radius,
                offset_x,
                offset_y,
                spread,
                color,
            })
        })
        .collect()
}

pub(super) fn infer_font_weight(style: &str) -> u32 {
    let s = style.to_lowercase().replace(' ', "");
    if s.contains("thin") || s.contains("hairline") {
        100
    } else if s.contains("extralight") || s.contains("ultralight") {
        200
    } else if s.contains("light") {
        300
    } else if s.contains("medium") {
        500
    } else if s.contains("semibold") || s.contains("demibold") {
        600
    } else if s.contains("extrabold") || s.contains("ultrabold") {
        800
    } else if s.contains("black") || s.contains("heavy") {
        900
    } else if s.contains("bold") {
        700
    } else {
        400
    }
}

fn build_document_from_message(
    doc_id: String,
    doc_name: String,
    file_path: Option<String>,
    role: DocumentRole,
    figma_version: u32,
    magic: String,
    message: &mut Value,
    images: HashMap<String, String>,
    thumbnail_data_uri: Option<String>,
) -> AppResult<ParsedFigDocument> {
    // Extract binary blobs (`Message.blobs[i].bytes` -> raw bytes for commandsBlob & vectorNetworkBlob)
    let blobs: Vec<Vec<u8>> = message
        .get("blobs")
        .and_then(|b| b.as_array())
        .map(|arr| {
            arr.iter()
                .map(|item| {
                    item.get("bytes")
                        .and_then(|v| v.as_str())
                        .and_then(decode_blob_base64)
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();

    let node_changes = message
        .get_mut("nodeChanges")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            AppError::FigmaParse("Decoded Kiwi message does not contain 'nodeChanges' array".into())
        })?;
    let mut images = images;
    // Clipboard messages embed image bytes in Message.blobs instead of a
    // separate images/ directory. Resolve only the paints used by the nodes
    // and by the changes that instances make to the layers of a component.
    for nc in node_changes.iter_mut() {
        embed_images(nc, &blobs, &mut images);
        for edit in nc.pointer_mut("/symbolData/symbolOverrides").and_then(Value::as_array_mut).into_iter().flatten() {
            embed_images(edit, &blobs, &mut images);
        }
    }
    let mut raw_nodes: HashMap<String, &Value> = HashMap::new();
    let mut file_order: Vec<String> = Vec::new();
    let mut children_by_parent: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut variable_sets: HashMap<String, String> = HashMap::new();
    let mut variable_collections: Vec<VariableCollection> = Vec::new();
    let mut variables: Vec<RawFigmaVariable> = Vec::new();
    let mut symbol_names: HashMap<String, (String, Option<String>)> = HashMap::new();

    // First pass: index nodes, parent-child links, variable sets/modes, and symbols
    for nc in node_changes.iter() {
        let Some(id) = nc.get("guid").and_then(guid_to_string) else {
            continue;
        };
        let node_type = nc.get("type").and_then(|v| v.as_str()).unwrap_or("UNKNOWN");
        let name = nc
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unnamed")
            .to_string();

        if node_type == "VARIABLE_SET" {
            variable_sets.insert(id.clone(), name.clone());
            let modes: Vec<VariableMode> = nc
                .get("variableSetModes")
                .and_then(|m| m.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .map(|(i, m)| VariableMode {
                            mode_id: m
                                .get("id")
                                .and_then(guid_to_string)
                                .or_else(|| m.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                                .unwrap_or_else(|| format!("mode-{}", i)),
                            name: m
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Default")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![VariableMode {
                        mode_id: "default".into(),
                        name: "Default".into(),
                    }]
                });
            let default_mode_id = modes
                .first()
                .map(|m| m.mode_id.clone())
                .unwrap_or_else(|| "default".into());
            variable_collections.push(VariableCollection {
                id: id.clone(),
                name: name.clone(),
                default_mode_id,
                modes,
            });
        } else if node_type == "SYMBOL" {
            symbol_names.insert(id.clone(), (name.clone(), component_key_for_node(nc)));
        }

        if let Some(parent_idx) = nc.get("parentIndex") {
            if let Some(parent_id) = parent_idx.get("guid").and_then(guid_to_string) {
                let pos = parent_idx
                    .get("position")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                children_by_parent
                    .entry(parent_id)
                    .or_default()
                    .push((pos, id.clone()));
            }
        }

        if raw_nodes.insert(id.clone(), nc).is_none() {
            file_order.push(id);
        }
    }
    // The map changes order on each read. Ids, tokens and the library must come out the same every time.
    let ordered: Vec<(&String, &Value)> = file_order.iter().map(|id| (id, raw_nodes[id])).collect();

    // Second pass: extract Figma variables
    for &(id, nc) in &ordered {
        let node_type = nc.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if node_type == "VARIABLE" {
            let name = nc
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("unnamed-token")
                .to_string();
            let set_id = nc
                .get("variableSetID")
                .and_then(|v| v.get("guid").or(Some(v)))
                .and_then(guid_to_string)
                .unwrap_or_default();
            let collection_name = variable_sets
                .get(&set_id)
                .cloned()
                .unwrap_or_else(|| "Tokens".to_string());
            let value_type = nc
                .get("variableResolvedType")
                .and_then(|v| v.as_str())
                .unwrap_or("STRING")
                .to_string();

            let mut mode_values = HashMap::new();
            let mut primary_value = Value::Null;

            if let Some(entries) = nc
                .get("variableDataValues")
                .and_then(|v| v.get("entries"))
                .and_then(|e| e.as_array())
            {
                for (idx, entry) in entries.iter().enumerate() {
                    let mode_key = entry
                        .get("modeID")
                        .and_then(guid_to_string)
                        .or_else(|| {
                            entry
                                .get("modeID")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                        })
                        .unwrap_or_else(|| format!("mode-{}", idx));
                    let val = extract_variable_value(entry.get("variableData").unwrap_or(entry));
                    if primary_value.is_null() {
                        primary_value = val.clone();
                    }
                    mode_values.insert(mode_key, val);
                }
            } else if let Some(val_obj) = nc.get("variableData") {
                primary_value = extract_variable_value(val_obj);
                mode_values.insert("default".into(), primary_value.clone());
            }

            variables.push(RawFigmaVariable {
                id: id.clone(),
                doc_id: doc_id.clone(),
                name,
                collection_id: set_id,
                collection_name,
                value_type,
                value: primary_value,
                mode_values,
                color_formulas: get_figmify_plugin_data(nc, "colorFormulas")
                    .and_then(|raw| serde_json::from_str(raw).ok()).unwrap_or_default(),
                alias_target: None,
            });
        }
    }

    // Keep same-collection native aliases as edges even after resolving their displayed values.
    let local_colors: HashMap<_, _> = variables.iter().filter(|v| v.value_type == "COLOR")
        .map(|v| (v.id.clone(), v.collection_id.clone())).collect();
    for var in variables.iter_mut().filter(|v| v.value_type == "COLOR") {
        for (mode, value) in &var.mode_values {
            if let Some(base) = extract_variable_alias_guid(value)
                .filter(|id| local_colors.get(id) == Some(&var.collection_id)) {
                var.color_formulas.insert(mode.clone(), crate::editor::color_formulas::ColorFormula::Alias { base });
            }
        }
    }
    resolve_variable_aliases(&mut variables);
    let styles = extract_local_styles(&ordered, &doc_id);

    // Sort children lexicographically by Figma fractional position string
    for list in children_by_parent.values_mut() {
        list.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let mut components: Vec<ComponentCatalogEntry> = Vec::new();
    let var_name_by_id: HashMap<String, String> = variables
        .iter()
        .map(|v| (v.id.clone(), v.name.clone()))
        .collect();

    // Find DOCUMENT root(s) or top-level CANVAS nodes (skip internalOnly canvases from visible pages!)
    let mut canvas_ids: Vec<String> = Vec::new();
    for &(id, nc) in &ordered {
        if nc.get("type").and_then(|v| v.as_str()) == Some("DOCUMENT") {
            if let Some(children) = children_by_parent.get(id) {
                for (_, cid) in children {
                    let is_internal = raw_nodes
                        .get(cid)
                        .and_then(|c| c.get("internalOnly"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if !is_internal {
                        canvas_ids.push(cid.clone());
                    }
                }
            }
        }
    }

    if canvas_ids.is_empty() {
        for &(id, nc) in &ordered {
            if nc.get("type").and_then(|v| v.as_str()) == Some("CANVAS")
                && !nc.get("internalOnly").and_then(|v| v.as_bool()).unwrap_or(false)
            {
                canvas_ids.push(id.clone());
            }
        }
    }

    // Clipboard snippets sometimes omit DOCUMENT/CANVAS and start directly at FRAME/INSTANCE
    if canvas_ids.is_empty() {
        let roots: Vec<String> = ordered
            .iter()
            .filter(|(_, nc)| {
                let p = nc.get("parentIndex").and_then(|pi| pi.get("guid")).and_then(guid_to_string);
                match p {
                    None => true,
                    Some(pid) => !raw_nodes.contains_key(&pid),
                }
            })
            .filter(|(_, nc)| {
                let t = nc.get("type").and_then(|v| v.as_str()).unwrap_or("");
                t != "VARIABLE" && t != "VARIABLE_SET"
            })
            .map(|(id, _)| (*id).clone())
            .collect();

        let mut virtual_children = Vec::new();
        for rid in roots {
            if let Some(node) = reconstruct_node(
                &rid,
                &doc_id,
                &doc_name,
                &raw_nodes,
                &children_by_parent,
                &symbol_names,
                &var_name_by_id,
                &blobs,
                &mut components,
                0,
            ) {
                virtual_children.push(node);
            }
        }
        let page = FigNode::new(crate::figma::parser::Layer {
            id: format!("{}:page-0", doc_id),
            doc_id: doc_id.clone(),
            name: "Clipboard Canvas".into(),
            node_type: "CANVAS".into(),
            visible: true,
            locked: false,
            clips_content: false,
            grid: None,
            live_control: None,
            layout_positioning: "AUTO".into(),
            opacity: 1.0,
            rotation: 0.0,
            blend_mode: "NORMAL".into(),
            is_mask: false,
            constraints: None,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            corner_radius: 0.0,
            corner_radii: None,
            fills: vec![],
            strokes: vec![],
            stroke_weight: 0.0,
            effects: vec![],
            auto_layout: None,
            text: None,
            component_key: None,
            is_component_set: false,
            instance_ref: None,
            bound_variables: HashMap::new(),
            vector_paths: vec![],
            vector_network: None,
            active_mode_id: None,
            active_modes: HashMap::new(),
            variant_properties: HashMap::new(),
            component_prop_defs: vec![],
            component_prop_refs: HashMap::new(),
            interactions: vec![],
            flow_start: None,
            color_styles: vec![],
            mirror: None,
            arc: None,
            conversions: Default::default(),
            children: virtual_children,
        });
        return Ok(ParsedFigDocument {
            id: doc_id,
            name: doc_name,
            file_path,
            role,
            figma_version,
            magic,
            node_count: raw_nodes.len(),
            pages: vec![page].into(),
            internal_sets: Vec::new(),
            components,
            variables,
            styles,
            variable_collections,
            closed_instances: 0,
            images,
            thumbnail_data_uri,
        });
    }

    let mut pages = Vec::new();
    for cid in canvas_ids {
        if let Some(page) = reconstruct_node(
            &cid,
            &doc_id,
            &doc_name,
            &raw_nodes,
            &children_by_parent,
            &symbol_names,
            &var_name_by_id,
            &blobs,
            &mut components,
            0,
        ) {
            pages.push(page);
        }
    }

    // Internal masters are dependencies, not additional pasted layers.
    let mut internal_sets = Vec::new();
    for &(id, change) in &ordered {
        if change["isStateGroup"] != true && change["type"] != "SYMBOL" { continue; }
        let internal = guid_to_string(&change["parentIndex"]["guid"])
            .and_then(|key| raw_nodes.get(&key)).is_some_and(|parent| parent["internalOnly"] == true);
        if internal {
            if let Some(set) = reconstruct_node(id, &doc_id, &doc_name, &raw_nodes,
                &children_by_parent, &symbol_names, &var_name_by_id, &blobs, &mut Vec::new(), 0) {
                internal_sets.push(set);
            }
        }
    }
    let closed_instances = super::roundtrip::variants::expand_instances(
        &mut pages,
        &mut internal_sets,
        &raw_nodes,
        &children_by_parent,
        &|id, change| read_layer(id, change, &doc_id, &raw_nodes, &symbol_names, &var_name_by_id, &blobs),
    );
    Ok(ParsedFigDocument {
        id: doc_id,
        name: doc_name,
        file_path,
        role,
        figma_version,
        magic,
        node_count: raw_nodes.len(),
        pages: pages.into(),
        internal_sets,
        components,
        variables,
        styles,
        variable_collections,
        closed_instances,
        images,
        thumbnail_data_uri,
    })
}

fn embed_images(change: &mut Value, blobs: &[Vec<u8>], images: &mut HashMap<String, String>) {
    for key in ["fillPaints", "strokePaints"] {
        let Some(paints) = change.get_mut(key).and_then(Value::as_array_mut) else {
            continue;
        };
        for paint in paints {
            let Some(image) = paint.get_mut("image") else {
                continue;
            };
            let Some(bytes) = image["dataBlob"]
                .as_u64()
                .and_then(|i| blobs.get(i as usize))
            else {
                continue;
            };
            let mime = detect_image_mime(bytes);
            if mime == "application/octet-stream" {
                continue;
            }
            let digest = image["hash"]
                .as_str()
                .and_then(decode_blob_base64)
                .filter(|raw| raw.len() == 20)
                .unwrap_or_else(|| {
                    // An inline blob may be the only reference. Assign its
                    // ID to the paint too, so the next copy can find it.
                    let hash = crate::figma::compat::sha1_bytes(bytes);
                    image["hash"] =
                        Value::String(base64::engine::general_purpose::STANDARD.encode(hash));
                    hash.to_vec()
                });
            let hash = crate::figma::compat::bytes_to_hex(&digest);
            images.entry(hash).or_insert_with(|| {
                format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                )
            });
        }
    }
}

pub(crate) fn extract_variable_alias_guid(val: &Value) -> Option<String> {
    let alias = val
        .get("alias")
        .or_else(|| val.get("value").and_then(|v| v.get("alias")))?;
    alias
        .get("guid")
        .and_then(guid_to_string)
        .or_else(|| guid_to_string(alias))
        .or_else(|| alias.as_str().map(str::to_owned))
}

// Keep live dimensions and independently selected palettes for VariableEnv.
// Flattening a dimension here disconnects it from future edits of the target.
fn preserve_mode_alias(source: &RawFigmaVariable, target: &RawFigmaVariable) -> bool {
    if source.doc_id != target.doc_id {
        return false;
    }
    if source.value_type == "FLOAT" && target.value_type == "FLOAT" {
        return true;
    }
    source.value_type == "COLOR"
        && target.value_type == "COLOR"
        && !source.collection_id.is_empty()
        && !target.collection_id.is_empty()
        && source.collection_id != target.collection_id
        && target.mode_values.len() > 1
}

fn resolve_variable_aliases(variables: &mut [RawFigmaVariable]) {
    let snapshot: HashMap<String, RawFigmaVariable> = variables
        .iter()
        .map(|v| (v.id.clone(), v.clone()))
        .collect();

    fn follow(
        val: &Value,
        preferred_mode: Option<&str>,
        lookup: &HashMap<String, RawFigmaVariable>,
        visited: &mut Vec<String>,
    ) -> (Value, Option<String>) {
        if visited.len() >= 16 {
            return (val.clone(), None);
        }
        let Some(target_id) = extract_variable_alias_guid(val) else {
            return (val.clone(), None);
        };
        if visited.contains(&target_id) {
            return (val.clone(), None);
        }
        let Some(target) = lookup.get(&target_id) else {
            return (val.clone(), None);
        };
        visited.push(target_id);
        let next_val = preferred_mode
            .and_then(|m| target.mode_values.get(m))
            .unwrap_or(&target.value);
        let (resolved, deeper_name) = follow(next_val, preferred_mode, lookup, visited);
        (resolved, Some(deeper_name.unwrap_or_else(|| target.name.clone())))
    }

    for var in variables.iter_mut() {
        let mut visited = vec![var.id.clone()];
        let (resolved_primary, target_name) = follow(&var.value, None, &snapshot, &mut visited);
        if target_name.is_some() {
            var.value = resolved_primary;
            var.alias_target = target_name;
        }
        let keys: Vec<String> = var.mode_values.keys().cloned().collect();
        for mode_key in keys {
            if let Some(raw_mode_val) = var.mode_values.get(&mode_key).cloned() {
                let mut mode_visited = vec![var.id.clone()];
                let (resolved_mode, alias_name) =
                    follow(&raw_mode_val, Some(&mode_key), &snapshot, &mut mode_visited);
                if alias_name.is_some() {
                    let independent = extract_variable_alias_guid(&raw_mode_val)
                        .and_then(|id| snapshot.get(&id))
                        .is_some_and(|target| preserve_mode_alias(var, target));
                    if !independent {
                        var.mode_values.insert(mode_key, resolved_mode);
                    }
                    if var.alias_target.is_none() {
                        var.alias_target = alias_name;
                    }
                }
            }
        }
    }
}

fn extract_local_styles(nodes: &[(&String, &Value)], doc_id: &str) -> Vec<RawFigmaStyle> {
    let mut styles = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for &(id, nc) in nodes {
        if nc
            .get("isSoftDeletedStyle")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            continue;
        }
        let Some(style_type) = nc
            .get("styleType")
            .and_then(|v| v.as_str())
            .filter(|t| matches!(*t, "FILL" | "TEXT"))
        else {
            continue;
        };
        let Some(name) = nc
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let dedup_key = format!("{}:{}", style_type, name.to_lowercase());
        if !seen.insert(dedup_key) {
            continue;
        }

        match style_type {
            "FILL" => {
                let paints = parse_paints(nc.get("fillPaints"));
                let Some(hex) = paints
                    .iter()
                    .find(|p| p.visible && p.paint_type == "SOLID")
                    .and_then(|p| p.color.as_ref())
                    .map(RgbaColor::to_hex)
                else {
                    continue;
                };
                styles.push(RawFigmaStyle {
                    id: id.clone(),
                    doc_id: doc_id.to_string(),
                    name: name.to_string(),
                    style_type: "FILL".into(),
                    value: Value::String(hex),
                });
            }
            "TEXT" => {
                let font_family = nc
                    .get("fontName")
                    .and_then(|f| f.get("family"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Inter")
                    .to_string();
                let font_style = nc
                    .get("fontName")
                    .and_then(|f| f.get("style"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Regular");
                let font_weight = infer_font_weight(font_style);
                let font_size = nc.get("fontSize").and_then(|v| v.as_f64()).unwrap_or(14.0);
                let line_height = line_height_px(&nc["lineHeight"], font_size);
                let letter_spacing = letter_spacing_px(&nc["letterSpacing"], font_size);
                let css = match line_height {
                    Some(lh) => format!(
                        "{} {}px/{}px \"{}\"",
                        font_weight,
                        font_size.round() as i64,
                        lh.round() as i64,
                        font_family
                    ),
                    None => format!(
                        "{} {}px \"{}\"",
                        font_weight,
                        font_size.round() as i64,
                        font_family
                    ),
                };
                styles.push(RawFigmaStyle {
                    id: id.clone(),
                    doc_id: doc_id.to_string(),
                    name: name.to_string(),
                    style_type: "TEXT".into(),
                    value: serde_json::json!({
                        "fontFamily": font_family,
                        "fontWeight": font_weight,
                        "fontSize": font_size,
                        "lineHeight": line_height,
                        "letterSpacing": letter_spacing,
                        "css": css,
                    }),
                });
            }
            _ => {}
        }
    }

    styles.sort_by(|a, b| a.style_type.cmp(&b.style_type).then(a.name.cmp(&b.name)));
    styles
}

fn extract_variable_value(val_obj: &Value) -> Value {
    if let Some(inner) = val_obj.get("value") {
        if let Some(color) = inner.get("colorValue").and_then(parse_color) {
            return Value::String(color.to_hex());
        }
        if let Some(f) = inner.get("floatValue").and_then(|v| v.as_f64()) {
            return Value::from(f);
        }
        if let Some(s) = inner.get("textValue").and_then(|v| v.as_str()) {
            return Value::String(s.to_string());
        }
        if let Some(b) = inner.get("boolValue").and_then(|v| v.as_bool()) {
            return Value::Bool(b);
        }
        return inner.clone();
    }
    if let Some(color) = val_obj.get("colorValue").and_then(parse_color) {
        return Value::String(color.to_hex());
    }
    if let Some(f) = val_obj.get("floatValue").and_then(|v| v.as_f64()) {
        return Value::from(f);
    }
    if let Some(s) = val_obj.get("textValue").and_then(|v| v.as_str()) {
        return Value::String(s.to_string());
    }
    val_obj.clone()
}

#[allow(clippy::too_many_arguments)]
fn reconstruct_node(
    id: &str,
    doc_id: &str,
    doc_name: &str,
    raw_nodes: &HashMap<String, &Value>,
    children_by_parent: &HashMap<String, Vec<(String, String)>>,
    symbol_names: &HashMap<String, (String, Option<String>)>,
    var_name_by_id: &HashMap<String, String>,
    blobs: &[Vec<u8>],
    components: &mut Vec<ComponentCatalogEntry>,
    depth: usize,
) -> Option<FigNode> {
    if depth > 48 {
        return None;
    }
    let nc = raw_nodes.get(id)?;
    let mut node = read_layer(id, nc, doc_id, raw_nodes, symbol_names, var_name_by_id, blobs)?;
    for (_, cid) in children_by_parent.get(id).into_iter().flatten() {
        node.children.extend(reconstruct_node(
            cid,
            doc_id,
            doc_name,
            raw_nodes,
            children_by_parent,
            symbol_names,
            var_name_by_id,
            blobs,
            components,
            depth + 1,
        ));
    }
    sync_visible_texts(&mut node, nc);

    if node.node_type == "SYMBOL" || node.is_component_set {
        let variant_properties = node
            .name
            .split(',')
            .filter_map(|part| part.split_once('=').map(|(k, _)| k.trim().to_string()))
            .collect();
        components.push(ComponentCatalogEntry {
            doc_id: doc_id.to_string(),
            doc_name: doc_name.to_string(),
            node_id: id.to_string(),
            name: node.name.clone(),
            component_key: node.component_key.clone(),
            is_component_set: node.is_component_set,
            width: node.width,
            height: node.height,
            description: nc
                .get("description")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            variant_properties,
        });
    }
    Some(node)
}

/// Figma edits the visible TEXT layer without updating Figmify plugin data.
/// Keep the component property in sync when the field comes back.
pub(super) fn sync_visible_texts(node: &mut FigNode, nc: &Value) {
    if nc["type"] != "FRAME" || !has_instance_metadata(nc) {
        return;
    }
    let node = &mut **node;
    let Some(instance) = &mut node.instance_ref else { return };
    for child in &node.children {
        if let Some(text) = &child.text {
            if child.name == "placeholder" || instance.overrides.contains_key(&child.name) {
                instance.overrides.insert(child.name.clone(), Value::String(text.characters.clone()));
            }
        }
    }
}

/// One layer without its children, which come from the file or from a component.
fn read_layer(
    id: &str,
    nc: &Value,
    doc_id: &str,
    raw_nodes: &HashMap<String, &Value>,
    symbol_names: &HashMap<String, (String, Option<String>)>,
    var_name_by_id: &HashMap<String, String>,
    blobs: &[Vec<u8>],
) -> Option<FigNode> {
    let raw_node_type = nc
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("FRAME");
    let is_figmify_instance = raw_node_type == "FRAME" && has_instance_metadata(nc);
    let node_type = if is_figmify_instance {
        "INSTANCE".to_string()
    } else {
        raw_node_type.to_string()
    };

    if node_type == "VARIABLE" || node_type == "VARIABLE_SET" {
        return None;
    }

    let name = nc
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Layer")
        .to_string();
    let visible = nc.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
    let locked = nc.get("locked").and_then(|v| v.as_bool()).unwrap_or(false);
    let clips_content = nc
        .get("frameMaskDisabled")
        .and_then(|v| v.as_bool())
        .map(|disabled| !disabled)
        .unwrap_or(node_type == "FRAME");
    let layout_positioning = nc
        .get("stackPositioning")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "AUTO".to_string());
    let opacity = nc.get("opacity").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let blend_mode = nc
        .get("blendMode")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "NORMAL".to_string());
    let is_mask = nc.get("mask").and_then(|v| v.as_bool()).unwrap_or(false);
    let constraints = {
        let h = nc.get("horizontalConstraint").and_then(|v| v.as_str());
        let v = nc.get("verticalConstraint").and_then(|v| v.as_str());
        if h.is_some() || v.is_some() {
            Some(NodeConstraints {
                horizontal: h.unwrap_or("MIN").to_string(),
                vertical: v.unwrap_or("MIN").to_string(),
            })
        } else {
            None
        }
    };
    let width = nc
        .get("size")
        .and_then(|s| s.get("x"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let height = nc
        .get("size")
        .and_then(|s| s.get("y"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let Placement { x, y, rotation, mirror } = Placement::read(nc.get("transform"), width, height);

    let corner_radius = nc
        .get("cornerRadius")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let corner_radii = if nc.get("rectangleCornerRadiiIndependent").and_then(|v| v.as_bool()).unwrap_or(false) {
        Some([
            nc.get("rectangleTopLeftCornerRadius").and_then(|v| v.as_f64()).unwrap_or(corner_radius),
            nc.get("rectangleTopRightCornerRadius").and_then(|v| v.as_f64()).unwrap_or(corner_radius),
            nc.get("rectangleBottomRightCornerRadius").and_then(|v| v.as_f64()).unwrap_or(corner_radius),
            nc.get("rectangleBottomLeftCornerRadius").and_then(|v| v.as_f64()).unwrap_or(corner_radius),
        ])
    } else {
        None
    };

    let mut fills = parse_paints(nc.get("fillPaints"));
    let figmify_fill_token = get_figmify_plugin_data(nc, "fillToken").map(|s| s.to_string());
    for (idx, fill) in fills.iter_mut().enumerate() {
        if fill.bound_variable.is_none() && idx == 0 {
            if let Some(ref tok) = figmify_fill_token {
                fill.bound_variable = Some(tok.clone());
            }
        }
        if let Some(vid) = &fill.bound_variable {
            if let Some(vname) = var_name_by_id.get(vid) {
                fill.bound_variable = Some(vname.clone());
            }
        }
    }
    let mut strokes = parse_paints(nc.get("strokePaints"));
    if let Some(tok) = get_figmify_plugin_data(nc, "strokeToken") {
        if let Some(first) = strokes.first_mut() {
            if first.bound_variable.is_none() {
                first.bound_variable = Some(tok.to_string());
            }
        }
    }
    let stroke_weight = nc
        .get("strokeWeight")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let effects = parse_effects(nc.get("effects"));

    let stack_mode = nc
        .get("stackMode")
        .and_then(|v| v.as_str())
        .unwrap_or("NONE");
    let stack_mode = if get_figmify_plugin_data(nc, "gridContainer") == Some("true") { "GRID" } else { stack_mode };
    let auto_layout = if stack_mode != "NONE" {
        let pad_h = nc.get("stackHorizontalPadding").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let pad_v = nc.get("stackVerticalPadding").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let pad_r = nc.get("stackPaddingRight").and_then(|v| v.as_f64()).unwrap_or(pad_h);
        let pad_b = nc.get("stackPaddingBottom").and_then(|v| v.as_f64()).unwrap_or(pad_v);
        Some(AutoLayout {
            mode: stack_mode.to_string(),
            spacing: nc.get("stackSpacing").and_then(|v| v.as_f64()).unwrap_or(0.0),
            padding_top: pad_v,
            padding_right: pad_r,
            padding_bottom: pad_b,
            padding_left: pad_h,
            primary_align: nc
                .get("stackPrimaryAlignItems")
                .and_then(|v| v.as_str())
                .unwrap_or("MIN")
                .to_string(),
            counter_align: nc
                .get("stackCounterAlignItems")
                .and_then(|v| v.as_str())
                .unwrap_or("MIN")
                .to_string(),
            primary_sizing: match nc
                .get("stackPrimarySizing")
                .and_then(|v| v.as_str())
                .unwrap_or("AUTO")
            {
                "RESIZE_TO_FIT" | "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE" => "AUTO".to_string(),
                other => other.to_string(),
            },
            counter_sizing: match nc
                .get("stackCounterSizing")
                .and_then(|v| v.as_str())
                // Desktop omits FIXED on the cross axis when saving or copying.
                .unwrap_or("FIXED")
            {
                "RESIZE_TO_FIT" | "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE" => "AUTO".to_string(),
                other => other.to_string(),
            },
            wrap: nc
                .get("stackWrap")
                .and_then(|v| v.as_str())
                .map(|s| s == "WRAP")
                .unwrap_or(false),
        })
    } else {
        None
    };

    let text = (node_type == "TEXT").then(|| text_style(nc, raw_nodes));

    let component_key = component_key_for_node(nc);
    let is_component_set = nc
        .get("isStateGroup")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut bound_variables = HashMap::new();
    if let Some(entries) = nc
        .get("variableConsumptionMap")
        .and_then(|m| m.get("entries"))
        .and_then(|e| e.as_array())
    {
        for entry in entries {
            let raw_field = entry
                .get("variableField")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let field = normalize_variable_field(raw_field);
            let target = entry
                .get("variableData")
                .and_then(|vd| vd.get("value"))
                .and_then(|v| v.get("alias"))
                .and_then(|a| a.get("guid"))
                .and_then(guid_to_string)
                .and_then(|gid| var_name_by_id.get(&gid).cloned().or(Some(gid)));
            if let Some(t) = target {
                bound_variables.insert(field, t);
            }
        }
    }
    if let Some(raw) = get_figmify_plugin_data(nc, "boundVariables") {
        if let Ok(saved) = serde_json::from_str::<HashMap<String, String>>(raw) {
            for (k, v) in saved {
                bound_variables.entry(k).or_insert(v);
            }
        }
    }
    let active_modes: HashMap<String, String> = get_figmify_plugin_data(nc, "activeModes")
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();
    let active_mode_id = active_modes.iter().min().map(|(_, mode)| mode.clone());

    let component_prop_defs = parse_component_prop_defs(nc);
    let component_prop_refs = parse_component_prop_refs(nc);

    let instance_ref = if node_type == "INSTANCE" {
        let sym_id = nc
            .get("symbolData")
            .and_then(|sd| sd.get("symbolID"))
            .and_then(guid_to_string)
            .or_else(|| {
                get_figmify_plugin_data(nc, "symbolId")
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
            .or_else(|| {
                nc.get("figmifySymbolId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            });
        let inst_ckey = component_key.clone().or_else(|| {
            nc.get("symbolData")
                .and_then(|sd| sd.get("componentKey"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });
        let (resolved_name, resolved_key, resolution, source_doc) =
            if let Some(sid) = &sym_id {
                if let Some((sname, skey)) = symbol_names.get(sid) {
                    (
                        Some(sname.clone()),
                        inst_ckey.clone().or_else(|| skey.clone()),
                        "local".to_string(),
                        Some(doc_id.to_string()),
                    )
                } else {
                    (
                        Some(name.clone()),
                        inst_ckey.clone(),
                        "unresolved_external".to_string(),
                        None,
                    )
                }
            } else {
                (
                    Some(name.clone()),
                    inst_ckey.clone(),
                    "unresolved_external".to_string(),
                    None,
                )
            };

        let text = match nc.get("symbolData") {
            Some(native) => crate::figma::compat::symbol_text_overrides(native),
            None if is_figmify_instance => get_figmify_plugin_data(nc, "textOverrides")
                .and_then(|raw| serde_json::from_str(raw).ok())
                .unwrap_or_default(),
            None => Default::default(),
        };
        let overrides = text
            .into_iter()
            .map(|(key, value)| (key, Value::String(value)))
            .collect();

        // Collect prop definitions from the local master symbol or its owning state group
        // so native `componentPropAssignments` map defID -> stripped display name.
        let mut master_defs = Vec::new();
        if let Some(sid) = &sym_id {
            if let Some(sym_nc) = raw_nodes.get(sid) {
                master_defs.extend(parse_component_prop_defs(sym_nc));
                if let Some(parent_id) = sym_nc
                    .get("parentIndex")
                    .and_then(|pi| pi.get("guid"))
                    .and_then(guid_to_string)
                {
                    if let Some(parent_nc) = raw_nodes.get(&parent_id) {
                        if parent_nc.get("isStateGroup").and_then(Value::as_bool) == Some(true) {
                            master_defs.extend(parse_component_prop_defs(parent_nc));
                        }
                    }
                }
            }
        }
        let component_prop_values = parse_component_prop_assignments(nc, &master_defs);

        Some(InstanceRef {
            symbol_id: sym_id.clone(),
            component_key: resolved_key,
            component_name: resolved_name,
            set_name: sym_id.as_deref().and_then(|id| component_set_name(raw_nodes.get(id)?, raw_nodes)),
            resolution,
            source_doc_id: source_doc,
            overrides,
            component_prop_values,
        })
    } else {
        None
    };

    // Decode real Figma vector geometry (`fillGeometry`, `strokeGeometry`, `vectorData.vectorNetworkBlob`)
    let mut vector_paths: Vec<VectorPathData> = Vec::new();
    for (field_name, is_stroke) in [("fillGeometry", false), ("strokeGeometry", true)] {
        if let Some(arr) = nc.get(field_name).and_then(|v| v.as_array()) {
            for geom in arr {
                let winding_rule = geom
                    .get("windingRule")
                    .and_then(|w| w.as_str())
                    .map(|w| if w == "ODD" { "evenodd" } else { "nonzero" })
                    .unwrap_or("nonzero")
                    .to_string();
                let decoded_path = geom
                    .get("commandsBlob")
                    .and_then(|b| b.as_u64())
                    .and_then(|idx| blobs.get(idx as usize))
                    .and_then(|raw| decode_commands_blob(raw))
                    .or_else(|| {
                        geom.get("commandsBlob")
                            .and_then(|b| b.as_str())
                            .and_then(decode_blob_base64)
                            .and_then(|raw| decode_commands_blob(&raw))
                    })
                    .or_else(|| geom.get("path").and_then(|s| s.as_str()).map(|s| s.to_string()));
                if let Some(data) = decoded_path {
                    vector_paths.push(VectorPathData {
                        data,
                        winding_rule,
                        is_stroke,
                        stroke_cap: None,
                        stroke_join: None,
                    });
                }
            }
        }
    }

    let mut vector_network = nc
        .get("vectorData")
        .and_then(|vd| vd.get("vectorNetworkBlob"))
        .and_then(|b| {
            b.as_u64()
                .and_then(|idx| blobs.get(idx as usize))
                .and_then(|raw| decode_vector_network_blob(raw))
                .or_else(|| {
                    b.as_str()
                        .and_then(decode_blob_base64)
                        .and_then(|raw| decode_vector_network_blob(&raw))
                })
        });
    if let Some(net) = &mut vector_network {
        let drawn = &nc["vectorData"]["normalizedSize"];
        net.drawn_size = drawn["x"].as_f64().zip(drawn["y"].as_f64()).map(|(x, y)| [x, y]);
    }
    if let Some(ref net) = vector_network {
        // A saved strokeGeometry describes the *outline*. Stroking it a
        // second time doubles the line. Prefer the same unscaled centerline
        // that Desktop sends on copy, leaving filled regions untouched.
        let unscaled = nc["vectorData"]["normalizedSize"] == nc["size"];
        let open_stroke = unscaled && net.regions.is_empty() && !net.segments.is_empty()
            && vector_paths.iter().all(|p| p.is_stroke);
        if vector_paths.is_empty() || open_stroke {
            vector_paths = vector_network_to_svg_paths(net);
        }
    }
    for path in &mut vector_paths {
        if path.is_stroke || !strokes.is_empty() {
            path.stroke_cap = nc["strokeCap"].as_str().map(str::to_owned);
            path.stroke_join = nc["strokeJoin"].as_str().map(str::to_owned);
        }
    }

    // Parse Figma variant key=value pairs from SYMBOL names inside Component Sets (e.g. "variant=Primary, size=md")
    let mut variant_properties = HashMap::new();
    if name.contains('=') {
        for part in name.split(',') {
            if let Some((k, v)) = part.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if !key.is_empty() && !val.is_empty() {
                    variant_properties.insert(key.to_string(), val.to_string());
                }
            }
        }
    }

    // Instances saved as frames keep a reference to the component, but their links are their own.
    let component = instance_ref.as_ref().and_then(|link| raw_nodes.get(link.symbol_id.as_ref()?));
    let interactions = match component {
        Some(component) if nc["type"] == "INSTANCE" => read_instance_links(nc, component),
        _ => read_links(nc),
    };

    Some(FigNode::new(crate::figma::parser::Layer {
        id: id.to_string(),
        doc_id: doc_id.to_string(),
        name,
        node_type,
        visible,
        locked,
        clips_content,
        layout_positioning,
        grid: crate::figma::grid::read(nc),
        live_control: get_figmify_plugin_data(nc, "liveControl").and_then(|v| v.parse().ok()),
        opacity,
        rotation,
        blend_mode,
        is_mask,
        constraints,
        x,
        y,
        width,
        height,
        corner_radius,
        corner_radii,
        fills,
        strokes,
        stroke_weight,
        effects,
        auto_layout,
        text,
        component_key,
        is_component_set,
        instance_ref,
        bound_variables,
        vector_paths,
        vector_network,
        active_mode_id,
        active_modes,
        variant_properties,
        component_prop_defs,
        component_prop_refs,
        interactions,
        flow_start: read_flow(nc),
        arc: parse_arc(nc),
        mirror,
        conversions: read_conversions(nc),
        color_styles: color_styles(nc, raw_nodes),
        children: Vec::new(),
    }))
}

fn strip_figma_prop_id_suffix(raw: &str) -> String {
    match raw.rsplit_once('#') {
        Some((head, tail))
            if !head.trim().is_empty()
                && tail
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == ':' || c == '-') =>
        {
            head.trim().to_string()
        }
        _ => raw.trim().to_string(),
    }
}

fn extract_component_prop_value(val: &Value) -> Value {
    if let Some(inner) = val.get("value").filter(|v| v.is_object()) {
        return extract_component_prop_value(inner);
    }
    if let Some(b) = val.get("boolValue").and_then(Value::as_bool) {
        return Value::Bool(b);
    }
    if let Some(s) = val.get("textValue").and_then(Value::as_str) {
        return Value::String(s.to_string());
    }
    if let Some(g) = val.get("guidValue").and_then(guid_to_string) {
        return Value::String(g);
    }
    if let Some(f) = val.get("floatValue").and_then(Value::as_f64) {
        return Value::from(f);
    }
    val.clone()
}

pub(crate) fn parse_component_prop_defs(nc: &Value) -> Vec<ComponentPropDef> {
    let mut defs = Vec::new();
    if let Some(arr) = nc.get("componentPropDefs").and_then(Value::as_array) {
        for def in arr {
            let raw_name = def.get("name").and_then(Value::as_str).unwrap_or("");
            let id = def
                .get("id")
                .and_then(guid_to_string)
                .or_else(|| def.get("id").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| raw_name.to_string());
            let name = strip_figma_prop_id_suffix(raw_name);
            let raw_type = def.get("type").and_then(Value::as_str).unwrap_or("TEXT");
            let prop_type = match raw_type {
                "BOOL" | "BOOLEAN" => "BOOLEAN",
                "TEXT" => "TEXT",
                "INSTANCE_SWAP" => "INSTANCE_SWAP",
                "VARIANT" => "VARIANT",
                other => other,
            }
            .to_string();
            let default_value = def
                .get("initialValue")
                .map(extract_component_prop_value)
                .filter(|v| !v.is_null() && v.as_object().is_none_or(|m| !m.is_empty()))
                .or_else(|| def.get("varValue").map(extract_component_prop_value))
                .unwrap_or_else(|| match prop_type.as_str() {
                    "BOOLEAN" => Value::Bool(false),
                    _ => Value::String(String::new()),
                });
            let preferred_values = def
                .get("preferredValues")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|pv| {
                            pv.get("key")
                                .and_then(Value::as_str)
                                .or_else(|| pv.as_str())
                                .map(str::to_owned)
                        })
                        .collect()
                })
                .unwrap_or_default();
            if !name.is_empty() {
                defs.push(ComponentPropDef {
                    id,
                    name,
                    prop_type,
                    default_value,
                    preferred_values,
                });
            }
        }
    }
    if let Some(raw) = get_figmify_plugin_data(nc, "componentPropDefs") {
        if let Ok(saved) = serde_json::from_str::<Vec<ComponentPropDef>>(raw) {
            for item in saved {
                if let Some(existing) = defs.iter_mut().find(|d| d.id == item.id || d.name == item.name) {
                    if existing.preferred_values.is_empty() && !item.preferred_values.is_empty() {
                        existing.preferred_values = item.preferred_values;
                    }
                } else {
                    defs.push(item);
                }
            }
        }
    }
    defs
}

pub(crate) fn parse_component_prop_refs(nc: &Value) -> HashMap<String, String> {
    let mut refs = HashMap::new();
    if let Some(arr) = nc.get("componentPropRefs").and_then(Value::as_array) {
        for entry in arr {
            let Some(def_id) = entry
                .get("defID")
                .and_then(guid_to_string)
                .or_else(|| entry.get("defID").and_then(Value::as_str).map(str::to_owned))
            else {
                continue;
            };
            let raw_field = entry
                .get("nodeField")
                .and_then(Value::as_str)
                .unwrap_or("");
            let field = match raw_field {
                "VISIBLE" | "visible" => "visible",
                "TEXT_DATA" | "CHARACTERS" | "characters" => "characters",
                "OVERRIDDEN_SYMBOL_ID" | "MAIN_COMPONENT" | "mainComponent" => "mainComponent",
                other => other,
            };
            if !field.is_empty() {
                refs.insert(field.to_string(), def_id);
            }
        }
    }
    if let Some(raw) = get_figmify_plugin_data(nc, "componentPropRefs") {
        if let Ok(saved) = serde_json::from_str::<HashMap<String, String>>(raw) {
            for (k, v) in saved {
                refs.entry(k).or_insert(v);
            }
        }
    }
    refs
}

pub(crate) fn parse_component_prop_assignments(
    nc: &Value,
    defs: &[ComponentPropDef],
) -> HashMap<String, Value> {
    let mut values = HashMap::new();
    if let Some(arr) = nc.get("componentPropAssignments").and_then(Value::as_array) {
        for entry in arr {
            let Some(def_id) = entry
                .get("defID")
                .and_then(guid_to_string)
                .or_else(|| entry.get("defID").and_then(Value::as_str).map(str::to_owned))
            else {
                continue;
            };
            let key = defs
                .iter()
                .find(|d| d.id == def_id)
                .map(|d| d.name.clone())
                .unwrap_or(def_id);
            if let Some(raw_val) = entry.get("value") {
                values.insert(key, extract_component_prop_value(raw_val));
            }
        }
    }
    if let Some(raw) = get_figmify_plugin_data(nc, "componentPropValues") {
        if let Ok(saved) = serde_json::from_str::<HashMap<String, Value>>(raw) {
            for (k, v) in saved {
                values.insert(k, v);
            }
        }
    }
    values
}

fn normalize_variable_field(raw: &str) -> String {
    match raw {
        "CORNER_RADIUS" | "TOP_LEFT_RADIUS" | "RECTANGLE_CORNER_RADII" => "cornerRadius".into(),
        "STACK_SPACING" | "ITEM_SPACING" => "itemSpacing".into(),
        "STACK_PADDING_TOP" | "PADDING_TOP" => "paddingTop".into(),
        "STACK_PADDING_RIGHT" | "PADDING_RIGHT" => "paddingRight".into(),
        "STACK_PADDING_BOTTOM" | "PADDING_BOTTOM" => "paddingBottom".into(),
        "STACK_PADDING_LEFT" | "PADDING_LEFT" => "paddingLeft".into(),
        "HEIGHT" => "height".into(),
        "STROKE_WEIGHT" => "strokeWeight".into(),
        "FONT_FAMILY" => "fontFamily".into(),
        "TEXT_FILL" => "fill".into(),
        other => other.to_string(),
    }
}

/// Line height in pixels, or `None` when the font decides. Figma saves "Auto" as 100 `PERCENT`
/// and a percentage typed by a person as a `RAW` multiplier of the font size.
pub(crate) fn line_height_px(saved: &Value, font_size: f64) -> Option<f64> {
    match line_height_ratio(saved) {
        Some(ratio) => Some(scaled_line_height(ratio, font_size)),
        None if saved["units"] == "PERCENT" => None,
        None => saved["value"].as_f64().map(|pixels| scaled_line_height(pixels, 1.0)),
    }
}

/// Letter spacing in pixels. Figma saves what a person typed as a percentage of the font size.
pub(crate) fn letter_spacing_px(saved: &Value, font_size: f64) -> Option<f64> {
    match letter_spacing_ratio(saved) {
        Some(ratio) => Some(scaled_line_height(ratio, font_size)),
        None => saved["value"].as_f64().map(|value| if value == 0.0 { 0.0 } else { value }),
    }
}

/// Zero is the same in any unit, so it is not a proportion.
fn letter_spacing_ratio(saved: &Value) -> Option<f64> {
    saved["value"].as_f64().filter(|value| saved["units"] == "PERCENT" && *value != 0.0).map(|value| value / 100.0)
}

fn line_height_ratio(saved: &Value) -> Option<f64> {
    let value = saved["value"].as_f64()?;
    match saved["units"].as_str() {
        Some("RAW") => Some(value),
        Some("PERCENT") if (value - 100.0).abs() >= 0.01 => Some(1.21 * value / 100.0),
        _ => None,
    }
}

/// Kiwi stores f32, whose noise would show up in the panel and in the generated code.
pub(crate) fn scaled_line_height(ratio: f64, font_size: f64) -> f64 {
    (ratio * font_size * 100.0).round() / 100.0
}

/// The name of the set a variant belongs to.
pub(super) fn component_set_name(symbol: &Value, raw_nodes: &HashMap<String, &Value>) -> Option<String> {
    let set = raw_nodes.get(&guid_to_string(&symbol["parentIndex"]["guid"])?)?;
    set["name"].as_str().filter(|_| set["isStateGroup"] == true).map(str::to_owned)
}

/// Session of the layers shown inside an instance of the file. They only exist in the editor:
/// saving turns their changes into overrides, so they cannot be added, removed or moved around.
pub(super) const INSTANCE_LAYERS: &str = "20000000:";

/// The same layer of the same instance always gets the same id, whatever else the file has.
pub(super) fn instance_layer_id(path: &str, attempt: u32) -> String {
    let digest = crate::figma::compat::sha1_bytes(path.as_bytes());
    let local = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("{INSTANCE_LAYERS}{}", local.wrapping_add(attempt))
}

pub(crate) fn is_instance_layer(id: &str) -> bool {
    id.starts_with(INSTANCE_LAYERS)
}

fn has_instance_metadata(nc: &Value) -> bool {
    get_figmify_plugin_data(nc, "role") == Some("INSTANCE")
        || nc["figmifyRole"] == "INSTANCE"
}

fn component_key_for_node(nc: &Value) -> Option<String> {
    if let Some(key) = get_figmify_plugin_data(nc, "variantKey") {
        return Some(key.to_owned());
    }
    // Figma keeps the frame's plugin data when the user promotes it to a
    // main component. That component no longer belongs to the old library.
    nc["componentKey"].as_str().filter(|key| !key.is_empty()).or_else(|| {
        if nc["type"] == "SYMBOL" && has_instance_metadata(nc) {
            None
        } else {
            get_figmify_plugin_data(nc, "componentKey").filter(|key| !key.is_empty())
        }
    }).map(str::to_owned)
}

pub(super) fn text_style(nc: &Value, raw_nodes: &HashMap<String, &Value>) -> TextStyle {
    let chars = nc
        .get("textData")
        .and_then(|td| td.get("characters"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // The layer keeps the values from before it followed the style. What Figma draws is the style.
    let shared = shared_text_style(nc, raw_nodes);
    let style = shared.as_ref().and_then(|(_, style)| *style);
    let typography = |field: &str| style.and_then(|style| style.get(field)).or_else(|| nc.get(field)).unwrap_or(&Value::Null);
    let font_family = typography("fontName")
        .get("family")
        .and_then(|v| v.as_str())
        .unwrap_or("Inter")
        .to_string();
    let font_style = typography("fontName")
        .get("style")
        .and_then(|v| v.as_str())
        .unwrap_or("Regular")
        .to_string();
    let font_size = typography("fontSize").as_f64().unwrap_or(14.0);
    let line_height = line_height_px(typography("lineHeight"), font_size);
    let letter_spacing = letter_spacing_px(typography("letterSpacing"), font_size);
    let text_align = nc
        .get("textAlignHorizontal")
        .and_then(|v| v.as_str())
        .unwrap_or("LEFT")
        .to_string();

    let styled_segments = parse_styled_text_segments(&chars, nc.get("textData"), raw_nodes);
    let max_lines = if nc["textTruncation"] == "ENDING" || nc["textAutoResize"] == "TRUNCATE" {
        let row = line_height.unwrap_or(font_size * 1.21).max(1.);
        let height = nc["size"]["y"].as_f64().unwrap_or(row);
        Some(nc["maxLines"].as_u64().filter(|n| *n > 0)
            .map(|n| n as usize).unwrap_or_else(|| ((height / row).floor() as usize).max(1)))
    } else {
        None
    };
    TextStyle {
        max_lines,
        characters: chars,
        font_family,
        font_weight: infer_font_weight(&font_style),
        font_style,
        font_size,
        line_height,
        line_height_ratio: line_height_ratio(typography("lineHeight")),
        letter_spacing,
        letter_spacing_ratio: letter_spacing_ratio(typography("letterSpacing")),
        text_align,
        styled_segments,
        shared_style: shared.map(|(shared, _)| shared),
        auto_width: nc["textAutoResize"] == "WIDTH_AND_HEIGHT",
    }
}

fn parse_styled_text_segments(chars: &str, text_data: Option<&Value>, raw_nodes: &HashMap<String, &Value>) -> Vec<StyledTextSegment> {
    let Some(td) = text_data else {
        return Vec::new();
    };
    let Some(style_ids) = td.get("characterStyleIDs").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let Some(table) = td.get("styleOverrideTable").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    if style_ids.is_empty() || table.is_empty() {
        return Vec::new();
    }

    let mut overrides: HashMap<u64, &Value> = HashMap::new();
    for entry in table {
        if let Some(sid) = entry.get("styleID").and_then(|v| v.as_u64()) {
            overrides.insert(sid, entry);
        }
    }

    let char_len = chars.chars().count();
    let mut segments = Vec::new();
    let mut run_start = 0usize;
    let mut run_id = style_ids[0].as_u64().unwrap_or(0);

    for (idx, val) in style_ids.iter().enumerate().take(char_len) {
        let sid = val.as_u64().unwrap_or(0);
        if sid != run_id {
            if let Some(ov) = overrides.get(&run_id) {
                segments.push(build_styled_segment(run_start, idx, ov, raw_nodes));
            }
            run_start = idx;
            run_id = sid;
        }
    }
    if run_start < char_len {
        if let Some(ov) = overrides.get(&run_id) {
            segments.push(build_styled_segment(run_start, char_len, ov, raw_nodes));
        }
    }
    segments
}

fn build_styled_segment(start: usize, end: usize, ov: &Value, raw_nodes: &HashMap<String, &Value>) -> StyledTextSegment {
    let style = shared_text_style(ov, raw_nodes).and_then(|(_, style)| style).unwrap_or(ov);
    let font_family = style
        .get("fontName")
        .and_then(|f| f.get("family"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let font_weight = style
        .get("fontName")
        .and_then(|f| f.get("style"))
        .and_then(|v| v.as_str())
        .map(infer_font_weight);
    let font_size = style.get("fontSize").and_then(|v| v.as_f64());
    let color = ov
        .get("fillPaints")
        .and_then(|p| p.as_array())
        .and_then(|a| a.first())
        .and_then(|p| p.get("color"))
        .and_then(parse_color);
    StyledTextSegment {
        italic: style["fontName"]["style"].as_str().map(|name| name.to_lowercase().contains("italic")),
        start,
        end,
        font_family,
        font_weight,
        font_size,
        color,
    }
}

/// Resolve cross-file `INSTANCE` references across all loaded `.fig` documents
/// (e.g., matching instances in `Screens.fig` against master `SYMBOL` definitions in `DS.fig`).
pub fn resolve_cross_file_references(documents: &mut [ParsedFigDocument]) {
    let mut by_key: HashMap<String, (String, String)> = HashMap::new();
    let mut by_name: HashMap<String, (String, String, Option<String>)> = HashMap::new();

    // Prioritize DesignSystem documents first, then all others
    for pass in 0..2 {
        for doc in documents.iter() {
            let is_ds = doc.role == DocumentRole::DesignSystem;
            if (pass == 0 && !is_ds) || (pass == 1 && is_ds) {
                continue;
            }
            for comp in &doc.components {
                if let Some(key) = &comp.component_key {
                    by_key
                        .entry(key.clone())
                        .or_insert_with(|| (doc.id.clone(), comp.name.clone()));
                }
                by_name
                    .entry(comp.name.to_lowercase())
                    .or_insert_with(|| (doc.id.clone(), comp.name.clone(), comp.component_key.clone()));
            }
        }
    }

    for doc in documents.iter_mut() {
        let current_doc_id = doc.id.clone();
        for i in 0..doc.pages.len() {
            if let Some(page) = resolve_node_refs(&doc.pages[i], &current_doc_id, &by_key, &by_name) {
                doc.pages[i] = page;
            }
        }
    }

    // GUIDs are local to each file. Only an absent local target can refer to another library.
    let snapshots: Vec<HashMap<String, RawFigmaVariable>> = documents.iter().map(|doc| {
        doc.variables.iter().map(|v| (v.id.clone(), v.clone())).collect()
    }).collect();
    let mut all_vars = HashMap::new();
    for local in &snapshots {
        for (id, var) in local {
            all_vars.entry(id.as_str()).or_insert(var);
        }
    }
    for (doc, local) in documents.iter_mut().zip(&snapshots) {
        let lookup = |id: &str| local.get(id).or_else(|| all_vars.get(id).copied());
        for var in &mut doc.variables {
            if let Some(target_id) = extract_variable_alias_guid(&var.value) {
                if let Some(target) = lookup(&target_id) {
                    if extract_variable_alias_guid(&target.value).is_none() {
                        var.value = target.value.clone();
                        var.alias_target = Some(target.name.clone());
                    }
                }
            }
            let keys: Vec<String> = var.mode_values.keys().cloned().collect();
            for mode_key in keys {
                if let Some(raw_val) = var.mode_values.get(&mode_key).cloned() {
                    if let Some(target_id) = extract_variable_alias_guid(&raw_val) {
                        if let Some(target) = lookup(&target_id) {
                            if preserve_mode_alias(var, target) {
                                continue;
                            }
                            let resolved = target
                                .mode_values
                                .get(&mode_key)
                                .unwrap_or(&target.value);
                            if extract_variable_alias_guid(resolved).is_none() {
                                var.mode_values.insert(mode_key, resolved.clone());
                                if var.alias_target.is_none() {
                                    var.alias_target = Some(target.name.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn resolve_node_refs(
    node: &FigNode,
    current_doc_id: &str,
    by_key: &HashMap<String, (String, String)>,
    by_name: &HashMap<String, (String, String, Option<String>)>,
) -> Option<FigNode> {
    let mut out = node.clone();
    if let Some(inst) = node.instance_ref.as_ref().filter(|i| i.resolution == "unresolved_external") {
        let matched = inst.component_key.as_ref().and_then(|key| by_key.get(key))
            .map(|(doc, name)| (doc, name, None))
            .or_else(|| {
                let name = inst.component_name.as_deref().unwrap_or(&node.name);
                by_name.get(&name.to_lowercase()).map(|(doc, name, key)| (doc, name, key.clone()))
            });
        if let Some((src_doc, name, key)) = matched {
            let inst = out.instance_ref.as_mut().unwrap();
            inst.component_name = Some(name.clone());
            if inst.component_key.is_none() {inst.component_key = key;}
            inst.source_doc_id = Some(src_doc.clone());
            inst.resolution = if src_doc == current_doc_id { "local" } else { "cross_file_ds" }.into();
        }
    }
    for (i, child) in node.children.iter().enumerate() {
        if let Some(updated) = resolve_node_refs(child, current_doc_id, by_key, by_name) {
            out.children[i] = updated;
        }
    }
    (!out.shared_with(node)).then_some(out)
}

/// Find a node by ID across all pages of a document.
pub fn find_node<'a>(doc: &'a ParsedFigDocument, node_id: &str) -> Option<&'a FigNode> {
    for page in &doc.pages {
        if let Some(found) = find_node_recursive(page, node_id) {
            return Some(found);
        }
    }
    None
}

fn find_node_recursive<'a>(node: &'a FigNode, node_id: &str) -> Option<&'a FigNode> {
    if node.id == node_id {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_node_recursive(child, node_id) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod limit_tests {
    use super::*;
    use flate2::{write::DeflateEncoder, write::ZlibEncoder, Compression};
    use std::io::Write;

    fn compressed(data: &[u8]) -> [(&'static str, Vec<u8>); 3] {
        let mut deflate = DeflateEncoder::new(Vec::new(), Compression::best());
        deflate.write_all(data).unwrap();
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
        zlib.write_all(data).unwrap();
        [
            ("zstd", zstd::bulk::compress(data, 3).unwrap()),
            ("deflate", deflate.finish().unwrap()),
            ("zlib", zlib.finish().unwrap()),
        ]
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn canvas() -> Vec<u8> {
        let bytes = crate::figma::sample::generate_sample_screen_fig().unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut canvas = Vec::new();
        archive.by_name("canvas.fig").unwrap().read_to_end(&mut canvas).unwrap();
        canvas
    }

    fn open(bytes: &[u8], limits: Limits) -> AppResult<ParsedFigDocument> {
        parse_within(bytes, None, "App.fig".into(), DocumentRole::Screen, limits).map(|(doc, _)| doc)
    }

    #[test]
    fn a_chunk_cannot_expand_past_its_limit() {
        for (kind, chunk) in compressed(&[0u8; 100_000]) {
            assert_eq!(decompress_chunk(&chunk, 100_000).unwrap().len(), 100_000, "{kind}");
            let error = decompress_chunk(&chunk, 99_999).unwrap_err();
            assert!(matches!(error, AppError::FigTooLarge(_)), "{kind}: {error}");
        }
    }

    #[test]
    fn a_damaged_chunk_is_an_error_and_not_taken_as_uncompressed_data() {
        let data: Vec<u8> = (0..20_000u32).flat_map(|i| i.to_le_bytes()).collect();
        for (kind, chunk) in compressed(&data) {
            assert!(decompress_chunk(&chunk[..chunk.len() / 2], 1 << 20).is_err(), "truncated {kind}");
        }
        assert!(decompress_chunk(b"\xff\xff\xff\xffnot compressed at all", 1 << 20).is_err());
    }

    #[test]
    fn archive_entries_share_one_limit() {
        let canvas = canvas();
        let image = vec![0u8; 100_000];
        let zip = zip_of(&[("canvas.fig", &canvas), ("images/abc", &image)]);
        let both = (canvas.len() + image.len()) as u64;

        assert_eq!(open(&zip, Limits { archive: both, ..LIMITS }).unwrap().images.len(), 1);
        // Too large must stop the load: skipping the image would drop it on the next save.
        assert!(matches!(open(&zip, Limits { archive: both - 1, ..LIMITS }), Err(AppError::FigTooLarge(_))));
        assert!(matches!(
            open(&zip, Limits { archive: canvas.len() as u64 - 1, ..LIMITS }),
            Err(AppError::FigTooLarge(_))
        ));
    }

    #[test]
    fn the_chunk_limit_applies_when_opening() {
        let error = open(&canvas(), Limits { chunk: 64, ..LIMITS });
        assert!(matches!(error, Err(AppError::FigTooLarge(_))));
    }

    #[test]
    fn the_schema_and_the_decoded_message_have_their_own_limits() {
        let canvas = canvas();
        for limits in [Limits { schema: 64, ..LIMITS }, Limits { decoded: 64, ..LIMITS }] {
            assert!(matches!(open(&canvas, limits), Err(AppError::FigTooLarge(_))));
        }
    }

    #[test]
    fn a_truncated_file_is_rejected() {
        let canvas = canvas();
        let zip = zip_of(&[("canvas.fig", &canvas)]);
        assert!(open(&zip[..zip.len() / 2], LIMITS).is_err());
        assert!(open(&canvas[..canvas.len() / 2], LIMITS).is_err());
    }

    #[test]
    fn variable_aliases_and_local_styles_are_resolved_safely() {
        let mut vars = vec![
            RawFigmaVariable {
                id: "1:10".into(),
                doc_id: "d1".into(),
                name: "palette/indigo-600".into(),
                collection_id: "1:1".into(),
                collection_name: "Primitives".into(),
                value_type: "COLOR".into(),
                value: Value::String("#4F46E5".into()),
                mode_values: HashMap::from([("m1".into(), Value::String("#4F46E5".into()))]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "1:11".into(),
                doc_id: "d1".into(),
                name: "semantic/primary".into(),
                collection_id: "1:2".into(),
                collection_name: "Semantic".into(),
                value_type: "COLOR".into(),
                value: serde_json::json!({"alias": {"guid": {"sessionID": 1, "localID": 10}}}),
                mode_values: HashMap::from([(
                    "m1".into(),
                    serde_json::json!({"alias": {"guid": {"sessionID": 1, "localID": 10}}}),
                )]),
                color_formulas: Default::default(),
                alias_target: None,
            },
            RawFigmaVariable {
                id: "1:12".into(),
                doc_id: "d1".into(),
                name: "cycle/a".into(),
                collection_id: "1:3".into(),
                collection_name: "Cycle".into(),
                value_type: "COLOR".into(),
                value: serde_json::json!({"alias": {"guid": {"sessionID": 1, "localID": 12}}}),
                mode_values: HashMap::new(),
                color_formulas: Default::default(),
                alias_target: None,
            },
        ];
        let mut independent = vars.clone();
        let alias = independent[1].mode_values["m1"].clone();
        independent[0].mode_values.insert("m2".into(), serde_json::json!("#0000FF"));
        resolve_variable_aliases(&mut independent);
        assert_eq!(independent[1].mode_values["m1"], alias);
        assert_eq!(independent[1].value, serde_json::json!("#4F46E5"));
        assert_eq!(independent[1].alias_target.as_deref(), Some("palette/indigo-600"));

        resolve_variable_aliases(&mut vars);
        assert_eq!(vars[1].value, Value::String("#4F46E5".into()));
        assert_eq!(vars[1].alias_target.as_deref(), Some("palette/indigo-600"));
        assert_eq!(vars[1].mode_values["m1"], Value::String("#4F46E5".into()));
        assert!(vars[2].alias_target.is_none());

        let fill_style = serde_json::json!({
            "type": "STYLE",
            "name": "Brand/Primary",
            "styleType": "FILL",
            "fillPaints": [{"type": "SOLID", "visible": true, "color": {"r": 0.31, "g": 0.275, "b": 0.898, "a": 1.0}}]
        });
        let text_style = serde_json::json!({
            "type": "STYLE",
            "name": "Heading/Title",
            "styleType": "TEXT",
            "fontName": {"family": "Inter", "style": "SemiBold"},
            "fontSize": 24.0,
            "lineHeight": {"value": 32.0, "units": "PIXELS"},
            "letterSpacing": {"value": 0.0, "units": "PIXELS"}
        });
        let deleted_style = serde_json::json!({
            "type": "STYLE",
            "name": "Deleted/Old",
            "styleType": "FILL",
            "isSoftDeletedStyle": true,
            "fillPaints": [{"type": "SOLID", "visible": true, "color": {"r": 1.0, "g": 0.0, "b": 0.0, "a": 1.0}}]
        });
        let ids = ["2:1", "2:2", "2:3"].map(String::from);
        let nodes = [(&ids[0], &fill_style), (&ids[1], &text_style), (&ids[2], &deleted_style)];
        let styles = extract_local_styles(&nodes, "d1");
        assert_eq!(styles.len(), 2);
        assert_eq!(styles[0].style_type, "FILL");
        assert_eq!(styles[0].name, "Brand/Primary");
        assert_eq!(styles[1].style_type, "TEXT");
        assert_eq!(styles[1].value["fontWeight"], 600);
    }

    #[test]
    fn parses_component_prop_defs_refs_and_assignments_stripping_figma_id_suffix() {
        let nc = serde_json::json!({
            "guid": {"sessionID": 1, "localID": 50},
            "type": "FRAME",
            "name": "Button",
            "isStateGroup": true,
            "componentPropDefs": [
                {
                    "id": {"sessionID": 1, "localID": 2},
                    "name": "showLeftIcon#1:2",
                    "type": "BOOL",
                    "initialValue": {"boolValue": false}
                },
                {
                    "id": {"sessionID": 1, "localID": 3},
                    "name": "label#1:3",
                    "type": "TEXT",
                    "initialValue": {"textValue": "Button"}
                },
                {
                    "id": {"sessionID": 1, "localID": 4},
                    "name": "leftIcon#1:4",
                    "type": "INSTANCE_SWAP",
                    "initialValue": {"guidValue": {"sessionID": 1, "localID": 90}},
                    "preferredValues": [{"key": "shadcn:icon/plus"}, {"key": "shadcn:icon/search"}]
                }
            ]
        });
        let defs = parse_component_prop_defs(&nc);
        assert_eq!(defs.len(), 3);
        assert_eq!(defs[0].id, "1:2");
        assert_eq!(defs[0].name, "showLeftIcon");
        assert_eq!(defs[0].prop_type, "BOOLEAN");
        assert_eq!(defs[0].default_value, serde_json::json!(false));
        assert_eq!(defs[1].name, "label");
        assert_eq!(defs[1].prop_type, "TEXT");
        assert_eq!(defs[1].default_value, serde_json::json!("Button"));
        assert_eq!(defs[2].name, "leftIcon");
        assert_eq!(defs[2].prop_type, "INSTANCE_SWAP");
        assert_eq!(defs[2].preferred_values, vec!["shadcn:icon/plus", "shadcn:icon/search"]);

        let child_nc = serde_json::json!({
            "componentPropRefs": [
                {"defID": {"sessionID": 1, "localID": 2}, "nodeField": "VISIBLE"},
                {"defID": {"sessionID": 1, "localID": 4}, "nodeField": "OVERRIDDEN_SYMBOL_ID"}
            ]
        });
        let refs = parse_component_prop_refs(&child_nc);
        assert_eq!(refs.get("visible").map(String::as_str), Some("1:2"));
        assert_eq!(refs.get("mainComponent").map(String::as_str), Some("1:4"));

        let inst_nc = serde_json::json!({
            "componentPropAssignments": [
                {"defID": {"sessionID": 1, "localID": 2}, "value": {"boolValue": true}},
                {"defID": {"sessionID": 1, "localID": 3}, "value": {"textValue": "Save"}}
            ]
        });
        let vals = parse_component_prop_assignments(&inst_nc, &defs);
        assert_eq!(vals.get("showLeftIcon"), Some(&serde_json::json!(true)));
        assert_eq!(vals.get("label"), Some(&serde_json::json!("Save")));
    }
}
