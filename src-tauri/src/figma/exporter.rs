//! Multi-format native asset exporter (PNG, SVG, PDF 1.4) and pure-Rust SVG preview generator
//! for Devin MCP `render_frame_svg`.

mod paints;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{flat_color, FigNode, Mirror};
use base64::Engine;
use paints::Definitions;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportAssetResult {
    pub path: String,
    pub format: String,
    pub bytes_written: usize,
}

/// Save an exported asset (`svg`, `png`, or `pdf`) to disk.
/// - `svg`: `payload` is UTF-8 SVG text.
/// - `png`: `payload` is base64 PNG bytes.
/// - `pdf`: `payload` is base64 JPEG bytes embedded at exact `(width_pt, height_pt)` into a valid PDF 1.4!
pub fn save_exported_asset(
    path: &Path,
    format: &str,
    payload: &str,
    width_pt: f64,
    height_pt: f64,
    pixel_width: u32,
    pixel_height: u32,
) -> AppResult<ExportAssetResult> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let bytes: Vec<u8> = match format.to_lowercase().as_str() {
        "svg" => payload.as_bytes().to_vec(),
        "png" => base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .map_err(|e| AppError::InvalidInput(format!("Invalid PNG base64: {}", e)))?,
        "pdf" => {
            let jpeg_bytes = base64::engine::general_purpose::STANDARD
                .decode(payload.trim())
                .map_err(|e| {
                    AppError::InvalidInput(format!("Invalid JPEG base64 for PDF: {}", e))
                })?;
            build_single_page_jpeg_pdf(
                &jpeg_bytes,
                width_pt.max(16.0),
                height_pt.max(16.0),
                pixel_width.max(1),
                pixel_height.max(1),
            )
        }
        other => {
            return Err(AppError::InvalidInput(format!(
                "Unsupported export format '{}'",
                other
            )));
        }
    };

    crate::fs_atomic::write_atomic(path, &bytes)?;
    Ok(ExportAssetResult {
        path: path.to_string_lossy().into_owned(),
        format: format.to_lowercase(),
        bytes_written: bytes.len(),
    })
}

/// Build a valid, spec-compliant PDF 1.4 file embedding a HiDPI JPEG image stream (`DCTDecode`)
/// at the exact Figma frame artboard dimensions (`width_pt × height_pt`).
pub fn build_single_page_jpeg_pdf(
    jpeg: &[u8],
    width_pt: f64,
    height_pt: f64,
    pixel_width: u32,
    pixel_height: u32,
) -> Vec<u8> {
    single_page_pdf(
        jpeg,
        "DCTDecode",
        width_pt,
        height_pt,
        pixel_width,
        pixel_height,
    )
}

pub(super) fn single_page_pdf(
    image: &[u8],
    filter: &str,
    width_pt: f64,
    height_pt: f64,
    pixel_width: u32,
    pixel_height: u32,
) -> Vec<u8> {
    let mut pdf: Vec<u8> = Vec::with_capacity(image.len() + 1024);
    let mut offsets: Vec<usize> = vec![0]; // index 0 = free object 0

    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // 1: Catalog
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2: Pages
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    // 3: Page
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
            width_pt, height_pt
        )
        .as_bytes(),
    );

    // 4: Image XObject
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /{filter} /Length {} >>\nstream\n",
            pixel_width,
            pixel_height,
            image.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(image);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    // 5: Page Content Stream drawing the image across the full MediaBox
    let content_stream = format!("q {:.2} 0 0 {:.2} 0 0 cm /Im0 Do Q\n", width_pt, height_pt);
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content_stream.len(),
            content_stream
        )
        .as_bytes(),
    );

    // Cross-reference table
    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }

    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            offsets.len(),
            xref_offset
        )
        .as_bytes(),
    );
    pdf
}

/// Pure-Rust SVG serializer for headless Devin MCP `render_frame_svg` visual inspection.
pub fn render_node_to_svg_rust(root: &FigNode) -> String {
    render_with_images(root, None).expect("without images there is no raster budget")
}

pub(crate) fn render_with_images(
    root: &FigNode,
    images: Option<&std::collections::HashMap<String, String>>,
) -> Result<String, String> {
    let mut defs = Definitions::new(images);

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    fn walk(node: &FigNode, is_root: bool, defs: &mut Definitions<'_>) -> Result<String, String> {
        if !node.visible || node.opacity <= 0. {
            return Ok(String::new());
        }
        let x = if is_root { 0.0 } else { node.x };
        let y = if is_root { 0.0 } else { node.y };
        let w = node.width.max(1.0);
        let h = node.height.max(1.0);

        let mut tf = Vec::new();
        if x.abs() > 0.01 || y.abs() > 0.01 {
            tf.push(format!("translate({:.1} {:.1})", x, y));
        }
        if node.rotation.abs() > 0.01 {
            // A layer turns around its corner. Only the exported one stays centered.
            let (cx, cy) = if is_root {
                (w / 2.0, h / 2.0)
            } else {
                (0.0, 0.0)
            };
            tf.push(format!("rotate({:.2} {:.1} {:.1})", node.rotation, cx, cy));
        }
        match node.mirror {
            Some(Mirror::Horizontal) => tf.push(format!("translate({w:.1} 0) scale(-1 1)")),
            Some(Mirror::Vertical) => tf.push(format!("translate(0 {h:.1}) scale(1 -1)")),
            None => {}
        }
        let tf_attr = if tf.is_empty() {
            String::new()
        } else {
            format!(" transform=\"{}\"", tf.join(" "))
        };

        let mut fills = defs.fills(node, w, h)?;
        if fills.is_empty() {
            fills.push("none".to_string());
        }
        let stroke_hex = flat_color(&node.strokes).map(|c| c.to_css());
        let stroke_attr = match stroke_hex {
            Some(c) if node.stroke_weight > 0.0 => {
                format!(
                    " stroke=\"{}\" stroke-width=\"{:.1}\"",
                    c,
                    node.stroke_weight.max(1.0)
                )
            }
            _ => String::new(),
        };

        let mut body = String::new();
        for (index, fill_hex) in fills.iter().enumerate() {
            let stroke_attr = if index + 1 == fills.len() {
                &stroke_attr[..]
            } else {
                ""
            };
            if node.node_type == "VECTOR" && !node.vector_paths.is_empty() {
                for vp in &node.vector_paths {
                    body.push_str(&format!(
                        "<path d=\"{}\" fill-rule=\"{}\" fill=\"{}\"{} />",
                        esc(&vp.data),
                        esc(&vp.winding_rule),
                        if vp.is_stroke {
                            "none"
                        } else {
                            fill_hex.as_str()
                        },
                        stroke_attr
                    ));
                }
            } else if node.node_type == "TEXT" {
                if let Some(ref ts) = node.text {
                    let col = if fill_hex == "none" {
                        "#F1F5F9"
                    } else {
                        fill_hex.as_str()
                    };
                    body.push_str(&super::text_layout::svg_text(
                        &mut defs.fonts,
                        ts,
                        w,
                        col,
                        esc,
                    ));
                }
            } else if let Some(arc) = &node.arc {
                body.push_str(&format!(
                    "<path d=\"{}\" fill-rule=\"evenodd\" fill=\"{}\"{} />",
                    crate::figma::vectors::arc_path(arc, w, h),
                    fill_hex,
                    stroke_attr
                ));
            } else if node.node_type == "ELLIPSE" {
                body.push_str(&format!(
                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\"{} />",
                    w / 2.0,
                    h / 2.0,
                    w / 2.0,
                    h / 2.0,
                    fill_hex,
                    stroke_attr
                ));
            } else {
                let rx = node.corner_radius.min(w.min(h) / 2.0);
                body.push_str(&format!(
                    "<rect width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\"{} />",
                    w, h, rx, fill_hex, stroke_attr
                ));
            }
        }

        let mut children_xml = String::new();
        for c in &node.children {
            children_xml.push_str(&walk(c, false, defs)?);
        }

        if node.clips_content && !children_xml.is_empty() {
            let cid = format!("clip-{}", defs.parts.len());
            let rx = node.corner_radius.min(w.min(h) / 2.0);
            defs.parts.push(format!(
                "<clipPath id=\"{}\"><rect width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" /></clipPath>",
                cid, w, h, rx
            ));
            children_xml = format!("<g clip-path=\"url(#{})\">{}</g>", cid, children_xml);
        }

        let opacity = if node.opacity < 1. {
            format!(r#" opacity="{}""#, node.opacity)
        } else {
            String::new()
        };
        Ok(format!(
            "<g data-id=\"{}\" data-name=\"{}\"{}{opacity}>{}{}</g>",
            esc(&node.id),
            esc(&node.name),
            tf_attr,
            body,
            children_xml
        ))
    }

    let w = root.width.max(1.0);
    let h = root.height.max(1.0);
    let inner = walk(root, true, &mut defs)?;
    let defs_block = if defs.parts.is_empty() {
        String::new()
    } else {
        format!("<defs>{}</defs>", defs.parts.join(""))
    };
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"0 0 {:.0} {:.0}\">{}{}</svg>",
        w, h, w, h, defs_block, inner
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_svg_wraps_and_truncates_text_using_the_canvas_layout() {
        let mut node = crate::figma::shadcn_kit::make_text(
            "t".into(),
            "d",
            "Title",
            "A & B\nNext\nHidden",
            14.,
            400,
            "#112233",
            None,
            200.,
            40.,
        );
        let text = node.text.as_mut().unwrap();
        text.line_height = Some(20.);
        text.max_lines = Some(2);
        text.text_align = "RIGHT".into();
        let svg = render_node_to_svg_rust(&node);
        assert!(svg.contains("A &amp; B") && svg.contains("Next") && svg.contains('…'));
        assert!(svg.contains(r#"y="15.040""#) && svg.contains(r#"y="35.040""#));
        assert!(!svg.contains("Hidden") && !svg.contains(r#"x="0.000""#));
    }

    #[test]
    fn test_pdf_generation_structure() {
        let fake_jpeg = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0xFF, 0xD9];
        let pdf = build_single_page_jpeg_pdf(&fake_jpeg, 960.0, 640.0, 1920, 1280);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/MediaBox [0 0 960.00 640.00]"));
        assert!(text.contains("/Filter /DCTDecode"));
        assert!(text.contains("%%EOF"));
    }
}
