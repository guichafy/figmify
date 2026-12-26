//! Page 3 (`Components`) of `ShadcnUI.ds.fig` — 20 essential `COMPONENT_SET`s
//! with Auto Layout, semantic color/style token bindings, and native
//! `VARIANT` / `BOOLEAN` / `TEXT` / `INSTANCE_SWAP` properties.

use super::icons::SHADCN_ICON_SLUGS;
use super::variables::dark_color_hex;
use super::{make_frame, make_text, solid_paint, IdGen};
use crate::figma::parser::{AutoLayout, ComponentPropDef, FigNode, InstanceRef, RgbaColor};
use serde_json::Value;
use std::collections::HashMap;

fn preferred_icon_keys() -> Vec<String> {
    SHADCN_ICON_SLUGS
        .iter()
        .map(|s| format!("shadcn:icon/{s}"))
        .collect()
}

fn prop_bool(id: &str, name: &str, default_val: bool) -> ComponentPropDef {
    ComponentPropDef {
        id: id.into(),
        name: name.into(),
        prop_type: "BOOLEAN".into(),
        default_value: Value::Bool(default_val),
        preferred_values: vec![],
    }
}

fn prop_text(id: &str, name: &str, default_val: &str) -> ComponentPropDef {
    ComponentPropDef {
        id: id.into(),
        name: name.into(),
        prop_type: "TEXT".into(),
        default_value: Value::String(default_val.into()),
        preferred_values: vec![],
    }
}

fn prop_icon(id: &str, name: &str, default_slug: &str) -> ComponentPropDef {
    ComponentPropDef {
        id: id.into(),
        name: name.into(),
        prop_type: "INSTANCE_SWAP".into(),
        default_value: Value::String(format!("shadcn:icon/{default_slug}")),
        preferred_values: preferred_icon_keys(),
    }
}

#[allow(clippy::too_many_arguments)]
fn make_icon_slot(
    id_gen: &mut IdGen,
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    slug: &str,
    stroke_token: &str,
    visible: bool,
    visible_prop_id: Option<&str>,
    swap_prop_id: Option<&str>,
) -> FigNode {
    let icon_sym = icons
        .get(slug)
        .or_else(|| icons.get("sparkles"))
        .expect("icon catalog populated");
    let mut node = icon_sym.clone();
    node.id = id_gen.next();
    node.doc_id = doc_id.into();
    node.node_type = "INSTANCE".into();
    node.x = 0.0;
    node.y = 0.0;
    node.width = 16.0;
    node.height = 16.0;
    node.visible = visible;
    node.strokes = vec![solid_paint(dark_color_hex(stroke_token), Some(stroke_token))];
    node.stroke_weight = 1.75;
    node.instance_ref = Some(InstanceRef {
        symbol_id: Some(icon_sym.id.clone()),
        component_key: icon_sym.component_key.clone(),
        component_name: Some(icon_sym.name.clone()),
        set_name: None,
        resolution: "local".into(),
        source_doc_id: Some(doc_id.into()),
        overrides: HashMap::new(),
        component_prop_values: HashMap::new(),
    });
    if let Some(vp) = visible_prop_id {
        node.component_prop_refs.insert("visible".into(), vp.into());
    }
    if let Some(sp) = swap_prop_id {
        node.component_prop_refs
            .insert("mainComponent".into(), sp.into());
    }
    node
}

fn make_variant_symbol(
    id_gen: &mut IdGen,
    doc_id: &str,
    key: String,
    props: &[(&str, &str)],
    width: f64,
    height: f64,
    fill_token: Option<&str>,
    stroke_token: Option<&str>,
) -> FigNode {
    let name = props
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut node = make_frame(
        id_gen.next(),
        doc_id,
        &name,
        0.0,
        0.0,
        width,
        height,
        fill_token.map(dark_color_hex),
        fill_token,
    );
    node.node_type = "SYMBOL".into();
    node.component_key = Some(key);
    node.variant_properties = props
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    if let Some(st) = stroke_token {
        node.strokes = vec![solid_paint(dark_color_hex(st), Some(st))];
        node.stroke_weight = 1.0;
    }
    node
}

fn make_component_set(
    id_gen: &mut IdGen,
    doc_id: &str,
    name: &str,
    base_key: &str,
    x: f64,
    y: f64,
    prop_defs: Vec<ComponentPropDef>,
    variants: Vec<FigNode>,
) -> FigNode {
    let mut set = make_frame(id_gen.next(), doc_id, name, x, y, 720.0, 120.0, None, None);
    set.is_component_set = true;
    set.clips_content = false;
    set.component_key = Some(base_key.into());
    set.corner_radius = 12.0;
    set.fills = vec![crate::figma::parser::Paint {
        paint_type: "SOLID".into(),
        visible: true,
        opacity: 1.0,
        color: Some(RgbaColor {
            r: 0.59,
            g: 0.28,
            b: 1.0,
            a: 0.05,
        }),
        image_hash: None,
        bound_variable: None,
        gradient_stops: vec![],
        gradient_transform: None,
        image_scale_mode: None,
    }];
    set.strokes = vec![crate::figma::parser::Paint {
        paint_type: "SOLID".into(),
        visible: true,
        opacity: 0.4,
        color: Some(RgbaColor {
            r: 0.59,
            g: 0.28,
            b: 1.0,
            a: 1.0,
        }),
        image_hash: None,
        bound_variable: None,
        gradient_stops: vec![],
        gradient_transform: None,
        image_scale_mode: None,
    }];
    set.stroke_weight = 1.0;
    set.auto_layout = Some(AutoLayout {
        mode: "HORIZONTAL".into(),
        spacing: 16.0,
        padding_top: 20.0,
        padding_right: 20.0,
        padding_bottom: 20.0,
        padding_left: 20.0,
        primary_align: "MIN".into(),
        counter_align: "CENTER".into(),
        primary_sizing: "AUTO".into(),
        counter_sizing: "AUTO".into(),
        wrap: true,
    });
    set.component_prop_defs = prop_defs;
    set.children = variants;
    set
}

fn bound_text(
    id_gen: &mut IdGen,
    doc_id: &str,
    name: &str,
    chars: &str,
    size: f64,
    weight: u32,
    color_token: &str,
    width: f64,
    height: f64,
    text_prop_id: Option<&str>,
) -> FigNode {
    let mut t = make_text(
        id_gen.next(),
        doc_id,
        name,
        chars,
        size,
        weight,
        dark_color_hex(color_token),
        Some(color_token),
        width,
        height,
    );
    t.bound_variables.insert("fontFamily".into(), "font/sans".into());
    if let Some(pid) = text_prop_id {
        t.component_prop_refs.insert("characters".into(), pid.into());
    }
    t
}

pub(crate) fn build_components_page(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
) -> FigNode {
    let mut sets = Vec::with_capacity(20);
    let mut y = 40.0;
    let mut place = |set: FigNode, row_h: f64| {
        let mut s = set;
        s.y = y;
        sets.push(s);
        y += row_h + 40.0;
    };

    // 1. Button (6 variants x 4 sizes = 24 variants)
    place(build_button_set(doc_id, icons, id_gen, 40.0, 0.0), 240.0);
    // 2. Badge (4 variants)
    place(build_badge_set(doc_id, id_gen, 40.0, 0.0), 90.0);
    // 3. Avatar (3 sizes)
    place(build_avatar_set(doc_id, id_gen, 40.0, 0.0), 100.0);
    // 4. Input (4 states)
    place(build_input_set(doc_id, icons, id_gen, 40.0, 0.0), 100.0);
    // 5. Textarea (3 states)
    place(build_textarea_set(doc_id, id_gen, 40.0, 0.0), 140.0);
    // 6. Label (2 variants)
    place(build_label_set(doc_id, id_gen, 40.0, 0.0), 80.0);
    // 7. Checkbox (4 variants)
    place(build_checkbox_set(doc_id, icons, id_gen, 40.0, 0.0), 84.0);
    // 8. Switch (4 variants)
    place(build_switch_set(doc_id, id_gen, 40.0, 0.0), 84.0);
    // 9. Select (2 states)
    place(build_select_set(doc_id, icons, id_gen, 40.0, 0.0), 100.0);
    // 10. Card (2 variants)
    place(build_card_set(doc_id, id_gen, 40.0, 0.0), 240.0);
    // 11. Tabs (2 variants)
    place(build_tabs_set(doc_id, id_gen, 40.0, 0.0), 110.0);
    // 12. Separator (2 orientations)
    place(build_separator_set(doc_id, id_gen, 40.0, 0.0), 90.0);
    // 13. SidebarNavItem (2 variants)
    place(build_sidebar_nav_item_set(doc_id, icons, id_gen, 40.0, 0.0), 90.0);
    // 14. Table (2 densities)
    place(build_table_set(doc_id, id_gen, 40.0, 0.0), 190.0);
    // 15. Skeleton (3 variants)
    place(build_skeleton_set(doc_id, id_gen, 40.0, 0.0), 140.0);
    // 16. Alert (2 variants)
    place(build_alert_set(doc_id, icons, id_gen, 40.0, 0.0), 130.0);
    // 17. Progress (4 values)
    place(build_progress_set(doc_id, id_gen, 40.0, 0.0), 84.0);
    // 18. Dialog (3 sizes)
    place(build_dialog_set(doc_id, id_gen, 40.0, 0.0), 240.0);
    // 19. DropdownMenu (2 variants)
    place(build_dropdown_menu_set(doc_id, icons, id_gen, 40.0, 0.0), 190.0);
    // 20. Tooltip (2 sides)
    place(build_tooltip_set(doc_id, id_gen, 40.0, 0.0), 90.0);

    FigNode::new(crate::figma::parser::Layer {
        id: "0:3".into(),
        doc_id: doc_id.into(),
        name: "Components".into(),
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
        children: sets,
    })
}

fn build_button_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let variants_spec = [
        ("default", Some("color/primary"), None, "color/primary-foreground"),
        ("secondary", Some("color/secondary"), None, "color/secondary-foreground"),
        ("outline", Some("color/background"), Some("color/border"), "color/foreground"),
        ("ghost", None, None, "color/foreground"),
        ("destructive", Some("color/destructive"), None, "color/destructive-foreground"),
        ("link", None, None, "color/primary"),
    ];
    let sizes_spec = [
        ("sm", 92.0, 32.0, "size/control-sm", 12.0, 6.0, 13.0),
        ("default", 112.0, 36.0, "size/control-md", 16.0, 8.0, 14.0),
        ("lg", 132.0, 40.0, "size/control-lg", 24.0, 10.0, 15.0),
        ("icon", 36.0, 36.0, "size/control-md", 0.0, 0.0, 14.0),
    ];

    let mut variants = Vec::with_capacity(24);
    for (vname, fill_tok, stroke_tok, fg_tok) in variants_spec {
        for (sname, w, h, h_tok, px, py, font_size) in sizes_spec {
            let mut sym = make_variant_symbol(
                id_gen,
                doc_id,
                format!("shadcn:button/{vname}/{sname}"),
                &[("variant", vname), ("size", sname)],
                w,
                h,
                fill_tok,
                stroke_tok,
            );
            sym.corner_radius = 8.0;
            sym.bound_variables
                .insert("cornerRadius".into(), "radius/control".into());
            sym.bound_variables.insert("height".into(), h_tok.into());
            if sname != "icon" {
                sym.bound_variables
                    .insert("paddingLeft".into(), "spacing/control-x".into());
                sym.bound_variables
                    .insert("paddingRight".into(), "spacing/control-x".into());
                sym.bound_variables
                    .insert("paddingTop".into(), "spacing/control-y".into());
                sym.bound_variables
                    .insert("paddingBottom".into(), "spacing/control-y".into());
                sym.bound_variables
                    .insert("itemSpacing".into(), "spacing/gap".into());
            }
            sym.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 8.0,
                padding_top: py,
                padding_right: px,
                padding_bottom: py,
                padding_left: px,
                primary_align: "CENTER".into(),
                counter_align: "CENTER".into(),
                primary_sizing: if sname == "icon" { "FIXED" } else { "AUTO" }.into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });

            let left_icon = make_icon_slot(
                id_gen,
                doc_id,
                icons,
                "plus",
                fg_tok,
                sname == "icon",
                if sname == "icon" { None } else { Some("p:btn:showLeftIcon") },
                Some("p:btn:leftIcon"),
            );
            sym.children.push(left_icon);

            if sname != "icon" {
                let mut label = bound_text(
                    id_gen,
                    doc_id,
                    "Label",
                    "Button",
                    font_size,
                    500,
                    fg_tok,
                    60.0,
                    20.0,
                    Some("p:btn:label"),
                );
                if let Some(ref mut ts) = label.text {
                    ts.text_align = "CENTER".into();
                }
                sym.children.push(label);

                let right_icon = make_icon_slot(
                    id_gen,
                    doc_id,
                    icons,
                    "arrow-right",
                    fg_tok,
                    false,
                    Some("p:btn:showRightIcon"),
                    Some("p:btn:rightIcon"),
                );
                sym.children.push(right_icon);
            }

            // Disabled overlay ring/dim layer controlled by `disabled` BOOLEAN prop
            let mut disabled_layer = make_frame(
                id_gen.next(),
                doc_id,
                "DisabledState",
                0.0,
                0.0,
                w,
                h,
                Some("#09090B"),
                Some("color/background"),
            );
            disabled_layer.visible = false;
            disabled_layer.opacity = 0.5;
            disabled_layer.layout_positioning = "ABSOLUTE".into();
            disabled_layer
                .component_prop_refs
                .insert("visible".into(), "p:btn:disabled".into());
            sym.children.push(disabled_layer);

            variants.push(sym);
        }
    }

    make_component_set(
        id_gen,
        doc_id,
        "Button",
        "shadcn:button",
        x,
        y,
        vec![
            prop_text("p:btn:label", "label", "Button"),
            prop_bool("p:btn:showLeftIcon", "showLeftIcon", false),
            prop_icon("p:btn:leftIcon", "leftIcon", "plus"),
            prop_bool("p:btn:showRightIcon", "showRightIcon", false),
            prop_icon("p:btn:rightIcon", "rightIcon", "arrow-right"),
            prop_bool("p:btn:disabled", "disabled", false),
        ],
        variants,
    )
}

fn build_badge_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let specs = [
        ("default", Some("color/primary"), None, "color/primary-foreground"),
        ("secondary", Some("color/secondary"), None, "color/secondary-foreground"),
        ("destructive", Some("color/destructive"), None, "color/destructive-foreground"),
        ("outline", None, Some("color/border"), "color/foreground"),
    ];
    let mut variants = Vec::new();
    for (v, fill, stroke, fg) in specs {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:badge/{v}"),
            &[("variant", v)],
            76.0,
            24.0,
            fill,
            stroke,
        );
        sym.corner_radius = 999.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/badge".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 4.0,
            padding_top: 2.0,
            padding_right: 10.0,
            padding_bottom: 2.0,
            padding_left: 10.0,
            primary_align: "CENTER".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Label",
            "Badge",
            12.0,
            600,
            fg,
            48.0,
            16.0,
            Some("p:badge:label"),
        ));
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Badge",
        "shadcn:badge",
        x,
        y,
        vec![prop_text("p:badge:label", "label", "Badge")],
        variants,
    )
}

fn build_avatar_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (sname, dim, fs) in [("sm", 32.0, 12.0), ("default", 40.0, 14.0), ("lg", 48.0, 16.0)] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:avatar/{sname}"),
            &[("size", sname)],
            dim,
            dim,
            Some("color/muted"),
            Some("color/border"),
        );
        sym.corner_radius = 999.0;
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 0.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            primary_align: "CENTER".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let mut fallback = bound_text(
            id_gen,
            doc_id,
            "Fallback",
            "CN",
            fs,
            500,
            "color/muted-foreground",
            dim,
            20.0,
            Some("p:avatar:fallback"),
        );
        if let Some(ref mut ts) = fallback.text {
            ts.text_align = "CENTER".into();
        }
        sym.children.push(fallback);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Avatar",
        "shadcn:avatar",
        x,
        y,
        vec![prop_text("p:avatar:fallback", "fallback", "CN")],
        variants,
    )
}

fn build_input_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let states = [
        ("default", "color/input", 1.0, 1.0),
        ("focus", "color/ring", 2.0, 1.0),
        ("error", "color/destructive", 1.5, 1.0),
        ("disabled", "color/border", 1.0, 0.5),
    ];
    let mut variants = Vec::new();
    for (st, border_tok, sw, opacity) in states {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:input/{st}"),
            &[("state", st)],
            280.0,
            36.0,
            Some("color/background"),
            Some(border_tok),
        );
        sym.stroke_weight = sw;
        sym.opacity = opacity;
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.bound_variables
            .insert("height".into(), "size/control-md".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 8.0,
            padding_top: 8.0,
            padding_right: 12.0,
            padding_bottom: 8.0,
            padding_left: 12.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(make_icon_slot(
            id_gen,
            doc_id,
            icons,
            "search",
            "color/muted-foreground",
            false,
            Some("p:input:showIcon"),
            Some("p:input:icon"),
        ));
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "placeholder",
            "Digite aqui...",
            14.0,
            400,
            "color/muted-foreground",
            220.0,
            20.0,
            Some("p:input:placeholder"),
        ));
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Input",
        "shadcn:input",
        x,
        y,
        vec![
            prop_text("p:input:placeholder", "placeholder", "Digite aqui..."),
            prop_bool("p:input:showIcon", "showIcon", false),
            prop_icon("p:input:icon", "icon", "search"),
        ],
        variants,
    )
}

fn build_textarea_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let states = [
        ("default", "color/input", 1.0),
        ("error", "color/destructive", 1.0),
        ("disabled", "color/border", 0.5),
    ];
    let mut variants = Vec::new();
    for (st, border_tok, opacity) in states {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:textarea/{st}"),
            &[("state", st)],
            280.0,
            88.0,
            Some("color/background"),
            Some(border_tok),
        );
        sym.opacity = opacity;
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 4.0,
            padding_top: 10.0,
            padding_right: 12.0,
            padding_bottom: 10.0,
            padding_left: 12.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "placeholder",
            "Escreva sua mensagem...",
            14.0,
            400,
            "color/muted-foreground",
            256.0,
            20.0,
            Some("p:textarea:placeholder"),
        ));
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Textarea",
        "shadcn:textarea",
        x,
        y,
        vec![prop_text(
            "p:textarea:placeholder",
            "placeholder",
            "Escreva sua mensagem...",
        )],
        variants,
    )
}

fn build_label_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for req in ["false", "true"] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:label/{req}"),
            &[("required", req)],
            120.0,
            20.0,
            None,
            None,
        );
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 4.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Text",
            "Rótulo",
            14.0,
            500,
            "color/foreground",
            96.0,
            20.0,
            Some("p:label:text"),
        ));
        if req == "true" {
            sym.children.push(bound_text(
                id_gen,
                doc_id,
                "Required",
                "*",
                14.0,
                600,
                "color/destructive",
                10.0,
                20.0,
                None,
            ));
        }
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Label",
        "shadcn:label",
        x,
        y,
        vec![prop_text("p:label:text", "text", "Rótulo")],
        variants,
    )
}

fn build_checkbox_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let mut variants = Vec::new();
    for checked in ["false", "true"] {
        for disabled in ["false", "true"] {
            let mut sym = make_variant_symbol(
                id_gen,
                doc_id,
                format!("shadcn:checkbox/{checked}/{disabled}"),
                &[("checked", checked), ("disabled", disabled)],
                160.0,
                20.0,
                None,
                None,
            );
            sym.opacity = if disabled == "true" { 0.5 } else { 1.0 };
            sym.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 8.0,
                padding_top: 0.0,
                padding_right: 0.0,
                padding_bottom: 0.0,
                padding_left: 0.0,
                primary_align: "MIN".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "AUTO".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let mut box_node = make_frame(
                id_gen.next(),
                doc_id,
                "Box",
                0.0,
                0.0,
                16.0,
                16.0,
                Some(dark_color_hex(if checked == "true" {
                    "color/primary"
                } else {
                    "color/background"
                })),
                Some(if checked == "true" {
                    "color/primary"
                } else {
                    "color/background"
                }),
            );
            box_node.corner_radius = 4.0;
            box_node.strokes = vec![solid_paint(
                dark_color_hex(if checked == "true" {
                    "color/primary"
                } else {
                    "color/input"
                }),
                Some(if checked == "true" {
                    "color/primary"
                } else {
                    "color/input"
                }),
            )];
            box_node.stroke_weight = 1.0;
            if checked == "true" {
                box_node.children.push(make_icon_slot(
                    id_gen,
                    doc_id,
                    icons,
                    "check",
                    "color/primary-foreground",
                    true,
                    None,
                    None,
                ));
            }
            sym.children.push(box_node);
            sym.children.push(bound_text(
                id_gen,
                doc_id,
                "Label",
                "Aceitar termos",
                14.0,
                400,
                "color/foreground",
                130.0,
                20.0,
                Some("p:checkbox:label"),
            ));
            variants.push(sym);
        }
    }
    make_component_set(
        id_gen,
        doc_id,
        "Checkbox",
        "shadcn:checkbox",
        x,
        y,
        vec![prop_text("p:checkbox:label", "label", "Aceitar termos")],
        variants,
    )
}

fn build_switch_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for checked in ["false", "true"] {
        for disabled in ["false", "true"] {
            let mut sym = make_variant_symbol(
                id_gen,
                doc_id,
                format!("shadcn:switch/{checked}/{disabled}"),
                &[("checked", checked), ("disabled", disabled)],
                164.0,
                22.0,
                None,
                None,
            );
            sym.opacity = if disabled == "true" { 0.5 } else { 1.0 };
            sym.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 8.0,
                padding_top: 0.0,
                padding_right: 0.0,
                padding_bottom: 0.0,
                padding_left: 0.0,
                primary_align: "MIN".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "AUTO".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let track_tok = if checked == "true" {
                "color/primary"
            } else {
                "color/input"
            };
            let mut track = make_frame(
                id_gen.next(),
                doc_id,
                "Track",
                0.0,
                0.0,
                36.0,
                20.0,
                Some(dark_color_hex(track_tok)),
                Some(track_tok),
            );
            track.corner_radius = 999.0;
            let mut thumb = make_frame(
                id_gen.next(),
                doc_id,
                "Thumb",
                if checked == "true" { 18.0 } else { 2.0 },
                2.0,
                16.0,
                16.0,
                Some(dark_color_hex("color/background")),
                Some("color/background"),
            );
            thumb.corner_radius = 999.0;
            track.children.push(thumb);
            sym.children.push(track);
            sym.children.push(bound_text(
                id_gen,
                doc_id,
                "Label",
                "Notificações",
                14.0,
                400,
                "color/foreground",
                116.0,
                20.0,
                Some("p:switch:label"),
            ));
            variants.push(sym);
        }
    }
    make_component_set(
        id_gen,
        doc_id,
        "Switch",
        "shadcn:switch",
        x,
        y,
        vec![prop_text("p:switch:label", "label", "Notificações")],
        variants,
    )
}

fn build_select_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let mut variants = Vec::new();
    for (st, opacity) in [("default", 1.0), ("disabled", 0.5)] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:select/{st}"),
            &[("state", st)],
            240.0,
            36.0,
            Some("color/background"),
            Some("color/input"),
        );
        sym.opacity = opacity;
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.bound_variables
            .insert("height".into(), "size/control-md".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 8.0,
            padding_top: 8.0,
            padding_right: 12.0,
            padding_bottom: 8.0,
            padding_left: 12.0,
            primary_align: "SPACE_BETWEEN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "placeholder",
            "Selecione uma opção",
            14.0,
            400,
            "color/muted-foreground",
            188.0,
            20.0,
            Some("p:select:placeholder"),
        ));
        sym.children.push(make_icon_slot(
            id_gen,
            doc_id,
            icons,
            "chevron-down",
            "color/muted-foreground",
            true,
            None,
            None,
        ));
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Select",
        "shadcn:select",
        x,
        y,
        vec![prop_text(
            "p:select:placeholder",
            "placeholder",
            "Selecione uma opção",
        )],
        variants,
    )
}

fn build_card_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for v in ["default", "metric"] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:card/{v}"),
            &[("variant", v)],
            320.0,
            if v == "metric" { 132.0 } else { 188.0 },
            Some("color/card"),
            Some("color/border"),
        );
        sym.corner_radius = 12.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/card".into());
        sym.bound_variables
            .insert("paddingTop".into(), "spacing/card".into());
        sym.bound_variables
            .insert("paddingRight".into(), "spacing/card".into());
        sym.bound_variables
            .insert("paddingBottom".into(), "spacing/card".into());
        sym.bound_variables
            .insert("paddingLeft".into(), "spacing/card".into());
        sym.bound_variables
            .insert("itemSpacing".into(), "spacing/gap".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 12.0,
            padding_top: 24.0,
            padding_right: 24.0,
            padding_bottom: 24.0,
            padding_left: 24.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Title",
            if v == "metric" { "Receita mensal" } else { "Título do cartão" },
            if v == "metric" { 13.0 } else { 18.0 },
            600,
            if v == "metric" {
                "color/muted-foreground"
            } else {
                "color/card-foreground"
            },
            272.0,
            22.0,
            Some("p:card:title"),
        ));
        if v == "metric" {
            sym.children.push(bound_text(
                id_gen,
                doc_id,
                "Value",
                "R$ 24.890,50",
                28.0,
                700,
                "color/card-foreground",
                272.0,
                34.0,
                Some("p:card:value"),
            ));
        }
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Description",
            if v == "metric" {
                "+18,2% em relação ao mês anterior"
            } else {
                "Descrição contextual do conteúdo."
            },
            13.0,
            400,
            "color/muted-foreground",
            272.0,
            20.0,
            Some("p:card:description"),
        ));
        let mut footer = make_frame(
            id_gen.next(),
            doc_id,
            "CardFooter",
            0.0,
            0.0,
            272.0,
            28.0,
            None,
            None,
        );
        footer.visible = v == "default";
        footer
            .component_prop_refs
            .insert("visible".into(), "p:card:showFooter".into());
        footer.children.push(bound_text(
            id_gen,
            doc_id,
            "FooterText",
            "Atualizado agora",
            12.0,
            500,
            "color/muted-foreground",
            272.0,
            18.0,
            None,
        ));
        sym.children.push(footer);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Card",
        "shadcn:card",
        x,
        y,
        vec![
            prop_text("p:card:title", "title", "Título do cartão"),
            prop_text(
                "p:card:description",
                "description",
                "Descrição contextual do conteúdo.",
            ),
            prop_text("p:card:value", "value", "R$ 24.890,50"),
            prop_bool("p:card:showFooter", "showFooter", true),
        ],
        variants,
    )
}

fn build_tabs_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for active in ["first", "second"] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:tabs/{active}"),
            &[("activeTab", active)],
            320.0,
            40.0,
            Some("color/muted"),
            None,
        );
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 4.0,
            padding_top: 4.0,
            padding_right: 4.0,
            padding_bottom: 4.0,
            padding_left: 4.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let tab_specs = [
            ("Tab 1", "Visão geral", "p:tabs:tab1", active == "first"),
            ("Tab 2", "Análises", "p:tabs:tab2", active == "second"),
            ("Tab 3", "Relatórios", "p:tabs:tab3", false),
        ];
        for (name, label, pid, is_active) in tab_specs {
            let mut item = make_frame(
                id_gen.next(),
                doc_id,
                name,
                0.0,
                0.0,
                96.0,
                32.0,
                if is_active {
                    Some(dark_color_hex("color/background"))
                } else {
                    None
                },
                if is_active {
                    Some("color/background")
                } else {
                    None
                },
            );
            item.corner_radius = 6.0;
            item.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 0.0,
                padding_top: 6.0,
                padding_right: 12.0,
                padding_bottom: 6.0,
                padding_left: 12.0,
                primary_align: "CENTER".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "AUTO".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            item.children.push(bound_text(
                id_gen,
                doc_id,
                name,
                label,
                13.0,
                500,
                if is_active {
                    "color/foreground"
                } else {
                    "color/muted-foreground"
                },
                72.0,
                18.0,
                Some(pid),
            ));
            sym.children.push(item);
        }
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Tabs",
        "shadcn:tabs",
        x,
        y,
        vec![
            prop_text("p:tabs:tab1", "tab1", "Visão geral"),
            prop_text("p:tabs:tab2", "tab2", "Análises"),
            prop_text("p:tabs:tab3", "tab3", "Relatórios"),
        ],
        variants,
    )
}

fn build_separator_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (orient, w, h) in [("horizontal", 240.0, 1.0), ("vertical", 1.0, 48.0)] {
        let sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:separator/{orient}"),
            &[("orientation", orient)],
            w,
            h,
            Some("color/border"),
            None,
        );
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Separator",
        "shadcn:separator",
        x,
        y,
        vec![],
        variants,
    )
}

fn build_sidebar_nav_item_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let mut variants = Vec::new();
    for active in ["false", "true"] {
        let is_active = active == "true";
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:sidebar-nav-item/{active}"),
            &[("active", active)],
            220.0,
            36.0,
            if is_active {
                Some("color/sidebar-accent")
            } else {
                None
            },
            None,
        );
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 10.0,
            padding_top: 8.0,
            padding_right: 12.0,
            padding_bottom: 8.0,
            padding_left: 12.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let fg = if is_active {
            "color/sidebar-accent-foreground"
        } else {
            "color/sidebar-foreground"
        };
        sym.children.push(make_icon_slot(
            id_gen,
            doc_id,
            icons,
            "layout-dashboard",
            fg,
            true,
            Some("p:snav:showIcon"),
            Some("p:snav:icon"),
        ));
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Label",
            "Dashboard",
            14.0,
            if is_active { 600 } else { 500 },
            fg,
            132.0,
            20.0,
            Some("p:snav:label"),
        ));
        let mut badge = make_frame(
            id_gen.next(),
            doc_id,
            "Badge",
            0.0,
            0.0,
            28.0,
            20.0,
            Some(dark_color_hex("color/sidebar-primary")),
            Some("color/sidebar-primary"),
        );
        badge.visible = false;
        badge.corner_radius = 999.0;
        badge
            .component_prop_refs
            .insert("visible".into(), "p:snav:showBadge".into());
        badge.children.push(bound_text(
            id_gen,
            doc_id,
            "BadgeText",
            "3",
            11.0,
            600,
            "color/sidebar-primary-foreground",
            28.0,
            16.0,
            Some("p:snav:badge"),
        ));
        sym.children.push(badge);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "SidebarNavItem",
        "shadcn:sidebar-nav-item",
        x,
        y,
        vec![
            prop_text("p:snav:label", "label", "Dashboard"),
            prop_bool("p:snav:showIcon", "showIcon", true),
            prop_icon("p:snav:icon", "icon", "layout-dashboard"),
            prop_bool("p:snav:showBadge", "showBadge", false),
            prop_text("p:snav:badge", "badge", "3"),
        ],
        variants,
    )
}

fn build_table_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (density, row_h) in [("default", 40.0), ("compact", 32.0)] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:table/{density}"),
            &[("density", density)],
            460.0,
            row_h * 3.0 + 4.0,
            Some("color/card"),
            Some("color/border"),
        );
        sym.corner_radius = 10.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/card".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 0.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let mut header = make_frame(
            id_gen.next(),
            doc_id,
            "HeaderRow",
            0.0,
            0.0,
            460.0,
            row_h,
            Some(dark_color_hex("color/muted")),
            Some("color/muted"),
        );
        header.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 12.0,
            padding_top: 8.0,
            padding_right: 16.0,
            padding_bottom: 8.0,
            padding_left: 16.0,
            primary_align: "SPACE_BETWEEN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        for (hname, htext, pid) in [
            ("Header1", "Fatura", "p:table:header1"),
            ("Header2", "Status", "p:table:header2"),
            ("Header3", "Valor", "p:table:header3"),
        ] {
            header.children.push(bound_text(
                id_gen,
                doc_id,
                hname,
                htext,
                12.0,
                600,
                "color/muted-foreground",
                120.0,
                18.0,
                Some(pid),
            ));
        }
        sym.children.push(header);
        for (idx, (c1, c2, c3)) in [
            ("INV-001", "Pago", "R$ 1.250,00"),
            ("INV-002", "Pendente", "R$ 890,00"),
        ]
        .iter()
        .enumerate()
        {
            let mut row = make_frame(
                id_gen.next(),
                doc_id,
                &format!("Row{}", idx + 1),
                0.0,
                0.0,
                460.0,
                row_h,
                None,
                None,
            );
            row.strokes = vec![solid_paint(dark_color_hex("color/border"), Some("color/border"))];
            row.stroke_weight = 1.0;
            row.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 12.0,
                padding_top: 8.0,
                padding_right: 16.0,
                padding_bottom: 8.0,
                padding_left: 16.0,
                primary_align: "SPACE_BETWEEN".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            for val in [c1, c2, c3] {
                row.children.push(bound_text(
                    id_gen,
                    doc_id,
                    "Cell",
                    val,
                    13.0,
                    400,
                    "color/card-foreground",
                    120.0,
                    18.0,
                    None,
                ));
            }
            sym.children.push(row);
        }
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Table",
        "shadcn:table",
        x,
        y,
        vec![
            prop_text("p:table:header1", "header1", "Fatura"),
            prop_text("p:table:header2", "header2", "Status"),
            prop_text("p:table:header3", "header3", "Valor"),
        ],
        variants,
    )
}

fn build_skeleton_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (v, w, h, r) in [
        ("line", 200.0, 16.0, 6.0),
        ("card", 220.0, 96.0, 12.0),
        ("avatar", 40.0, 40.0, 999.0),
    ] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:skeleton/{v}"),
            &[("variant", v)],
            w,
            h,
            Some("color/muted"),
            None,
        );
        sym.corner_radius = r;
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Skeleton",
        "shadcn:skeleton",
        x,
        y,
        vec![],
        variants,
    )
}

fn build_alert_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let mut variants = Vec::new();
    for (v, border_tok, fg_tok, icon_slug) in [
        ("default", "color/border", "color/foreground", "info"),
        ("destructive", "color/destructive", "color/destructive", "alert-circle"),
    ] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:alert/{v}"),
            &[("variant", v)],
            360.0,
            76.0,
            Some("color/card"),
            Some(border_tok),
        );
        sym.corner_radius = 10.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/card".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 12.0,
            padding_top: 14.0,
            padding_right: 16.0,
            padding_bottom: 14.0,
            padding_left: 16.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "AUTO".into(),
            wrap: false,
        });
        sym.children.push(make_icon_slot(
            id_gen,
            doc_id,
            icons,
            icon_slug,
            fg_tok,
            true,
            Some("p:alert:showIcon"),
            Some("p:alert:icon"),
        ));
        let mut body = make_frame(
            id_gen.next(),
            doc_id,
            "Content",
            0.0,
            0.0,
            300.0,
            44.0,
            None,
            None,
        );
        body.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 4.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        body.children.push(bound_text(
            id_gen,
            doc_id,
            "Title",
            "Aviso importante",
            14.0,
            600,
            fg_tok,
            300.0,
            20.0,
            Some("p:alert:title"),
        ));
        body.children.push(bound_text(
            id_gen,
            doc_id,
            "Description",
            "Revise os detalhes antes de continuar.",
            13.0,
            400,
            "color/muted-foreground",
            300.0,
            18.0,
            Some("p:alert:description"),
        ));
        sym.children.push(body);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Alert",
        "shadcn:alert",
        x,
        y,
        vec![
            prop_bool("p:alert:showIcon", "showIcon", true),
            prop_icon("p:alert:icon", "icon", "info"),
            prop_text("p:alert:title", "title", "Aviso importante"),
            prop_text(
                "p:alert:description",
                "description",
                "Revise os detalhes antes de continuar.",
            ),
        ],
        variants,
    )
}

fn build_progress_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (val_str, pct) in [("25", 0.25), ("50", 0.50), ("75", 0.75), ("100", 1.0)] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:progress/{val_str}"),
            &[("value", val_str)],
            200.0,
            8.0,
            Some("color/secondary"),
            None,
        );
        sym.corner_radius = 999.0;
        let mut bar = make_frame(
            id_gen.next(),
            doc_id,
            "Indicator",
            0.0,
            0.0,
            200.0 * pct,
            8.0,
            Some(dark_color_hex("color/primary")),
            Some("color/primary"),
        );
        bar.corner_radius = 999.0;
        sym.children.push(bar);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Progress",
        "shadcn:progress",
        x,
        y,
        vec![],
        variants,
    )
}

fn build_dialog_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for (sz, w) in [("sm", 340.0), ("default", 420.0), ("lg", 520.0)] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:dialog/{sz}"),
            &[("size", sz)],
            w,
            188.0,
            Some("color/popover"),
            Some("color/border"),
        );
        sym.corner_radius = 12.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/card".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 16.0,
            padding_top: 24.0,
            padding_right: 24.0,
            padding_bottom: 24.0,
            padding_left: 24.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Title",
            "Confirmar ação",
            18.0,
            600,
            "color/popover-foreground",
            w - 48.0,
            24.0,
            Some("p:dialog:title"),
        ));
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Description",
            "Esta ação atualizará os dados do projeto.",
            14.0,
            400,
            "color/muted-foreground",
            w - 48.0,
            20.0,
            Some("p:dialog:description"),
        ));
        let mut footer = make_frame(
            id_gen.next(),
            doc_id,
            "Footer",
            0.0,
            0.0,
            w - 48.0,
            36.0,
            None,
            None,
        );
        footer.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 8.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
            primary_align: "MAX".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let mut cancel_btn = make_frame(
            id_gen.next(),
            doc_id,
            "CancelButton",
            0.0,
            0.0,
            92.0,
            36.0,
            Some(dark_color_hex("color/background")),
            Some("color/background"),
        );
        cancel_btn.strokes = vec![solid_paint(dark_color_hex("color/border"), Some("color/border"))];
        cancel_btn.stroke_weight = 1.0;
        cancel_btn.corner_radius = 8.0;
        cancel_btn.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 0.0,
            padding_top: 8.0,
            padding_right: 14.0,
            padding_bottom: 8.0,
            padding_left: 14.0,
            primary_align: "CENTER".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        cancel_btn.children.push(bound_text(
            id_gen,
            doc_id,
            "CancelLabel",
            "Cancelar",
            14.0,
            500,
            "color/foreground",
            64.0,
            20.0,
            Some("p:dialog:cancelLabel"),
        ));
        let mut confirm_btn = make_frame(
            id_gen.next(),
            doc_id,
            "ConfirmButton",
            0.0,
            0.0,
            98.0,
            36.0,
            Some(dark_color_hex("color/primary")),
            Some("color/primary"),
        );
        confirm_btn.corner_radius = 8.0;
        confirm_btn.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 0.0,
            padding_top: 8.0,
            padding_right: 14.0,
            padding_bottom: 8.0,
            padding_left: 14.0,
            primary_align: "CENTER".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        confirm_btn.children.push(bound_text(
            id_gen,
            doc_id,
            "ConfirmLabel",
            "Confirmar",
            14.0,
            500,
            "color/primary-foreground",
            70.0,
            20.0,
            Some("p:dialog:confirmLabel"),
        ));
        footer.children.push(cancel_btn);
        footer.children.push(confirm_btn);
        sym.children.push(footer);
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Dialog",
        "shadcn:dialog",
        x,
        y,
        vec![
            prop_text("p:dialog:title", "title", "Confirmar ação"),
            prop_text(
                "p:dialog:description",
                "description",
                "Esta ação atualizará os dados do projeto.",
            ),
            prop_text("p:dialog:confirmLabel", "confirmLabel", "Confirmar"),
            prop_text("p:dialog:cancelLabel", "cancelLabel", "Cancelar"),
        ],
        variants,
    )
}

fn build_dropdown_menu_set(
    doc_id: &str,
    icons: &HashMap<String, FigNode>,
    id_gen: &mut IdGen,
    x: f64,
    y: f64,
) -> FigNode {
    let mut variants = Vec::new();
    for v in ["default", "withIcons"] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:dropdown-menu/{v}"),
            &[("variant", v)],
            200.0,
            124.0,
            Some("color/popover"),
            Some("color/border"),
        );
        sym.corner_radius = 8.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 2.0,
            padding_top: 6.0,
            padding_right: 6.0,
            padding_bottom: 6.0,
            padding_left: 6.0,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let items = [
            ("Item1", "Perfil", "user", "p:dd:item1"),
            ("Item2", "Configurações", "settings", "p:dd:item2"),
            ("Item3", "Sair", "external-link", "p:dd:item3"),
        ];
        for (iname, label, slug, pid) in items {
            let mut row = make_frame(
                id_gen.next(),
                doc_id,
                iname,
                0.0,
                0.0,
                188.0,
                34.0,
                None,
                None,
            );
            row.corner_radius = 6.0;
            row.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 8.0,
                padding_top: 6.0,
                padding_right: 10.0,
                padding_bottom: 6.0,
                padding_left: 10.0,
                primary_align: "MIN".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            if v == "withIcons" {
                row.children.push(make_icon_slot(
                    id_gen,
                    doc_id,
                    icons,
                    slug,
                    "color/popover-foreground",
                    true,
                    None,
                    None,
                ));
            }
            row.children.push(bound_text(
                id_gen,
                doc_id,
                iname,
                label,
                14.0,
                400,
                "color/popover-foreground",
                140.0,
                20.0,
                Some(pid),
            ));
            sym.children.push(row);
        }
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "DropdownMenu",
        "shadcn:dropdown-menu",
        x,
        y,
        vec![
            prop_text("p:dd:item1", "item1", "Perfil"),
            prop_text("p:dd:item2", "item2", "Configurações"),
            prop_text("p:dd:item3", "item3", "Sair"),
        ],
        variants,
    )
}

fn build_tooltip_set(doc_id: &str, id_gen: &mut IdGen, x: f64, y: f64) -> FigNode {
    let mut variants = Vec::new();
    for side in ["top", "bottom"] {
        let mut sym = make_variant_symbol(
            id_gen,
            doc_id,
            format!("shadcn:tooltip/{side}"),
            &[("side", side)],
            132.0,
            28.0,
            Some("color/primary"),
            None,
        );
        sym.corner_radius = 6.0;
        sym.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        sym.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 0.0,
            padding_top: 4.0,
            padding_right: 10.0,
            padding_bottom: 4.0,
            padding_left: 10.0,
            primary_align: "CENTER".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        sym.children.push(bound_text(
            id_gen,
            doc_id,
            "Text",
            "Dica rápida",
            12.0,
            500,
            "color/primary-foreground",
            100.0,
            18.0,
            Some("p:tooltip:text"),
        ));
        variants.push(sym);
    }
    make_component_set(
        id_gen,
        doc_id,
        "Tooltip",
        "shadcn:tooltip",
        x,
        y,
        vec![prop_text("p:tooltip:text", "text", "Dica rápida")],
        variants,
    )
}
