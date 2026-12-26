//! Deterministic Auto Layout engine powered by `taffy` (Flexbox / CSS Grid in pure Rust).
//!
//! Ensures computed `(x, y, width, height)` bounding boxes stay identical across the
//! DOM/SVG renderer (Level 1), Skia/CanvasKit renderer (Level 2), Devin MCP edits,
//! and `.fig` round-trip export.

use crate::figma::parser::{AutoLayout, FigNode, ParsedFigDocument};
use taffy::prelude::*;

/// Recompute every Auto Layout subtree across all pages of a document.
pub fn recompute_document_layouts(doc: &mut ParsedFigDocument) {
    for i in 0..doc.pages.len() {
        let mut page = doc.pages[i].clone();
        layout_children(&mut page);
        if page != doc.pages[i] {doc.pages[i] = page;}
    }
}

fn layout_children(node: &mut FigNode) {
    for i in 0..node.children.len() {
        let mut child = node.children[i].clone();
        recompute_node_layout(&mut child);
        if child != node.children[i] {node.children[i] = child;}
    }
}

/// Recompute Auto Layout for `node` and any Auto Layout descendants.
pub fn recompute_node_layout(node: &mut FigNode) {
    if node.auto_layout.is_none() {
        layout_children(node);
        return;
    }

    // For an Auto Layout root, build a complete Taffy tree for the entire subtree so
    // nested Auto Layout containers hug/fill cooperatively in a single layout pass.
    let mut tree: TaffyTree<()> = TaffyTree::new();
    // Design coordinates are fractional. Pixel snapping here moves evenly
    // spaced siblings whenever an unrelated edit triggers another layout.
    tree.disable_rounding();
    let mut node_map: Vec<(NodeId, Vec<usize>)> = Vec::new();
    let root_tid = build_taffy_subtree(&mut tree, node, None, &mut vec![], &mut node_map);

    let avail_w = match node.auto_layout.as_ref().map(|a| a.mode.as_str()) {
        Some("HORIZONTAL" | "GRID") => {
            if node
                .auto_layout
                .as_ref()
                .map(|a| a.primary_sizing == "FIXED")
                .unwrap_or(true)
            {
                AvailableSpace::Definite(node.width.max(1.0) as f32)
            } else {
                AvailableSpace::MaxContent
            }
        }
        Some("VERTICAL") => {
            if node
                .auto_layout
                .as_ref()
                .map(|a| a.counter_sizing == "FIXED")
                .unwrap_or(true)
            {
                AvailableSpace::Definite(node.width.max(1.0) as f32)
            } else {
                AvailableSpace::MaxContent
            }
        }
        _ => AvailableSpace::Definite(node.width.max(1.0) as f32),
    };

    let avail_h = match node.auto_layout.as_ref().map(|a| a.mode.as_str()) {
        Some("VERTICAL") => {
            if node
                .auto_layout
                .as_ref()
                .map(|a| a.primary_sizing == "FIXED")
                .unwrap_or(true)
            {
                AvailableSpace::Definite(node.height.max(1.0) as f32)
            } else {
                AvailableSpace::MaxContent
            }
        }
        Some("HORIZONTAL" | "GRID") => {
            if node
                .auto_layout
                .as_ref()
                .map(|a| a.counter_sizing == "FIXED")
                .unwrap_or(true)
            {
                AvailableSpace::Definite(node.height.max(1.0) as f32)
            } else {
                AvailableSpace::MaxContent
            }
        }
        _ => AvailableSpace::Definite(node.height.max(1.0) as f32),
    };

    if tree
        .compute_layout(
            root_tid,
            Size {
                width: avail_w,
                height: avail_h,
            },
        )
        .is_ok()
    {
        apply_taffy_results(&tree, node, &node_map);
    }

    // Recompute internal Auto Layout for any children excluded from the parent stack flow
    // (e.g., ABSOLUTE-positioned DS components like a Button whose own Label is centered via Auto Layout).
    recompute_skipped_descendants(node);
}

fn recompute_skipped_descendants(node: &mut FigNode) {
    for i in 0..node.children.len() {
        let mut child = node.children[i].clone();
        if !child.visible {continue;}
        if child.layout_positioning == "ABSOLUTE" {
            recompute_node_layout(&mut child);
        } else if node.auto_layout.is_some() {
            recompute_skipped_descendants(&mut child);
        }
        if child != node.children[i] {node.children[i] = child;}
    }
}

fn build_taffy_subtree(
    tree: &mut TaffyTree<()>,
    node: &FigNode,
    parent: Option<&FigNode>,
    path: &mut Vec<usize>,
    node_map: &mut Vec<(NodeId, Vec<usize>)>,
) -> NodeId {
    let mut style = fig_node_to_taffy_style(node, parent.and_then(|p| p.auto_layout.as_ref()));
    apply_grid_style(&mut style, node, parent);

    let child_ids: Vec<NodeId> = if node.auto_layout.is_some() {
        node.children
            .iter()
            .enumerate()
            .filter(|(_, c)| c.visible && c.layout_positioning != "ABSOLUTE")
            .map(|(idx, child)| {
                path.push(idx);
                let cid = build_taffy_subtree(tree, child, Some(node), path, node_map);
                path.pop();
                cid
            })
            .collect()
    } else {
        Vec::new()
    };

    let tid = if child_ids.is_empty() {
        tree.new_leaf(style).expect("taffy new_leaf")
    } else {
        tree.new_with_children(style, &child_ids)
            .expect("taffy new_with_children")
    };

    node_map.push((tid, path.clone()));
    tid
}

fn fig_node_to_taffy_style(node: &FigNode, parent_al: Option<&AutoLayout>) -> Style {
    let mut style = Style::default();

    // Estimate intrinsic size for TEXT nodes if dimensions are missing or very small
    let (intrinsic_w, intrinsic_h) = estimate_node_size(node);

    if let Some(al) = &node.auto_layout {
        let is_row = matches!(al.mode.as_str(), "HORIZONTAL" | "GRID");
        style.display = Display::Flex;
        style.flex_direction = if is_row {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        };
        style.flex_wrap = if al.wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        };
        style.gap = Size {
            width: LengthPercentage::Length(al.spacing.max(0.0) as f32),
            height: LengthPercentage::Length(al.spacing.max(0.0) as f32),
        };
        style.padding = Rect {
            top: LengthPercentage::Length(al.padding_top.max(0.0) as f32),
            right: LengthPercentage::Length(al.padding_right.max(0.0) as f32),
            bottom: LengthPercentage::Length(al.padding_bottom.max(0.0) as f32),
            left: LengthPercentage::Length(al.padding_left.max(0.0) as f32),
        };
        style.justify_content = Some(match al.primary_align.as_str() {
            "CENTER" => JustifyContent::Center,
            "MAX" => JustifyContent::FlexEnd,
            "SPACE_BETWEEN" => JustifyContent::SpaceBetween,
            _ => JustifyContent::FlexStart,
        });
        style.align_items = Some(match al.counter_align.as_str() {
            "CENTER" => AlignItems::Center,
            "MAX" => AlignItems::FlexEnd,
            "STRETCH" => AlignItems::Stretch,
            _ => AlignItems::FlexStart,
        });

        // Resolve width & height sizing based on primary/counter sizing
        let (w_sizing, h_sizing) = if is_row {
            (al.primary_sizing.as_str(), al.counter_sizing.as_str())
        } else {
            (al.counter_sizing.as_str(), al.primary_sizing.as_str())
        };

        style.size.width = match w_sizing {
            "AUTO" => Dimension::Auto,
            "FILL" => {
                if parent_al.is_some() {
                    Dimension::Percent(1.0)
                } else {
                    Dimension::Length(intrinsic_w as f32)
                }
            }
            _ => Dimension::Length(intrinsic_w as f32),
        };
        style.size.height = match h_sizing {
            "AUTO" => Dimension::Auto,
            "FILL" => {
                if parent_al.is_some() {
                    Dimension::Percent(1.0)
                } else {
                    Dimension::Length(intrinsic_h as f32)
                }
            }
            _ => Dimension::Length(intrinsic_h as f32),
        };

        if let Some(pal) = parent_al.filter(|a| a.mode != "GRID") {
            let parent_is_row = pal.mode == "HORIZONTAL";
            if parent_is_row && w_sizing == "FILL" {
                style.flex_grow = 1.0;
                style.flex_basis = Dimension::Length(0.0);
                style.size.width = Dimension::Auto;
            } else if !parent_is_row && h_sizing == "FILL" {
                style.flex_grow = 1.0;
                style.flex_basis = Dimension::Length(0.0);
                style.size.height = Dimension::Auto;
            } else if !parent_is_row && w_sizing == "FILL" {
                style.align_self = Some(AlignSelf::Stretch);
                style.size.width = Dimension::Auto;
            } else if parent_is_row && h_sizing == "FILL" {
                style.align_self = Some(AlignSelf::Stretch);
                style.size.height = Dimension::Auto;
            }
        }
    } else {
        style.display = Display::Block;
        style.size = Size {
            width: Dimension::Length(intrinsic_w as f32),
            height: Dimension::Length(intrinsic_h as f32),
        };
        // Prevent flex parents from squashing fixed leaf nodes below their authored width/height
        style.flex_shrink = 0.0;
    }

    style
}

/// Estimate sensible dimensions for text and shape leaf nodes when authored dimensions are zero.
pub fn estimate_node_size(node: &FigNode) -> (f64, f64) {
    if node.node_type == "TEXT" {
        if let Some(ref ts) = node.text {
            let lines: Vec<&str> = ts.characters.split('\n').collect();
            let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1);
            let est_w = (max_chars as f64 * ts.font_size * 0.56).ceil().max(16.0);
            let line_h = ts.line_height.unwrap_or(ts.font_size * 1.35);
            let est_h = (lines.len().max(1) as f64 * line_h).ceil().max(ts.font_size);
            let w = if node.width > 1.0 { node.width } else { est_w };
            let h = if node.height > 1.0 { node.height } else { est_h };
            return (w, h);
        }
    }
    (node.width.max(1.0), node.height.max(1.0))
}

fn apply_taffy_results(
    tree: &TaffyTree<()>,
    root: &mut FigNode,
    node_map: &[(NodeId, Vec<usize>)],
) {
    for (tid, path) in node_map {
        let Ok(layout) = tree.layout(*tid) else {
            continue;
        };
        let Some(current) = path.iter().try_fold(&*root, |node, i| node.children.get(*i)) else {continue;};
        let x = if path.is_empty() {current.x} else {(layout.location.x as f64 * 100.0).round() / 100.0};
        let y = if path.is_empty() {current.y} else {(layout.location.y as f64 * 100.0).round() / 100.0};
        let w = ((layout.size.width as f64).max(1.0) * 100.0).round() / 100.0;
        let h = ((layout.size.height as f64).max(1.0) * 100.0).round() / 100.0;
        if (current.x,current.y,current.width,current.height) != (x,y,w,h) {
            if let Some(target) = get_node_by_path_mut(root, path) {
                target.x=x;
                target.y=y;
                target.width=w;
                target.height=h;
            }
        }
    }
}

fn get_node_by_path_mut<'a>(root: &'a mut FigNode, path: &[usize]) -> Option<&'a mut FigNode> {
    let mut cur = root;
    for &idx in path {
        cur = cur.children.get_mut(idx)?;
    }
    Some(cur)
}

fn apply_grid_style(style: &mut Style, node: &FigNode, parent: Option<&FigNode>) {
    use crate::figma::grid::{Kind, Track, LIMIT};
    fn template(tracks: &[Track]) -> Vec<TrackSizingFunction> {
        tracks
            .iter()
            .take(LIMIT)
            .map(|t| match t.kind {
                Kind::Flex => flex(t.value.max(0.001) as f32),
                Kind::Fixed => length(t.value.max(0.) as f32),
                Kind::Hug => max_content(),
            })
            .collect()
    }
    fn placement(
        tracks: &[Track],
        anchor: Option<&String>,
        count: u16,
        size: &mut Dimension,
    ) -> Line<GridPlacement> {
        let tracks = &tracks[..tracks.len().min(LIMIT)];
        let index = anchor.and_then(|id| tracks.iter().position(|t| &t.id == id));
        let count = count.clamp(1, LIMIT as u16);
        // Hug tracks need the child's authored size for the intrinsic pass.
        let area = if let Some(i) = index {
            &tracks[i..(i + count as usize).min(tracks.len())]
        } else {
            tracks
        };
        if !area.is_empty() && area.iter().all(|t| t.kind != Kind::Hug) {
            *size = auto();
        }
        Line {
            start: index.map_or_else(auto, |i| line((i + 1) as i16)),
            end: span(count),
        }
    }
    let is_grid = |n: &FigNode| n.auto_layout.as_ref().is_some_and(|a| a.mode == "GRID");
    if is_grid(node) {
        style.display = Display::Grid;
        style.align_items = Some(AlignItems::Stretch);
        style.justify_items = Some(JustifyItems::Stretch);
        if let Some(g) = node.grid.as_deref() {
            style.grid_template_columns = template(&g.columns);
            style.grid_template_rows = template(&g.rows);
            style.gap = Size {
                width: length(g.column_gap.max(0.) as f32),
                height: length(g.row_gap.max(0.) as f32),
            };
        }
    }
    if let Some(g) = parent
        .filter(|n| is_grid(n))
        .and_then(|n| n.grid.as_deref())
    {
        let cell = node.grid.as_deref();
        style.grid_column = placement(
            &g.columns,
            cell.and_then(|c| c.column_anchor.as_ref()),
            cell.map_or(1, |c| c.column_span),
            &mut style.size.width,
        );
        style.grid_row = placement(
            &g.rows,
            cell.and_then(|c| c.row_anchor.as_ref()),
            cell.map_or(1, |c| c.row_span),
            &mut style.size.height,
        );
    }
}
