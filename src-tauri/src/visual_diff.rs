//! Pixel measurements for the Code browser, in 1× frame coordinates.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Bounds {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sample {
    pub x: u32,
    pub y: u32,
    pub expected: String,
    pub actual: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionReport {
    #[serde(flatten)]
    pub region: Region,
    pub above16: u32,
    pub pct_above16: f64,
    pub mae_rgb: f64,
    pub bounds: Option<Bounds>,
    pub sample: Option<Sample>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub width: u32,
    pub height: u32,
    pub total: u32,
    pub above16: u32,
    pub pct_above16: f64,
    pub mae_rgb: f64,
    pub bounds: Option<Bounds>,
    pub sample: Option<Sample>,
    pub regions: Vec<RegionReport>,
    pub regions_truncated: bool,
}

pub fn compare(
    reference: &str,
    actual: &str,
    width: u32,
    height: u32,
    regions: &[Region],
) -> Result<Report, String> {
    if !(1..=3840).contains(&width) || !(1..=2160).contains(&height) {
        return Err("A seleção precisa ter entre 1 × 1 e 3840 × 2160 px.".into());
    }
    let expected = decode(reference, Some((width, height)))?.pixels;
    let actual = decode(actual, Some((width, height)))?.pixels;
    let screen = Bounds {
        x: 0,
        y: 0,
        width,
        height,
    };
    let stats = measure(&expected, &actual, width, &screen);

    // The selection may include many nested, overlapping layers. Always compute
    // the full-frame stats once, then bound the cost of detailed diagnostics.
    let mut remaining = 32_000_000u32;
    let mut rows = Vec::new();
    let mut truncated = false;
    if stats.above16 > 0 {
        for (index, layer) in regions.iter().enumerate() {
            if index >= 2048 {
                truncated = true;
                break;
            }
            let Some(rect) = layer.clip(width, height) else {
                continue;
            };
            let area = rect.width * rect.height;
            if area > remaining || layer.id.len() > 512 {
                truncated = true;
                continue;
            }
            remaining -= area;
            let local = measure(&expected, &actual, width, &rect);
            if local.above16 > 0 {
                rows.push(RegionReport {
                    region: Region {
                        id: layer.id.clone(),
                        name: layer.name.chars().take(120).collect(),
                        ..*layer
                    },
                    above16: local.above16,
                    pct_above16: local.pct_above16,
                    mae_rgb: local.mae_rgb,
                    bounds: local.bounds,
                    sample: local.sample,
                });
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.above16));
        truncated |= rows.len() > 12;
        rows.truncate(12);
    }
    Ok(Report {
        width,
        height,
        total: width * height,
        above16: stats.above16,
        pct_above16: stats.pct_above16,
        mae_rgb: stats.mae_rgb,
        bounds: stats.bounds,
        sample: stats.sample,
        regions: rows,
        regions_truncated: truncated,
    })
}

impl Region {
    // Use the same rounding as the browser viewport. Keep the source geometry
    // for the agent, but count only pixels inside the selected frame.
    fn clip(&self, width: u32, height: u32) -> Option<Bounds> {
        if ![self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite())
        {
            return None;
        }
        let x = self.x.round() as u32;
        let y = self.y.round() as u32;
        let right = width.min((self.x + self.width).round() as u32);
        let bottom = height.min((self.y + self.height).round() as u32);
        (right > x && bottom > y).then(|| Bounds {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

type Rgb = [u8; 3];

#[derive(PartialEq)]
struct Raster {
    size: (u32, u32),
    pixels: Vec<Rgb>,
}

// A change in the shared tab is independent of its distance to the Figma
// reference. Count even a single different channel, but ignore PNG metadata.
pub fn pixels_changed(before: &str, after: &str) -> Result<bool, String> {
    Ok(decode(before, None)? != decode(after, None)?)
}

fn decode(data: &str, expected: Option<(u32, u32)>) -> Result<Raster, String> {
    const INVALID: &str = "A comparação requer capturas PNG válidas.";
    let data = data.strip_prefix("data:image/png;base64,").ok_or(INVALID)?;
    // One RGBA frame plus framing, compression and metadata overhead.
    let (max_w, max_h) = expected.unwrap_or((3840, 2160));
    if data.len() > ((max_w * max_h) as usize * 4 + (1 << 20)).div_ceil(3) * 4 {
        return Err("O PNG excede o limite para o tamanho da seleção.".into());
    }
    let raw = STANDARD.decode(data).map_err(|_| INVALID)?;
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(raw), png::Limits { bytes: 8 << 20 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| INVALID)?;
    let info = reader.info();
    let size = (info.width, info.height);
    if let Some((width, height)) = expected {
        if size != (width, height) {
            return Err(format!(
                "Captura de {} × {} px. Ajuste o Chrome para {width} × {height} px e escala 1×.",
                info.width, info.height
            ));
        }
    }
    if info.width > max_w || info.height > max_h || info.animation_control.is_some() {
        return Err(INVALID.into());
    }
    let pixels = (info.width * info.height) as usize;
    let len = reader
        .output_buffer_size()
        .filter(|n| *n <= pixels * 4)
        .ok_or(INVALID)?;
    let mut buf = vec![0; len];
    let frame = reader.next_frame(&mut buf).map_err(|_| INVALID)?;
    reader.finish().map_err(|_| INVALID)?;
    if frame.buffer_size() != pixels * frame.color_type.samples() {
        return Err(INVALID.into());
    }
    let on_white =
        |channel: u8, alpha: u8| 255 - (((255 - channel) as u16 * alpha as u16 + 127) / 255) as u8;
    let pixels = buf
        .chunks_exact(frame.color_type.samples())
        .map(|p| match *p {
            [r, g, b] => [r, g, b],
            [r, g, b, a] => [on_white(r, a), on_white(g, a), on_white(b, a)],
            [gray] => [gray; 3],
            [gray, a] => [on_white(gray, a); 3],
            _ => unreachable!(),
        })
        .collect();
    Ok(Raster { size, pixels })
}

struct Measurements {
    above16: u32,
    pct_above16: f64,
    mae_rgb: f64,
    bounds: Option<Bounds>,
    sample: Option<Sample>,
}

fn measure(expected: &[Rgb], actual: &[Rgb], stride: u32, rect: &Bounds) -> Measurements {
    let mut sum = 0u64;
    let mut above16 = 0;
    let mut peak = 16;
    let mut sample = None;
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            let i = (y * stride + x) as usize;
            let a = expected[i];
            let b = actual[i];
            if a == b {
                continue;
            }
            let r = a[0].abs_diff(b[0]);
            let g = a[1].abs_diff(b[1]);
            let blue = a[2].abs_diff(b[2]);
            sum += u64::from(r) + u64::from(g) + u64::from(blue);
            let delta = r.max(g).max(blue);
            if delta <= 16 {
                continue;
            }
            above16 += 1;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = y + 1;
            if delta > peak {
                peak = delta;
                let hex = |[r, g, b]: Rgb| format!("#{r:02X}{g:02X}{b:02X}");
                sample = Some(Sample {
                    x,
                    y,
                    expected: hex(a),
                    actual: hex(b),
                });
            }
        }
    }
    let count = f64::from(rect.width * rect.height);
    Measurements {
        above16,
        pct_above16: 100. * f64::from(above16) / count,
        mae_rgb: sum as f64 / (3. * count),
        bounds: (above16 > 0).then(|| Bounds {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }),
        sample,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn png_url(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> String {
        let mut data = Vec::new();
        let mut encoder = png::Encoder::new(&mut data, width, height);
        encoder.set_color(color);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
        format!("data:image/png;base64,{}", STANDARD.encode(data))
    }

    #[tokio::test]
    async fn motion_and_rewriting_the_same_source_do_not_create_previews() {
        let repo = tempfile::tempdir().unwrap();
        let file = repo.path().join("tema.css");
        std::fs::write(&file, "body{background:red}").unwrap();
        let mut preview = crate::agent_turn::Preview::new(repo.path());
        preview.track_implementation().await.unwrap();
        let before = png_url(1, 1, png::ColorType::Rgb, &[255, 0, 0]);
        let after = png_url(1, 1, png::ColorType::Rgb, &[0, 0, 255]);
        std::fs::write(&file, "body{background:red}").unwrap();
        std::fs::write(repo.path().join("README.md"), "nota").unwrap();
        for dir in [".figforge", "dist", "node_modules"] {
            std::fs::create_dir(repo.path().join(dir)).unwrap();
            std::fs::write(repo.path().join(dir).join("cache.js"), "generated").unwrap();
        }
        let saved = preview
            .should_save(Some(before), &after, false)
            .await
            .unwrap();
        assert!(!saved);
    }

    #[tokio::test]
    async fn reverted_acp_edit_does_not_save_a_different_animation_frame() {
        let repo = tempfile::tempdir().unwrap();
        let file = repo.path().join("App.tsx");
        std::fs::write(&file, "export default () => <div/>").unwrap();
        let mut preview = crate::agent_turn::Preview::new(repo.path());
        preview.track_implementation().await.unwrap();
        let before = png_url(1, 1, png::ColorType::Rgb, &[255, 0, 0]);
        let after = png_url(1, 1, png::ColorType::Rgb, &[0, 0, 255]);
        std::fs::write(&file, "export default () => <nav/>").unwrap();
        std::fs::write(&file, "export default () => <div/>").unwrap();
        assert!(!preview
            .should_save(Some(before), &after, true)
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn preview_saves_the_final_pixels_without_an_acp_edit_even_below_the_figma_threshold() {
        let repo = tempfile::tempdir().unwrap();
        let file = repo.path().join("tema.css");
        std::fs::write(&file, "body{color:#010000}").unwrap();
        let mut preview = crate::agent_turn::Preview::new(repo.path());
        preview.track_implementation().await.unwrap();
        std::fs::write(file, "body{color:#000001}").unwrap();
        let before = png_url(2, 1, png::ColorType::Rgb, &[1, 0, 0, 0, 0, 0]);
        let after = png_url(2, 1, png::ColorType::Rgb, &[0, 0, 0, 1, 0, 0]);
        assert!(preview
            .should_save(Some(before), &after, false)
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn preview_ignores_encoding_changes_and_missing_baselines_unless_acp_reports_an_edit() {
        let repo = tempfile::tempdir().unwrap();
        let mut preview = crate::agent_turn::Preview::new(repo.path());
        preview.track_implementation().await.unwrap();
        std::fs::write(repo.path().join("main.ts"), "// added").unwrap();
        let rgb = png_url(1, 1, png::ColorType::Rgb, &[18, 55, 99]);
        let rgba = png_url(1, 1, png::ColorType::Rgba, &[18, 55, 99, 255]);
        for before in [None, Some(rgb.as_str()), Some(rgba.as_str())] {
            assert!(!preview
                .should_save(before.map(str::to_owned), &rgb, false)
                .await
                .unwrap());
        }
        assert!(preview
            .should_save(Some(rgb.clone()), &rgb, true)
            .await
            .unwrap());
        assert!(preview.should_save(None, &rgb, true).await.unwrap());
    }

    #[tokio::test]
    async fn preview_detects_a_resized_viewport_with_identical_flattened_pixels_after_an_edit() {
        let repo = tempfile::tempdir().unwrap();
        let file = repo.path().join("removed.tsx");
        std::fs::write(&file, "export default () => null").unwrap();
        let mut preview = crate::agent_turn::Preview::new(repo.path());
        preview.track_implementation().await.unwrap();
        std::fs::remove_file(file).unwrap();
        let before = png_url(1, 2, png::ColorType::Rgb, &[0; 6]);
        let after = png_url(2, 1, png::ColorType::Rgb, &[0; 6]);
        assert!(preview
            .should_save(Some(before), &after, false)
            .await
            .unwrap());
    }

    fn region(id: &str, x: f64, y: f64, width: f64, height: f64) -> Region {
        Region {
            id: id.into(),
            name: "Saldo".into(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn counts_each_pixel_once_above_16_and_localizes_the_largest_errors() {
        let black = png_url(3, 2, png::ColorType::Rgb, &[0; 18]);
        let colors = png_url(
            3,
            2,
            png::ColorType::Rgb,
            &[16, 0, 0, 0, 0, 17, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0],
        );
        let regions = [
            region("bottom", 2., 1., 8., 8.),
            region("right", 1.25, 0., 2., 2.),
            region("left", -2., 0., 3., 2.),
            region("outside", 9., 9., 3., 2.),
        ];
        let r = compare(&black, &colors, 3, 2, &regions).unwrap();
        assert_eq!((r.total, r.above16, r.mae_rgb), (6, 2, 16.0));
        assert!((r.pct_above16 - 33.333333).abs() < 0.001);
        let report = serde_json::to_value(r).unwrap();
        assert_eq!(report["bounds"], json!({"x":1,"y":0,"width":2,"height":2}));
        assert_eq!(
            report["sample"],
            json!({"x":2,"y":1,"expected":"#000000","actual":"#FF0000"})
        );
        let rows = report["regions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], "right");
        assert_eq!(rows[0]["pctAbove16"], 50.0);
        assert_eq!(rows[1]["pctAbove16"], 100.0);
        assert_eq!(rows[1]["maeRgb"], 85.0);
        assert_eq!(rows[1]["bounds"], json!({"x":2,"y":1,"width":1,"height":1}));
    }

    #[test]
    fn transparent_and_translucent_colors_are_compared_on_white() {
        let alpha = png_url(2, 1, png::ColorType::Rgba, &[2, 33, 251, 0, 255, 0, 0, 128]);
        let rgb = png_url(2, 1, png::ColorType::Rgb, &[255, 255, 255, 255, 127, 127]);
        let r = compare(&alpha, &rgb, 2, 1, &[]).unwrap();
        assert_eq!((r.above16, r.mae_rgb), (0, 0.0));
        assert!(r.bounds.is_none() && r.sample.is_none());
    }

    #[test]
    fn reports_only_the_twelve_most_affected_layers() {
        let white = png_url(13, 1, png::ColorType::Rgb, &[255; 39]);
        let black = png_url(13, 1, png::ColorType::Rgb, &[0; 39]);
        let layers: Vec<_> = (1..=13)
            .map(|n| region(&n.to_string(), 0., 0., f64::from(n), 1.))
            .collect();
        let r = compare(&white, &black, 13, 1, &layers).unwrap();
        assert_eq!(r.above16, 13);
        assert_eq!(r.mae_rgb, 255.0);
        assert_eq!(r.regions.len(), 12);
        assert!(r.regions_truncated);
        assert_eq!(r.regions.first().unwrap().above16, 13);
        assert_eq!(r.regions.last().unwrap().above16, 2);
    }

    #[test]
    fn refuses_invalid_png_and_mismatched_or_impossible_viewports() {
        let small = png_url(1, 1, png::ColorType::Rgb, &[0; 3]);
        let wide = png_url(2, 1, png::ColorType::Rgb, &[0; 6]);
        assert!(compare(&small, &wide, 1, 1, &[]).is_err());
        assert!(compare(&small, &wide, 2, 1, &[]).is_err());
        assert!(compare(&small, &small, 0, 0, &[]).is_err());
        assert!(compare(&small, &small, u32::MAX, u32::MAX, &[]).is_err());
        assert!(compare("data:image/jpeg;base64,AAAA", &small, 1, 1, &[]).is_err());
        assert!(compare("data:image/png;base64,AAAA", &small, 1, 1, &[]).is_err());
    }
}
