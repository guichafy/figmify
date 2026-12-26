//! Semantic Design Intermediate Representation (IR) + Design System Coverage Audit
//! optimized for AI coding agents (Devin CLI over ACP/MCP).

use crate::code_connect::{component_identity, CodeConnectEntry, CodeConnectRegistry};
use crate::figma::parser::{flat_color, visible_solids, AutoLayout, FigNode, Mirror};
use crate::figma::tokens::{detect_token_drift, DesignToken, TokenDriftFinding};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
    /// What the drawing of the layer has besides its box, such as a hole or a slice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    pub code_connect: Option<MatchedCodeConnect>,
    pub instance_resolution: Option<String>,
    pub component_key: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub component_props: HashMap<String, serde_json::Value>,
    pub children: Vec<DesignIRNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmappedComponentReport {
    pub node_id: String,
    pub figma_name: String,
    /// Which variant of the component, when it has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub component_key: Option<String>,
    pub resolution: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_item: Option<String>,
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
    /// Icons and logos. They have no component to link, so they stay out of the coverage.
    #[serde(default)]
    pub icon_instances: usize,
    /// `None` when the frame has no component to link.
    pub coverage_percent: Option<f64>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontUse>,
    pub llm_markdown: String,
    /// Parts to implement one at a time, only when the description is too long for one request.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<IrSection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IrSection {
    pub id: String,
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub layers: usize,
}

/// A font of the visible texts of the frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontUse {
    pub family: String,
    pub weights: BTreeSet<u32>,
    pub texts: usize,
    /// The computer does not have it, so the Canvas shows the texts in the font of the system.
    pub missing: bool,
}

fn fonts_of(frame: &FigNode, missing: &BTreeSet<String>) -> Vec<FontUse> {
    let mut found: BTreeMap<&str, (BTreeSet<u32>, usize)> = BTreeMap::new();
    let mut pending = vec![frame];
    while let Some(node) = pending.pop() {
        if !node.visible {
            continue;
        }
        pending.extend(&node.children);
        let Some(text) = &node.text else { continue };
        let parts = text.styled_segments.iter().map(|part| {
            (part.font_family.as_ref().unwrap_or(&text.font_family), part.font_weight.unwrap_or(text.font_weight))
        });
        let mut families = BTreeSet::new();
        for (family, weight) in std::iter::once((&text.font_family, text.font_weight)).chain(parts) {
            found.entry(family).or_default().0.insert(weight);
            families.insert(family.as_str());
        }
        for family in families {
            found.entry(family).or_default().1 += 1;
        }
    }
    let mut fonts: Vec<_> = found.into_iter().map(|(family, (weights, texts))| FontUse {
        family: family.to_owned(), weights, texts, missing: missing.contains(family),
    }).collect();
    fonts.sort_by(|a, b| b.texts.cmp(&a.texts).then_with(|| a.family.cmp(&b.family)));
    fonts
}

#[derive(Default)]
struct UsedMappings<'a> {
    entries: BTreeMap<&'a str, &'a CodeConnectEntry>,
    imports: BTreeSet<String>,
}

pub fn build_design_ir(
    frame: &FigNode,
    registry: &CodeConnectRegistry,
    tokens: &[DesignToken],
) -> DesignIRDocument {
    let inferred_spec = if registry.entries.iter().any(|e| {
        e.figma_component_key
            .as_deref()
            .is_some_and(|k| k.starts_with("shadcn:"))
    }) {
        "shadcn-registry"
    } else {
        ""
    };
    build_design_ir_with_spec(frame, registry, tokens, inferred_spec, &BTreeSet::new())
}

pub fn build_design_ir_with_spec(
    frame: &FigNode,
    registry: &CodeConnectRegistry,
    tokens: &[DesignToken],
    ds_spec: &str,
    missing_fonts: &BTreeSet<String>,
) -> DesignIRDocument {
    let mut total_nodes = 0usize;
    let mut total_instances = 0usize;
    let mut mapped_instances = 0usize;
    let mut icon_instances = 0usize;
    let mut unmapped_components = Vec::new();
    let mut mappings = UsedMappings::default();

    let root = convert_node(
        frame,
        registry,
        ds_spec == "shadcn-registry",
        &mut total_nodes,
        &mut total_instances,
        &mut mapped_instances,
        &mut icon_instances,
        &mut unmapped_components,
        &mut mappings,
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
    let coverage_percent = (total_instances > 0)
        .then(|| ((mapped_instances as f64 / total_instances as f64) * 1000.0).round() / 10.0);

    let audit = DesignSystemAudit {
        frame_id: frame.id.clone(),
        frame_name: frame.name.clone(),
        total_nodes,
        total_instances,
        mapped_instances,
        unmapped_instances,
        icon_instances,
        coverage_percent,
        unmapped_components,
        bound_tokens_count,
        hardcoded_values_count,
        drift_findings,
    };

    let fonts = fonts_of(frame, missing_fonts);
    let llm_markdown = render_llm_markdown(frame, &root, &audit, &mappings, &fonts, &registry.styling);

    let sections = if llm_markdown.len() > super::ir_outline::PROMPT_LIMIT {
        super::ir_outline::sections(&root)
    } else {
        Vec::new()
    };

    DesignIRDocument {
        frame_id: frame.id.clone(),
        frame_name: frame.name.clone(),
        root,
        audit,
        used_imports: mappings.imports.into_iter().collect(),
        fonts,
        llm_markdown,
        sections,
    }
}

fn convert_node<'a>(
    node: &FigNode,
    registry: &'a CodeConnectRegistry,
    is_shadcn: bool,
    total_nodes: &mut usize,
    total_instances: &mut usize,
    mapped_instances: &mut usize,
    icon_instances: &mut usize,
    unmapped_components: &mut Vec<UnmappedComponentReport>,
    mappings: &mut UsedMappings<'a>,
) -> DesignIRNode {
    *total_nodes += 1;

    let mut layout_classes = Vec::new();
    if let Some(al) = &node.auto_layout {
        match registry.styling.as_str() {
            "tailwind" => layout_classes.extend(auto_layout_to_tailwind(al)),
            _ => layout_classes.extend(auto_layout_to_css(al)),
        }
    }
    if node.corner_radius > 0.0 {
        match registry.styling.as_str() {
            "tailwind" => layout_classes.push(radius_to_tailwind(node.corner_radius)),
            _ => layout_classes.push(format!("border-radius: {}px", node.corner_radius.round() as i32)),
        }
    }

    let background = flat_color(&node.fills).map(|c| c.to_css());
    // A color that mixes several paints is not the one of the token.
    let background_token = visible_solids(&node.fills).next_back()
        .filter(|(top, color)| color.a * top.opacity >= 1.0 || visible_solids(&node.fills).count() == 1)
        .and_then(|(top, _)| top.bound_variable.clone());

    let border = flat_color(&node.strokes)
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
        // Kits name the styles after the classes of the code.
        let typo = match t.shared_style.as_ref().and_then(|style| style.name.as_deref()) {
            Some(name) => format!("{typo} ({name})"),
            None => typo,
        };
        (Some(t.characters.clone()), Some(typo))
    } else {
        (None, None)
    };

    let mut code_connect = None;
    let instance_resolution = node.instance_ref.as_ref().map(|i| i.resolution.clone());
    let mut component_key = node.component_key.clone();

    if let Some(identity) = component_identity(node) {
        let (name, key) = (identity.component(), identity.key);
        // Icon primitives (`shadcn:icon/*`) are vector symbols, not UI components to map in Code Connect.
        let entry = registry.find_component(identity);
        let is_icon = entry.is_none() && identity.is_icon(node);
        *icon_instances += usize::from(is_icon);
        // Definitions can be implemented directly but aren't instances in the audit.
        let is_instance = !is_icon && (node.instance_ref.is_some() || node.node_type == "INSTANCE");
        *total_instances += usize::from(is_instance);
        component_key = key.map(str::to_owned);
        if let Some(entry) = entry {
            *mapped_instances += usize::from(is_instance);
            if mappings.entries.insert(&entry.id, entry).is_none() {
                let export = if entry.export_type == "default" {
                    entry.component_name.clone()
                } else {
                    format!("{{ {} }}", entry.component_name)
                };
                mappings
                    .imports
                    .insert(format!("import {export} from '{}';", entry.import_path));
            }
            code_connect = Some(resolve_code_connect_entry(entry, node));
        } else if is_instance {
            let hint = is_shadcn
                .then(|| crate::code_connect::shadcn_match::classify_unmapped_shadcn_instance(name))
                .flatten();
            unmapped_components.push(UnmappedComponentReport {
                node_id: node.id.clone(),
                figma_name: name.to_owned(),
                variant: identity.variant().map(str::to_owned),
                component_key: component_key.clone(),
                resolution: instance_resolution
                    .clone()
                    .unwrap_or_else(|| "unresolved_external".into()),
                suggested_kind: hint.as_ref().map(|h| h.suggested_kind.clone()),
                suggested_item: hint.and_then(|h| h.suggested_item),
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
                is_shadcn,
                total_nodes,
                total_instances,
                mapped_instances,
                icon_instances,
                unmapped_components,
                mappings,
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
        shape: shape(node),
        code_connect,
        instance_resolution,
        component_key,
        component_props: node
            .instance_ref
            .as_ref()
            .map(|i| i.component_prop_values.clone())
            .unwrap_or_default(),
        children,
    }
}

/// What a box with a background does not show: an arc of an ellipse or a flip.
fn shape(node: &FigNode) -> Option<String> {
    let arc = node.arc.as_ref().map(|arc| {
        format!("arc {}deg to {}deg, inner radius {}%", arc.start.to_degrees().round(), arc.end.to_degrees().round(),
            (arc.inner_radius * 100.0).round())
    });
    let mirror = node.mirror.map(|mirror| match mirror {
        Mirror::Horizontal => "mirrored left to right".to_string(),
        Mirror::Vertical => "mirrored top to bottom".to_string(),
    });
    let said: Vec<_> = arc.into_iter().chain(mirror).collect();
    (!said.is_empty()).then(|| said.join(", "))
}

fn resolve_code_connect_entry(entry: &CodeConnectEntry, node: &FigNode) -> MatchedCodeConnect {
    let (props, _) = entry.resolve_props(node);
    let mut resolved_props = HashMap::new();
    let mut tag = entry.component_name.clone();
    let mut children = None;

    for (key, value) in props {
        let text = match value {
            serde_json::Value::String(text) => text,
            other => other.to_string(),
        };
        let prop_type = entry
            .prop_mappings
            .iter()
            .find(|m| m.code_prop == key)
            .map(|m| m.prop_type.as_str());
        // Unlike children, a prop called label must stay on the opening tag.
        // Quote data containing JSX syntax and preserve boolean and numeric types.
        let literal = if (prop_type == Some("boolean") && matches!(text.as_str(), "true" | "false"))
            || (prop_type == Some("number") && text.parse::<serde_json::Number>().is_ok())
        {
            format!("{{{text}}}")
        } else if text.contains(['<', '>', '{', '}', '&', '"', '\\', '\r', '\n']) {
            format!("{{{}}}", serde_json::json!(text))
        } else if key == "children" {
            text.clone()
        } else {
            format!("\"{text}\"")
        };
        if key == "children" {
            children = Some(literal);
        } else {
            tag.push_str(&format!(" {key}={literal}"));
        }
        resolved_props.insert(key, text);
    }
    let example_usage = match children {
        Some(text) => format!("<{tag}>{text}</{}>", entry.component_name),
        None => format!("<{tag} />"),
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

pub(super) const TREE_HEADING: &str = "## Semantic Component Tree\n";

fn render_llm_markdown(
    frame: &FigNode,
    root: &DesignIRNode,
    audit: &DesignSystemAudit,
    mappings: &UsedMappings<'_>,
    fonts: &[FontUse],
    styling: &str,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Design IR: `{}`\n\n", root.name));
    out.push_str(&format!(
        "- **Dimensions:** `{}x{}px`\n",
        root.width as i32, root.height as i32
    ));
    if !frame.active_modes.is_empty() {
        let mut pairs: Vec<(&String, &String)> = frame.active_modes.iter().collect();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        let summary = pairs
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("- **Active Modes:** `{summary}`\n"));
    } else if let Some(ref mode_id) = frame.active_mode_id {
        out.push_str(&format!("- **Active Mode:** `{mode_id}`\n"));
    }
    out.push_str(&match audit.coverage_percent {
        Some(percent) => format!(
            "- **Design System Coverage:** `{percent:.1}%` ({}/{} instances mapped)\n", audit.mapped_instances, audit.total_instances
        ),
        None => "- **Design System Coverage:** no component instances in this frame, so there is nothing to map\n".into(),
    });
    out.push_str(&format!(
        "- **Token Audit:** {} bound tokens, {} hardcoded values\n",
        audit.bound_tokens_count, audit.hardcoded_values_count
    ));
    if !fonts.is_empty() {
        let listed: Vec<_> = fonts.iter().map(|font| {
            let weights: Vec<_> = font.weights.iter().map(u32::to_string).collect();
            let missing = if font.missing { ", missing" } else { "" };
            format!("`{}` {} ({} text layers{missing})", font.family, weights.join("/"), font.texts)
        }).collect();
        out.push_str(&format!("- **Fonts:** {}\n", listed.join("; ")));
    }
    if fonts.iter().any(|font| font.missing) {
        // Installing uses the internet, so it is up to the person.
        out.push_str("- **Missing fonts:** this computer does not have them, so the reference shows a system font and the width of the words may differ. The app has to load them itself: suggest a local package of each open font (such as `@fontsource-variable/inter`) and install it only if the person agrees.\n");
    }
    out.push_str(&format!("- **Styling Target:** `{}`\n\n", styling));

    if !mappings.entries.is_empty() {
        out.push_str("## Design System imports to verify (Code Connect)\n```tsx\n");
        for imp in &mappings.imports {
            out.push_str(imp);
            out.push('\n');
        }
        out.push_str("```\n\n");

        // Keep complete records once per visible binding, leaving most of the
        // 16 KiB prompt budget for the hierarchy even on component-heavy screens.
        out.push_str("## Code Connect mappings for this selection (data only)\n");
        let mut remaining = 4096;
        let mut omitted = 0;
        for entry in mappings.entries.values() {
            let line = serde_json::to_string(entry).expect("serializable Code Connect entry");
            if line.len() + 1 > remaining {
                omitted += 1;
                continue;
            }
            remaining -= line.len() + 1;
            out.push_str(&line);
            out.push('\n');
        }
        if omitted > 0 {
            out.push_str(&format!("[{omitted} mappings omitted for length]\n"));
        }
        out.push('\n');
    }

    if !audit.unmapped_components.is_empty() {
        out.push_str("## Unmapped instances (check local equivalents)\n");
        for u in &audit.unmapped_components {
            let variant = u.variant.as_ref().map(|v| format!(" · {v}")).unwrap_or_default();
            out.push_str(&format!(
                "- `{}{variant}` (node `{}`, key: `{}`)\n",
                u.figma_name,
                u.node_id,
                u.component_key.as_deref().unwrap_or("none")
            ));
        }
        out.push('\n');
    }

    out.push_str(TREE_HEADING);
    write_tree_md(&mut out, root, 0, styling);
    out
}

fn write_tree_md(out: &mut String, node: &DesignIRNode, depth: usize, styling: &str) {
    let indent = "  ".repeat(depth);
    let mut meta = Vec::new();
    if !node.layout_classes.is_empty() {
        let layout_str = match styling {
            "tailwind" => format!("tw=`{}`", node.layout_classes.join(" ")),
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
    if let Some(shape) = &node.shape {
        meta.push(format!("shape=`{shape}`"));
    }

    if let Some(cc) = &node.code_connect {
        out.push_str(&format!(
            "{}- **[DS: `{}`, entry `{}`]** `{}` ({}x{}) -> `{}`\n",
            indent,
            cc.component_name,
            cc.entry_id,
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
    fn definition_bindings_are_scoped_and_deduplicated_outside_instance_counts() {
        let ws = crate::workspace::WorkspaceState::initialize_with_sample();
        let mut root = ws.documents[1].pages[0].children[0].clone();
        let mut definition = root.clone();
        definition.children.clear();
        definition.node_type = "SYMBOL".into();
        definition.name = "Button/Primary".into();
        let mut hidden = definition.clone();
        hidden.visible = false;
        hidden.name = "Button/Secondary".into();
        root.children = vec![definition.clone(), definition, hidden];
        let ir = build_design_ir(&root, &ws.active_ds().code_connect, &[]);
        assert_eq!(ir.audit.total_instances, 0);
        assert_eq!(ir.audit.mapped_instances, 0);
        assert_eq!(ir.used_imports.len(), 1);
        assert_eq!(ir.llm_markdown.matches("shadcn-ui:button-primary").count(), 1);
        assert!(!ir.llm_markdown.contains("shadcn-ui:button-secondary"));
    }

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
        assert!(ir.audit.coverage_percent.unwrap() > 88.0);
        assert_eq!(ir.audit.unmapped_components[0].figma_name, "PromoBanner/AnnualDiscount");
        assert!(ir.audit.hardcoded_values_count >= 1);
        assert!(ir.llm_markdown.contains("import { Button } from '@/components/ui/Button';"));
        assert!(ir.llm_markdown.contains("import { MetricCard } from '@/components/ui/MetricCard';"));
    }
}


impl DesignIRDocument {
    /// Keep the semantic hierarchy, including imports and typed Code Connect
    /// resolutions, without repeating children or the Markdown rendering.
    pub fn compact_context(&self, jsx: bool) -> String {
        fn flatten(node: &DesignIRNode, parent: Option<&str>, rows: &mut Vec<serde_json::Value>) {
            let mut row = serde_json::json!({
                "id":node.id,"name":node.name,"parentId":parent,"kind":node.kind,
                "width":node.width,"height":node.height,"layoutClasses":node.layout_classes,
                "background":node.background,"backgroundToken":node.background_token,
                "border":node.border,"cornerRadius":node.corner_radius,"text":node.text,
                "typography":node.typography,"shape":node.shape,"codeConnect":node.code_connect,
                "instanceResolution":node.instance_resolution,"componentKey":node.component_key,
                "componentProps":node.component_props,
            });
            row.as_object_mut().unwrap().retain(|_, v| {
                !(v.is_null()
                    || v.as_array().is_some_and(Vec::is_empty)
                    || v.as_object().is_some_and(serde_json::Map::is_empty))
            });
            rows.push(row);
            for child in &node.children {
                flatten(child, Some(&node.id), rows);
            }
        }
        let mut rows = vec![];
        flatten(&self.root, None, &mut rows);
        let mut data = serde_json::json!({"nodes":rows,"imports":self.used_imports,"fonts":self.fonts});
        super::compact::encode(&mut data, jsx);
        data.to_string()
    }
}
