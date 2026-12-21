//! Elaborate multi-page, multi-screen binary `.fig` Showcase Project ("LaranjaPay SuperApp")
//! engineered to exercise every Level 1 + Level 2 capability end-to-end:
//!
//! 1. **`LaranjaPayDS.fig` (Design System Library — 2 Pages):**
//!    - 12 Semantic Tokens with 3 native `.fig` Variable Modes (`dark`, `light`, `high-contrast`)
//!    - Component Set `LaranjaButton` (`variant=Primary|Secondary|Outline|Danger`, `size=md|lg`)
//!    - Component Set `StatusBadge` (`tone=Success|Warning|Brand`)
//!    - Master Components: `LaranjaCard`, `LaranjaInput`, `QuickActionTile`
//!    - 6 Binary Vector Icons (`commandsBlob` -> SVG & Skia `Path.MakeFromSVGString`)
//!    - Linear, Radial & Angular Gradient Swatches + Embedded SVG Asset (`images/laranja_avatar.svg`)
//!
//! 2. **`LaranjaPayApp.fig` (Product Screens — 3 Pages / 4 Rich Screens):**
//!    - Page 1 — Mobile App (`390×844`):
//!      - `Home / Conta Digital` (Auto Layout, Hero Card w/ Linear Gradient + Drop/Inner Shadow + Rotated accent + `ABSOLUTE` floating badge, Embedded Avatar Image, Multi-Style `styledTextSegments`, 4 Horizontal Quick Actions w/ binary vectors, 3 Transactions, Variant-Switchable `LaranjaButton`, and 1 intentionally unmapped `CashbackPromo/TurboBanner` for DS Audit & Token Drift!)
//!      - `Fluxo Pix / Transferência` (Form with `LaranjaInput`, Radial Gradient limit card, Secondary + Primary `LaranjaButton`s)
//!    - Page 2 — Desktop Executive Dashboard (`1280×820`):
//!      - `Internet Banking / Visão Executiva` (Sidebar + Header + 3 KPI Cards + Bar Chart + Rotated Virtual Card w/ `SCREEN` Blend Mode glow)
//!    - Page 3 — Freeform Playground (`1080×720`, NO Auto Layout):
//!      - `Canvas Livre / Testes Visuais` (Free drag/smart-guides, Blend Modes `MULTIPLY`/`SCREEN`/`OVERLAY`, Rotated cards, Angular/Radial/Linear gradients, Binary Vector Gallery!)

use crate::error::AppResult;
use crate::figma::compat::generate_laranja_avatar_png;
use crate::figma::sample::package_fig_zip_rich;
use crate::figma::vectors::{
    commands_to_vector_network, encode_commands_blob_from_svg_commands, encode_vector_network_blob,
    PathCmd,
};
use base64::Engine;
use serde_json::{json, Value};

fn c(r: f64, g: f64, b: f64, a: f64) -> Value {
    json!({ "r": r, "g": g, "b": b, "a": a })
}

fn hex_c(hex: &str, a: f64) -> Value {
    let clean = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0) as f64 / 255.0;
    let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0) as f64 / 255.0;
    let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0) as f64 / 255.0;
    c(r, g, b, a)
}

fn solid(hex: &str, a: f64, var: Option<&str>) -> Value {
    let mut p = json!({
        "type": "SOLID",
        "color": hex_c(hex, a),
        "opacity": 1.0,
        "visible": true
    });
    if let Some(v) = var {
        p["boundVariable"] = Value::String(v.into());
    }
    p
}

fn linear_grad(stops: &[(&str, f64, f64)]) -> Value {
    let st: Vec<Value> = stops
        .iter()
        .map(|(h, a, pos)| json!({ "color": hex_c(h, *a), "position": pos }))
        .collect();
    json!({
        "type": "GRADIENT_LINEAR",
        "opacity": 1.0,
        "visible": true,
        "stops": st,
        "transform": { "m00": 0.85, "m01": 0.5, "m02": 0.0, "m10": -0.5, "m11": 0.85, "m12": 0.0 }
    })
}

fn radial_grad(stops: &[(&str, f64, f64)]) -> Value {
    let st: Vec<Value> = stops
        .iter()
        .map(|(h, a, pos)| json!({ "color": hex_c(h, *a), "position": pos }))
        .collect();
    json!({
        "type": "GRADIENT_RADIAL",
        "opacity": 1.0,
        "visible": true,
        "stops": st
    })
}

fn angular_grad(stops: &[(&str, f64, f64)]) -> Value {
    let st: Vec<Value> = stops
        .iter()
        .map(|(h, a, pos)| json!({ "color": hex_c(h, *a), "position": pos }))
        .collect();
    json!({
        "type": "GRADIENT_ANGULAR",
        "opacity": 1.0,
        "visible": true,
        "stops": st
    })
}

fn mat(x: f64, y: f64) -> Value {
    json!({ "m00": 1.0, "m01": 0.0, "m02": x, "m10": 0.0, "m11": 1.0, "m12": y })
}

fn mat_rot(x: f64, y: f64, deg: f64) -> Value {
    let rad = deg.to_radians();
    let (cr, sr) = (rad.cos(), rad.sin());
    json!({ "m00": cr, "m01": -sr, "m02": x, "m10": sr, "m11": cr, "m12": y })
}

fn drop_shadow(ox: f64, oy: f64, radius: f64, hex: &str, alpha: f64) -> Value {
    json!({
        "type": "DROP_SHADOW",
        "color": hex_c(hex, alpha),
        "offset": { "x": ox, "y": oy },
        "radius": radius,
        "spread": 0.0,
        "visible": true
    })
}

fn inner_shadow(ox: f64, oy: f64, radius: f64, hex: &str, alpha: f64) -> Value {
    json!({
        "type": "INNER_SHADOW",
        "color": hex_c(hex, alpha),
        "offset": { "x": ox, "y": oy },
        "radius": radius,
        "spread": 0.0,
        "visible": true
    })
}

/// Build the 12 reusable binary vector blobs:
/// - Indices 0..5: `commandsBlob` (0=PixDiamond, 1=ShieldCheck, 2=ArrowUpRight, 3=CreditCard, 4=Sparkle, 5=ChartBarWave)
/// - Indices 6..11: matching native `vectorNetworkBlob` (`VectorData`) for real Figma Desktop editability!
fn build_icon_blobs() -> Value {
    let b64_bytes = |raw: Vec<u8>| -> Value {
        json!({ "bytes": base64::engine::general_purpose::STANDARD.encode(raw) })
    };

    // 0: Pix Diamond (24x24, evenodd filled)
    let pix_cmds = vec![
        PathCmd::MoveTo(12.0, 2.0),
        PathCmd::LineTo(22.0, 12.0),
        PathCmd::LineTo(12.0, 22.0),
        PathCmd::LineTo(2.0, 12.0),
        PathCmd::Close,
        // Keep the cutout when Figma rebuilds fill geometry from the editable network.
        // Opposite winding works with both nonzero and even-odd fills.
        PathCmd::MoveTo(12.0, 7.0),
        PathCmd::LineTo(7.0, 12.0),
        PathCmd::LineTo(12.0, 17.0),
        PathCmd::LineTo(17.0, 12.0),
        PathCmd::Close,
    ];

    // 1: Shield (24x24, filled)
    let shield_cmds = vec![
        PathCmd::MoveTo(12.0, 2.0),
        PathCmd::LineTo(20.0, 5.5),
        PathCmd::LineTo(20.0, 11.5),
        PathCmd::CubicTo(20.0, 16.8, 16.4, 20.5, 12.0, 22.0),
        PathCmd::CubicTo(7.6, 20.5, 4.0, 16.8, 4.0, 11.5),
        PathCmd::LineTo(4.0, 5.5),
        PathCmd::Close,
    ];

    // 2: ArrowUpRight (24x24, open stroke)
    let arrow_cmds = vec![
        PathCmd::MoveTo(7.0, 17.0),
        PathCmd::LineTo(17.0, 7.0),
        PathCmd::MoveTo(9.0, 7.0),
        PathCmd::LineTo(17.0, 7.0),
        PathCmd::LineTo(17.0, 15.0),
    ];

    // 3: Credit Card (24x24, open wireframe stroke)
    let card_cmds = vec![
        PathCmd::MoveTo(3.0, 6.0),
        PathCmd::LineTo(21.0, 6.0),
        PathCmd::LineTo(21.0, 18.0),
        PathCmd::LineTo(3.0, 18.0),
        PathCmd::Close,
        PathCmd::MoveTo(3.0, 10.0),
        PathCmd::LineTo(21.0, 10.0),
    ];

    // 4: 4-Point Sparkle Star (24x24, filled — elevated to pure Figma CubicTo!)
    let sparkle_cmds = vec![
        PathCmd::MoveTo(12.0, 1.5),
        PathCmd::QuadTo(13.5, 10.5, 22.5, 12.0),
        PathCmd::QuadTo(13.5, 13.5, 12.0, 22.5),
        PathCmd::QuadTo(10.5, 13.5, 1.5, 12.0),
        PathCmd::QuadTo(10.5, 10.5, 12.0, 1.5),
        PathCmd::Close,
    ];

    // 5: Wave Line for Analytics Chart (240x80, open cubic stroke)
    let chart_wave_cmds = vec![
        PathCmd::MoveTo(0.0, 62.0),
        PathCmd::CubicTo(40.0, 58.0, 55.0, 24.0, 95.0, 34.0),
        PathCmd::CubicTo(135.0, 44.0, 160.0, 12.0, 200.0, 18.0),
        PathCmd::CubicTo(220.0, 21.0, 232.0, 8.0, 240.0, 6.0),
    ];

    let specs: [(&[PathCmd], &str, bool); 6] = [
        (&pix_cmds, "evenodd", true),
        (&shield_cmds, "nonzero", true),
        (&arrow_cmds, "nonzero", false),
        (&card_cmds, "nonzero", false),
        (&sparkle_cmds, "nonzero", true),
        (&chart_wave_cmds, "nonzero", false),
    ];

    let mut blobs_vec: Vec<Value> = Vec::with_capacity(12);
    // 0..5: commandsBlob (all QuadTo automatically elevated to CubicTo)
    for (cmds, _, _) in &specs {
        blobs_vec.push(b64_bytes(encode_commands_blob_from_svg_commands(cmds)));
    }
    // 6..11: authentic Figma vectorNetworkBlob
    for (cmds, rule, fill_closed) in &specs {
        let net = commands_to_vector_network(cmds, rule, *fill_closed);
        blobs_vec.push(b64_bytes(encode_vector_network_blob(&net)));
    }
    Value::Array(blobs_vec)
}

fn make_multi_mode_var(
    local_id: u64,
    set_id: u64,
    name: &str,
    dark_hex: &str,
    light_hex: &str,
    hc_hex: &str,
) -> Value {
    json!({
        "guid": { "sessionID": 10, "localID": local_id },
        "type": "VARIABLE",
        "name": name,
        "variableSetID": { "sessionID": 10, "localID": set_id },
        "variableResolvedType": "COLOR",
        "variableData": { "value": { "colorValue": hex_c(dark_hex, 1.0) } },
        "variableDataValues": {
            "entries": [
                { "modeID": "dark", "variableData": { "value": { "colorValue": hex_c(dark_hex, 1.0) } } },
                { "modeID": "light", "variableData": { "value": { "colorValue": hex_c(light_hex, 1.0) } } },
                { "modeID": "high-contrast", "variableData": { "value": { "colorValue": hex_c(hc_hex, 1.0) } } }
            ]
        }
    })
}

/// Generate `LaranjaPayDS.fig` — Elaborate Design System library with 2 pages, 12 multi-mode variables,
/// 2 Component Sets (8 total variants), Master Components, 6 binary vector icons, and gradient swatches.
pub fn generate_showcase_ds_fig() -> AppResult<Vec<u8>> {
    let blobs = build_icon_blobs();
    let mut nodes: Vec<Value> = vec![
        json!({ "guid": { "sessionID": 10, "localID": 0 }, "type": "DOCUMENT", "name": "LaranjaPay Design System", "visible": true }),
        // Page 1: Components & Variants
        json!({ "guid": { "sessionID": 10, "localID": 1 }, "parentIndex": { "guid": { "sessionID": 10, "localID": 0 }, "position": "!000" }, "type": "CANVAS", "name": "Componentes & Variantes", "visible": true }),
        // Page 2: Vector Icons & Foundations
        json!({ "guid": { "sessionID": 10, "localID": 2 }, "parentIndex": { "guid": { "sessionID": 10, "localID": 0 }, "position": "!001" }, "type": "CANVAS", "name": "Ícones Vetoriais & Fundações", "visible": true }),

        // Native Multi-Mode Variable Collection (Dark / Light / High Contrast)
        json!({
            "guid": { "sessionID": 10, "localID": 50 },
            "type": "VARIABLE_SET",
            "name": "Banco Laranja Semantic",
            "variableSetModes": [
                { "id": "dark", "name": "Dark" },
                { "id": "light", "name": "Light" },
                { "id": "high-contrast", "name": "High Contrast" }
            ]
        }),
        make_multi_mode_var(51, 50, "color/brand/primary", "#EC7000", "#EC7000", "#FF8A1F"),
        make_multi_mode_var(52, 50, "color/brand/primary-hover", "#D45F00", "#C25400", "#FFA347"),
        make_multi_mode_var(53, 50, "color/surface/canvas", "#141210", "#FAF7F4", "#000000"),
        make_multi_mode_var(54, 50, "color/surface/card", "#1F1B18", "#FFFFFF", "#0A0A0A"),
        make_multi_mode_var(55, 50, "color/surface/elevated", "#2A2420", "#F3EDE6", "#161616"),
        make_multi_mode_var(56, 50, "color/text/primary", "#FAF7F4", "#1C1917", "#FFFFFF"),
        make_multi_mode_var(57, 50, "color/text/muted", "#A8A29E", "#57534E", "#E2E8F0"),
        make_multi_mode_var(58, 50, "color/border/subtle", "#3A312B", "#E7DDD3", "#FFFFFF"),
        make_multi_mode_var(59, 50, "color/status/success", "#22C55E", "#15803D", "#4ADE80"),
        make_multi_mode_var(60, 50, "color/status/warning", "#F59E0B", "#B45309", "#FACC15"),
        make_multi_mode_var(61, 50, "color/status/danger", "#E11D48", "#BE123C", "#FB7185"),
        json!({
            "guid": { "sessionID": 10, "localID": 62 },
            "type": "VARIABLE",
            "name": "radius/control",
            "variableSetID": { "sessionID": 10, "localID": 50 },
            "variableResolvedType": "FLOAT",
            "variableData": { "value": { "floatValue": 12.0 } }
        }),

        // Artboard Sheet on Page 1 containing Component Sets + Masters
        json!({
            "guid": { "sessionID": 10, "localID": 100 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 1 }, "position": "!000" },
            "type": "FRAME",
            "name": "DS Sheet · LaranjaPay",
            "visible": true, "opacity": 1.0,
            "size": { "x": 1040.0, "y": 700.0 },
            "transform": mat(0.0, 0.0),
            "cornerRadius": 20.0,
            "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 24.0,
            "stackHorizontalPadding": 32.0, "stackVerticalPadding": 28.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
        json!({
            "guid": { "sessionID": 10, "localID": 101 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 100 }, "position": "!000" },
            "type": "TEXT", "name": "SheetTitle",
            "visible": true, "opacity": 1.0,
            "size": { "x": 520.0, "y": 32.0 }, "transform": mat(32.0, 28.0),
            "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
            "textData": { "characters": "LaranjaPay Design System · Component Sets" },
            "fontName": { "family": "Inter", "style": "Bold" },
            "fontSize": 22.0, "lineHeight": { "value": 30.0 }, "textAlignHorizontal": "LEFT"
        }),

        // === COMPONENT SET 1: LaranjaButton (5 switchable variants!) ===
        json!({
            "guid": { "sessionID": 10, "localID": 200 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 100 }, "position": "!001" },
            "type": "FRAME",
            "name": "LaranjaButton",
            "componentKey": "bl:set:laranja-button",
            "isStateGroup": true,
            "description": "Botão institucional Banco Laranja DS com 5 variantes",
            "visible": true, "opacity": 1.0,
            "size": { "x": 976.0, "y": 108.0 },
            "transform": mat(32.0, 84.0),
            "cornerRadius": 14.0,
            "fillPaints": [solid("#9747FF", 0.06, None)],
            "stackMode": "HORIZONTAL", "stackSpacing": 18.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 24.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
    ];

    // Add 5 variants inside Component Set LaranjaButton (localID 201..205, labels 211..215)
    let btn_variants: [(&str, &str, &str, Option<&str>, &str, &str, f64, f64, &str); 5] = [
        ("variant=Primary, size=md", "bl:btn:primary-md", "#EC7000", Some("color/brand/primary"), "", "#FFFFFF", 168.0, 42.0, "Continuar"),
        ("variant=Secondary, size=md", "bl:btn:secondary-md", "#2A2420", Some("color/surface/elevated"), "#443A34", "#FAF7F4", 156.0, 42.0, "Cancelar"),
        ("variant=Outline, size=md", "bl:btn:outline-md", "#141210", Some("color/surface/canvas"), "#EC7000", "#EC7000", 156.0, 42.0, "Saiba mais"),
        ("variant=Primary, size=lg", "bl:btn:primary-lg", "#EC7000", Some("color/brand/primary"), "", "#FFFFFF", 196.0, 50.0, "Confirmar Pix"),
        ("variant=Danger, size=md", "bl:btn:danger-md", "#E11D48", Some("color/status/danger"), "", "#FFFFFF", 168.0, 42.0, "Bloquear"),
    ];
    for (idx, (vname, ckey, bg, bg_var, stroke, txt_col, w, h, label)) in btn_variants.iter().enumerate() {
        let sym_id = 201 + idx as u64;
        let lbl_id = 211 + idx as u64;
        let stroke_paints = if stroke.is_empty() {
            json!([])
        } else {
            json!([solid(stroke, 1.0, None)])
        };
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": sym_id },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 200 }, "position": format!("!00{}", idx) },
            "type": "SYMBOL",
            "name": vname,
            "componentKey": ckey,
            "visible": true, "opacity": 1.0,
            "size": { "x": w, "y": h },
            "transform": mat(20.0 + idx as f64 * 185.0, 28.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(bg, 1.0, *bg_var)],
            "strokePaints": stroke_paints,
            "strokeWeight": if stroke.is_empty() { 0.0 } else { 1.5 },
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 18.0, "stackVerticalPadding": 10.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": lbl_id },
            "parentIndex": { "guid": { "sessionID": 10, "localID": sym_id }, "position": "!000" },
            "type": "TEXT", "name": "Label",
            "visible": true, "opacity": 1.0,
            "size": { "x": w - 32.0, "y": 20.0 }, "transform": mat(16.0, (h - 20.0) / 2.0),
            "fillPaints": [solid(txt_col, 1.0, None)],
            "textData": { "characters": label },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": if *h > 46.0 { 15.0 } else { 14.0 },
            "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
        }));
    }

    // === COMPONENT SET 2: StatusBadge (3 tones!) ===
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 230 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 100 }, "position": "!002" },
        "type": "FRAME",
        "name": "StatusBadge",
        "componentKey": "bl:set:status-badge",
        "isStateGroup": true,
        "visible": true, "opacity": 1.0,
        "size": { "x": 520.0, "y": 76.0 },
        "transform": mat(32.0, 216.0),
        "cornerRadius": 14.0,
        "fillPaints": [solid("#9747FF", 0.06, None)],
        "stackMode": "HORIZONTAL", "stackSpacing": 16.0,
        "stackHorizontalPadding": 20.0, "stackVerticalPadding": 20.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    let badge_variants: [(&str, &str, &str, &str, &str, &str); 3] = [
        ("tone=Success", "bl:badge:success", "#22C55E", "color/status/success", "#4ADE80", "Confirmado"),
        ("tone=Warning", "bl:badge:warning", "#F59E0B", "color/status/warning", "#FBBF24", "Em análise"),
        ("tone=Brand", "bl:badge:brand", "#EC7000", "color/brand/primary", "#FB923C", "Conta Prime"),
    ];
    for (idx, (vname, ckey, bg, bg_var, txt, lbl)) in badge_variants.iter().enumerate() {
        let sym_id = 231 + idx as u64;
        let lbl_id = 241 + idx as u64;
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": sym_id },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 230 }, "position": format!("!00{}", idx) },
            "type": "SYMBOL",
            "name": vname,
            "componentKey": ckey,
            "visible": true, "opacity": 1.0,
            "size": { "x": 124.0, "y": 28.0 },
            "transform": mat(20.0 + idx as f64 * 140.0, 24.0),
            "cornerRadius": 999.0,
            "fillPaints": [solid(bg, 0.18, Some(bg_var))],
            "strokePaints": [solid(bg, 0.45, Some(bg_var))],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 6.0,
            "stackHorizontalPadding": 12.0, "stackVerticalPadding": 4.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": lbl_id },
            "parentIndex": { "guid": { "sessionID": 10, "localID": sym_id }, "position": "!000" },
            "type": "TEXT", "name": "Label",
            "visible": true, "opacity": 1.0,
            "size": { "x": 100.0, "y": 16.0 }, "transform": mat(12.0, 6.0),
            "fillPaints": [solid(txt, 1.0, None)],
            "textData": { "characters": lbl },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "CENTER"
        }));
    }

    // === MASTER ROW: LaranjaCard + LaranjaInput + QuickActionTile ===
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 260 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 100 }, "position": "!003" },
        "type": "FRAME", "name": "MasterRow",
        "visible": true, "opacity": 1.0,
        "size": { "x": 976.0, "y": 160.0 }, "transform": mat(32.0, 316.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 24.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 261 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 260 }, "position": "!000" },
        "type": "SYMBOL", "name": "LaranjaCard", "componentKey": "bl:card:surface",
        "visible": true, "opacity": 1.0,
        "size": { "x": 320.0, "y": 112.0 }, "transform": mat(0.0, 0.0),
        "cornerRadius": 16.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "effects": [drop_shadow(0.0, 8.0, 20.0, "#000000", 0.35), inner_shadow(0.0, 1.0, 0.0, "#FFFFFF", 0.06)],
        "stackMode": "VERTICAL", "stackSpacing": 6.0,
        "stackHorizontalPadding": 18.0, "stackVerticalPadding": 16.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 262 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 260 }, "position": "!001" },
        "type": "SYMBOL", "name": "LaranjaInput", "componentKey": "bl:input:field",
        "visible": true, "opacity": 1.0,
        "size": { "x": 320.0, "y": 46.0 }, "transform": mat(344.0, 0.0),
        "cornerRadius": 10.0,
        "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 14.0, "stackVerticalPadding": 12.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 263 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 260 }, "position": "!002" },
        "type": "SYMBOL", "name": "QuickActionTile", "componentKey": "bl:tile:quick-action",
        "visible": true, "opacity": 1.0,
        "size": { "x": 76.0, "y": 82.0 }, "transform": mat(688.0, 0.0),
        "cornerRadius": 16.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "VERTICAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 12.0, "stackVerticalPadding": 12.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));

    // === PAGE 2: Vector Icons & Gradient Foundations ===
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 300 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 2 }, "position": "!000" },
        "type": "FRAME", "name": "Ícones Vetoriais & Gradientes",
        "visible": true, "opacity": 1.0,
        "size": { "x": 880.0, "y": 520.0 }, "transform": mat(0.0, 0.0),
        "cornerRadius": 20.0,
        "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0
    }));
    let icon_specs: [(&str, u32, bool, &str); 5] = [
        ("Icon/PixDiamond", 0, false, "#EC7000"),
        ("Icon/ShieldCheck", 1, false, "#22C55E"),
        ("Icon/ArrowUpRight", 2, true, "#FAF7F4"),
        ("Icon/CreditCard", 3, true, "#F59E0B"),
        ("Icon/Sparkle", 4, false, "#FB923C"),
    ];
    for (i, (iname, blob_idx, is_stroke, col)) in icon_specs.iter().enumerate() {
        let bx = 40.0 + i as f64 * 156.0;
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": 310 + i as u64 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 300 }, "position": format!("!00{}", i) },
            "type": "FRAME", "name": format!("Tile · {}", iname),
            "visible": true, "opacity": 1.0,
            "size": { "x": 132.0, "y": 116.0 }, "transform": mat(bx, 48.0),
            "cornerRadius": 16.0,
            "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0
        }));
        let mut vec_node = json!({
            "guid": { "sessionID": 10, "localID": 320 + i as u64 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 310 + i as u64 }, "position": "!000" },
            "type": "VECTOR", "name": iname,
            "visible": true, "opacity": 1.0,
            "size": { "x": 24.0, "y": 24.0 }, "transform": mat(54.0, 28.0),
            "vectorData": {
                "vectorNetworkBlob": blob_idx + 6,
                "normalizedSize": { "x": 24.0, "y": 24.0 }
            },
            "fillPaints": if *is_stroke { json!([]) } else { json!([solid(col, 1.0, None)]) },
            "strokePaints": if *is_stroke { json!([solid(col, 1.0, None)]) } else { json!([]) },
            "strokeWeight": if *is_stroke { 2.0 } else { 0.0 },
            "strokeCap": "ROUND",
            "strokeJoin": "ROUND"
        });
        if !*is_stroke {
            vec_node["fillGeometry"] = json!([{ "windingRule": "ODD", "commandsBlob": blob_idx }]);
        }
        nodes.push(vec_node);
        nodes.push(json!({
            "guid": { "sessionID": 10, "localID": 330 + i as u64 },
            "parentIndex": { "guid": { "sessionID": 10, "localID": 310 + i as u64 }, "position": "!001" },
            "type": "TEXT", "name": "IconName",
            "visible": true, "opacity": 1.0,
            "size": { "x": 116.0, "y": 18.0 }, "transform": mat(8.0, 78.0),
            "fillPaints": [solid("#A8A29E", 1.0, Some("color/text/muted"))],
            "textData": { "characters": iname.trim_start_matches("Icon/") },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "CENTER"
        }));
    }

    // Gradient Swatches Row on Page 2
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 350 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 300 }, "position": "!010" },
        "type": "RECTANGLE", "name": "Gradient / Linear Hero",
        "visible": true, "opacity": 1.0,
        "size": { "x": 240.0, "y": 130.0 }, "transform": mat(40.0, 210.0),
        "cornerRadius": 18.0,
        "fillPaints": [linear_grad(&[("#EC7000", 1.0, 0.0), ("#B45309", 1.0, 0.55), ("#1C1917", 1.0, 1.0)])]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 351 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 300 }, "position": "!011" },
        "type": "RECTANGLE", "name": "Gradient / Radial Glow",
        "visible": true, "opacity": 1.0,
        "size": { "x": 240.0, "y": 130.0 }, "transform": mat(310.0, 210.0),
        "cornerRadius": 18.0,
        "fillPaints": [radial_grad(&[("#EC7000", 0.9, 0.0), ("#7C2D12", 0.65, 0.55), ("#141210", 1.0, 1.0)])]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 10, "localID": 352 },
        "parentIndex": { "guid": { "sessionID": 10, "localID": 300 }, "position": "!012" },
        "type": "ELLIPSE", "name": "Gradient / Angular Ring",
        "visible": true, "opacity": 1.0,
        "size": { "x": 130.0, "y": 130.0 }, "transform": mat(590.0, 210.0),
        "cornerRadius": 999.0,
        "fillPaints": [angular_grad(&[("#EC7000", 1.0, 0.0), ("#F59E0B", 1.0, 0.35), ("#22C55E", 1.0, 0.7), ("#EC7000", 1.0, 1.0)])]
    }));

    let (avatar_png, avatar_hex, _) = generate_laranja_avatar_png();
    let avatar_asset_path = format!("images/{}", avatar_hex);
    package_fig_zip_rich(
        "LaranjaPayDS.fig",
        Value::Array(nodes),
        blobs,
        &[(avatar_asset_path.as_str(), avatar_png.as_slice())],
    )
}

/// Generate `LaranjaPayApp.fig` — 3 Pages, 4 complete product screens exercising Auto Layout,
/// ABSOLUTE positioning, Component Set variant switching, multi-style text runs, binary vector
/// icons, linear/radial/angular gradients, embedded images, rotation, blend modes, shadows, and audit drift.
pub fn generate_showcase_app_fig() -> AppResult<Vec<u8>> {
    let blobs = build_icon_blobs();
    let (avatar_png, avatar_hex, avatar_b64) = generate_laranja_avatar_png();
    let mut nodes: Vec<Value> = vec![
        json!({ "guid": { "sessionID": 0, "localID": 0 }, "type": "DOCUMENT", "name": "Document", "visible": true }),
        // 3 Pages using Figma's canonical 0:1 primary page GUID (0:2 is reserved for Internal Only Canvas)
        json!({ "guid": { "sessionID": 0, "localID": 1 }, "parentIndex": { "guid": { "sessionID": 0, "localID": 0 }, "position": "!000" }, "type": "CANVAS", "name": "Mobile App (390×844)", "visible": true }),
        json!({ "guid": { "sessionID": 0, "localID": 3 }, "parentIndex": { "guid": { "sessionID": 0, "localID": 0 }, "position": "!001" }, "type": "CANVAS", "name": "Desktop Dashboard (1280×820)", "visible": true }),
        json!({ "guid": { "sessionID": 0, "localID": 4 }, "parentIndex": { "guid": { "sessionID": 0, "localID": 0 }, "position": "!002" }, "type": "CANVAS", "name": "Freeform Playground (Livre)", "visible": true }),

        // =====================================================================
        // SCREEN 1 (Page 1): Mobile Home / Conta Digital (390×844)
        // =====================================================================
        json!({
            "guid": { "sessionID": 20, "localID": 100 },
            "parentIndex": { "guid": { "sessionID": 0, "localID": 1 }, "position": "!000" },
            "type": "FRAME", "name": "Home / Conta Digital",
            "visible": true, "opacity": 1.0,
            "size": { "x": 390.0, "y": 844.0 }, "transform": mat(0.0, 0.0),
            "cornerRadius": 32.0,
            "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 18.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 24.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),

        // Top Bar (Avatar Image + Multi-Style Greeting + StatusBadge Variant Instance)
        json!({
            "guid": { "sessionID": 20, "localID": 110 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!000" },
            "type": "FRAME", "name": "MobileTopBar",
            "visible": true, "opacity": 1.0,
            "size": { "x": 350.0, "y": 44.0 }, "transform": mat(20.0, 24.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 12.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 111 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 110 }, "position": "!000" },
            "type": "FRAME", "name": "ProfileCluster",
            "visible": true, "opacity": 1.0,
            "size": { "x": 204.0, "y": 40.0 }, "transform": mat(0.0, 2.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 10.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 112 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 111 }, "position": "!000" },
            "type": "ELLIPSE", "name": "UserAvatar",
            "visible": true, "opacity": 1.0,
            "size": { "x": 38.0, "y": 38.0 }, "transform": mat(0.0, 1.0),
            "fillPaints": [{
                "type": "IMAGE", "visible": true, "opacity": 1.0,
                "image": { "hash": avatar_b64, "name": avatar_hex },
                "originalImageWidth": 80, "originalImageHeight": 80,
                "imageScaleMode": "FILL"
            }]
        }),
        // Multi-style Text Run (`Olá, ` Regular + `Guilherme` Bold Orange!)
        json!({
            "guid": { "sessionID": 20, "localID": 113 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 111 }, "position": "!001" },
            "type": "TEXT", "name": "GreetingText",
            "visible": true, "opacity": 1.0,
            "size": { "x": 152.0, "y": 24.0 }, "transform": mat(48.0, 8.0),
            "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
            "textData": {
                "characters": "Olá, Guilherme",
                "characterStyleIDs": [0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1],
                "styleOverrideTable": [
                    {
                        "styleID": 1,
                        "fontName": { "family": "Inter", "style": "Bold" },
                        "fontSize": 16.0,
                        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))]
                    }
                ]
            },
            "fontName": { "family": "Inter", "style": "Regular" },
            "fontSize": 16.0, "lineHeight": { "value": 24.0 }, "textAlignHorizontal": "LEFT"
        }),
        // StatusBadge Instance (linked to Component Set `StatusBadge` -> switchable in Inspector!)
        json!({
            "guid": { "sessionID": 20, "localID": 114 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 110 }, "position": "!001" },
            "type": "INSTANCE", "name": "tone=Brand",
            "componentKey": "bl:badge:brand",
            "symbolData": {
                "symbolID": { "sessionID": 10, "localID": 233 },
                "componentKey": "bl:badge:brand",
                "symbolOverrides": [{ "name": "Label", "textData": { "characters": "Conta Prime" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 112.0, "y": 28.0 }, "transform": mat(238.0, 8.0),
            "cornerRadius": 999.0,
            "fillPaints": [solid("#EC7000", 0.18, Some("color/brand/primary"))],
            "strokePaints": [solid("#EC7000", 0.45, Some("color/brand/primary"))],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 6.0,
            "stackHorizontalPadding": 12.0, "stackVerticalPadding": 4.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 115 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 114 }, "position": "!000" },
            "type": "TEXT", "name": "Label",
            "visible": true, "opacity": 1.0,
            "size": { "x": 88.0, "y": 16.0 }, "transform": mat(12.0, 6.0),
            "fillPaints": [solid("#FB923C", 1.0, None)],
            "textData": { "characters": "Conta Prime" },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "CENTER"
        }),

        // Hero Balance Card (Linear Gradient + Drop/Inner Shadow + Rotated Accent + ABSOLUTE Sparkle Badge!)
        json!({
            "guid": { "sessionID": 20, "localID": 120 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!001" },
            "type": "FRAME", "name": "HeroBalanceCard",
            "visible": true, "opacity": 1.0,
            "size": { "x": 350.0, "y": 152.0 }, "transform": mat(20.0, 86.0),
            "cornerRadius": 20.0,
            "fillPaints": [linear_grad(&[("#EC7000", 1.0, 0.0), ("#C2410C", 1.0, 0.6), ("#292524", 1.0, 1.0)])],
            "effects": [drop_shadow(0.0, 14.0, 28.0, "#EC7000", 0.28), inner_shadow(0.0, 1.0, 0.0, "#FFFFFF", 0.24)]
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 121 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 120 }, "position": "!000" },
            "type": "ELLIPSE", "name": "HeroAmbientGlow",
            "visible": true, "opacity": 0.35, "blendMode": "SCREEN",
            "size": { "x": 180.0, "y": 180.0 }, "transform": mat(210.0, -40.0),
            "cornerRadius": 999.0,
            "fillPaints": [radial_grad(&[("#FDE68A", 0.9, 0.0), ("#EC7000", 0.0, 1.0)])]
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 122 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 120 }, "position": "!001" },
            "type": "TEXT", "name": "BalanceCaption",
            "visible": true, "opacity": 0.9,
            "size": { "x": 180.0, "y": 18.0 }, "transform": mat(20.0, 22.0),
            "fillPaints": [solid("#FFEDD5", 1.0, None)],
            "textData": { "characters": "Saldo disponível em conta" },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 123 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 120 }, "position": "!002" },
            "type": "TEXT", "name": "BalanceAmount",
            "visible": true, "opacity": 1.0,
            "size": { "x": 260.0, "y": 38.0 }, "transform": mat(20.0, 48.0),
            "fillPaints": [solid("#FFFFFF", 1.0, None)],
            "textData": { "characters": "R$ 24.890,50" },
            "fontName": { "family": "Inter", "style": "Bold" },
            "fontSize": 28.0, "lineHeight": { "value": 36.0 }, "textAlignHorizontal": "LEFT"
        }),
        json!({
            "guid": { "sessionID": 20, "localID": 124 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 120 }, "position": "!003" },
            "type": "TEXT", "name": "YieldSummary",
            "visible": true, "opacity": 0.9,
            "size": { "x": 260.0, "y": 18.0 }, "transform": mat(20.0, 108.0),
            "fillPaints": [solid("#FED7AA", 1.0, None)],
            "textData": { "characters": "+R$ 184,20 rendendo 105% do CDI este mês" },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 11.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        }),
        // Binary Vector Sparkle icon rotated 15° inside Hero Card!
        json!({
            "guid": { "sessionID": 20, "localID": 125 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 120 }, "position": "!004" },
            "type": "VECTOR", "name": "Icon/Sparkle",
            "visible": true, "opacity": 0.95,
            "size": { "x": 24.0, "y": 24.0 }, "transform": mat_rot(304.0, 22.0, 15.0),
            "vectorData": {
                "vectorNetworkBlob": 10,
                "normalizedSize": { "x": 24.0, "y": 24.0 }
            },
            "fillPaints": [solid("#FFF7ED", 1.0, None)],
            "fillGeometry": [{ "windingRule": "NONZERO", "commandsBlob": 4 }]
        }),

        // Quick Actions Horizontal Auto Layout (4 tiles with binary vector icons — try dragging to reorder!)
        json!({
            "guid": { "sessionID": 20, "localID": 130 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!002" },
            "type": "FRAME", "name": "QuickActionsRow",
            "visible": true, "opacity": 1.0,
            "size": { "x": 350.0, "y": 82.0 }, "transform": mat(20.0, 256.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 12.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }),
    ];

    let qa_items: [(&str, u32, bool, &str); 4] = [
        ("Pix", 0, false, "#EC7000"),
        ("Pagar", 2, true, "#FAF7F4"),
        ("Cartões", 3, true, "#F59E0B"),
        ("Seguro", 1, false, "#22C55E"),
    ];
    for (idx, (label, blob_idx, is_stroke, col)) in qa_items.iter().enumerate() {
        let tid = 131 + idx as u64;
        let vid = 141 + idx as u64;
        let lid = 151 + idx as u64;
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": tid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 130 }, "position": format!("!00{}", idx) },
            "type": "INSTANCE", "name": format!("QuickActionTile/{}", label),
            "componentKey": "bl:tile:quick-action",
            "symbolData": { "symbolID": { "sessionID": 10, "localID": 263 }, "componentKey": "bl:tile:quick-action" },
            "visible": true, "opacity": 1.0,
            "size": { "x": 78.0, "y": 82.0 }, "transform": mat(idx as f64 * (350.0 - 78.0) / 3.0, 0.0),
            "cornerRadius": 16.0,
            "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 8.0, "stackVerticalPadding": 12.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        let mut vnode = json!({
            "guid": { "sessionID": 20, "localID": vid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": tid }, "position": "!000" },
            "type": "VECTOR", "name": format!("Icon/{}", label),
            "visible": true, "opacity": 1.0,
            "size": { "x": 24.0, "y": 24.0 }, "transform": mat(27.0, 17.0),
            "vectorData": {
                "vectorNetworkBlob": blob_idx + 6,
                "normalizedSize": { "x": 24.0, "y": 24.0 }
            },
            "fillPaints": if *is_stroke { json!([]) } else { json!([solid(col, 1.0, None)]) },
            "strokePaints": if *is_stroke { json!([solid(col, 1.0, None)]) } else { json!([]) },
            "strokeWeight": if *is_stroke { 2.0 } else { 0.0 },
            "strokeCap": "ROUND",
            "strokeJoin": "ROUND"
        });
        if !*is_stroke {
            vnode["fillGeometry"] = json!([{ "windingRule": "ODD", "commandsBlob": blob_idx }]);
        }
        nodes.push(vnode);
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": lid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": tid }, "position": "!001" },
            "type": "TEXT", "name": "Label",
            "visible": true, "opacity": 1.0,
            "size": { "x": 62.0, "y": 16.0 }, "transform": mat(8.0, 49.0),
            "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
            "textData": { "characters": label },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "CENTER"
        }));
    }

    // Recent Transactions Section (3 LaranjaCard instances)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 160 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!003" },
        "type": "TEXT", "name": "SectionTitle",
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 20.0 }, "transform": mat(20.0, 356.0),
        "fillPaints": [solid("#A8A29E", 1.0, Some("color/text/muted"))],
        "textData": { "characters": "Últimas movimentações" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 161 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!004" },
        "type": "FRAME", "name": "TransactionsList",
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 216.0 }, "transform": mat(20.0, 394.0),
        "stackMode": "VERTICAL", "stackSpacing": 10.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    let txs: [(&str, &str, &str); 3] = [
        ("Transferência Pix · Studio Design", "+R$ 1.250,00", "#22C55E"),
        ("Padaria Artesanal Bela Vista", "-R$ 48,90", "#FAF7F4"),
        ("AWS Cloud South America", "-R$ 312,40", "#FAF7F4"),
    ];
    for (idx, (title, amt, amt_col)) in txs.iter().enumerate() {
        let cid = 162 + idx as u64;
        let t1 = 172 + idx as u64;
        let t2 = 182 + idx as u64;
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": cid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 161 }, "position": format!("!00{}", idx) },
            "type": "INSTANCE", "name": "LaranjaCard",
            "componentKey": "bl:card:surface",
            "symbolData": {
                "symbolID": { "sessionID": 10, "localID": 261 },
                "componentKey": "bl:card:surface",
                "symbolOverrides": [
                    { "name": "title", "textData": { "characters": title } },
                    { "name": "value", "textData": { "characters": amt } }
                ]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 350.0, "y": 64.0 }, "transform": mat(0.0, idx as f64 * 74.0),
            "cornerRadius": 14.0,
            "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 16.0, "stackVerticalPadding": 14.0,
            "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": t1 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": cid }, "position": "!000" },
            "type": "TEXT", "name": "TxTitle",
            "visible": true, "opacity": 1.0,
            "size": { "x": 212.0, "y": 18.0 }, "transform": mat(16.0, 23.0),
            "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
            "textData": { "characters": title },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": t2 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": cid }, "position": "!001" },
            "type": "TEXT", "name": "TxAmount",
            "visible": true, "opacity": 1.0,
            "size": { "x": 96.0, "y": 18.0 }, "transform": mat(238.0, 23.0),
            "fillPaints": [solid(amt_col, 1.0, if *amt_col == "#22C55E" { Some("color/status/success") } else { Some("color/text/primary") })],
            "textData": { "characters": amt },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "RIGHT"
        }));
    }

    // Intentionally UNMAPPED component + Hardcoded color for DS Coverage Audit & Code Connect validation!
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 190 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!005" },
        "type": "INSTANCE", "name": "CashbackPromo/TurboBanner",
        "componentKey": "external:unmapped-cashback-turbo",
        "symbolData": { "symbolID": { "sessionID": 88, "localID": 1 }, "componentKey": "external:unmapped-cashback-turbo" },
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 56.0 }, "transform": mat(20.0, 628.0),
        "cornerRadius": 14.0,
        "fillPaints": [solid("#FF6B2C", 0.16, None)],
        "strokePaints": [solid("#FF6B2C", 0.55, None)],
        "strokeWeight": 1.0,
        "stackMode": "HORIZONTAL", "stackSpacing": 10.0,
        "stackHorizontalPadding": 14.0, "stackVerticalPadding": 12.0,
        "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 191 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 190 }, "position": "!000" },
        "type": "TEXT", "name": "PromoText",
        "visible": true, "opacity": 1.0,
        "size": { "x": 316.0, "y": 18.0 }, "transform": mat(14.0, 19.0),
        "fillPaints": [solid("#FDBA74", 1.0, None)],
        "textData": { "characters": "Ative o Turbo Cashback 2% no cartão virtual →" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
    }));

    // Primary CTA Button linked to Component Set `LaranjaButton` (variant=Primary, size=lg)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 195 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!006" },
        "type": "INSTANCE", "name": "variant=Primary, size=lg",
        "componentKey": "bl:btn:primary-lg",
        "symbolData": {
            "symbolID": { "sessionID": 10, "localID": 204 },
            "componentKey": "bl:btn:primary-lg",
            "symbolOverrides": [{ "name": "Label", "textData": { "characters": "Fazer Pix agora" } }]
        },
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 50.0 }, "transform": mat(20.0, 702.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))],
        "effects": [drop_shadow(0.0, 8.0, 20.0, "#EC7000", 0.3)],
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 20.0, "stackVerticalPadding": 12.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 196 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 195 }, "position": "!000" },
        "type": "TEXT", "name": "Label",
        "visible": true, "opacity": 1.0,
        "size": { "x": 200.0, "y": 20.0 }, "transform": mat(75.0, 15.0),
        "fillPaints": [solid("#FFFFFF", 1.0, None)],
        "textData": { "characters": "Fazer Pix agora" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 15.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
    }));

    // ABSOLUTE-positioned floating notification badge inside the Auto Layout Mobile Home!
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 198 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 100 }, "position": "!007" },
        "type": "FRAME", "name": "FloatingLivePill (Absolute)",
        "stackPositioning": "ABSOLUTE",
        "visible": true, "opacity": 1.0,
        "size": { "x": 96.0, "y": 24.0 }, "transform": mat(264.0, 796.0),
        "cornerRadius": 999.0,
        "fillPaints": [solid("#22C55E", 0.18, Some("color/status/success"))],
        "strokePaints": [solid("#22C55E", 0.6, Some("color/status/success"))],
        "strokeWeight": 1.0,
        "stackMode": "HORIZONTAL", "stackSpacing": 4.0,
        "stackHorizontalPadding": 8.0, "stackVerticalPadding": 4.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 199 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 198 }, "position": "!000" },
        "type": "TEXT", "name": "LiveText",
        "visible": true, "opacity": 1.0,
        "size": { "x": 76.0, "y": 14.0 }, "transform": mat(10.0, 5.0),
        "fillPaints": [solid("#4ADE80", 1.0, Some("color/status/success"))],
        "textData": { "characters": "● Pix 24h ON" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 10.0, "lineHeight": { "value": 14.0 }, "textAlignHorizontal": "CENTER"
    }));

    // =====================================================================
    // SCREEN 2 (Page 1): Fluxo Pix / Transferência (390×844)
    // =====================================================================
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 200 },
        "parentIndex": { "guid": { "sessionID": 0, "localID": 1 }, "position": "!001" },
        "type": "FRAME", "name": "Fluxo Pix / Transferência",
        "visible": true, "opacity": 1.0,
        "size": { "x": 390.0, "y": 844.0 }, "transform": mat(440.0, 0.0),
        "cornerRadius": 32.0,
        "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "VERTICAL", "stackSpacing": 20.0,
        "stackHorizontalPadding": 20.0, "stackVerticalPadding": 28.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 201 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 200 }, "position": "!000" },
        "type": "TEXT", "name": "PixTitle",
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 30.0 }, "transform": mat(20.0, 28.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "Transferir com Pix" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 22.0, "lineHeight": { "value": 30.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 202 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 200 }, "position": "!001" },
        "type": "INSTANCE", "name": "LaranjaInput",
        "componentKey": "bl:input:field",
        "symbolData": {
            "symbolID": { "sessionID": 10, "localID": 262 },
            "componentKey": "bl:input:field",
            "symbolOverrides": [{ "name": "placeholder", "textData": { "characters": "Chave Pix (CPF, e-mail ou celular)" } }]
        },
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 48.0 }, "transform": mat(20.0, 78.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 203 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 200 }, "position": "!002" },
        "type": "INSTANCE", "name": "LaranjaInput",
        "componentKey": "bl:input:field",
        "symbolData": {
            "symbolID": { "sessionID": 10, "localID": 262 },
            "componentKey": "bl:input:field",
            "symbolOverrides": [{ "name": "placeholder", "textData": { "characters": "Valor · R$ 450,00" } }]
        },
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 48.0 }, "transform": mat(20.0, 146.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#EC7000", 0.85, Some("color/brand/primary"))],
        "strokeWeight": 1.5
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 204 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 200 }, "position": "!003" },
        "type": "FRAME", "name": "PixLimitSummary",
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 118.0 }, "transform": mat(20.0, 214.0),
        "cornerRadius": 16.0,
        "fillPaints": [radial_grad(&[("#EC7000", 0.35, 0.0), ("#1F1B18", 1.0, 1.0)])],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "VERTICAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 18.0, "stackVerticalPadding": 18.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 205 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 204 }, "position": "!000" },
        "type": "TEXT", "name": "LimitLabel",
        "visible": true, "opacity": 1.0,
        "size": { "x": 300.0, "y": 18.0 }, "transform": mat(18.0, 18.0),
        "fillPaints": [solid("#A8A29E", 1.0, Some("color/text/muted"))],
        "textData": { "characters": "Limite diário Pix disponível" },
        "fontName": { "family": "Inter", "style": "Medium" },
        "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 206 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 204 }, "position": "!001" },
        "type": "TEXT", "name": "LimitValue",
        "visible": true, "opacity": 1.0,
        "size": { "x": 300.0, "y": 28.0 }, "transform": mat(18.0, 44.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "R$ 15.000,00 · Tarifa R$ 0,00" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 18.0, "lineHeight": { "value": 26.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 207 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 200 }, "position": "!004" },
        "type": "FRAME", "name": "PixActionRow",
        "visible": true, "opacity": 1.0,
        "size": { "x": 350.0, "y": 46.0 }, "transform": mat(20.0, 352.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 12.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 208 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 207 }, "position": "!000" },
        "type": "INSTANCE", "name": "variant=Secondary, size=md",
        "componentKey": "bl:btn:secondary-md",
        "symbolData": { "symbolID": { "sessionID": 10, "localID": 202 }, "componentKey": "bl:btn:secondary-md" },
        "visible": true, "opacity": 1.0,
        "size": { "x": 130.0, "y": 44.0 }, "transform": mat(0.0, 1.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#2A2420", 1.0, Some("color/surface/elevated"))],
        "strokePaints": [solid("#443A34", 1.0, None)],
        "strokeWeight": 1.0,
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 16.0, "stackVerticalPadding": 10.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 209 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 208 }, "position": "!000" },
        "type": "TEXT", "name": "Label",
        "visible": true, "opacity": 1.0,
        "size": { "x": 96.0, "y": 20.0 }, "transform": mat(17.0, 12.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "Voltar" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 14.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 210 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 207 }, "position": "!001" },
        "type": "INSTANCE", "name": "variant=Primary, size=md",
        "componentKey": "bl:btn:primary-md",
        "symbolData": { "symbolID": { "sessionID": 10, "localID": 201 }, "componentKey": "bl:btn:primary-md" },
        "visible": true, "opacity": 1.0,
        "size": { "x": 208.0, "y": 44.0 }, "transform": mat(142.0, 1.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))],
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 16.0, "stackVerticalPadding": 10.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 211 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 210 }, "position": "!000" },
        "type": "TEXT", "name": "Label",
        "visible": true, "opacity": 1.0,
        "size": { "x": 160.0, "y": 20.0 }, "transform": mat(24.0, 12.0),
        "fillPaints": [solid("#FFFFFF", 1.0, None)],
        "textData": { "characters": "Confirmar Pix" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 14.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
    }));

    // =====================================================================
    // SCREEN 3 (Page 2): Desktop Internet Banking Dashboard (1280×820)
    // =====================================================================
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 300 },
        "parentIndex": { "guid": { "sessionID": 0, "localID": 3 }, "position": "!000" },
        "type": "FRAME", "name": "Internet Banking / Visão Executiva",
        "visible": true, "opacity": 1.0,
        "size": { "x": 1280.0, "y": 820.0 }, "transform": mat(0.0, 0.0),
        "cornerRadius": 20.0,
        "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "HORIZONTAL", "stackSpacing": 0.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    // Sidebar (240px)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 310 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 300 }, "position": "!000" },
        "type": "FRAME", "name": "DesktopSidebar",
        "visible": true, "opacity": 1.0,
        "size": { "x": 240.0, "y": 820.0 }, "transform": mat(0.0, 0.0),
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0,
        "stackMode": "VERTICAL", "stackSpacing": 14.0,
        "stackHorizontalPadding": 20.0, "stackVerticalPadding": 24.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 311 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 310 }, "position": "!000" },
        "type": "FRAME", "name": "BrandLogoRow",
        "visible": true, "opacity": 1.0,
        "size": { "x": 200.0, "y": 36.0 }, "transform": mat(20.0, 24.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 10.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 312 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 311 }, "position": "!000" },
        "type": "VECTOR", "name": "BrandMark",
        "visible": true, "opacity": 1.0,
        "size": { "x": 24.0, "y": 24.0 }, "transform": mat(0.0, 6.0),
        "vectorData": {
            "vectorNetworkBlob": 6,
            "normalizedSize": { "x": 24.0, "y": 24.0 }
        },
        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))],
        "fillGeometry": [{ "windingRule": "ODD", "commandsBlob": 0 }]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 313 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 311 }, "position": "!001" },
        "type": "TEXT", "name": "BrandName",
        "visible": true, "opacity": 1.0,
        "size": { "x": 150.0, "y": 24.0 }, "transform": mat(34.0, 6.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "LaranjaPay PJ" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 17.0, "lineHeight": { "value": 24.0 }, "textAlignHorizontal": "LEFT"
    }));
    for (i, item) in ["Visão Geral", "Extrato & Pix", "Cartões Corporativos", "Investimentos", "Configurações"].iter().enumerate() {
        let active = i == 0;
        let nid = 314 + i as u64;
        let lid = 324 + i as u64;
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": nid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 310 }, "position": format!("!00{}", i + 1) },
            "type": "FRAME", "name": format!("NavItem/{}", item),
            "visible": true, "opacity": 1.0,
            "size": { "x": 200.0, "y": 38.0 }, "transform": mat(20.0, 74.0 + i as f64 * 52.0),
            "cornerRadius": 10.0,
            "fillPaints": if active { json!([solid("#EC7000", 0.18, Some("color/brand/primary"))]) } else { json!([]) },
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 12.0, "stackVerticalPadding": 9.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": lid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": nid }, "position": "!000" },
            "type": "TEXT", "name": "NavLabel",
            "visible": true, "opacity": 1.0,
            "size": { "x": 176.0, "y": 18.0 }, "transform": mat(12.0, 10.0),
            "fillPaints": [solid(if active { "#EC7000" } else { "#A8A29E" }, 1.0, Some(if active { "color/brand/primary" } else { "color/text/muted" }))],
            "textData": { "characters": item },
            "fontName": { "family": "Inter", "style": if active { "SemiBold" } else { "Medium" } },
            "fontSize": 13.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        }));
    }

    // Desktop Main Panel (1040px)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 340 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 300 }, "position": "!001" },
        "type": "FRAME", "name": "DashboardMain",
        "visible": true, "opacity": 1.0,
        "size": { "x": 1040.0, "y": 820.0 }, "transform": mat(240.0, 0.0),
        "stackMode": "VERTICAL", "stackSpacing": 24.0,
        "stackHorizontalPadding": 32.0, "stackVerticalPadding": 28.0,
        "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    // Desktop Header Bar
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 341 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 340 }, "position": "!000" },
        "type": "FRAME", "name": "DesktopHeader",
        "visible": true, "opacity": 1.0,
        "size": { "x": 976.0, "y": 48.0 }, "transform": mat(32.0, 28.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 16.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 342 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 341 }, "position": "!000" },
        "type": "TEXT", "name": "DashHeading",
        "visible": true, "opacity": 1.0,
        "size": { "x": 420.0, "y": 32.0 }, "transform": mat(0.0, 8.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "Painel Executivo · Dezembro 2026" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 22.0, "lineHeight": { "value": 30.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 343 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 341 }, "position": "!001" },
        "type": "INSTANCE", "name": "variant=Primary, size=md",
        "componentKey": "bl:btn:primary-md",
        "symbolData": { "symbolID": { "sessionID": 10, "localID": 201 }, "componentKey": "bl:btn:primary-md" },
        "visible": true, "opacity": 1.0,
        "size": { "x": 176.0, "y": 42.0 }, "transform": mat(800.0, 3.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))],
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 18.0, "stackVerticalPadding": 10.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 344 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 343 }, "position": "!000" },
        "type": "TEXT", "name": "Label",
        "visible": true, "opacity": 1.0,
        "size": { "x": 140.0, "y": 20.0 }, "transform": mat(18.0, 11.0),
        "fillPaints": [solid("#FFFFFF", 1.0, None)],
        "textData": { "characters": "+ Novo Pix em Lote" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 13.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
    }));

    // 3 KPI Cards Row
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 350 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 340 }, "position": "!001" },
        "type": "FRAME", "name": "KpiRow",
        "visible": true, "opacity": 1.0,
        "size": { "x": 976.0, "y": 124.0 }, "transform": mat(32.0, 100.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 18.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    let kpis: [(&str, &str, &str); 3] = [
        ("Saldo Consolidado", "R$ 482.910,00", "+12,4% vs mês anterior"),
        ("Recebimentos Pix (30d)", "R$ 194.320,80", "318 transações confirmadas"),
        ("Fatura Cartão Black", "R$ 18.420,00", "Vence em 05 Jan · Cashback 2%"),
    ];
    for (idx, (k_lbl, k_val, k_sub)) in kpis.iter().enumerate() {
        let kid = 351 + idx as u64;
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": kid },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 350 }, "position": format!("!00{}", idx) },
            "type": "INSTANCE", "name": "LaranjaCard",
            "componentKey": "bl:card:surface",
            "symbolData": { "symbolID": { "sessionID": 10, "localID": 261 }, "componentKey": "bl:card:surface" },
            "visible": true, "opacity": 1.0,
            "size": { "x": 313.0, "y": 122.0 }, "transform": mat(idx as f64 * (976.0 - 313.0) / 2.0, 0.0),
            "cornerRadius": 16.0,
            "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
            "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
            "strokeWeight": 1.0,
            "effects": [drop_shadow(0.0, 8.0, 20.0, "#000000", 0.28)],
            "stackMode": "VERTICAL", "stackSpacing": 6.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 18.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN",
            "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": 361 + idx as u64 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": kid }, "position": "!000" },
            "type": "TEXT", "name": "KpiLabel",
            "visible": true, "opacity": 1.0,
            "size": { "x": 270.0, "y": 18.0 }, "transform": mat(20.0, 18.0),
            "fillPaints": [solid("#A8A29E", 1.0, Some("color/text/muted"))],
            "textData": { "characters": k_lbl },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 12.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": 371 + idx as u64 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": kid }, "position": "!001" },
            "type": "TEXT", "name": "KpiValue",
            "visible": true, "opacity": 1.0,
            "size": { "x": 270.0, "y": 32.0 }, "transform": mat(20.0, 42.0),
            "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
            "textData": { "characters": k_val },
            "fontName": { "family": "Inter", "style": "Bold" },
            "fontSize": 24.0, "lineHeight": { "value": 30.0 }, "textAlignHorizontal": "LEFT"
        }));
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": 381 + idx as u64 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": kid }, "position": "!002" },
            "type": "TEXT", "name": "KpiSub",
            "visible": true, "opacity": 1.0,
            "size": { "x": 270.0, "y": 16.0 }, "transform": mat(20.0, 80.0),
            "fillPaints": [solid(if idx == 0 { "#22C55E" } else { "#EC7000" }, 1.0, Some(if idx == 0 { "color/status/success" } else { "color/brand/primary" }))],
            "textData": { "characters": k_sub },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "LEFT"
        }));
    }

    // Analytics Split Row (Vector Line + Gradient Bars Chart + Rotated Virtual Black Card!)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 390 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 340 }, "position": "!002" },
        "type": "FRAME", "name": "AnalyticsSplit",
        "visible": true, "opacity": 1.0,
        "size": { "x": 976.0, "y": 320.0 }, "transform": mat(32.0, 248.0),
        "stackMode": "HORIZONTAL", "stackSpacing": 20.0,
        "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
        "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "MIN",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    // Left Chart Card
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 391 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 390 }, "position": "!000" },
        "type": "FRAME", "name": "CashflowChartCard",
        "visible": true, "opacity": 1.0,
        "size": { "x": 586.0, "y": 310.0 }, "transform": mat(0.0, 0.0),
        "cornerRadius": 18.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 392 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 391 }, "position": "!000" },
        "type": "TEXT", "name": "ChartTitle",
        "visible": true, "opacity": 1.0,
        "size": { "x": 360.0, "y": 24.0 }, "transform": mat(24.0, 22.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "Fluxo de Caixa · Entradas vs Saídas" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 15.0, "lineHeight": { "value": 22.0 }, "textAlignHorizontal": "LEFT"
    }));
    // 6 Gradient Bars
    let bar_heights = [90.0, 130.0, 110.0, 175.0, 152.0, 200.0];
    for (i, bh) in bar_heights.iter().enumerate() {
        nodes.push(json!({
            "guid": { "sessionID": 20, "localID": 400 + i as u64 },
            "parentIndex": { "guid": { "sessionID": 20, "localID": 391 }, "position": format!("!00{}", i + 1) },
            "type": "RECTANGLE", "name": format!("BarMonth_{}", i + 1),
            "visible": true, "opacity": 1.0,
            "size": { "x": 52.0, "y": bh }, "transform": mat(38.0 + i as f64 * 86.0, 274.0 - bh),
            "cornerRadius": 8.0,
            "fillPaints": [linear_grad(&[("#EC7000", 1.0, 0.0), ("#7C2D12", 0.7, 1.0)])]
        }));
    }
    // Vector Trend Wave overlay (vectorNetworkBlob #11)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 410 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 391 }, "position": "!010" },
        "type": "VECTOR", "name": "TrendCurveVector",
        "visible": true, "opacity": 1.0,
        "size": { "x": 240.0, "y": 80.0 }, "transform": mat(310.0, 60.0),
        "vectorData": {
            "vectorNetworkBlob": 11,
            "normalizedSize": { "x": 240.0, "y": 80.0 }
        },
        "fillPaints": [],
        "strokePaints": [solid("#4ADE80", 1.0, Some("color/status/success"))],
        "strokeWeight": 3.0,
        "strokeCap": "ROUND",
        "strokeJoin": "ROUND"
    }));

    // Right Panel: Rotated Virtual Credit Card (-3.5°!) w/ Linear Gradient + SCREEN Glow
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 420 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 390 }, "position": "!001" },
        "type": "FRAME", "name": "VirtualCardShowcase",
        "visible": true, "opacity": 1.0,
        "size": { "x": 370.0, "y": 310.0 }, "transform": mat(606.0, 0.0),
        "cornerRadius": 18.0,
        "fillPaints": [solid("#1F1B18", 1.0, Some("color/surface/card"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 421 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 420 }, "position": "!000" },
        "type": "FRAME", "name": "CartaoBlackVirtual",
        "visible": true, "opacity": 1.0,
        "size": { "x": 300.0, "y": 184.0 }, "transform": mat_rot(35.0, 62.0, -3.5),
        "cornerRadius": 18.0,
        "fillPaints": [linear_grad(&[("#292524", 1.0, 0.0), ("#0C0A09", 1.0, 0.65), ("#EC7000", 0.85, 1.0)])],
        "strokePaints": [solid("#FDBA74", 0.35, None)],
        "strokeWeight": 1.0,
        "effects": [drop_shadow(0.0, 18.0, 32.0, "#000000", 0.55), inner_shadow(0.0, 1.0, 0.0, "#FFFFFF", 0.18)]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 422 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 421 }, "position": "!000" },
        "type": "TEXT", "name": "CardBrand",
        "visible": true, "opacity": 1.0,
        "size": { "x": 200.0, "y": 20.0 }, "transform": mat(22.0, 22.0),
        "fillPaints": [solid("#FED7AA", 1.0, None)],
        "textData": { "characters": "LARANJA BLACK INFINITE" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 11.0, "lineHeight": { "value": 16.0 }, "textAlignHorizontal": "LEFT"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 423 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 421 }, "position": "!001" },
        "type": "TEXT", "name": "CardNumber",
        "visible": true, "opacity": 1.0,
        "size": { "x": 250.0, "y": 24.0 }, "transform": mat(22.0, 108.0),
        "fillPaints": [solid("#FFFFFF", 1.0, None)],
        "textData": { "characters": "••••  ••••  ••••  4829" },
        "fontName": { "family": "Inter", "style": "Semi Bold" },
        "fontSize": 16.0, "lineHeight": { "value": 24.0 }, "textAlignHorizontal": "LEFT"
    }));

    // =====================================================================
    // SCREEN 4 (Page 3): Freeform Playground (1080×720 — NO Auto Layout!)
    // =====================================================================
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 500 },
        "parentIndex": { "guid": { "sessionID": 0, "localID": 4 }, "position": "!000" },
        "type": "FRAME", "name": "Canvas Livre / Testes Visuais",
        "visible": true, "opacity": 1.0,
        "size": { "x": 1080.0, "y": 720.0 }, "transform": mat(0.0, 0.0),
        "cornerRadius": 20.0,
        "fillPaints": [solid("#141210", 1.0, Some("color/surface/canvas"))],
        "strokePaints": [solid("#3A312B", 1.0, Some("color/border/subtle"))],
        "strokeWeight": 1.0
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 501 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!000" },
        "type": "TEXT", "name": "PlaygroundTitle",
        "visible": true, "opacity": 1.0,
        "size": { "x": 620.0, "y": 30.0 }, "transform": mat(40.0, 32.0),
        "fillPaints": [solid("#FAF7F4", 1.0, Some("color/text/primary"))],
        "textData": { "characters": "Playground Livre · Arraste, Rotacione, Troque Skia/DOM e Exporte" },
        "fontName": { "family": "Inter", "style": "Bold" },
        "fontSize": 18.0, "lineHeight": { "value": 26.0 }, "textAlignHorizontal": "LEFT"
    }));
    // Overlapping Blend Mode circles (`SCREEN` / `MULTIPLY`)
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 502 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!001" },
        "type": "ELLIPSE", "name": "BlendCircle / Orange",
        "visible": true, "opacity": 0.9, "blendMode": "SCREEN",
        "size": { "x": 180.0, "y": 180.0 }, "transform": mat(60.0, 110.0),
        "cornerRadius": 999.0,
        "fillPaints": [radial_grad(&[("#EC7000", 1.0, 0.0), ("#7C2D12", 0.2, 1.0)])]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 503 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!002" },
        "type": "ELLIPSE", "name": "BlendCircle / Violet",
        "visible": true, "opacity": 0.85, "blendMode": "SCREEN",
        "size": { "x": 180.0, "y": 180.0 }, "transform": mat(160.0, 140.0),
        "cornerRadius": 999.0,
        "fillPaints": [radial_grad(&[("#8B5CF6", 1.0, 0.0), ("#312E81", 0.2, 1.0)])]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 504 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!003" },
        "type": "RECTANGLE", "name": "RotatedCard / 12deg",
        "visible": true, "opacity": 1.0,
        "size": { "x": 220.0, "y": 140.0 }, "transform": mat_rot(420.0, 130.0, 12.0),
        "cornerRadius": 20.0,
        "fillPaints": [linear_grad(&[("#EC7000", 1.0, 0.0), ("#F59E0B", 1.0, 1.0)])],
        "effects": [drop_shadow(0.0, 14.0, 24.0, "#000000", 0.45)]
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 505 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!004" },
        "type": "ELLIPSE", "name": "AngularColorWheel",
        "visible": true, "opacity": 1.0,
        "size": { "x": 160.0, "y": 160.0 }, "transform": mat(740.0, 120.0),
        "cornerRadius": 999.0,
        "fillPaints": [angular_grad(&[("#EC7000", 1.0, 0.0), ("#22C55E", 1.0, 0.33), ("#38BDF8", 1.0, 0.66), ("#EC7000", 1.0, 1.0)])]
    }));
    // Free draggable LaranjaButton instance right in the Playground!
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 506 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 500 }, "position": "!005" },
        "type": "INSTANCE", "name": "variant=Primary, size=md",
        "componentKey": "bl:btn:primary-md",
        "symbolData": { "symbolID": { "sessionID": 10, "localID": 201 }, "componentKey": "bl:btn:primary-md" },
        "visible": true, "opacity": 1.0,
        "size": { "x": 210.0, "y": 46.0 }, "transform": mat(420.0, 380.0),
        "cornerRadius": 12.0,
        "fillPaints": [solid("#EC7000", 1.0, Some("color/brand/primary"))],
        "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
        "stackHorizontalPadding": 18.0, "stackVerticalPadding": 10.0,
        "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER",
        "stackPrimarySizing": "FIXED", "stackCounterSizing": "FIXED"
    }));
    nodes.push(json!({
        "guid": { "sessionID": 20, "localID": 507 },
        "parentIndex": { "guid": { "sessionID": 20, "localID": 506 }, "position": "!000" },
        "type": "TEXT", "name": "Label",
        "visible": true, "opacity": 1.0,
        "size": { "x": 170.0, "y": 20.0 }, "transform": mat(20.0, 13.0),
        "fillPaints": [solid("#FFFFFF", 1.0, None)],
        "textData": { "characters": "Arraste-me livremente!" },
        "fontName": { "family": "Inter", "style": "SemiBold" },
        "fontSize": 14.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
    }));

    let avatar_asset_path = format!("images/{}", avatar_hex);
    package_fig_zip_rich(
        "LaranjaPayApp.fig",
        Value::Array(nodes),
        blobs,
        &[(avatar_asset_path.as_str(), avatar_png.as_slice())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::components::list_component_sets;
    use crate::figma::parser::{parse_fig_bytes, resolve_cross_file_references, DocumentRole};

    #[test]
    fn test_showcase_laranjapay_full_features_decode() {
        let (_, expected_avatar_hex, _) = generate_laranja_avatar_png();
        let ds_bytes = generate_showcase_ds_fig().unwrap();
        let app_bytes = generate_showcase_app_fig().unwrap();

        let ds_doc = parse_fig_bytes(
            &ds_bytes,
            None,
            "LaranjaPayDS.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let app_doc = parse_fig_bytes(
            &app_bytes,
            None,
            "LaranjaPayApp.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();

        assert_eq!(ds_doc.pages.len(), 2);
        assert_eq!(app_doc.pages.len(), 3);
        assert_eq!(ds_doc.variables.len(), 12);
        assert_eq!(ds_doc.variable_collections.len(), 1);
        assert_eq!(ds_doc.variable_collections[0].modes.len(), 3);
        assert!(app_doc.images.contains_key(&expected_avatar_hex));
        let avatar_node = &app_doc.pages[0].children[0].children[0].children[0].children[0];
        assert_eq!(
            avatar_node.fills[0].image_hash.as_deref(),
            Some(expected_avatar_hex.as_str())
        );

        let mut docs = vec![ds_doc, app_doc];
        resolve_cross_file_references(&mut docs);

        // Verify 2 Component Sets with 5 + 3 variants
        let sets = list_component_sets(&docs);
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].variants.len() + sets[1].variants.len(), 8);

        // Verify binary commandsBlob vector decoded inside Mobile Home Hero Card
        let home = &docs[1].pages[0].children[0];
        let hero = &home.children[1];
        let sparkle = hero.children.iter().find(|n| n.name == "Icon/Sparkle").unwrap();
        assert!(!sparkle.vector_paths.is_empty());
        assert!((sparkle.rotation - 15.0).abs() < 0.2);

        // Verify multi-style styledTextSegments decoded on GreetingText
        let greeting = &home.children[0].children[0].children[1];
        assert!(!greeting.text.as_ref().unwrap().styled_segments.is_empty());

        // Verify ABSOLUTE floating pill inside Auto Layout Mobile Home
        let floating = home
            .children
            .iter()
            .find(|n| n.name.contains("FloatingLivePill"))
            .unwrap();
        assert_eq!(floating.layout_positioning, "ABSOLUTE");
    }
}
