//! A bounded XPath subset. Propagating matching path prefixes down the tree keeps
//! descendant queries linear in the number of nodes even with nested matches.
use super::parser::{FigNode, ParsedFigDocument};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

static STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(/[/]?)([A-Za-z_]+|\*)(?:\[\s*@([a-zA-Z]+)\s*(<=|>=|!=|=|<|>)\s*(?:"([^"]*)"|'([^']*)'|(-?\d+(?:\.\d+)?))\s*\])?"#).unwrap()
});

struct Step<'a> {
    descendant: bool,
    kind: &'a str,
    attr: &'a str,
    op: &'a str,
    value: &'a str,
    number: Option<f64>,
}

impl Step<'_> {
    fn matches(&self, n: &FigNode) -> bool {
        if self.kind != "*" && !n.node_type.eq_ignore_ascii_case(self.kind) {
            return false;
        }
        let numeric = match self.attr {
            "" => return true,
            "width" => n.width,
            "height" => n.height,
            "x" => n.x,
            "y" => n.y,
            "opacity" => n.opacity,
            "radius" => n.corner_radius,
            key => {
                let actual = match key {
                    "name" => &n.name,
                    "id" => &n.id,
                    "type" => &n.node_type,
                    "text" => match &n.text {
                        Some(t) => &t.characters,
                        None => return false,
                    },
                    _ => return false,
                };
                return (actual == self.value) == (self.op == "=");
            }
        };
        let Some(target) = self.number else {
            return false;
        };
        match self.op {
            "=" => numeric == target,
            "!=" => numeric != target,
            "<" => numeric < target,
            ">" => numeric > target,
            "<=" => numeric <= target,
            ">=" => numeric >= target,
            _ => false,
        }
    }
}

fn parse(mut query: &str) -> Result<Vec<Step<'_>>, String> {
    let mut path = Vec::new();
    if query.is_empty() || query.len() > 2048 {
        return Err("Consulta vazia ou maior que 2.048 bytes.".into());
    }
    while !query.is_empty() {
        if path.len() == 32 {
            return Err("Limite de 32 passos por consulta.".into());
        }
        let caps = STEP
            .captures(query)
            .ok_or("Consulta inválida. Exemplo: //FRAME[@width < 300]/TEXT")?;
        let at = |i| caps.get(i).map_or("", |s| s.as_str());
        let attr = at(3);
        let op = at(4);
        let number = at(7).parse::<f64>().ok().filter(|f| f.is_finite());
        match attr {
            "" => (),
            "width" | "height" | "x" | "y" | "opacity" | "radius" if number.is_some() => (),
            "name" | "id" | "type" | "text" if matches!(op, "=" | "!=") && at(7).is_empty() => (),
            _ => return Err("Atributo, operador ou valor incompatível.".into()),
        }
        path.push(Step {
            descendant: at(1) == "//",
            kind: at(2),
            attr,
            op,
            number,
            value: if caps.get(5).is_some() { at(5) } else { at(6) },
        });
        query = &query[caps[0].len()..];
    }
    Ok(path)
}

pub fn summary(n: &FigNode) -> Value {
    json!({"nodeId": n.id, "type": n.node_type, "name": n.name, "x":n.x, "y":n.y, "width":n.width, "height":n.height})
}

pub fn query(
    doc: &ParsedFigDocument,
    expression: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    let steps = parse(expression)?;
    if !(1..=500).contains(&limit) {
        return Err("Escolha um limite de 1 a 500 resultados.".into());
    }
    let mut hits = Vec::new();
    let mut skipped = 0;
    let mut stack: Vec<_> = doc.pages.iter().rev().map(|page| (page, 1u64)).collect();
    while let Some((n, active)) = stack.pop() {
        let mut next = 0u64;
        for (i, step) in steps.iter().enumerate() {
            let bit = 1u64 << i;
            if active & bit == 0 {
                continue;
            }
            if step.descendant {
                next |= bit;
            }
            if step.matches(n) {
                next |= bit << 1;
            }
        }
        if next & (1 << steps.len()) != 0 {
            if skipped < offset {
                skipped += 1;
            } else if hits.len() == limit {
                return Ok(json!({"nodes":hits,"nextOffset":skipped + limit}));
            } else {
                hits.push(summary(n));
            }
        }
        if next != 0 {
            stack.extend(n.children.iter().rev().map(|child| (child, next)));
        }
    }
    Ok(json!({"nodes":hits, "nextOffset":Value::Null}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::shadcn_kit::{make_frame, make_text};
    use crate::workspace::WorkspaceState;

    #[test]
    fn paths_distinguish_children_from_descendants_and_page_results() {
        let mut ws = WorkspaceState::initialize_with_sample();
        let d = &mut ws.documents[1];
        let mut root = make_frame("a".into(), "d", "A/B", 0., 0., 200., 200., None, None);
        let mut sub = root.clone();
        sub.id = "b".into();
        sub.children.push(make_text(
            "c".into(),
            "d",
            "Label",
            "olá",
            20.,
            400,
            "#000000",
            None,
            50.,
            20.,
        ));
        root.children.push(sub);
        d.pages[0].children = vec![root];
        d.pages.truncate(1);
        assert_eq!(
            query(d, "//FRAME[@width < 300]//TEXT[@text='olá']", 0, 20).unwrap()["nodes"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            query(d, "//FRAME[@id='a']/TEXT", 0, 20).unwrap()["nodes"],
            json!([])
        );
        assert_eq!(
            query(d, "//FRAME[@name='A/B']", 0, 1).unwrap()["nextOffset"],
            1
        );
        assert_eq!(
            query(d, "//FRAME", 1, 1).unwrap()["nodes"][0]["nodeId"],
            "b"
        );
        for bad in [
            "",
            "//",
            "//FRAME[@height='x']",
            "//TEXT[@id>2]",
            "//FRAME/..",
            "//*junk",
            "//FRAME[1]",
        ] {
            assert!(query(d, bad, 0, 1).is_err());
        }
    }
}
