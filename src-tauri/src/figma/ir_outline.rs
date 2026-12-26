//! Shorter descriptions of the IR for screens that do not fit in the request to the agent. A layer
//! is either described or counted as left out, and the text never stops in the middle of one.

use super::ir::{DesignIRDocument, DesignIRNode, IrSection, TREE_HEADING};
use super::parser::INSTANCE_LAYERS;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What the request to an agent that can read the rest over MCP may carry.
pub const PROMPT_LIMIT: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Detail {
    Full,
    /// Every layer is there, with repetitions described once.
    Summary,
    /// Some layers are only counted.
    Partial,
}

#[derive(Clone, Copy)]
struct Level {
    layout: bool,
    style: bool,
    /// Longest text, in characters.
    text: usize,
    depth: usize,
}

pub fn for_prompt(ir: &DesignIRDocument, limit: usize) -> (String, Detail) {
    if ir.llm_markdown.len() <= limit {
        return (ir.llm_markdown.clone(), Detail::Full);
    }
    let mut out = header(ir, limit / 2);
    let sections = sections(&ir.root);
    out.push_str("## Sections\n");
    for section in sections.iter().filter(|section| section.layers > 1) {
        let _ = writeln!(out, "- `{}` #{} ({}x{}, {} layers)", one_line(&section.name, 80), section.id,
            section.width as i32, section.height as i32, section.layers);
    }
    out.push_str("\n## Layer structure\n`×N` is a layer repeated N times and described once. After it, each repetition has only the values that change, in the order of the layers.\n");

    let root = Run { layers: vec![summarize(&ir.root)], between: None };
    let whole = usize::MAX;
    let levels = [
        Level { layout: true, style: true, text: 200, depth: whole },
        Level { layout: true, style: false, text: 120, depth: whole },
        Level { layout: false, style: false, text: 60, depth: whole },
    ];
    for level in levels {
        let summary = tree(&root, level);
        if out.len() + summary.len() <= limit {
            // Dropping styles can free enough space to restore longer labels and body copy.
            if level.text < levels[0].text && summary.contains('…') {
                let longer = tree(&root, Level { text: levels[0].text, ..level });
                if out.len() + longer.len() <= limit {
                    return (out + &longer, Detail::Summary);
                }
            }
            return (out + &summary, Detail::Summary);
        }
    }
    for depth in (0..height(&ir.root)).rev() {
        let tree = tree(&root, Level { depth, ..levels[2] });
        if out.len() + tree.len() <= limit {
            return (out + &tree, Detail::Partial);
        }
    }
    (whole_lines(&out, limit), Detail::Partial)
}

/// The parts to implement one at a time: the children of the frame, opening the ones that hold most of it.
pub fn sections(root: &DesignIRNode) -> Vec<IrSection> {
    let mut found: Vec<&DesignIRNode> = root.children.iter().collect();
    let total = layers(root);
    while let Some((at, largest)) = found.iter().enumerate().max_by_key(|(_, node)| layers(node)) {
        let largest = *largest;
        let opened = found.len() - 1 + largest.children.len();
        if largest.children.is_empty() || opened > 12 || (found.len() > 2 && layers(largest) * 3 < total) {
            break;
        }
        found.splice(at..=at, &largest.children);
    }
    found.iter().map(|node| IrSection {
        id: node.id.clone(),
        name: node.name.clone(),
        width: node.width,
        height: node.height,
        layers: layers(node),
    }).collect()
}

fn layers(node: &DesignIRNode) -> usize {
    1 + node.children.iter().map(layers).sum::<usize>()
}

fn height(node: &DesignIRNode) -> usize {
    node.children.iter().map(|child| 1 + height(child)).max().unwrap_or(0)
}

fn one_line(text: &str, limit: usize) -> String {
    let mut line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = line.char_indices().nth(limit) {
        line.truncate(end);
        line.push('…');
    }
    line
}

/// `text` up to the last line that fits, telling how many were left out.
fn whole_lines(text: &str, limit: usize) -> String {
    const NOTE: usize = 48;
    if text.len() <= limit {
        return text.into();
    }
    let mut out = String::new();
    let mut lines = text.lines();
    for line in lines.by_ref() {
        if out.len() + line.len() + 1 + NOTE > limit {
            let _ = writeln!(out, "[{} lines omitted for length]", lines.count() + 1);
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// What the full description says before the layers. Only its list of unmapped instances, the last
/// part, has no limit of its own.
fn header(ir: &DesignIRDocument, limit: usize) -> String {
    let text = ir.llm_markdown.split_once(TREE_HEADING).map_or("", |(header, _)| header);
    let mut out = whole_lines(text.trim_end(), limit);
    out.push_str("\n\n");
    out
}

fn tree(root: &Run<'_>, level: Level) -> String {
    let mut out = String::new();
    write_run(&mut out, root, 0, level);
    out
}

/// A drawing small enough to be an icon. Its vectors say nothing that its name does not.
fn is_icon(node: &DesignIRNode) -> bool {
    fn only_drawing(node: &DesignIRNode) -> bool {
        node.text.is_none() && node.code_connect.is_none() && node.children.iter().all(only_drawing)
    }
    !node.children.is_empty() && node.width.max(node.height) <= 32.0 && node.children.iter().all(only_drawing)
}

/// Build runs bottom-up once. Hashing a child again after grouping siblings would
/// double the work for every frame in a chain, even before trying shorter summaries.
struct Outline<'a> {
    node: &'a DesignIRNode,
    signature: u64,
    inside: Vec<Run<'a>>,
}

/// Neighbors with the same structure.
struct Run<'a> {
    layers: Vec<Outline<'a>>,
    /// The same simple layer between every two of them, such as a table divider.
    between: Option<Outline<'a>>,
}

fn summarize(node: &DesignIRNode) -> Outline<'_> {
    let inside = if is_icon(node) {
        Vec::new()
    } else {
        runs(node.children.iter().map(summarize).collect())
    };
    // The number of equal rows and their individual values belong to `facts`.
    let mut hash = DefaultHasher::new();
    node.kind.hash(&mut hash);
    node.text.is_some().hash(&mut hash);
    node.code_connect.as_ref().map(|cc| &cc.component_name).hash(&mut hash);
    inside.len().hash(&mut hash);
    for run in &inside {
        run.layers[0].signature.hash(&mut hash);
        run.between.as_ref().map(|line| line.signature).hash(&mut hash);
    }
    Outline { node, signature: hash.finish(), inside }
}

fn runs(children: Vec<Outline<'_>>) -> Vec<Run<'_>> {
    let mut pending = children.into_iter();
    let mut found = Vec::new();
    while let Some(first) = pending.next() {
        let rest = pending.as_slice();
        let same = rest.iter().take_while(|item| item.signature == first.signature).count();
        let pairs = match rest.first() {
            Some(line) if same == 0 && line.node.children.is_empty() && line.node.text.is_none() =>
                rest.chunks_exact(2).take_while(|pair|
                    pair[0].signature == line.signature && pair[1].signature == first.signature
                ).count(),
            _ => 0,
        };
        let mut layers = vec![first];
        let between = if pairs > 0 {
            let line = pending.next();
            layers.extend(pending.by_ref().take(2 * pairs - 1).step_by(2));
            line
        } else {
            layers.extend(pending.by_ref().take(same));
            None
        };
        found.push(Run { layers, between });
    }
    found
}

fn background(node: &DesignIRNode) -> Option<&String> {
    node.background_token.as_ref().or(node.background.as_ref())
}

/// What may change between layers of the same structure, always as many items for each structure.
fn facts(run: &[Outline<'_>], level: Level) -> Vec<String> {
    let each: Vec<Vec<String>> = run.iter().map(|layer| {
        let node = layer.node;
        let styled = |label: &str, value: Option<&String>| value.filter(|_| level.style).map(|value| format!("{label}`{value}`")).unwrap_or_default();
        // The size of a text or of a container follows the content. That of a bar in a chart is the data.
        let drawn = node.children.is_empty() && node.text.is_none();
        let mut own = vec![
            label(node, level),
            styled("", node.code_connect.as_ref().map(|cc| &cc.example_usage)),
            styled("bg=", background(node)),
            styled("font=", node.typography.as_ref()),
            styled("shape=", node.shape.as_ref()),
            if drawn { size(node) } else { String::new() },
        ];
        own.extend(layer.inside.iter().flat_map(|inside| facts(&inside.layers, level)));
        own
    }).collect();
    let mut out = vec![if run.len() > 1 { format!("×{}", run.len()) } else { String::new() }];
    out.extend((0..each[0].len()).map(|at| {
        if each.iter().all(|item| item[at] == each[0][at]) {
            each[0][at].clone()
        } else {
            each.iter().map(|item| shown(&item[at])).collect::<Vec<_>>().join(" | ")
        }
    }));
    out
}

fn shown(value: &str) -> &str {
    if value.is_empty() { "none" } else { value }
}

fn label(node: &DesignIRNode, level: Level) -> String {
    match &node.text {
        Some(text) => format!("\"{}\"", one_line(text, level.text)),
        None if is_default_name(&node.name) => String::new(),
        None => format!("`{}`", one_line(&node.name, level.text)),
    }
}

/// What Figma calls a layer that nobody named, such as "Frame 26".
fn is_default_name(name: &str) -> bool {
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    matches!(name, "Frame" | "Group" | "Rectangle" | "Ellipse" | "Vector" | "Path" | "Line" | "Polygon" | "Star" | "Union" | "Subtract" | "Intersect" | "Exclude")
}

fn size(node: &DesignIRNode) -> String {
    format!("{}x{}", node.width as i32, node.height as i32)
}

/// Layers inside an instance are reached through it.
fn short_id(node: &DesignIRNode) -> String {
    if node.children.is_empty() || node.id.contains(';') || node.id.starts_with(INSTANCE_LAYERS) { String::new() } else { format!(" #{}", node.id) }
}

fn write_run(out: &mut String, run: &Run<'_>, depth: usize, level: Level) {
    let group = &run.layers;
    let node = group[0].node;
    let indent = " ".repeat(depth);
    let kind = match &node.code_connect {
        Some(cc) => format!("[DS: `{}`]", cc.component_name),
        None if is_icon(node) => "ICON".into(),
        None => node.kind.clone(),
    };
    let _ = write!(out, "{indent}- {kind}");
    let label = label(node, level);
    if !label.is_empty() {
        let _ = write!(out, " {label}");
    }
    if level.style || node.text.is_none() {
        let _ = write!(out, " {}", size(node));
    }
    out.push_str(&short_id(node));
    if group.len() > 1 {
        let _ = write!(out, " ×{}", group.len());
    }
    if let Some(line) = run.between.as_ref().map(|line| line.node) {
        let _ = write!(out, " ({} {} {} between them)", line.kind, self::label(line, level), size(line));
    }
    if level.layout && !node.layout_classes.is_empty() {
        let _ = write!(out, " layout=`{}`", node.layout_classes.join(" "));
    }
    if level.style {
        if let Some(cc) = &node.code_connect {
            let _ = write!(out, " -> `{}`", cc.example_usage);
        }
        for (label, value) in [("bg", background(node)), ("font", node.typography.as_ref()), ("shape", node.shape.as_ref())] {
            if let Some(value) = value {
                let _ = write!(out, " {label}=`{value}`");
            }
        }
    }
    let inside = &group[0].inside;
    let hidden = depth == level.depth && !inside.is_empty();
    if hidden {
        let _ = write!(out, " [{} layers inside, not listed]", layers(node) - 1);
    }
    let changes = if group.len() > 1 && !hidden { changes(group, level) } else { Vec::new() };
    // Short values, such as the labels of an axis, stay with the layer.
    if inside.is_empty() && !changes.is_empty() {
        let _ = write!(out, ": {}", changes.join(" | "));
    }
    out.push('\n');
    if hidden {
        return;
    }
    for run in inside {
        write_run(out, run, depth + 1, level);
    }
    if !inside.is_empty() {
        for (node, change) in group.iter().zip(changes) {
            let _ = writeln!(out, "{indent} ×{} {change}", short_id(node.node));
        }
    }
}

/// For each repetition, the values that are not the same in all of them.
fn changes(group: &[Outline<'_>], level: Level) -> Vec<String> {
    let values: Vec<_> = group.iter().map(|node| facts(std::slice::from_ref(node), level)).collect();
    let changing: Vec<_> = (0..values[0].len()).filter(|&at| values.iter().any(|item| item[at] != values[0][at])).collect();
    if changing.is_empty() {
        return Vec::new();
    }
    values.iter().map(|item| changing.iter().map(|&at| shown(&item[at])).collect::<Vec<_>>().join(" · ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::ir::build_design_ir;
    use crate::figma::parser::FigNode;
    use serde_json::json;

    fn node(id: &str, kind: &str, name: &str, children: Vec<FigNode>) -> FigNode {
        static BLANK: std::sync::LazyLock<FigNode> = std::sync::LazyLock::new(|| {
            let mut frame = crate::workspace::WorkspaceState::initialize_with_sample().documents[1].pages[0].children[0].clone();
            frame.children.clear();
            frame
        });
        let mut node = BLANK.clone();
        node.id = id.into();
        node.node_type = kind.into();
        node.name = name.into();
        node.auto_layout = None;
        node.instance_ref = None;
        node.text = None;
        node.children = children;
        (node.width, node.height) = (400.0, 300.0);
        node
    }

    fn text(id: &str, characters: &str) -> FigNode {
        let mut node = node(id, "TEXT", characters, vec![]);
        node.text = Some(serde_json::from_value(json!({
            "characters": characters, "fontFamily": "Inter", "fontStyle": "Regular", "fontWeight": 400, "fontSize": 14.0,
            "lineHeight": 20.0, "letterSpacing": null, "textAlign": "LEFT", "styledSegments": [],
        })).unwrap());
        node
    }

    fn table(rows: usize) -> FigNode {
        let mut icon = node("1:9", "INSTANCE", "trash", vec![node("1:8", "VECTOR", "Vector", vec![])]);
        (icon.width, icon.height) = (16.0, 16.0);
        let mut lines = Vec::new();
        for i in 0..rows {
            if i > 0 {
                lines.push(node(&format!("3:{i}"), "LINE", "Divisória", vec![]));
            }
            let avatars = (0..=i % 3).map(|at| node(&format!("4:{i}{at}"), "ELLIPSE", "Avatar", vec![])).collect();
            lines.push(node(&format!("2:{i}"), "FRAME", "Linha", vec![
                text(&format!("5:{i}"), &format!("Pessoa {i}")),
                node(&format!("6:{i}"), "FRAME", "Equipe", avatars),
                icon.clone(),
            ]));
        }
        node("1:1", "FRAME", "Tela", vec![
            node("1:2", "FRAME", "Menu", vec![text("1:3", "Início"), text("1:4", "Conta")]),
            node("1:5", "FRAME", "Tabela", lines),
        ])
    }

    fn outline(frame: &FigNode, limit: usize) -> (String, Detail) {
        for_prompt(&build_design_ir(frame, &Default::default(), &[]), limit)
    }

    #[test]
    fn a_short_screen_is_sent_whole() {
        let (text, detail) = outline(&table(3), PROMPT_LIMIT);
        assert_eq!(detail, Detail::Full);
        assert!(text.contains(TREE_HEADING));
    }

    #[test]
    fn deeply_nested_frames_keep_the_last_layer_in_the_summary() {
        let mut frame = text("2:1", &format!("Última camada {}", "x".repeat(PROMPT_LIMIT)));
        for depth in 1..=30 {
            frame = node(&format!("1:{depth}"), "FRAME", "Container", vec![frame]);
        }
        let (summary, detail) = outline(&frame, PROMPT_LIMIT);
        assert_eq!(detail, Detail::Summary);
        assert!(summary.len() <= PROMPT_LIMIT);
        let (_, tree) = summary.split_once("## Layer structure\n").unwrap();
        assert_eq!(tree.matches("`Container`").count(), 30);
        assert!(summary.contains("Última camada"));
    }

    #[test]
    fn repetitions_are_described_once_with_the_values_that_change() {
        let (text, detail) = outline(&table(60), 8_000);
        assert_eq!(detail, Detail::Summary, "{text}");
        assert!(text.contains("- `Tabela` #1:5 (400x300, "), "{text}");
        assert_eq!(text.matches("`Linha`").count(), 1, "{text}");
        assert!(text.contains("#2:0 ×60 (LINE `Divisória` 400x300 between them)"), "{text}");
        assert!(text.contains("- ICON `trash` 16x16"));
        assert!(!text.contains("VECTOR"));
        for i in 0..60 {
            assert!(text.contains(&format!("× #2:{i} \"Pessoa {i}\"")), "{text}");
        }
        assert!(text.contains("× #2:2 \"Pessoa 2\" · ×3"), "{text}");
    }

    #[test]
    fn summaries_keep_long_copy_when_there_is_space_after_dropping_styles() {
        let copy = "Uma descrição que ocupa mais de uma linha e precisa aparecer por inteiro mesmo quando a estrutura de uma tela pede um resumo mais curto.";
        let mut frame = table(60);
        frame.children.insert(0, text("8:1", copy));
        let mut ir = build_design_ir(&frame, &Default::default(), &[]);
        for (i, row) in ir.root.children[2].children.iter_mut().step_by(2).enumerate() {
            row.children[0].typography = Some(format!("Inter {}px weight 400 line-height 20px", 12 + i % 3));
        }
        let (summary, detail) = for_prompt(&ir, 5_500);
        assert_eq!(detail, Detail::Summary);
        assert!(summary.len() <= 5_500);
        assert!(summary.contains(copy));
    }

    #[test]
    fn the_description_ends_after_a_whole_layer_at_any_limit() {
        let mut frame = table(60);
        // Neighbors of different kinds cannot be grouped.
        for i in 0..400 {
            let kind = if i % 2 == 0 { "FRAME" } else { "GROUP" };
            frame.children.push(node(&format!("7:{i}"), kind, &format!("Seção {i} é única"), vec![text(&format!("8:{i}"), "Título")]));
        }
        for limit in [600, 1_500, 4_000, 9_000, 20_000] {
            let (text, detail) = outline(&frame, limit);
            assert_eq!(detail, Detail::Partial);
            assert!(text.len() <= limit, "{} > {limit}", text.len());
            assert!(text.ends_with('\n'));
            let last = text.lines().last().unwrap();
            assert!(last.ends_with("omitted for length]") || last.ends_with("not listed]"), "{last}");
        }
    }

    #[test]
    fn sections_open_the_containers_that_hold_most_of_the_screen() {
        let part = |id: usize| node(&format!("9:{id}"), "FRAME", &format!("Parte {id}"), vec![text(&format!("8:{id}"), "Título")]);
        let page = node("1:1", "FRAME", "Tela", vec![
            node("1:2", "FRAME", "Conteúdo", vec![node("1:3", "FRAME", "Área", (0..5).map(part).collect())]),
        ]);
        let ir = build_design_ir(&page, &Default::default(), &[]);
        assert!(ir.sections.is_empty(), "the whole screen fits in one request");
        let names: Vec<_> = sections(&ir.root).into_iter().map(|section| section.name).collect();
        assert_eq!(names, ["Parte 0", "Parte 1", "Parte 2", "Parte 3", "Parte 4"]);
    }
}
