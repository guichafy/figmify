//! Pure-Rust binary decoders for Figma `.fig` Kiwi vector blobs (`commandsBlob` & `vectorNetworkBlob`).
//!
//! - `decode_commands_blob`: decodes Figma's compact binary path command stream
//!   (`0=Z`, `1=M`, `2=L`, `3=Q`, `4=C` with little-endian `f32` coords) into SVG path `d` strings.
//! - `decode_vector_network_blob`: decodes Figma's full non-planar Vector Network graph
//!   (`vertices`, cubic Bézier `segments`, closed `regions`) — directly reusable in Level 3 M7 Pen Tool!

use crate::figma::parser::EllipseArc;
use std::f64::consts::TAU;
use base64::Engine;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VectorPathData {
    pub data: String,
    /// "nonzero" | "evenodd"
    pub winding_rule: String,
    pub is_stroke: bool,
    pub stroke_cap: Option<String>,
    pub stroke_join: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VectorVertex {
    pub x: f64,
    pub y: f64,
    pub stroke_cap: Option<String>,
    pub stroke_join: Option<String>,
    pub corner_radius: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VectorSegment {
    pub start: usize,
    pub end: usize,
    pub tangent_start_x: f64,
    pub tangent_start_y: f64,
    pub tangent_end_x: f64,
    pub tangent_end_y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VectorRegion {
    /// "nonzero" | "evenodd"
    pub winding_rule: String,
    /// Each loop is an ordered sequence of segment indices
    pub loops: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VectorNetwork {
    pub vertices: Vec<VectorVertex>,
    pub segments: Vec<VectorSegment>,
    pub regions: Vec<VectorRegion>,
    /// Size of the layer when it was drawn. The points stay in it after the layer is scaled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_size: Option<[f64; 2]>,
}

/// Decode a base64 blob string (from Kiwi `Message.blobs[i].bytes`) into raw bytes.
pub fn decode_blob_base64(b64: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()
}

/// Decode Figma's binary `commandsBlob` into an SVG `d` path string.
///
/// Command opcodes used by Figma Kiwi:
/// - `0`: ClosePath (`Z`)
/// - `1`: MoveTo (`M x y`)
/// - `2`: LineTo (`L x y`)
/// - `3`: QuadTo (`Q cx cy x y`)
/// - `4`: CubicTo (`C c1x c1y c2x c2y x y`)
pub fn decode_commands_blob(bytes: &[u8]) -> Option<String> {
    let mut offset = 0usize;
    let mut parts: Vec<String> = Vec::new();

    let read_f32 = |data: &[u8], off: &mut usize| -> Option<f32> {
        if *off + 4 > data.len() {
            return None;
        }
        let val = f32::from_le_bytes(data[*off..*off + 4].try_into().ok()?);
        *off += 4;
        if val.is_finite() {
            Some(val)
        } else {
            Some(0.0)
        }
    };

    while offset < bytes.len() {
        let cmd = bytes[offset];
        offset += 1;
        match cmd {
            0 => parts.push("Z".into()),
            1 => {
                let x = read_f32(bytes, &mut offset)?;
                let y = read_f32(bytes, &mut offset)?;
                parts.push(format!("M {} {}", fmt_coord(x), fmt_coord(y)));
            }
            2 => {
                let x = read_f32(bytes, &mut offset)?;
                let y = read_f32(bytes, &mut offset)?;
                parts.push(format!("L {} {}", fmt_coord(x), fmt_coord(y)));
            }
            3 => {
                let cx = read_f32(bytes, &mut offset)?;
                let cy = read_f32(bytes, &mut offset)?;
                let x = read_f32(bytes, &mut offset)?;
                let y = read_f32(bytes, &mut offset)?;
                parts.push(format!(
                    "Q {} {} {} {}",
                    fmt_coord(cx),
                    fmt_coord(cy),
                    fmt_coord(x),
                    fmt_coord(y)
                ));
            }
            4 => {
                let c1x = read_f32(bytes, &mut offset)?;
                let c1y = read_f32(bytes, &mut offset)?;
                let c2x = read_f32(bytes, &mut offset)?;
                let c2y = read_f32(bytes, &mut offset)?;
                let x = read_f32(bytes, &mut offset)?;
                let y = read_f32(bytes, &mut offset)?;
                parts.push(format!(
                    "C {} {} {} {} {} {}",
                    fmt_coord(c1x),
                    fmt_coord(c1y),
                    fmt_coord(c2x),
                    fmt_coord(c2y),
                    fmt_coord(x),
                    fmt_coord(y)
                ));
            }
            _ => break,
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Read back the absolute commands written by this module, the only ones kept in `VectorPathData`.
pub fn parse_path_data(data: &str) -> Vec<PathCmd> {
    let mut tokens = data.split(|c: char| c.is_whitespace() || c == ',').filter(|token| !token.is_empty());
    let mut out = Vec::new();
    while let Some(command) = tokens.next() {
        let mut number = || tokens.next().and_then(|token| token.parse::<f32>().ok());
        let parsed = (|| Some(match command {
            "Z" => PathCmd::Close,
            "M" => PathCmd::MoveTo(number()?, number()?),
            "L" => PathCmd::LineTo(number()?, number()?),
            "Q" => PathCmd::QuadTo(number()?, number()?, number()?, number()?),
            "C" => PathCmd::CubicTo(number()?, number()?, number()?, number()?, number()?, number()?),
            _ => return None,
        }))();
        let Some(parsed) = parsed else { return Vec::new() };
        out.push(parsed);
    }
    out
}

/// Encode simple path commands into a Figma `commandsBlob` byte vector (used for tests & samples).
/// Converts `QuadTo` into exact `CubicTo` so emitted blobs strictly use Figma's native
/// `0=Close, 1=MoveTo, 2=LineTo, 4=CubicTo` opcodes.
pub fn encode_commands_blob_from_svg_commands(cmds: &[PathCmd]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut sub_start = (0.0f32, 0.0f32);
    for cmd in cmds {
        match *cmd {
            PathCmd::Close => {
                out.push(0);
                cur = sub_start;
            }
            PathCmd::MoveTo(x, y) => {
                out.push(1);
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                cur = (x, y);
                sub_start = (x, y);
            }
            PathCmd::LineTo(x, y) => {
                out.push(2);
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                cur = (x, y);
            }
            PathCmd::QuadTo(cx, cy, x, y) => {
                // Exact degree elevation from quadratic Bezier (cur, c, p) to cubic Bezier
                let c1x = cur.0 + (2.0 / 3.0) * (cx - cur.0);
                let c1y = cur.1 + (2.0 / 3.0) * (cy - cur.1);
                let c2x = x + (2.0 / 3.0) * (cx - x);
                let c2y = y + (2.0 / 3.0) * (cy - y);
                out.push(4);
                for v in [c1x, c1y, c2x, c2y, x, y] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                cur = (x, y);
            }
            PathCmd::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                out.push(4);
                for v in [c1x, c1y, c2x, c2y, x, y] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                cur = (x, y);
            }
        }
    }
    out
}

/// Encode a `VectorNetwork` into Figma's native binary `vectorNetworkBlob` format
/// (exact inverse of `decode_vector_network_blob`).
pub fn encode_vector_network_blob(net: &VectorNetwork) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(
        12 + net.vertices.len() * 12 + net.segments.len() * 28 + net.regions.len() * 24,
    );
    bytes.extend_from_slice(&(net.vertices.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(net.segments.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(net.regions.len() as u32).to_le_bytes());

    for v in &net.vertices {
        bytes.extend_from_slice(&0u32.to_le_bytes()); // styleID = 0
        bytes.extend_from_slice(&(v.x as f32).to_le_bytes());
        bytes.extend_from_slice(&(v.y as f32).to_le_bytes());
    }

    for s in &net.segments {
        bytes.extend_from_slice(&0u32.to_le_bytes()); // styleID = 0
        bytes.extend_from_slice(&(s.start as u32).to_le_bytes());
        bytes.extend_from_slice(&(s.tangent_start_x as f32).to_le_bytes());
        bytes.extend_from_slice(&(s.tangent_start_y as f32).to_le_bytes());
        bytes.extend_from_slice(&(s.end as u32).to_le_bytes());
        bytes.extend_from_slice(&(s.tangent_end_x as f32).to_le_bytes());
        bytes.extend_from_slice(&(s.tangent_end_y as f32).to_le_bytes());
    }

    for r in &net.regions {
        let rule_bit: u32 = if r.winding_rule.eq_ignore_ascii_case("evenodd")
            || r.winding_rule.eq_ignore_ascii_case("odd")
        {
            1
        } else {
            0
        };
        bytes.extend_from_slice(&rule_bit.to_le_bytes());
        bytes.extend_from_slice(&(r.loops.len() as u32).to_le_bytes());
        for lp in &r.loops {
            bytes.extend_from_slice(&(lp.len() as u32).to_le_bytes());
            for &seg_idx in lp {
                bytes.extend_from_slice(&(seg_idx as u32).to_le_bytes());
            }
        }
    }

    bytes
}

/// Convert a sequence of `PathCmd`s into an editable Figma `VectorNetwork` (with closed regions
/// when `fill_closed == true`, or open stroked segments when `fill_closed == false`).
pub fn commands_to_vector_network(
    cmds: &[PathCmd],
    winding_rule: &str,
    fill_closed: bool,
) -> VectorNetwork {
    let mut vertices: Vec<VectorVertex> = Vec::new();
    let mut segments: Vec<VectorSegment> = Vec::new();
    let mut closed_loops: Vec<Vec<usize>> = Vec::new();

    let find_or_add_vertex = |verts: &mut Vec<VectorVertex>, x: f64, y: f64| -> usize {
        if let Some(idx) = verts
            .iter()
            .position(|v| (v.x - x).abs() < 1e-3 && (v.y - y).abs() < 1e-3)
        {
            return idx;
        }
        let idx = verts.len();
        verts.push(VectorVertex {
            x,
            y,
            stroke_cap: None,
            stroke_join: None,
            corner_radius: 0.0,
        });
        idx
    };

    let mut cur_v: Option<usize> = None;
    let mut sub_start_v: Option<usize> = None;
    let mut cur_loop: Vec<usize> = Vec::new();

    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => {
                cur_loop.clear();
                let vi = find_or_add_vertex(&mut vertices, x as f64, y as f64);
                cur_v = Some(vi);
                sub_start_v = Some(vi);
            }
            PathCmd::LineTo(x, y) => {
                if let Some(from) = cur_v {
                    let to = find_or_add_vertex(&mut vertices, x as f64, y as f64);
                    if to != from {
                        let seg_idx = segments.len();
                        segments.push(VectorSegment {
                            start: from,
                            end: to,
                            tangent_start_x: 0.0,
                            tangent_start_y: 0.0,
                            tangent_end_x: 0.0,
                            tangent_end_y: 0.0,
                        });
                        cur_loop.push(seg_idx);
                        cur_v = Some(to);
                    }
                }
            }
            PathCmd::QuadTo(cx, cy, x, y) => {
                if let Some(from) = cur_v {
                    let p0 = (vertices[from].x, vertices[from].y);
                    let q = (cx as f64, cy as f64);
                    let p = (x as f64, y as f64);
                    let c1x = p0.0 + (2.0 / 3.0) * (q.0 - p0.0);
                    let c1y = p0.1 + (2.0 / 3.0) * (q.1 - p0.1);
                    let c2x = p.0 + (2.0 / 3.0) * (q.0 - p.0);
                    let c2y = p.1 + (2.0 / 3.0) * (q.1 - p.1);
                    let to = find_or_add_vertex(&mut vertices, p.0, p.1);
                    let seg_idx = segments.len();
                    segments.push(VectorSegment {
                        start: from,
                        end: to,
                        tangent_start_x: c1x - p0.0,
                        tangent_start_y: c1y - p0.1,
                        tangent_end_x: c2x - p.0,
                        tangent_end_y: c2y - p.1,
                    });
                    cur_loop.push(seg_idx);
                    cur_v = Some(to);
                }
            }
            PathCmd::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                if let Some(from) = cur_v {
                    let p0 = (vertices[from].x, vertices[from].y);
                    let p = (x as f64, y as f64);
                    let to = find_or_add_vertex(&mut vertices, p.0, p.1);
                    let seg_idx = segments.len();
                    segments.push(VectorSegment {
                        start: from,
                        end: to,
                        tangent_start_x: c1x as f64 - p0.0,
                        tangent_start_y: c1y as f64 - p0.1,
                        tangent_end_x: c2x as f64 - p.0,
                        tangent_end_y: c2y as f64 - p.1,
                    });
                    cur_loop.push(seg_idx);
                    cur_v = Some(to);
                }
            }
            PathCmd::Close => {
                if let (Some(from), Some(start)) = (cur_v, sub_start_v) {
                    if from != start {
                        let seg_idx = segments.len();
                        segments.push(VectorSegment {
                            start: from,
                            end: start,
                            tangent_start_x: 0.0,
                            tangent_start_y: 0.0,
                            tangent_end_x: 0.0,
                            tangent_end_y: 0.0,
                        });
                        cur_loop.push(seg_idx);
                    }
                    if !cur_loop.is_empty() {
                        closed_loops.push(std::mem::take(&mut cur_loop));
                    }
                    cur_v = Some(start);
                }
            }
        }
    }

    let regions = if fill_closed && !closed_loops.is_empty() {
        vec![VectorRegion {
            winding_rule: winding_rule.to_string(),
            loops: closed_loops,
        }]
    } else {
        Vec::new()
    };

    VectorNetwork {
        drawn_size: None,
        vertices,
        segments,
        regions,
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PathCmd {
    Close,
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
}

/// Decode Figma's binary `vectorNetworkBlob` into a structured `VectorNetwork` + SVG path fallback.
pub fn decode_vector_network_blob(bytes: &[u8]) -> Option<VectorNetwork> {
    if bytes.len() < 12 {
        return None;
    }
    let mut offset = 0usize;

    let read_u32 = |data: &[u8], off: &mut usize| -> Option<u32> {
        if *off + 4 > data.len() {
            return None;
        }
        let val = u32::from_le_bytes(data[*off..*off + 4].try_into().ok()?);
        *off += 4;
        Some(val)
    };
    let read_f32 = |data: &[u8], off: &mut usize| -> Option<f32> {
        if *off + 4 > data.len() {
            return None;
        }
        let val = f32::from_le_bytes(data[*off..*off + 4].try_into().ok()?);
        *off += 4;
        Some(if val.is_finite() { val } else { 0.0 })
    };

    let vertex_count = read_u32(bytes, &mut offset)? as usize;
    let segment_count = read_u32(bytes, &mut offset)? as usize;
    let region_count = read_u32(bytes, &mut offset)? as usize;

    // Sanity bounds against corrupt blobs
    if vertex_count > 100_000 || segment_count > 200_000 || region_count > 50_000 {
        return None;
    }

    let mut vertices = Vec::with_capacity(vertex_count.min(4096));
    for _ in 0..vertex_count {
        let _style_id = read_u32(bytes, &mut offset)?;
        let x = read_f32(bytes, &mut offset)? as f64;
        let y = read_f32(bytes, &mut offset)? as f64;
        vertices.push(VectorVertex {
            x: round3(x),
            y: round3(y),
            stroke_cap: None,
            stroke_join: None,
            corner_radius: 0.0,
        });
    }

    let mut segments = Vec::with_capacity(segment_count.min(4096));
    for _ in 0..segment_count {
        let _style_id = read_u32(bytes, &mut offset)?;
        let start = read_u32(bytes, &mut offset)? as usize;
        let t_sx = read_f32(bytes, &mut offset)? as f64;
        let t_sy = read_f32(bytes, &mut offset)? as f64;
        let end = read_u32(bytes, &mut offset)? as usize;
        let t_ex = read_f32(bytes, &mut offset)? as f64;
        let t_ey = read_f32(bytes, &mut offset)? as f64;
        if start < vertices.len() && end < vertices.len() {
            segments.push(VectorSegment {
                start,
                end,
                tangent_start_x: round3(t_sx),
                tangent_start_y: round3(t_sy),
                tangent_end_x: round3(t_ex),
                tangent_end_y: round3(t_ey),
            });
        }
    }

    let mut regions = Vec::with_capacity(region_count.min(1024));
    for _ in 0..region_count {
        let style_and_rule = read_u32(bytes, &mut offset)?;
        let winding_rule = if (style_and_rule & 1) == 1 {
            "evenodd".to_string()
        } else {
            "nonzero".to_string()
        };
        let loop_count = read_u32(bytes, &mut offset)? as usize;
        let mut loops = Vec::with_capacity(loop_count.min(256));
        for _ in 0..loop_count {
            let idx_count = read_u32(bytes, &mut offset)? as usize;
            let mut seg_indices = Vec::with_capacity(idx_count.min(4096));
            for _ in 0..idx_count {
                seg_indices.push(read_u32(bytes, &mut offset)? as usize);
            }
            loops.push(seg_indices);
        }
        regions.push(VectorRegion {
            winding_rule,
            loops,
        });
    }

    Some(VectorNetwork {
        drawn_size: None,
        vertices,
        segments,
        regions,
    })
}

/// Convert a `VectorNetwork` into renderable SVG `VectorPathData` paths when `fillGeometry` is absent.
pub fn vector_network_to_svg_paths(net: &VectorNetwork) -> Vec<VectorPathData> {
    if net.vertices.is_empty() || net.segments.is_empty() {
        return Vec::new();
    }

    let mut paths = Vec::new();

    if !net.regions.is_empty() {
        for region in &net.regions {
            let mut d_parts = Vec::new();
            for lp in &region.loops {
                if lp.is_empty() {
                    continue;
                }
                let mut current_vertex: Option<usize> = None;
                for &seg_idx in lp {
                    let Some(seg) = net.segments.get(seg_idx) else {
                        continue;
                    };
                    let (from_idx, to_idx, tsx, tsy, tex, tey) =
                        if current_vertex == Some(seg.end) {
                            (
                                seg.end,
                                seg.start,
                                seg.tangent_end_x,
                                seg.tangent_end_y,
                                seg.tangent_start_x,
                                seg.tangent_start_y,
                            )
                        } else {
                            (
                                seg.start,
                                seg.end,
                                seg.tangent_start_x,
                                seg.tangent_start_y,
                                seg.tangent_end_x,
                                seg.tangent_end_y,
                            )
                        };
                    let from = &net.vertices[from_idx];
                    let to = &net.vertices[to_idx];
                    if current_vertex.is_none() {
                        d_parts.push(format!("M {} {}", fmt_coord(from.x as f32), fmt_coord(from.y as f32)));
                    }
                    append_segment_cmd(&mut d_parts, from, to, tsx, tsy, tex, tey);
                    current_vertex = Some(to_idx);
                }
                d_parts.push("Z".into());
            }
            if !d_parts.is_empty() {
                paths.push(VectorPathData {
                    data: d_parts.join(" "),
                    winding_rule: region.winding_rule.clone(),
                    is_stroke: false,
                    stroke_cap: None,
                    stroke_join: None,
                });
            }
        }
    } else {
        // Open strokes / unregioned paths: emit every segment as move+line/cubic
        let mut d_parts = Vec::new();
        let mut last_v: Option<usize> = None;
        for seg in &net.segments {
            let from = &net.vertices[seg.start];
            let to = &net.vertices[seg.end];
            if last_v != Some(seg.start) {
                d_parts.push(format!("M {} {}", fmt_coord(from.x as f32), fmt_coord(from.y as f32)));
            }
            append_segment_cmd(
                &mut d_parts,
                from,
                to,
                seg.tangent_start_x,
                seg.tangent_start_y,
                seg.tangent_end_x,
                seg.tangent_end_y,
            );
            last_v = Some(seg.end);
        }
        if !d_parts.is_empty() {
            paths.push(VectorPathData {
                data: d_parts.join(" "),
                winding_rule: "nonzero".into(),
                is_stroke: true,
                stroke_cap: None,
                stroke_join: None,
            });
        }
    }

    paths
}

fn append_segment_cmd(
    out: &mut Vec<String>,
    from: &VectorVertex,
    to: &VectorVertex,
    tsx: f64,
    tsy: f64,
    tex: f64,
    tey: f64,
) {
    let straight = tsx.abs() < 1e-4 && tsy.abs() < 1e-4 && tex.abs() < 1e-4 && tey.abs() < 1e-4;
    if straight {
        out.push(format!("L {} {}", fmt_coord(to.x as f32), fmt_coord(to.y as f32)));
    } else {
        let c1x = from.x + tsx;
        let c1y = from.y + tsy;
        let c2x = to.x + tex;
        let c2y = to.y + tey;
        out.push(format!(
            "C {} {} {} {} {} {}",
            fmt_coord(c1x as f32),
            fmt_coord(c1y as f32),
            fmt_coord(c2x as f32),
            fmt_coord(c2y as f32),
            fmt_coord(to.x as f32),
            fmt_coord(to.y as f32)
        ));
    }
}

fn fmt_coord(v: f32) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 1e-4 {
        format!("{}", rounded as i64)
    } else {
        format!("{:.2}", rounded)
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// SVG path of a ring, a slice or an open arc. `arcPath` in `src/lib/figmaGeometry.ts` draws the same.
pub fn arc_path(arc: &EllipseArc, width: f64, height: f64) -> String {
    let (rx, ry) = (width / 2.0, height / 2.0);
    let sweep = (arc.end - arc.start).clamp(-TAU, TAU);
    let whole = sweep.abs() >= TAU - 0.001;
    let point = |angle: f64, scale: f64| format!("{:.3} {:.3}", rx + rx * scale * angle.cos(), ry + ry * scale * angle.sin());
    // Two halves, because one SVG arc cannot return to where it starts.
    let trace = |from: f64, sweep: f64, scale: f64| -> String {
        let flag = u8::from(sweep > 0.0);
        [from + sweep / 2.0, from + sweep].map(|to| {
            format!("A {:.3} {:.3} 0 0 {flag} {}", rx * scale, ry * scale, point(to, scale))
        }).join(" ")
    };
    let hole = arc.inner_radius;
    let outside = format!("M {} {}", point(arc.start, 1.0), trace(arc.start, sweep, 1.0));
    if whole {
        format!("{outside} Z M {} {} Z", point(arc.start, hole), trace(arc.start, sweep, hole))
    } else if hole > 0.0 {
        format!("{outside} L {} {} Z", point(arc.end, hole), trace(arc.end, -sweep, hole))
    } else {
        format!("{outside} L {rx:.3} {ry:.3} Z")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_commands_blob_roundtrip_svg() {
        let blob = encode_commands_blob_from_svg_commands(&[
            PathCmd::MoveTo(0.0, 10.0),
            PathCmd::LineTo(20.0, 10.0),
            PathCmd::CubicTo(25.0, 10.0, 25.0, 20.0, 20.0, 20.0),
            PathCmd::Close,
        ]);
        let svg = decode_commands_blob(&blob).expect("should decode commandsBlob");
        assert_eq!(svg, "M 0 10 L 20 10 C 25 10 25 20 20 20 Z");
    }

    #[test]
    fn test_vector_network_blob_decode_and_svg() {
        // Build a triangle VectorNetwork blob: 3 vertices, 3 segments, 1 region with 1 loop
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&3u32.to_le_bytes()); // vertices
        bytes.extend_from_slice(&3u32.to_le_bytes()); // segments
        bytes.extend_from_slice(&1u32.to_le_bytes()); // regions
        // Vertices: (12,0), (24,24), (0,24)
        for (x, y) in [(12.0f32, 0.0f32), (24.0, 24.0), (0.0, 24.0)] {
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&x.to_le_bytes());
            bytes.extend_from_slice(&y.to_le_bytes());
        }
        // Segments: 0->1, 1->2, 2->0 (straight tangents)
        for (s, e) in [(0u32, 1u32), (1, 2), (2, 0)] {
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&s.to_le_bytes());
            bytes.extend_from_slice(&0.0f32.to_le_bytes());
            bytes.extend_from_slice(&0.0f32.to_le_bytes());
            bytes.extend_from_slice(&e.to_le_bytes());
            bytes.extend_from_slice(&0.0f32.to_le_bytes());
            bytes.extend_from_slice(&0.0f32.to_le_bytes());
        }
        // Region 0: nonzero (0), 1 loop, 3 segments [0, 1, 2]
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&3u32.to_le_bytes());
        for idx in [0u32, 1, 2] {
            bytes.extend_from_slice(&idx.to_le_bytes());
        }

        let net = decode_vector_network_blob(&bytes).expect("decode vectorNetworkBlob");
        assert_eq!(net.vertices.len(), 3);
        assert_eq!(net.segments.len(), 3);
        assert_eq!(net.regions.len(), 1);

        let paths = vector_network_to_svg_paths(&net);
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].data, "M 12 0 L 24 24 L 0 24 L 12 0 Z");

        // Verify encode_vector_network_blob round-trips cleanly
        let re_encoded = encode_vector_network_blob(&net);
        assert_eq!(re_encoded, bytes);

        // Verify QuadTo elevation produces pure CubicTo (opcode 4, zero opcode 3)
        let sparkle_cmds = vec![
            PathCmd::MoveTo(12.0, 1.5),
            PathCmd::QuadTo(13.5, 10.5, 22.5, 12.0),
            PathCmd::QuadTo(13.5, 13.5, 12.0, 22.5),
            PathCmd::QuadTo(10.5, 13.5, 1.5, 12.0),
            PathCmd::QuadTo(10.5, 10.5, 12.0, 1.5),
            PathCmd::Close,
        ];
        let cmd_blob = encode_commands_blob_from_svg_commands(&sparkle_cmds);
        let svg_str = decode_commands_blob(&cmd_blob).unwrap();
        assert!(!svg_str.contains("Q "), "QuadTo must elevate to CubicTo: {}", svg_str);
        assert!(svg_str.contains("C "), "Expected CubicTo commands: {}", svg_str);

        let sparkle_net = commands_to_vector_network(&sparkle_cmds, "nonzero", true);
        let net_blob = encode_vector_network_blob(&sparkle_net);
        let decoded_sparkle = decode_vector_network_blob(&net_blob).unwrap();
        assert_eq!(decoded_sparkle.vertices.len(), 4);
        assert_eq!(decoded_sparkle.segments.len(), 4);
        assert_eq!(decoded_sparkle.regions.len(), 1);
    }
}
