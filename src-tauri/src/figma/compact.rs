//! Page-local dictionaries. Intern the bodies first, so the frequency of a
//! style counts distinct consumers after deduplication, including templates.
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const INSTANCE: &[&str] = &[
    "id", "name", "parentId", "x", "y", "targetX", "targetY", "text",
];
const STYLE: &[&str] = &[
    "layout",
    "layoutClasses",
    "autoLayout",
    "fills",
    "strokes",
    "effects",
    "textStyle",
    "typography",
    "background",
    "border",
];

fn split(node: Value) -> (Value, Value) {
    let Value::Object(mut body) = node else {
        unreachable!()
    };
    if body.get("text").is_some_and(Value::is_object) {
        let Value::Object(mut text) = body.remove("text").unwrap() else {
            unreachable!()
        };
        for key in ["characters", "styledSegments"] {
            if let Some(v) = text.remove(key) {
                body.entry("text").or_insert_with(|| json!({}))[key] = v;
            }
        }
        body.insert("textStyle".into(), Value::Object(text));
    }
    let mut instance = Map::new();
    for key in INSTANCE {
        if let Some(value) = body.remove(*key) {
            instance.insert(key.to_string(), value);
        }
    }
    (Value::Object(instance), Value::Object(body))
}

fn named(style: &Value) -> bool {
    style.get("styleName").is_some()
        || style.get("boundVariable").is_some_and(Value::is_string)
        || style.as_array().is_some_and(|a| a.iter().any(named))
}

pub(crate) fn encode(page: &mut Value, jsx: bool) {
    let Value::Array(nodes) = page["nodes"].take() else {
        unreachable!()
    };
    let mut rows: Vec<_> = nodes.into_iter().map(split).collect();
    let mut counts = HashMap::new();
    for (_, body) in &rows {
        *counts.entry(body.clone()).or_insert(0usize) += 1;
    }
    let mut ids = HashMap::new();
    let mut elements = Map::new();
    for (instance, body) in &mut rows {
        if counts[body] > 1 {
            let key = ids.entry(body.clone()).or_insert_with(|| {
                let id = format!("e{}", elements.len());
                elements.insert(id.clone(), body.take());
                id
            });
            instance["template"] = json!(key);
        } else if let Value::Object(fields) = body.take() {
            instance.as_object_mut().unwrap().extend(fields);
        }
    }
    let mut uses = HashMap::new();
    for row in elements.values().chain(rows.iter().map(|r| &r.0)) {
        for &key in STYLE {
            if let Some(v) = row.get(key) {
                *uses.entry((key, v.clone())).or_insert(0usize) += 1;
            }
        }
    }
    let mut styles = Map::new();
    let mut names = HashMap::new();
    for row in elements
        .values_mut()
        .chain(rows.iter_mut().map(|r| &mut r.0))
    {
        for &key in STYLE {
            let Some(v) = row.get_mut(key) else { continue };
            let signature = (key, v.clone());
            if uses[&signature] >= 2 || named(v) {
                let id = names.entry(signature).or_insert_with(|| {
                    let id = format!("s{}", styles.len());
                    styles.insert(id.clone(), v.take());
                    id
                });
                *v = json!({"style":id});
            }
        }
    }
    page["styles"] = Value::Object(styles);
    page["elements"] = Value::Object(elements);
    let nodes: Vec<_> = rows.into_iter().map(|r| r.0).collect();
    if jsx {
        page.as_object_mut().unwrap().remove("nodes");
        page["jsx"] = Value::String(design_jsx(&nodes, &page["elements"]));
    } else {
        page["nodes"] = Value::Array(nodes);
    }
}

// Each fragment stands on its own even if the parent was on a previous page.
// Attributes use JSON literals only. Never evaluate expressions from a design.
fn design_jsx(nodes: &[Value], elements: &Value) -> String {
    let mut out = String::from("<>");
    for node in nodes {
        let body = node["template"].as_str().map_or(node, |id| &elements[id]);
        let tag = match body["type"].as_str().or(body["kind"].as_str()) {
            Some("FRAME" | "frame") => "Frame",
            Some("INSTANCE" | "instance") => "Instance",
            Some("TEXT" | "text") => "Text",
            _ => "Layer",
        };
        out.push_str(&format!("<{tag}"));
        for (key, value) in node.as_object().unwrap() {
            let literal = value
                .to_string()
                .replace('<', "\\u003c")
                .replace('>', "\\u003e");
            out.push_str(&format!(" {key}={{{literal}}}"));
        }
        out.push_str("/>");
    }
    out.push_str("</>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_have_real_consumers_and_templates_ignore_only_instance_data() {
        let mut data = json!({"nodes":[
            {"id":"1","fills":[1],"text":{"characters":"hi","fontSize":12},"effects":[2]},
            {"id":"2","fills":[1],"text":{"characters":"ok","fontSize":12},"effects":[2]},
            {"id":"3","fills":[1],"layout":{"gap":2},"strokes":[{"boundVariable":"primary"}]}
        ]});
        let mut again = data.clone();
        encode(&mut data, false);
        encode(&mut again, false);
        assert_eq!(data, again);
        assert_eq!(data["elements"]["e0"]["effects"], json!([2]));
        assert_eq!(data["elements"]["e0"]["textStyle"]["fontSize"], 12);
        assert_eq!(data["nodes"][1]["text"]["characters"], "ok");
        assert_eq!(data["nodes"][2]["layout"]["gap"], 2);
        assert_eq!(data["styles"].as_object().unwrap().len(), 2);
        assert_eq!(data["nodes"][2]["fills"], data["elements"]["e0"]["fills"]);
    }
}
