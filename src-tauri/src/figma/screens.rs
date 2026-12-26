//! Which frames of a document are screens of the product, and which tokens those screens use. Files
//! published for others to copy bring a lot more: covers, instructions, whole color scales and pages
//! that only show the variants of a component.
use super::parser::{FigNode, Paint, ParsedFigDocument};
use super::tokens::normalize_css_var;
use std::collections::{HashMap, HashSet};

/// First words of pages and frames that hold artwork, credits or instructions.
const AROUND_THE_SCREENS: &[&str] = &[
    "cover", "capa", "thumbnail", "thumb", "miniatura", "license", "licence", "licença", "licenca", "readme",
    "leia-me", "intro", "introdução", "introducao", "changelog", "credits", "créditos", "creditos",
];

/// First words of pages that document the Design System.
const DOCUMENTATION: &[&str] = &[
    "color", "colors", "colour", "colours", "cor", "cores", "typography", "tipografia", "text", "shadow",
    "shadows", "sombras", "effects", "efeitos", "icon", "icons", "ícones", "icones", "logo", "logos", "brand",
    "marca", "foundation", "foundations", "fundamentos", "style", "styles", "estilos", "styleguide", "token",
    "tokens", "variables", "variáveis", "grid", "spacing", "espaçamento", "component", "components",
    "componente", "componentes", "library", "biblioteca", "documentation", "documentação",
];

/// Pages named like this hold the screens, whatever the other pages have.
const SCREEN_PAGES: &[&str] = &["pages", "páginas", "paginas", "screens", "telas", "views", "examples", "exemplos"];

fn starts_with_word(name: &str, words: &[&str]) -> bool {
    let name = name.to_lowercase();
    let name = name.trim_start_matches(|c: char| !c.is_alphanumeric());
    words.iter().any(|word| {
        name.strip_prefix(word)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    })
}

/// The same sizes that `src/lib/startScreen.ts` accepts.
fn is_screen_sized(node: &FigNode) -> bool {
    let (width, height) = (node.width, node.height);
    if (320.0..=480.0).contains(&width) {
        height >= 560.0
    } else if (600.0..1024.0).contains(&width) {
        height >= 600.0
    } else {
        (1024.0..=1920.0).contains(&width) && height >= 600.0
    }
}

fn has_components(node: &FigNode) -> bool {
    node.visible && (node.node_type == "INSTANCE" || node.children.iter().any(has_components))
}

fn frames(page: &FigNode) -> impl Iterator<Item = &FigNode> {
    page.children.iter().filter(|frame| {
        frame.visible
            && frame.node_type == "FRAME"
            && is_screen_sized(frame)
            && !starts_with_word(&frame.name, AROUND_THE_SCREENS)
    })
}

/// The screens in the order of the file. Empty when nothing looks like one, as in a library.
pub fn screens(doc: &ParsedFigDocument) -> Vec<&FigNode> {
    let named: Vec<_> = doc
        .pages
        .iter()
        .filter(|page| starts_with_word(&page.name, SCREEN_PAGES))
        .flat_map(frames)
        .collect();
    if !named.is_empty() {
        return named;
    }
    let others: Vec<_> = doc
        .pages
        .iter()
        .filter(|page| {
            !starts_with_word(&page.name, AROUND_THE_SCREENS) && !starts_with_word(&page.name, DOCUMENTATION)
        })
        .flat_map(frames)
        .collect();
    // Frames drawn without any component next to others that have them are usually sketches.
    let (built, plain): (Vec<_>, Vec<_>) = others.into_iter().partition(|frame| has_components(frame));
    if built.is_empty() { plain } else { built }
}

/// The variables and styles, by the name they have in a stylesheet, that are seen in the screens.
pub fn tokens_in_use(documents: &[ParsedFigDocument]) -> HashSet<String> {
    let mut used = HashSet::new();
    for doc in documents {
        let names: HashMap<&str, &str> =
            doc.variables.iter().map(|variable| (variable.id.as_str(), variable.name.as_str())).collect();
        let mut add = |reference: &str| {
            used.insert(normalize_css_var(names.get(reference).copied().unwrap_or(reference)));
        };
        let mut pending = screens(doc);
        while let Some(node) = pending.pop() {
            if !node.visible {
                continue;
            }
            pending.extend(&node.children);
            node.bound_variables.values().for_each(|name| add(name));
            node.color_styles.iter().for_each(|name| add(name));
            let paints = node.fills.iter().chain(&node.strokes);
            paints
                .filter(|paint: &&Paint| paint.visible)
                .filter_map(|paint| paint.bound_variable.as_deref())
                .for_each(&mut add);
            let shared = node.text.as_ref().and_then(|text| text.shared_style.as_ref());
            if let Some(name) = shared.and_then(|style| style.name.as_deref()) {
                add(name);
            }
        }
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::parser::RawFigmaVariable;
    use serde_json::json;

    fn node(kind: &str, name: &str, size: (f64, f64), children: Vec<FigNode>) -> FigNode {
        static BLANK: std::sync::LazyLock<FigNode> = std::sync::LazyLock::new(|| {
            crate::workspace::WorkspaceState::initialize_with_sample().documents[1].pages[0].children[0].shell()
        });
        let mut node = BLANK.clone();
        (node.id, node.name, node.node_type) = (name.into(), name.into(), kind.into());
        (node.width, node.height) = size;
        (node.instance_ref, node.text) = (None, None);
        (node.fills, node.strokes, node.children) = (vec![], vec![], children);
        node.bound_variables.clear();
        node
    }

    fn doc(pages: Vec<(&str, Vec<FigNode>)>) -> ParsedFigDocument {
        let mut doc = crate::workspace::WorkspaceState::initialize_with_sample().documents[1].without_content();
        doc.variables.clear();
        doc.pages = pages.into_iter().map(|(name, frames)| node("CANVAS", name, (0.0, 0.0), frames)).collect::<Vec<_>>().into();
        doc
    }

    fn screen(name: &str) -> FigNode {
        node("FRAME", name, (1440.0, 900.0), vec![node("INSTANCE", "Button", (80.0, 32.0), vec![])])
    }

    fn names(doc: &ParsedFigDocument) -> Vec<&str> {
        screens(doc).into_iter().map(|frame| frame.name.as_str()).collect()
    }

    #[test]
    fn a_published_file_has_fewer_screens_than_large_frames() {
        let mut hidden = screen("Old");
        hidden.visible = false;
        let published = doc(vec![
            ("Material Dashboard", vec![screen("Cover")]),
            ("• Colors", vec![screen("Colors")]),
            ("• Tables", vec![screen("Tables")]),
            ("Pages", vec![screen("Dashboard"), hidden, screen("Sign In"), node("FRAME", "Tooltip", (120.0, 40.0), vec![])]),
        ]);
        assert_eq!(names(&published), ["Dashboard", "Sign In"]);
    }

    #[test]
    fn other_files_show_the_frames_built_with_components() {
        let sketch = node("FRAME", "Sketch", (1440.0, 900.0), vec![]);
        let file = doc(vec![("Colors", vec![screen("Palette")]), ("App", vec![sketch.clone(), screen("Home")])]);
        assert_eq!(names(&file), ["Home"]);
        assert_eq!(names(&doc(vec![("Page 1", vec![sketch])])), ["Sketch"]);
        assert!(names(&doc(vec![("Components", vec![screen("Buttons")])])).is_empty());
    }

    #[test]
    fn a_word_is_not_the_start_of_another() {
        assert!(starts_with_word("• Cores", DOCUMENTATION));
        assert!(!starts_with_word("Corretores", DOCUMENTATION));
        assert!(!starts_with_word("Covered plans", AROUND_THE_SCREENS));
    }

    #[test]
    fn only_what_the_screens_show_is_in_use() {
        let paint = |variable: &str, visible: bool| -> Paint {
            serde_json::from_value(json!({
                "paintType": "SOLID", "visible": visible, "opacity": 1.0, "color": null,
                "imageHash": null, "boundVariable": variable,
            })).unwrap()
        };
        let mut layer = node("RECTANGLE", "Card", (10.0, 10.0), vec![]);
        layer.fills = vec![paint("1:1", true), paint("Not/Painted", false)];
        layer.color_styles = vec!["Gray/100".into()];
        layer.bound_variables.insert("cornerRadius".into(), "Radius/md".into());
        let mut hidden = node("RECTANGLE", "Hidden", (10.0, 10.0), vec![]);
        hidden.color_styles = vec!["Red/500".into()];
        let mut home = screen("Home");
        home.children.extend([layer.clone(), hidden]);
        home.children.last_mut().unwrap().visible = false;
        layer.color_styles = vec!["Blue/50".into()];
        let mut palette = screen("Palette");
        palette.children.push(layer);

        let mut file = doc(vec![("Colors", vec![palette]), ("Pages", vec![home])]);
        file.variables = vec![RawFigmaVariable {
            id: "1:1".into(), doc_id: file.id.clone(), name: "Surface/Default".into(), collection_id: "c".into(),
            collection_name: "Tokens".into(), value_type: "COLOR".into(), value: json!("#fff"),
            mode_values: HashMap::new(), alias_target: None, color_formulas: Default::default(),
        }];
        let mut used: Vec<_> = tokens_in_use(&[file]).into_iter().collect();
        used.sort();
        assert_eq!(used, ["--gray-100", "--radius-md", "--surface-default"]);
    }
}
