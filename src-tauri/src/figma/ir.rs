//! Semantic Design Intermediate Representation (IR) + Design System Coverage Audit
//! optimized for AI coding agents (Devin CLI over ACP/MCP).

use crate::code_connect::{CodeConnectEntry, CodeConnectRegistry};
use crate::figma::parser::{AutoLayout, FigNode};
use crate::figma::tokens::{detect_token_drift, DesignToken, TokenDriftFinding};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedCodeConnect {
    pub entry_id: String,
    pub component_name: String,
    pub import_path: String,
    pub export_type: String,
    pub resolved_props: HashMap<String, String>,
    pub example_usage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignIRNode {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub layout_classes: Vec<String>,
    pub width: f64,
    pub height: f64,
    pub background: Option<String>,
    pub background_token: Option<String>,
    pub border: Option<String>,
    pub corner_radius: Option<f64>,
    pub text: Option<String>,
    pub typography: Option<String>,
    pub code_connect: Option<MatchedCodeConnect>,
    pub instance_resolution: Option<String>,
    pub component_key: Option<String>,
    pub children: Vec<DesignIRNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmappedComponentReport {
    pub node_id: String,
    pub figma_name: String,
    pub component_key: Option<String>,
    pub resolution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystemAudit {
    pub frame_id: String,
    pub frame_name: String,
    pub total_nodes: usize,
    pub total_instances: usize,
    pub mapped_instances: usize,
    pub unmapped_instances: usize,
    pub coverage_percent: f64,
    pub unmapped_components: Vec<UnmappedComponentReport>,
    pub bound_tokens_count: usize,
    pub hardcoded_values_count: usize,
    pub drift_findings: Vec<TokenDriftFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignIRDocument {
    pub frame_id: String,
    pub frame_name: String,
    pub root: DesignIRNode,
    pub audit: DesignSystemAudit,
    pub used_imports: Vec<String>,
    pub llm_markdown: String,
}

pub fn build_design_ir(
    frame: &FigNode,
    registry: &CodeConnectRegistry,
    tokens: &[DesignToken],
) -> DesignIRDocument {
    let mut total_nodes = 0usize;
    let mut total_instances = 0usize;
    let mut mapped_instances = 0usize;
    let mut unmapped_components = Vec::new();
    let mut imports_set = std::collections::BTreeSet::new();

    let root = convert_node(
        frame,
        registry,
        &mut total_nodes,
        &mut total_instances,
        &mut mapped_instances,
        &mut unmapped_components,
        &mut imports_set,
    );

    let mut drift_findings = Vec::new();
    let mut bound_tokens_count = 0usize;
    let mut hardcoded_values_count = 0usize;
    detect_token_drift(
        frame,
        tokens,
        &mut drift_findings,
        &mut bound_tokens_count,
        &mut hardcoded_values_count,
    );

    let unmapped_instances = total_instances.saturating_sub(mapped_instances);
    let coverage_percent = if total_instances == 0 {
        100.0
    } else {
        ((mapped_instances as f64 / total_instances as f64) * 1000.0).round() / 10.0
    };

    let audit = DesignSystemAudit {
        frame_id: frame.id.clone(),
        frame_name: frame.name.clone(),
        total_nodes,
        total_instances,
        mapped_instances,
        unmapped_instances,
        coverage_percent,
        unmapped_components,
        bound_tokens_count,
        hardcoded_values_count,
        drift_findings,
    };

    let used_imports: Vec<String> = imports_set.into_iter().collect();
    let llm_markdown = render_llm_markdown(&root, &audit, &used_imports, &registry.styling);

    DesignIRDocument {
        frame_id: frame.id.clone(),
        frame_name: frame.name.clone(),
        root,
        audit,
        used_imports,
        llm_markdown,
    }
}

fn convert_node(
    node: &FigNode,
    registry: &CodeConnectRegistry,
    total_nodes: &mut usize,
    total_instances: &mut usize,
    mapped_instances: &mut usize,
    unmapped_components: &mut Vec<UnmappedComponentReport>,
    imports_set: &mut std::collections::BTreeSet<String>,
) -> DesignIRNode {
    *total_nodes += 1;

    let mut layout_classes = Vec::new();
    if let Some(al) = &node.auto_layout {
        match registry.styling.as_str() {
            "tailwind" => layout_classes.extend(auto_layout_to_tailwind(al)),
            "mui_sx" => layout_classes.extend(auto_layout_to_mui_sx(al)),
            _ => layout_classes.extend(auto_layout_to_css(al)),
        }
    }
    if node.corner_radius > 0.0 {
        match registry.styling.as_str() {
            "tailwind" => layout_classes.push(radius_to_tailwind(node.corner_radius)),
            "mui_sx" => layout_classes.push(format!("borderRadius: '{}px'", node.corner_radius.round() as i32)),
            _ => layout_classes.push(format!("border-radius: {}px", node.corner_radius.round() as i32)),
        }
    }

    let primary_fill = node
        .fills
        .iter()
        .find(|f| f.visible && f.paint_type == "SOLID");
    let background = primary_fill
        .and_then(|f| f.color.as_ref())
        .map(|c| c.to_css());
    let background_token = primary_fill.and_then(|f| f.bound_variable.clone());

    let border = node
        .strokes
        .iter()
        .find(|s| s.visible && s.paint_type == "SOLID")
        .and_then(|s| s.color.as_ref())
        .map(|c| format!("{}px solid {}", node.stroke_weight.max(1.0), c.to_css()));

    let (text, typography) = if let Some(t) = &node.text {
        let typo = format!(
            "{} {} {}px{}",
            t.font_family,
            t.font_weight,
            t.font_size.round() as i32,
            t.line_height
                .map(|lh| format!("/{}px", lh.round() as i32))
                .unwrap_or_default()
        );
        (Some(t.characters.clone()), Some(typo))
    } else {
        (None, None)
    };

    let mut code_connect = None;
    let mut instance_resolution = None;
    let mut component_key = node.component_key.clone();

    if let Some(inst) = &node.instance_ref {
        *total_instances += 1;
        instance_resolution = Some(inst.resolution.clone());
        if component_key.is_none() {
            component_key = inst.component_key.clone();
        }
        let candidate_name = inst.component_name.as_deref().unwrap_or(&node.name);
        if let Some(entry) = registry.find_match(component_key.as_deref(), candidate_name) {
            *mapped_instances += 1;
            let matched = resolve_code_connect_entry(entry, inst);
            let import_stmt = if matched.export_type == "default" {
                format!("import {} from '{}';", matched.component_name, matched.import_path)
            } else {
                format!(
                    "import {{ {} }} from '{}';",
                    matched.component_name, matched.import_path
                )
            };
            imports_set.insert(import_stmt);
            code_connect = Some(matched);
        } else {
            unmapped_components.push(UnmappedComponentReport {
                node_id: node.id.clone(),
                figma_name: candidate_name.to_string(),
                component_key: component_key.clone(),
                resolution: inst.resolution.clone(),
            });
        }
    }

    let children = node
        .children
        .iter()
        .filter(|c| c.visible)
        .map(|child| {
            convert_node(
                child,
                registry,
                total_nodes,
                total_instances,
                mapped_instances,
                unmapped_components,
                imports_set,
            )
        })
        .collect();

    DesignIRNode {
        id: node.id.clone(),
        name: node.name.clone(),
        kind: node.node_type.clone(),
        layout_classes,
        width: node.width.round(),
        height: node.height.round(),
        background,
        background_token,
        border,
        corner_radius: (node.corner_radius > 0.0).then_some(node.corner_radius),
        text,
        typography,
        code_connect,
        instance_resolution,
        component_key,
        children,
    }
}

fn resolve_code_connect_entry(
    entry: &CodeConnectEntry,
    inst: &crate::figma::parser::InstanceRef,
) -> MatchedCodeConnect {
    let mut resolved_props = HashMap::new();
    for pm in &entry.prop_mappings {
        if let Some(fixed) = &pm.fixed_value {
            resolved_props.insert(pm.code_prop.clone(), fixed.clone());
        } else if let Some(ov) = inst.override_for(&pm.figma_prop) {
            if let Some(s) = ov.as_str() {
                resolved_props.insert(pm.code_prop.clone(), s.to_string());
            } else {
                resolved_props.insert(pm.code_prop.clone(), ov.to_string());
            }
        } else if let Some(default_val) = &pm.default_value {
            resolved_props.insert(pm.code_prop.clone(), default_val.clone());
        }
    }
    // Include any direct text overrides not explicitly mapped
    for (k, v) in &inst.overrides {
        if !resolved_props.contains_key(k)
            && !entry.prop_mappings.iter().any(|p| p.figma_prop.eq_ignore_ascii_case(k))
        {
            if let Some(s) = v.as_str() {
                resolved_props.insert(k.clone(), s.to_string());
            }
        }
    }

    let props_inline: Vec<String> = resolved_props
        .iter()
        .filter(|(k, _)| *k != "children" && *k != "label")
        .map(|(k, v)| format!("{}=\"{}\"", k, v))
        .collect();
    let label_text = resolved_props
        .get("children")
        .or_else(|| resolved_props.get("label"))
        .cloned();

    let example_usage = match label_text {
        Some(lbl) if props_inline.is_empty() => {
            format!("<{}>{}</{}>", entry.component_name, lbl, entry.component_name)
        }
        Some(lbl) => format!(
            "<{} {}>{}</{}>",
            entry.component_name,
            props_inline.join(" "),
            lbl,
            entry.component_name
        ),
        None if props_inline.is_empty() => format!("<{} />", entry.component_name),
        None => format!("<{} {} />", entry.component_name, props_inline.join(" ")),
    };

    MatchedCodeConnect {
        entry_id: entry.id.clone(),
        component_name: entry.component_name.clone(),
        import_path: entry.import_path.clone(),
        export_type: entry.export_type.clone(),
        resolved_props,
        example_usage,
    }
}

fn auto_layout_to_tailwind(al: &AutoLayout) -> Vec<String> {
    let mut cls = vec!["flex".to_string()];
    if al.mode == "VERTICAL" {
        cls.push("flex-col".into());
    } else {
        cls.push("flex-row".into());
    }
    if al.wrap {
        cls.push("flex-wrap".into());
    }
    if al.spacing > 0.0 {
        cls.push(px_to_tw("gap", al.spacing));
    }
    if al.padding_left == al.padding_right && al.padding_top == al.padding_bottom {
        if al.padding_left == al.padding_top && al.padding_left > 0.0 {
            cls.push(px_to_tw("p", al.padding_left));
        } else {
            if al.padding_left > 0.0 {
                cls.push(px_to_tw("px", al.padding_left));
            }
            if al.padding_top > 0.0 {
                cls.push(px_to_tw("py", al.padding_top));
            }
        }
    } else {
        if al.padding_top > 0.0 {
            cls.push(px_to_tw("pt", al.padding_top));
        }
        if al.padding_right > 0.0 {
            cls.push(px_to_tw("pr", al.padding_right));
        }
        if al.padding_bottom > 0.0 {
            cls.push(px_to_tw("pb", al.padding_bottom));
        }
        if al.padding_left > 0.0 {
            cls.push(px_to_tw("pl", al.padding_left));
        }
    }

    match al.primary_align.as_str() {
        "CENTER" => cls.push("justify-center".into()),
        "MAX" => cls.push("justify-end".into()),
        "SPACE_BETWEEN" => cls.push("justify-between".into()),
        _ => {}
    }
    match al.counter_align.as_str() {
        "CENTER" => cls.push("items-center".into()),
        "MAX" => cls.push("items-end".into()),
        _ => {}
    }
    cls
}

fn px_to_tw(prefix: &str, px: f64) -> String {
    let rounded = px.round() as i32;
    if rounded % 4 == 0 && rounded <= 96 {
        format!("{}-{}", prefix, rounded / 4)
    } else {
        format!("{}-[{}px]", prefix, rounded)
    }
}

fn auto_layout_to_css(al: &AutoLayout) -> Vec<String> {
    let mut props = vec![
        "display: flex".to_string(),
        format!(
            "flex-direction: {}",
            if al.mode == "VERTICAL" { "column" } else { "row" }
        ),
    ];
    if al.wrap {
        props.push("flex-wrap: wrap".into());
    }
    if al.spacing > 0.0 {
        props.push(format!("gap: {}px", al.spacing.round() as i32));
    }
    if al.padding_top > 0.0
        || al.padding_right > 0.0
        || al.padding_bottom > 0.0
        || al.padding_left > 0.0
    {
        props.push(format!(
            "padding: {}px {}px {}px {}px",
            al.padding_top.round() as i32,
            al.padding_right.round() as i32,
            al.padding_bottom.round() as i32,
            al.padding_left.round() as i32
        ));
    }
    match al.primary_align.as_str() {
        "CENTER" => props.push("justify-content: center".into()),
        "MAX" => props.push("justify-content: flex-end".into()),
        "SPACE_BETWEEN" => props.push("justify-content: space-between".into()),
        _ => {}
    }
    match al.counter_align.as_str() {
        "CENTER" => props.push("align-items: center".into()),
        "MAX" => props.push("align-items: flex-end".into()),
        _ => {}
    }
    props
}

fn auto_layout_to_mui_sx(al: &AutoLayout) -> Vec<String> {
    let mut props = vec![
        "display: 'flex'".to_string(),
        format!(
            "flexDirection: '{}'",
            if al.mode == "VERTICAL" { "column" } else { "row" }
        ),
    ];
    if al.spacing > 0.0 {
        let units = (al.spacing / 8.0 * 10.0).round() / 10.0;
        props.push(format!("gap: {}", units));
    }
    if al.padding_top > 0.0 || al.padding_left > 0.0 {
        let py = (al.padding_top / 8.0 * 10.0).round() / 10.0;
        let px = (al.padding_left / 8.0 * 10.0).round() / 10.0;
        props.push(format!("px: {}, py: {}", px, py));
    }
    match al.primary_align.as_str() {
        "CENTER" => props.push("justifyContent: 'center'".into()),
        "MAX" => props.push("justifyContent: 'flex-end'".into()),
        "SPACE_BETWEEN" => props.push("justifyContent: 'space-between'".into()),
        _ => {}
    }
    match al.counter_align.as_str() {
        "CENTER" => props.push("alignItems: 'center'".into()),
        "MAX" => props.push("alignItems: 'flex-end'".into()),
        _ => {}
    }
    props
}

fn radius_to_tailwind(r: f64) -> String {
    let v = r.round() as i32;
    match v {
        0 => String::new(),
        4 => "rounded".into(),
        6 => "rounded-md".into(),
        8 => "rounded-lg".into(),
        12 => "rounded-xl".into(),
        16 => "rounded-2xl".into(),
        x if x >= 999 => "rounded-full".into(),
        x => format!("rounded-[{}px]", x),
    }
}

fn render_llm_markdown(
    root: &DesignIRNode,
    audit: &DesignSystemAudit,
    used_imports: &[String],
    styling: &str,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Design IR: `{}`\n\n", root.name));
    out.push_str(&format!(
        "- **Dimensions:** `{}x{}px`\n",
        root.width as i32, root.height as i32
    ));
    out.push_str(&format!(
        "- **Design System Coverage:** `{:.1}%` ({}/{} instances mapped)\n",
        audit.coverage_percent, audit.mapped_instances, audit.total_instances
    ));
    out.push_str(&format!(
        "- **Token Audit:** {} bound tokens, {} hardcoded values\n",
        audit.bound_tokens_count, audit.hardcoded_values_count
    ));
    out.push_str(&format!("- **Styling Target:** `{}`\n\n", styling));

    if !used_imports.is_empty() {
        out.push_str("## Required Design System Imports (Code Connect)\n```tsx\n");
        for imp in used_imports {
            out.push_str(imp);
            out.push('\n');
        }
        out.push_str("```\n\n");
    }

    if !audit.unmapped_components.is_empty() {
        out.push_str("## Unmapped Instances (Needs new component or styling-native fallback)\n");
        for u in &audit.unmapped_components {
            out.push_str(&format!(
                "- `{}` (node `{}`, key: `{}`)\n",
                u.figma_name,
                u.node_id,
                u.component_key.as_deref().unwrap_or("none")
            ));
        }
        out.push('\n');
    }

    out.push_str("## Semantic Component Tree\n");
    write_tree_md(&mut out, root, 0, styling);
    out
}

fn write_tree_md(out: &mut String, node: &DesignIRNode, depth: usize, styling: &str) {
    let indent = "  ".repeat(depth);
    let mut meta = Vec::new();
    if !node.layout_classes.is_empty() {
        let layout_str = match styling {
            "tailwind" => format!("tw=`{}`", node.layout_classes.join(" ")),
            "mui_sx" => format!("sx={{{{ {} }}}}", node.layout_classes.join(", ")),
            _ => format!("css=`{}`", node.layout_classes.join("; ")),
        };
        meta.push(layout_str);
    }
    if let Some(tok) = &node.background_token {
        meta.push(format!("bgToken=`{}`", tok));
    } else if let Some(bg) = &node.background {
        meta.push(format!("bg=`{}`", bg));
    }
    if let Some(t) = &node.text {
        meta.push(format!("text=\"{}\"", t));
    }
    if let Some(typo) = &node.typography {
        meta.push(format!("font=`{}`", typo));
    }

    if let Some(cc) = &node.code_connect {
        out.push_str(&format!(
            "{}- **[DS: `{}`]** `{}` ({}x{}) -> `{}`\n",
            indent,
            cc.component_name,
            node.name,
            node.width as i32,
            node.height as i32,
            cc.example_usage
        ));
    } else {
        out.push_str(&format!(
            "{}- **{}** `{}` ({}x{}){}\n",
            indent,
            node.kind,
            node.name,
            node.width as i32,
            node.height as i32,
            if meta.is_empty() {
                String::new()
            } else {
                format!(" — {}", meta.join(", "))
            }
        ));
    }

    for child in &node.children {
        write_tree_md(out, child, depth + 1, styling);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_connect::CodeConnectRegistry;
    use crate::figma::parser::{parse_fig_bytes, resolve_cross_file_references, DocumentRole};
    use crate::figma::sample::{generate_sample_design_system_fig, generate_sample_screen_fig};
    use crate::figma::tokens::extract_design_tokens;

    #[test]
    fn test_end_to_end_ir_audit_and_tokens() {
        let ds_doc = parse_fig_bytes(
            &generate_sample_design_system_fig().unwrap(),
            None,
            "AcmeDesignSystem.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let screen_doc = parse_fig_bytes(
            &generate_sample_screen_fig().unwrap(),
            None,
            "CheckoutDashboard.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();

        let mut docs = vec![ds_doc, screen_doc];
        resolve_cross_file_references(&mut docs);

        let token_bundle = extract_design_tokens(&docs);
        assert_eq!(token_bundle.tokens.len(), 8);
        assert!(token_bundle.tailwind_theme.contains("@theme"));
        assert!(token_bundle.css_variables.contains("--color-brand-primary"));
        assert!(token_bundle.dtcg_json.contains("$type"));

        let registry = CodeConnectRegistry::sample_acme_registry();
        let billing_frame = &docs[1].pages[0].children[0];
        let ir = build_design_ir(billing_frame, &registry, &token_bundle.tokens);

        // 8 mapped instances (Badge, 2 Buttons, 3 MetricCards, 2 TextFields) + 1 unmapped (PromoBanner) = 9 total
        assert_eq!(ir.audit.total_instances, 9);
        assert_eq!(ir.audit.mapped_instances, 8);
        assert_eq!(ir.audit.unmapped_instances, 1);
        assert!(ir.audit.coverage_percent > 88.0);
        assert_eq!(ir.audit.unmapped_components[0].figma_name, "PromoBanner/AnnualDiscount");
        assert!(ir.audit.hardcoded_values_count >= 1);
        assert!(ir.llm_markdown.contains("import { Button } from '@/components/ui/Button';"));
        assert!(ir.llm_markdown.contains("import { MetricCard } from '@/components/ui/MetricCard';"));
    }
}

