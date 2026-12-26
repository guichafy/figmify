//! Keep fill order consistent with src/canvas/exporter.ts. Only the CLI opts in
//! to embedding images: the MCP agent retrieves each asset separately by hash.
use crate::figma::parser::{detect_image_mime, flat_color, FigNode, Paint};
use base64::Engine;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Definitions<'a> {
    pub parts: Vec<String>,
    pub fonts: crate::figma::fonts::Fonts,
    pub images: Option<&'a HashMap<String, String>>,
    patterns: HashMap<(String, u64, u64, u64, bool), String>,
    image_bytes: usize,
    pixels: usize,
}

impl<'a> Definitions<'a> {
    pub fn new(images: Option<&'a HashMap<String, String>>) -> Self {
        Self {
            images,
            ..Default::default()
        }
    }

    pub fn fills(&mut self, node: &FigNode, w: f64, h: f64) -> Result<Vec<String>, String> {
        let visible = node.fills.iter().filter(|p| p.visible && p.opacity > 0.);
        if visible.clone().all(|p| p.paint_type == "SOLID") {
            return Ok(flat_color(&node.fills)
                .map(|c| c.to_css())
                .into_iter()
                .collect());
        }
        let mut layers = Vec::new();
        for p in visible {
            match p.paint_type.as_str() {
                "SOLID" => {
                    if let Some(mut color) = p.color.clone() {
                        color.a *= p.opacity;
                        layers.push(color.to_css());
                    }
                }
                "IMAGE" => {
                    if let Some(pattern) = self.image(p, w, h)? {
                        layers.push(pattern);
                    }
                }
                kind if kind.starts_with("GRADIENT_") && p.gradient_stops.len() >= 2 => {
                    let id = format!("gradient-{}", self.parts.len());
                    let mut stops = String::new();
                    for stop in &p.gradient_stops {
                        let mut c = stop.color.clone();
                        let alpha = (p.opacity * c.a).clamp(0., 1.);
                        c.a = 1.;
                        stops.push_str(&format!(
                            r#"<stop offset="{}" stop-color="{}" stop-opacity="{alpha}"/>"#,
                            stop.position.clamp(0., 1.),
                            c.to_hex()
                        ));
                    }
                    let gradient = if matches!(kind, "GRADIENT_RADIAL" | "GRADIENT_DIAMOND") {
                        format!(r#"<radialGradient id="{id}">{stops}</radialGradient>"#)
                    } else {
                        let [x1, y1, x2, y2] = gradient_line(p, w, h);
                        format!(
                            r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{stops}</linearGradient>"#
                        )
                    };
                    self.parts.push(gradient);
                    layers.push(format!("url(#{id})"));
                }
                _ => {}
            }
        }
        Ok(layers)
    }

    fn image(&mut self, paint: &Paint, w: f64, h: f64) -> Result<Option<String>, String> {
        let Some((images, hash)) = self.images.zip(paint.image_hash.as_ref()) else {
            return Ok(None);
        };
        let Some(uri) = images.get(hash) else {
            return Ok(None);
        };
        let fit = paint.image_scale_mode.as_deref() == Some("FIT");
        let key = (
            hash.clone(),
            w.to_bits(),
            h.to_bits(),
            paint.opacity.to_bits(),
            fit,
        );
        if let Some(pattern) = self.patterns.get(&key) {
            return Ok(Some(pattern.clone()));
        }
        let Some((mime, encoded)) = uri.split_once(";base64,") else {
            return Ok(None);
        };
        if !matches!(
            mime,
            "data:image/png" | "data:image/jpeg" | "data:image/webp" | "data:image/gif"
        ) {
            return Ok(None);
        }
        self.image_bytes = self.image_bytes.saturating_add(uri.len());
        if self.image_bytes > 64 * 1024 * 1024 {
            return Err("Imagens incorporadas excedem 64 MiB. Exporte uma seleção menor.".into());
        }
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
            return Ok(None);
        };
        if detect_image_mime(&bytes) != &mime[5..] {
            return Ok(None);
        }
        let Ok(size) = imagesize::blob_size(&bytes) else {
            return Ok(None);
        };
        let pixels = size.width.saturating_mul(size.height);
        self.pixels = self.pixels.saturating_add(pixels);
        if pixels > 16_777_216 || self.pixels > 64 * 1024 * 1024 {
            return Err("As imagens excedem o limite de pixels. Exporte uma seleção menor.".into());
        }
        let id = format!("image-{}", self.parts.len());
        let aspect = if fit { "meet" } else { "slice" };
        let opacity = paint.opacity.clamp(0., 1.);
        self.parts.push(format!(r#"<pattern id="{id}" patternUnits="userSpaceOnUse" width="{w}" height="{h}"><image href="{uri}" width="{w}" height="{h}" opacity="{opacity}" preserveAspectRatio="xMidYMid {aspect}"/></pattern>"#));
        let value = format!("url(#{id})");
        self.patterns.insert(key, value.clone());
        Ok(Some(value))
    }
}

fn gradient_line(p: &Paint, w: f64, h: f64) -> [f64; 4] {
    let fallback = [0., 0., w, h];
    let Some([a, b, offset, ..]) = p.gradient_transform else {
        return fallback;
    };
    let (x, y) = (a / w, b / h);
    let norm = x * x + y * y;
    if !norm.is_finite() || norm == 0. || !offset.is_finite() {
        return fallback;
    }
    let (dx, dy) = (x / norm, y / norm);
    [
        -offset * dx,
        -offset * dy,
        (1. - offset) * dx,
        (1. - offset) * dy,
    ]
}
