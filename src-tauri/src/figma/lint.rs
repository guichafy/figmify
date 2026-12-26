//! Read-only checks shared by the editor, MCP and headless CLI. Keep speculative
//! findings separate from measurements and never infer the colour of an image.
use super::parser::{find_node, FigNode, ParsedFigDocument};
use crate::workspace::web_app::color::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    #[default]
    Recommended,
    Strict,
    Accessibility,
}

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub node_id: String,
    pub name: String,
    pub rule: &'static str,
    pub severity: Severity,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap: Option<[f64; 2]>,
}

#[derive(Serialize, Default)]
pub struct Report {
    pub total: usize,
    pub findings: Vec<Finding>,
}

pub fn audit(
    doc: &ParsedFigDocument,
    node_id: Option<&str>,
    preset: Preset,
) -> Result<Report, String> {
    let mut report = Report::default();
    if let Some(id) = node_id {
        let node = find_node(doc, id).ok_or("Camada não encontrada.")?;
        report.visit(node, preset, None, 0, false);
    } else {
        for frame in doc.pages.iter().flat_map(|p| p.children.iter()) {
            report.visit(frame, preset, None, 0, false);
        }
    }
    report.findings.sort_by_key(|f| f.severity);
    Ok(report)
}

impl Report {
    fn add(
        &mut self,
        node: &FigNode,
        rule: &'static str,
        severity: Severity,
        message: impl Into<String>,
        snap: Option<[f64; 2]>,
    ) {
        self.total += 1;
        // Bound the IPC payload even on very large library files.
        if self.findings.len() >= 500 {
            if severity != Severity::Error {
                return;
            }
            let Some(replace) = self
                .findings
                .iter()
                .rposition(|f| f.severity != Severity::Error)
            else {
                return;
            };
            self.findings.remove(replace);
        }
        self.findings.push(Finding {
            node_id: node.id.clone(),
            name: node.name.chars().take(120).collect(),
            rule,
            severity,
            message: message.into(),
            snap,
        });
    }

    fn visit(
        &mut self,
        node: &FigNode,
        preset: Preset,
        background: Option<Color>,
        depth: usize,
        fixed: bool,
    ) {
        use Severity::*;
        let strict = preset == Preset::Strict;
        if !node.visible || node.opacity <= 0. {
            if strict {
                self.add(node, "no-hidden-layers", Info, "Camada oculta.", None);
            }
            return;
        }
        let background =
            background.filter(|_| matches!(node.blend_mode.as_str(), "NORMAL" | "PASS_THROUGH"));
        let painted = surface(node, background);
        if let Some(text) = node
            .text
            .as_ref()
            .filter(|t| !t.characters.trim().is_empty())
        {
            if text.font_size < 12. {
                self.add(
                    node,
                    "min-text-size",
                    Warning,
                    "Texto menor que 12 px. Confira a legibilidade.",
                    None,
                );
            }
            if let (Some(bg), Some(fg)) = (background, painted) {
                if node.fills.iter().any(|p| {
                    p.visible && p.opacity > 0. && p.color.as_ref().is_some_and(|c| c.a > 0.)
                }) && text.styled_segments.is_empty()
                {
                    let large = text.font_size >= 24.
                        || (text.font_weight >= 700 && text.font_size >= 14. * 96. / 72.);
                    let minimum = if large { 3.0 } else { 4.5 };
                    let ratio = fg.contrast(bg);
                    if ratio < minimum {
                        self.add(
                            node,
                            "color-contrast",
                            Error,
                            format!(
                                "Contraste estimado de {ratio:.2}∶1. Mínimo AA de {minimum}∶1."
                            ),
                            None,
                        );
                    }
                }
            }
        }
        let target = if strict { 44. } else { 24. };
        if node.interactions.iter().any(|link| {
            matches!(
                link.trigger.as_str(),
                "ON_CLICK" | "ON_PRESS" | "MOUSE_DOWN"
            )
        }) && node.width.min(node.height) < target
        {
            self.add(
                node,
                "touch-target-size",
                Warning,
                format!(
                    "Alvo menor que {target} × {target} px. Confira o espaçamento e as exceções."
                ),
                None,
            );
        }
        if preset != Preset::Accessibility {
            self.structure(node, depth, strict, fixed);
            if strict && depth == 0 {
                self.visual_patterns(node);
            }
        }
        let flow = node.auto_layout.as_ref().is_some_and(|a| a.mode != "NONE");
        let inner = if node.opacity < 1. || node.is_mask {
            None
        } else {
            painted
        };
        for child in &node.children {
            self.visit(
                child,
                preset,
                inner,
                depth + 1,
                fixed
                    || node.locked
                    || node.node_type == "INSTANCE"
                    || (flow && child.layout_positioning != "ABSOLUTE"),
            );
        }
    }

    fn structure(&mut self, n: &FigNode, depth: usize, strict: bool, fixed: bool) {
        use Severity::*;
        if n.node_type == "FRAME" {
            if n.children.is_empty()
                && n.fills.is_empty()
                && n.strokes.is_empty()
                && n.interactions.is_empty()
                && n.effects.is_empty()
            {
                self.add(
                    n,
                    "no-empty-frames",
                    Warning,
                    "Frame vazio e sem aparência.",
                    None,
                );
            }
            if n.children.len() >= 3
                && n.auto_layout.as_ref().is_none_or(|a| a.mode == "NONE")
                && !n.is_component_set
            {
                self.add(
                    n,
                    "prefer-auto-layout",
                    Info,
                    "Considere Auto Layout para organizar as camadas.",
                    None,
                );
            }
        }
        if [("fill", &n.fills), ("stroke", &n.strokes)]
            .iter()
            .any(|(key, paints)| {
                !n.bound_variables.contains_key(*key)
                    && paints.iter().any(|p| {
                        p.visible
                            && p.opacity > 0.
                            && p.paint_type == "SOLID"
                            && p.bound_variable.is_none()
                            && p.color.as_ref().is_some_and(|c| c.a > 0.)
                    })
            })
        {
            self.add(
                n,
                "no-hardcoded-colors",
                Warning,
                "Cor sólida sem vínculo com uma variável.",
                None,
            );
        }
        if !fixed && !n.locked && n.rotation == 0. && (n.x.fract() != 0. || n.y.fract() != 0.) {
            self.add(
                n,
                "pixel-perfect",
                Info,
                "Posição entre pixels inteiros.",
                Some([n.x.round(), n.y.round()]),
            );
        }
        if !strict {
            return;
        }
        if depth == 9 {
            self.add(
                n,
                "no-deeply-nested",
                Info,
                "Mais de oito níveis de camadas.",
                None,
            );
        }
        if n.node_type == "GROUP" {
            self.add(
                n,
                "no-groups",
                Info,
                "Considere um frame no lugar do grupo.",
                None,
            );
        }
        if n.name.split_once(' ').is_some_and(|(name, num)| {
            matches!(name, "Frame" | "Rectangle" | "Group" | "Text") && num.parse::<u32>().is_ok()
        }) {
            self.add(n, "no-default-names", Info, "Use um nome descritivo.", None);
        }
        let off_scale = |v: f64| v > 0. && (v % 4.).abs() > 0.001;
        if n.auto_layout.as_ref().is_some_and(|a| {
            [
                a.spacing,
                a.padding_left,
                a.padding_right,
                a.padding_top,
                a.padding_bottom,
            ]
            .into_iter()
            .any(off_scale)
        }) {
            self.add(
                n,
                "consistent-spacing",
                Info,
                "Espaçamento fora da escala de 4 px.",
                None,
            );
        }
        if n.corner_radii
            .unwrap_or([n.corner_radius; 4])
            .into_iter()
            .any(|v| off_scale(v) && v < n.width.min(n.height) / 2.)
        {
            self.add(
                n,
                "consistent-radius",
                Info,
                "Raio fora da escala de 4 px.",
                None,
            );
        }
    }

    fn visual_patterns(&mut self, root: &FigNode) {
        let total = root.width.max(0.) * root.height.max(0.);
        if total <= 0. {
            return;
        }
        // Estimate the union on a fixed grid so overlapping cards cannot inflate coverage.
        let mut coverage = [0u128; 128];
        let mut cards = 0;
        let mut stack = vec![(root, 0., 0., [0., 0., root.width, root.height])];
        while let Some((n, x, y, clip)) = stack.pop() {
            if !n.visible || n.opacity <= 0. {
                continue;
            }
            let [left, top, right, bottom] = [
                clip[0].max(x),
                clip[1].max(y),
                clip[2].min(x + n.width),
                clip[3].min(y + n.height),
            ];
            let bounds = if n.clips_content {
                [left, top, right, bottom]
            } else {
                clip
            };
            stack.extend(n.children.iter().map(|c| (c, x + c.x, y + c.y, bounds)));
            if right <= left || bottom <= top {
                continue;
            }
            if (right - left) * (bottom - top) >= total * 0.25
                && n.fills.iter().any(|p| {
                    p.visible
                        && p.opacity > 0.
                        && p.gradient_stops.len() >= 2
                        && p.gradient_stops.iter().all(|s| {
                            let c = &s.color;
                            c.a > 0. && c.b > 0.7 && c.b - c.g > 0.35 && c.b >= c.r
                        })
                        && p.gradient_stops.iter().any(|s| s.color.r > 0.4)
                })
            {
                self.add(
                    n,
                    "slop/purple-glow-gradient",
                    Severity::Info,
                    "Gradiente violeta dominante. Confira a identidade visual.",
                    None,
                );
            }
            let mut children: Vec<_> = n
                .children
                .iter()
                .filter(|c| c.visible && c.opacity > 0.)
                .collect();
            let card = |c: &FigNode| {
                matches!(c.node_type.as_str(), "FRAME" | "INSTANCE")
                    && c.width >= 80.
                    && c.height >= 80.
            };
            if children.len() == 3 {
                children.sort_by(|a, b| a.x.total_cmp(&b.x));
            }
            if children.len() == 3
                && !n.name.to_lowercase().contains("nav")
                && children.iter().all(|c| {
                    card(c)
                        && (c.y - children[0].y).abs() <= 1.
                        && c.width == children[0].width
                        && c.height == children[0].height
                        && c.children
                            .iter()
                            .any(|child| child.visible && child.text.is_some())
                        && c.children.iter().any(|child| {
                            child.visible
                                && matches!(child.node_type.as_str(), "VECTOR" | "INSTANCE")
                        })
                })
                && children
                    .windows(2)
                    .all(|pair| (pair[0].x - pair[1].x).abs() >= pair[0].width)
            {
                self.add(
                    n,
                    "slop/three-card-feature-row",
                    Severity::Info,
                    "Três cartões idênticos em linha. Revise a hierarquia.",
                    None,
                );
            }
            if n.id != root.id && card(n) && n.corner_radius >= 16. && !n.children.is_empty() {
                let cell = |v: f64, size: f64| (128. * v / size).round().clamp(0., 128.) as usize;
                let (l, r) = (cell(left, root.width), cell(right, root.width));
                if l < r {
                    let mask = (u128::MAX << l) & (u128::MAX >> (128 - r));
                    let mut added = false;
                    for row in &mut coverage[cell(top, root.height)..cell(bottom, root.height)] {
                        added |= *row & mask != mask;
                        *row |= mask;
                    }
                    cards += usize::from(added);
                }
            }
        }
        let occupied: u32 = coverage.iter().map(|row| row.count_ones()).sum();
        if cards >= 6 && occupied * 10 >= 128 * 128 * 6 {
            self.add(
                root,
                "slop/rounded-card-wall",
                Severity::Info,
                "Muitos cartões arredondados. Revise o agrupamento.",
                None,
            );
        }
    }
}

fn surface(n: &FigNode, below: Option<Color>) -> Option<Color> {
    let mut paints = n.fills.iter().filter(|p| p.visible && p.opacity > 0.);
    let Some(p) = paints.next() else { return below };
    if paints.next().is_some() || p.paint_type != "SOLID" {
        return None;
    }
    let mut rgba = p.color.clone()?;
    rgba.a *= p.opacity * n.opacity;
    let color = Color::parse(&rgba.to_hex())?;
    if rgba.a >= 1. {
        Some(color)
    } else {
        Some(color.over(below?))
    }
}

#[tauri::command]
pub(crate) async fn lint_frame(
    state: tauri::State<'_, crate::ManagedAppState>,
    doc_id: String,
    node_id: String,
    preset: Preset,
) -> crate::error::AppResult<Report> {
    use crate::error::AppError;
    let workspace = state.workspace.clone();
    tokio::task::spawn_blocking(move || {
        let ws = workspace.lock();
        let doc = ws
            .documents
            .iter()
            .find(|d| d.id == doc_id)
            .ok_or_else(|| AppError::NotFound("Documento não encontrado.".into()))?;
        audit(doc, Some(&node_id), preset).map_err(AppError::InvalidInput)
    })
    .await
    .map_err(|_| AppError::InvalidInput("Não foi possível verificar o frame.".into()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::shadcn_kit::{make_frame, make_text};

    fn rules(n: &FigNode, preset: Preset) -> Vec<&'static str> {
        let mut report = Report::default();
        report.visit(n, preset, None, 0, false);
        report.findings.iter().map(|f| f.rule).collect()
    }

    #[test]
    fn contrast_accounts_for_large_text_and_skips_unknown_backgrounds() {
        let mut frame = make_frame(
            "1".into(),
            "d",
            "Frame 1",
            0.,
            0.,
            160.,
            80.,
            Some("#ffffff"),
            None,
        );
        frame.children.push(make_text(
            "2".into(),
            "d",
            "Label",
            "text",
            14.,
            400,
            "#888888",
            None,
            80.,
            30.,
        ));
        assert_eq!(rules(&frame, Preset::Accessibility), ["color-contrast"]);
        frame.children[0].fills[0].opacity = 0.;
        assert!(rules(&frame, Preset::Accessibility).is_empty());
        frame.children[0].fills[0].opacity = 1.;
        frame.children[0].text.as_mut().unwrap().font_size = 24.;
        assert!(rules(&frame, Preset::Accessibility).is_empty());
        frame.children[0].text.as_mut().unwrap().font_size = 10.;
        frame.fills[0].paint_type = "IMAGE".into();
        assert_eq!(rules(&frame, Preset::Accessibility), ["min-text-size"]);
        assert!(rules(&frame, Preset::Strict).contains(&"no-default-names"));
        frame.children[0].visible = false;
        assert!(rules(&frame, Preset::Accessibility).is_empty());
    }

    #[test]
    fn only_unlocked_coordinates_get_fixes_and_patterns_are_advisory() {
        let mut frame = make_frame("1".into(), "d", "Home", 0., 0., 300., 200., None, None);
        let mut card = make_frame(
            "2".into(),
            "d",
            "Item",
            0.5,
            0.,
            96.,
            96.,
            Some("#aaaaaa"),
            Some("brand"),
        );
        card.corner_radius = 16.;
        card.children.push(make_text(
            "3".into(),
            "d",
            "X",
            "Label",
            13.,
            400,
            "#000000",
            Some("ink"),
            80.,
            30.,
        ));
        assert_eq!(rules(&card, Preset::Recommended), ["pixel-perfect"]);
        card.locked = true;
        assert!(rules(&card, Preset::Recommended).is_empty());
        frame.children = vec![card; 6];
        assert!(!rules(&frame, Preset::Strict).contains(&"slop/rounded-card-wall"));
        for (i, child) in frame.children.iter_mut().enumerate() {
            child.x = (i % 3 * 100) as f64;
            child.y = (i / 3 * 100) as f64;
        }
        assert!(rules(&frame, Preset::Strict).contains(&"slop/rounded-card-wall"));
        assert!(!rules(&frame, Preset::Recommended).contains(&"slop/rounded-card-wall"));
        frame.children[0].x = 320.;
        assert!(!rules(&frame, Preset::Strict).contains(&"slop/rounded-card-wall"));
    }
}
