//! Starter screen templates (`Login`, `Dashboard`, `Checkout`) built exclusively
//! with real cross-file instances of `Biblioteca.ds.fig` (`ShadcnUI.ds.fig`)
//! and live semantic `Theme` + `Style` variable bindings.

use super::{
    make_frame, make_text, solid_paint, IdGen, SHADCN_STYLE_COLLECTION_ID,
    SHADCN_THEME_COLLECTION_ID, SHADCN_THEME_DARK_MODE_ID,
};
use crate::editor::components::{
    instantiate_symbol_in_doc, set_instance_property, switch_instance_variant,
};
use crate::editor::layout::recompute_document_layouts;
use crate::editor::modes::apply_collection_mode_to_node;
use crate::editor::ops::find_node_mut;
use crate::editor::templates::Layout;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{AutoLayout, DocumentRole, FigNode, ParsedFigDocument};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

fn find_library_set<'a>(library: &'a ParsedFigDocument, set_name: &str) -> AppResult<&'a FigNode> {
    fn walk<'a>(node: &'a FigNode, target: &str) -> Option<&'a FigNode> {
        if node.is_component_set && node.name.eq_ignore_ascii_case(target) {
            return Some(node);
        }
        for c in &node.children {
            if let Some(found) = walk(c, target) {
                return Some(found);
            }
        }
        None
    }
    for page in &library.pages {
        if let Some(found) = walk(page, set_name) {
            return Ok(found);
        }
    }
    Err(AppError::NotFound(format!(
        "ComponentSet '{set_name}' not found in shadcn library"
    )))
}

#[allow(clippy::too_many_arguments)]
fn place_instance(
    docs: &mut [ParsedFigDocument],
    parent_id: &str,
    set_name: &str,
    variant_props: &[(&str, &str)],
    comp_props: &[(&str, Value)],
    width: Option<f64>,
) -> AppResult<String> {
    let lib_id = docs[0].id.clone();
    let set = find_library_set(&docs[0], set_name)?.clone();
    let inst_id = instantiate_symbol_in_doc(&mut docs[1], parent_id, &set, &lib_id, 0.0, 0.0)?;
    if !variant_props.is_empty() {
        let map: HashMap<String, String> = variant_props
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        switch_instance_variant(docs, 1, &inst_id, &map)?;
    }
    for (pname, pval) in comp_props {
        set_instance_property(docs, 1, &inst_id, pname, pval.clone())?;
    }
    if let Some(w) = width {
        if let Some(node) = find_node_mut(&mut docs[1], &inst_id) {
            node.width = w;
        }
    }
    Ok(inst_id)
}

pub(crate) fn generate_shadcn_template_screen(
    kind: Layout,
    library_doc: &ParsedFigDocument,
    brand_name: &str,
) -> AppResult<ParsedFigDocument> {
    let doc_id = Uuid::new_v4().to_string();
    let mut id_gen = IdGen::new(1, 200);
    let title = match kind {
        Layout::Login => "Login",
        Layout::Dashboard => "Painel",
        Layout::Checkout => "Checkout",
        Layout::Transfer => "Transferência",
        Layout::Form => "Formulário",
    };

    let (root_w, root_h) = match kind {
        Layout::Dashboard => (1280.0, 800.0),
        _ => (1080.0, 740.0),
    };

    let mut root = make_frame(
        id_gen.next(),
        &doc_id,
        &format!("{title} · {brand_name}"),
        0.0,
        0.0,
        root_w,
        root_h,
        Some("#09090B"),
        Some("color/background"),
    );
    root.corner_radius = 12.0;
    root.bound_variables
        .insert("cornerRadius".into(), "radius/card".into());
    root.active_modes.insert(
        SHADCN_THEME_COLLECTION_ID.into(),
        SHADCN_THEME_DARK_MODE_ID.into(),
    );
    root.active_modes
        .insert(SHADCN_STYLE_COLLECTION_ID.into(), "10:21".into());
    let root_id = root.id.clone();

    let mut container_ids = Vec::new();
    match kind {
        Layout::Dashboard => {
            root.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 0.0,
                padding_top: 0.0,
                padding_right: 0.0,
                padding_bottom: 0.0,
                padding_left: 0.0,
                primary_align: "MIN".into(),
                counter_align: "MIN".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let mut sidebar = make_frame(
                id_gen.next(),
                &doc_id,
                "Sidebar",
                0.0,
                0.0,
                252.0,
                root_h,
                Some("#18181B"),
                Some("color/sidebar"),
            );
            sidebar.strokes = vec![solid_paint("#27272A", Some("color/sidebar-border"))];
            sidebar.stroke_weight = 1.0;
            sidebar.auto_layout = Some(AutoLayout {
                mode: "VERTICAL".into(),
                spacing: 8.0,
                padding_top: 24.0,
                padding_right: 16.0,
                padding_bottom: 24.0,
                padding_left: 16.0,
                primary_align: "MIN".into(),
                counter_align: "MIN".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let mut brand_lbl = make_text(
                id_gen.next(),
                &doc_id,
                "Brand",
                brand_name,
                16.0,
                700,
                "#FAFAFA",
                Some("color/sidebar-foreground"),
                220.0,
                24.0,
            );
            brand_lbl
                .bound_variables
                .insert("fontFamily".into(), "font/sans".into());
            sidebar.children.push(brand_lbl);
            let sidebar_id = sidebar.id.clone();

            let mut main = make_frame(
                id_gen.next(),
                &doc_id,
                "Main",
                0.0,
                0.0,
                root_w - 252.0,
                root_h,
                None,
                None,
            );
            main.auto_layout = Some(AutoLayout {
                mode: "VERTICAL".into(),
                spacing: 20.0,
                padding_top: 28.0,
                padding_right: 32.0,
                padding_bottom: 28.0,
                padding_left: 32.0,
                primary_align: "MIN".into(),
                counter_align: "MIN".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let mut heading = make_text(
                id_gen.next(),
                &doc_id,
                "Heading",
                "Visão geral",
                24.0,
                700,
                "#FAFAFA",
                Some("color/foreground"),
                480.0,
                32.0,
            );
            heading
                .bound_variables
                .insert("fontFamily".into(), "font/sans".into());
            main.children.push(heading);

            let mut kpi_row = make_frame(
                id_gen.next(),
                &doc_id,
                "KPIRow",
                0.0,
                0.0,
                960.0,
                140.0,
                None,
                None,
            );
            kpi_row.auto_layout = Some(AutoLayout {
                mode: "HORIZONTAL".into(),
                spacing: 16.0,
                padding_top: 0.0,
                padding_right: 0.0,
                padding_bottom: 0.0,
                padding_left: 0.0,
                primary_align: "MIN".into(),
                counter_align: "MIN".into(),
                primary_sizing: "AUTO".into(),
                counter_sizing: "AUTO".into(),
                wrap: false,
            });
            let kpi_row_id = kpi_row.id.clone();
            main.children.push(kpi_row);

            let main_id = main.id.clone();
            root.children.push(sidebar);
            root.children.push(main);
            container_ids.push(sidebar_id);
            container_ids.push(kpi_row_id);
            container_ids.push(main_id);
        }
        _ => {
            root.auto_layout = Some(AutoLayout {
                mode: "VERTICAL".into(),
                spacing: 20.0,
                padding_top: 56.0,
                padding_right: 40.0,
                padding_bottom: 56.0,
                padding_left: 40.0,
                primary_align: "CENTER".into(),
                counter_align: "CENTER".into(),
                primary_sizing: "FIXED".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            });
            let mut card = make_frame(
                id_gen.next(),
                &doc_id,
                if kind == Layout::Checkout {
                    "CheckoutCard"
                } else {
                    "AuthCard"
                },
                0.0,
                0.0,
                440.0,
                480.0,
                Some("#18181B"),
                Some("color/card"),
            );
            card.corner_radius = 12.0;
            card.bound_variables
                .insert("cornerRadius".into(), "radius/card".into());
            card.bound_variables
                .insert("paddingTop".into(), "spacing/card".into());
            card.bound_variables
                .insert("paddingRight".into(), "spacing/card".into());
            card.bound_variables
                .insert("paddingBottom".into(), "spacing/card".into());
            card.bound_variables
                .insert("paddingLeft".into(), "spacing/card".into());
            card.bound_variables
                .insert("itemSpacing".into(), "spacing/gap".into());
            card.strokes = vec![solid_paint("#27272A", Some("color/border"))];
            card.stroke_weight = 1.0;
            card.auto_layout = Some(AutoLayout {
                mode: "VERTICAL".into(),
                spacing: 14.0,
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
            let mut heading = make_text(
                id_gen.next(),
                &doc_id,
                "Heading",
                &format!("{title} · {brand_name}"),
                22.0,
                700,
                "#FAFAFA",
                Some("color/card-foreground"),
                392.0,
                28.0,
            );
            heading
                .bound_variables
                .insert("fontFamily".into(), "font/sans".into());
            card.children.push(heading);
            let mut sub = make_text(
                id_gen.next(),
                &doc_id,
                "Subtitle",
                if kind == Layout::Checkout {
                    "Revise os detalhes do pagamento para concluir."
                } else {
                    "Entre com suas credenciais para continuar."
                },
                14.0,
                400,
                "#A1A1AA",
                Some("color/muted-foreground"),
                392.0,
                20.0,
            );
            sub.bound_variables
                .insert("fontFamily".into(), "font/sans".into());
            card.children.push(sub);
            let card_id = card.id.clone();
            root.children.push(card);
            container_ids.push(card_id);
        }
    }

    let page = FigNode::new(crate::figma::parser::Layer {
        id: "0:1".into(),
        doc_id: doc_id.clone(),
        name: "Telas".into(),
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
        children: vec![root],
    });

    let screen = ParsedFigDocument {
        id: doc_id,
        name: "Telas.fig".into(),
        file_path: None,
        role: DocumentRole::Screen,
        figma_version: 101,
        magic: "fig-kiwi".into(),
        node_count: 1,
        pages: vec![page].into(),
        internal_sets: vec![],
        components: vec![],
        variables: vec![],
        styles: vec![],
        variable_collections: vec![],
        closed_instances: 0,
        images: HashMap::new(),
        thumbnail_data_uri: None,
    };

    let mut docs = vec![library_doc.clone(), screen];

    match kind {
        Layout::Dashboard => {
            let (sidebar_id, kpi_row_id, main_id) = (
                container_ids[0].clone(),
                container_ids[1].clone(),
                container_ids[2].clone(),
            );
            place_instance(
                &mut docs,
                &sidebar_id,
                "SidebarNavItem",
                &[("active", "true")],
                &[
                    ("label", json!("Visão geral")),
                    ("icon", json!("shadcn:icon/layout-dashboard")),
                ],
                Some(220.0),
            )?;
            place_instance(
                &mut docs,
                &sidebar_id,
                "SidebarNavItem",
                &[("active", "false")],
                &[
                    ("label", json!("Pagamentos")),
                    ("icon", json!("shadcn:icon/credit-card")),
                ],
                Some(220.0),
            )?;
            place_instance(
                &mut docs,
                &sidebar_id,
                "SidebarNavItem",
                &[("active", "false")],
                &[
                    ("label", json!("Configurações")),
                    ("icon", json!("shadcn:icon/settings")),
                ],
                Some(220.0),
            )?;
            place_instance(
                &mut docs,
                &kpi_row_id,
                "Card",
                &[("variant", "metric")],
                &[
                    ("title", json!("Receita mensal")),
                    ("value", json!("R$ 24.890,50")),
                    ("description", json!("+18,2% vs mês anterior")),
                ],
                Some(300.0),
            )?;
            place_instance(
                &mut docs,
                &kpi_row_id,
                "Card",
                &[("variant", "metric")],
                &[
                    ("title", json!("Pedidos ativos")),
                    ("value", json!("1.248")),
                    ("description", json!("+6,4% esta semana")),
                ],
                Some(300.0),
            )?;
            place_instance(
                &mut docs,
                &kpi_row_id,
                "Card",
                &[("variant", "metric")],
                &[
                    ("title", json!("Conversão")),
                    ("value", json!("4,8%")),
                    ("description", json!("Meta: 5,0%")),
                ],
                Some(300.0),
            )?;
            place_instance(
                &mut docs,
                &main_id,
                "Tabs",
                &[("activeTab", "first")],
                &[],
                None,
            )?;
            place_instance(
                &mut docs,
                &main_id,
                "Table",
                &[("density", "default")],
                &[],
                Some(932.0),
            )?;
            place_instance(
                &mut docs,
                &main_id,
                "Button",
                &[("variant", "default"), ("size", "default")],
                &[
                    ("label", json!("Novo relatório")),
                    ("showLeftIcon", json!(true)),
                    ("leftIcon", json!("shadcn:icon/plus")),
                ],
                None,
            )?;
        }
        Layout::Checkout => {
            let card_id = container_ids[0].clone();
            place_instance(
                &mut docs,
                &card_id,
                "Badge",
                &[("variant", "secondary")],
                &[("label", json!("Pagamento seguro"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Label",
                &[("required", "true")],
                &[("text", json!("Número do cartão"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Input",
                &[("state", "default")],
                &[
                    ("placeholder", json!("0000 0000 0000 0000")),
                    ("showIcon", json!(true)),
                    ("icon", json!("shadcn:icon/credit-card")),
                ],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Label",
                &[("required", "true")],
                &[("text", json!("Titular"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Input",
                &[("state", "default")],
                &[("placeholder", json!("Nome completo"))],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Separator",
                &[("orientation", "horizontal")],
                &[],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Button",
                &[("variant", "default"), ("size", "lg")],
                &[
                    ("label", json!("Finalizar pagamento")),
                    ("showRightIcon", json!(true)),
                    ("rightIcon", json!("shadcn:icon/arrow-right")),
                ],
                Some(392.0),
            )?;
        }
        _ => {
            let card_id = container_ids[0].clone();
            place_instance(
                &mut docs,
                &card_id,
                "Badge",
                &[("variant", "secondary")],
                &[("label", json!("shadcn/ui"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Label",
                &[("required", "true")],
                &[("text", json!("E-mail"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Input",
                &[("state", "default")],
                &[
                    ("placeholder", json!("nome@exemplo.com")),
                    ("showIcon", json!(true)),
                    ("icon", json!("shadcn:icon/mail")),
                ],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Label",
                &[("required", "true")],
                &[("text", json!("Senha"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Input",
                &[("state", "default")],
                &[
                    ("placeholder", json!("••••••••")),
                    ("showIcon", json!(true)),
                    ("icon", json!("shadcn:icon/lock")),
                ],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Checkbox",
                &[("checked", "true"), ("disabled", "false")],
                &[("label", json!("Manter conectado"))],
                None,
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Button",
                &[("variant", "default"), ("size", "lg")],
                &[
                    ("label", json!("Entrar")),
                    ("showRightIcon", json!(true)),
                    ("rightIcon", json!("shadcn:icon/arrow-right")),
                ],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Separator",
                &[("orientation", "horizontal")],
                &[],
                Some(392.0),
            )?;
            place_instance(
                &mut docs,
                &card_id,
                "Button",
                &[("variant", "outline"), ("size", "default")],
                &[("label", json!("Criar conta"))],
                Some(392.0),
            )?;
        }
    }

    let docs_ro = docs.clone();
    let _ = apply_collection_mode_to_node(
        &docs_ro,
        &mut docs[1],
        &root_id,
        SHADCN_THEME_COLLECTION_ID,
        SHADCN_THEME_DARK_MODE_ID,
        None,
    );
    let docs_ro = docs.clone();
    let _ = apply_collection_mode_to_node(
        &docs_ro,
        &mut docs[1],
        &root_id,
        SHADCN_STYLE_COLLECTION_ID,
        "10:21",
        None,
    );
    recompute_document_layouts(&mut docs[1]);

    Ok(docs.pop().unwrap())
}
