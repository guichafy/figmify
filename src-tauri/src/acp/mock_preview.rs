//! A deterministic, offline demo. Render the same measured layers into inline HTML
//! and TSX. Never turn arbitrary Figma strings or lines in a user prompt into code.
use crate::figma::parser::{Effect, GradientStop};
use crate::mcp_server::{
    call_live_bridge, execute_mcp_tool_on_workspace, load_workspace_from_snapshot,
};
use serde_json::{json, Value};
use std::fmt::Write;
use std::path::Path;

const TOOL: &str = "get_implementation_context";
const MAX_LAYERS: usize = 128;

pub(super) fn fetch(selection: &Value, server: &Value) -> Result<Value, String> {
    let arg = |key: &str| {
        server["args"]
            .as_array()?
            .windows(2)
            .find(|pair| pair[0] == key)
            .and_then(|pair| pair[1].as_str())
    };
    let bridge = super::mock_agent::bridge(server);
    let mut snapshot = if bridge.is_none() {
        Some(load_workspace_from_snapshot(Path::new(
            arg("--snapshot").ok_or("Missing snapshot")?,
        ))?)
    } else {
        None
    };

    let mut nodes = Vec::new();
    let mut pending = Vec::new();
    loop {
        let args = json!({"docId":selection["docId"],"nodeId":selection["nodeId"],"limit":64,"offset":nodes.len()});
        let result = if let Some((addr, token)) = bridge {
            call_live_bridge(addr, token, TOOL, &args)?
        } else {
            execute_mcp_tool_on_workspace(snapshot.as_mut().ok_or("Missing snapshot")?, TOOL, &args)
                .0
        };
        let mut page = serde_json::from_str::<Value>(&result).map_err(|e| e.to_string())?;
        let layers = page["nodes"]
            .as_array_mut()
            .filter(|v| !v.is_empty())
            .ok_or("Empty selection")?;
        nodes.append(layers);
        if let Some(issues) = page["pending"].as_array_mut() {
            pending.append(issues);
        }
        if page["nextOffset"].is_null() || nodes.len() >= MAX_LAYERS {
            page["nodes"] = Value::Array(nodes);
            page["pending"] = Value::Array(pending);
            return Ok(page);
        }
    }
}

pub(super) fn review(context: &Value) -> String {
    let layers = context["nodes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mapped = layers
        .iter()
        .filter(|n| n["codeConnect"].is_object())
        .count();
    let issues = context["pending"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut text = format!(
        "Revisão local de {} de {} camadas do Figma. {} vínculos Code Connect e {} pendências no MCP.",
        layers.len(), context["totalNodes"], mapped, issues.len()
    );
    for issue in issues.iter().take(6) {
        let id = &issue["nodeId"];
        let layer = layers
            .iter()
            .find(|n| n["id"] == *id)
            .and_then(|n| n["name"].as_str())
            .unwrap_or("Camada");
        let name: String = layer
            .chars()
            .filter(|c| !c.is_control() && *c != '`')
            .take(80)
            .collect();
        let action = match issue["kind"].as_str() {
            Some("unmappedComponent") => "mapear o componente no Code Connect",
            Some("hardcodedColor") => "vincular a cor a um token",
            Some("unresolvedToken") => "revisar o vínculo do token",
            Some("missingVectorPath") => "conferir o vetor",
            Some("missingImage") => "recuperar o arquivo da imagem",
            _ => "revisar a camada",
        };
        let _ = write!(text, "\n• {name} · {action}");
    }
    text.push_str("\nO simulador usa os dados do design. Para procurar equivalentes no código, conecte o agente.");
    text
}

pub(super) struct Preview {
    pub name: String,
    pub html: String,
    pub tsx: String,
    pub summary: String,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('`', "&#96;")
}

fn hex(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        matches!(s.len(), 7 | 9)
            && s.starts_with('#')
            && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
    })
}

fn gradient(fill: &Value) -> Option<String> {
    let stops: Vec<GradientStop> =
        serde_json::from_value(fill.get("gradientStops")?.clone()).ok()?;
    let colors = stops
        .iter()
        .take(32)
        .map(|s| format!("{} {:.1}%", s.color.to_css(), s.position * 100.))
        .collect::<Vec<_>>()
        .join(", ");
    match fill["paintType"].as_str()? {
        "GRADIENT_LINEAR" => {
            let m = &fill["gradientTransform"];
            let angle = match (m[0].as_f64(), m[3].as_f64()) {
                (Some(x), Some(y)) => (y.atan2(x).to_degrees() + 90.).round(),
                _ => 135.,
            };
            Some(format!("linear-gradient({angle}deg, {colors})"))
        }
        "GRADIENT_RADIAL" | "GRADIENT_DIAMOND" => {
            Some(format!("radial-gradient(circle, {colors})"))
        }
        "GRADIENT_ANGULAR" => Some(format!("conic-gradient({colors})")),
        _ => None,
    }
}

// Emit only path commands and numbers. Never paste raw XML into either document.
fn paths(node: &Value) -> String {
    let mut svg = String::new();
    for path in node["vectorPaths"].as_array().into_iter().flatten() {
        let Some(d) = path["data"].as_str().filter(|s| {
            s.bytes()
                .all(|b| b.is_ascii_digit() || b"MmLlHhVvCcSsQqTtAaZzEe.,-+ ".contains(&b))
        }) else {
            continue;
        };
        let stroke = hex(&node["strokes"][0]["color"]).unwrap_or("none");
        let fill = if path["isStroke"] == true {
            "none"
        } else {
            hex(&node["fills"][0]["color"]).unwrap_or("none")
        };
        let width = node["strokeWeight"].as_f64().unwrap_or(1.);
        let _ = write!(
            svg,
            "<path d=\"{d}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{width}\"/>"
        );
    }
    svg
}

fn layer_style(node: &Value) -> Value {
    let px = |key: &str| format!("{}px", node[key].as_f64().unwrap_or_default());
    let mut style = json!({
        "position":"absolute","boxSizing":"border-box","left":px("targetX"),"top":px("targetY"),
        "width":px("width"),"height":px("height"),"borderRadius":px("cornerRadius"),
        "opacity":node["opacity"].as_f64().unwrap_or(1.0),
    });
    if node["type"] == "ELLIPSE" {
        style["borderRadius"] = json!("50%");
    }
    let turned = node["rotation"].as_f64().filter(|deg| *deg != 0.0).map(|deg| format!("rotate({deg}deg)"));
    let flipped = match node["mirror"].as_str() {
        Some("HORIZONTAL") => Some("translateX(100%) scaleX(-1)".to_string()),
        Some("VERTICAL") => Some("translateY(100%) scaleY(-1)".to_string()),
        _ => None,
    };
    if turned.is_some() || flipped.is_some() {
        style["transform"] = json!(turned.into_iter().chain(flipped).collect::<Vec<_>>().join(" "));
        style["transformOrigin"] = json!("0 0");
    }
    if node["vectorPaths"].is_array() {
        return style;
    }
    if let Some(effects) = node["effects"].as_array() {
        let shadows = effects
            .iter()
            .filter_map(|v| serde_json::from_value::<Effect>(v.clone()).ok())
            .filter_map(|e| {
                let inset = match e.effect_type.as_str() {
                    "DROP_SHADOW" => "",
                    "INNER_SHADOW" => "inset ",
                    _ => return None,
                };
                Some(format!(
                    "{inset}{}px {}px {}px {}px {}",
                    e.offset_x,
                    e.offset_y,
                    e.radius,
                    e.spread,
                    e.color?.to_css()
                ))
            })
            .collect::<Vec<_>>();
        if !shadows.is_empty() {
            style["boxShadow"] = json!(shadows.join(", "));
        }
    }
    if let Some(color) = hex(&node["strokes"][0]["color"]) {
        style["border"] = json!(format!("{} solid {color}", px("strokeWeight")));
    }
    let fill = hex(&node["fills"][0]["color"]);
    let text = &node["text"];
    if text.is_object() {
        style["color"] = json!(fill.unwrap_or("#20242C"));
        style["fontSize"] = json!(format!("{}px", text["fontSize"].as_f64().unwrap_or(14.)));
        style["fontWeight"] = json!(text["fontWeight"].as_u64().unwrap_or(400));
        style["whiteSpace"] = json!("pre-wrap");
        style["textAlign"] = json!(match text["textAlign"].as_str() {
            Some("CENTER") => "center",
            Some("RIGHT") => "right",
            _ => "left",
        });
        if let Some(line) = text["lineHeight"].as_f64() {
            style["lineHeight"] = json!(format!("{line}px"));
        }
        if let Some(font) = text["fontFamily"].as_str().filter(|s| {
            s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
        }) {
            style["fontFamily"] = json!(format!("{font}, sans-serif"));
        }
    } else if let Some(background) = gradient(&node["fills"][0]) {
        style["background"] = json!(background);
    } else if let Some(fill) = fill {
        style["background"] = json!(fill);
    }
    style
}

// React uses camelCase while the HTML inline style uses hyphenated CSS keys.
fn css(style: &Value) -> String {
    let mut result = String::new();
    for (key, value) in style.as_object().into_iter().flatten() {
        for ch in key.chars() {
            if ch.is_ascii_uppercase() {
                result.push('-');
            }
            result.push(ch.to_ascii_lowercase());
        }
        result.push(':');
        if let Some(text) = value.as_str() {
            result.push_str(text);
        } else {
            let _ = write!(result, "{value}");
        }
        result.push(';');
    }
    result
}

pub(super) fn render(context: Option<&Value>, prompt: &str) -> Preview {
    let target = context.map(|ctx| &ctx["target"]).unwrap_or(&Value::Null);
    let title = target["name"]
        .as_str()
        .or_else(|| {
            prompt
                .lines()
                .find_map(|line| line.strip_prefix("# Design IR: `")?.strip_suffix('`'))
        })
        .unwrap_or("Figmify");
    let name = format!(
        "Preview{}",
        title
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(64)
            .collect::<String>()
    );
    let dims = prompt.lines().find_map(|line| {
        line.strip_prefix("- **Dimensions:** `")?
            .strip_suffix("px`")?
            .split_once('x')
    });
    let width = target["width"]
        .as_f64()
        .or_else(|| dims?.0.parse::<u32>().ok().map(f64::from))
        .unwrap_or(440.);
    let height = target["height"]
        .as_f64()
        .or_else(|| dims?.1.parse::<u32>().ok().map(f64::from))
        .unwrap_or(240.);
    let root = json!({"position":"relative","overflow":"hidden","width":format!("{width}px"),"height":format!("{height}px"),"fontFamily":"system-ui, sans-serif"});
    let mut html = format!("<!doctype html><html><head><meta charset=\"utf-8\"></head><body style=\"margin:0\"><section style=\"{}\">\n",css(&root));
    let mut tsx = format!("// Figmify · Simulação local de camadas estáticas\nexport function {name}() {{\n  return (\n    <section style={{{root}}}>\n");
    let mut layer = |style: Value, label: &str, vector: String| {
        if !vector.is_empty() {
            let _ = writeln!(html, "<svg style=\"{}\">{vector}</svg>", css(&style));
            let paths = vector.replace("stroke-width=", "strokeWidth=");
            let _ = writeln!(tsx, "      <svg style={{{style}}}>{paths}</svg>");
            return;
        }
        let label = label.chars().take(2048).collect::<String>();
        let _ = writeln!(
            html,
            "<div style=\"{}\">{}</div>",
            css(&style),
            escape(&label)
        );
        let escaped = json!(label)
            .to_string()
            .replace('`', "\\u0060")
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        let _ = writeln!(tsx, "      <div style={{{style}}}>{{{escaped}}}</div>");
    };
    let summary = if let Some(context) = context {
        let layers = context["nodes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for node in layers {
            layer(
                layer_style(node),
                node["text"]["characters"].as_str().unwrap_or_default(),
                paths(node),
            );
        }
        format!("Simulação local com {} de {} camadas do Figma. Imagens, vetores e efeitos complexos podem diferir.", layers.len(),context["totalNodes"])
    } else {
        layer(
            json!({"padding":"24px","fontWeight":600,"fontSize":"20px","color":"#183753","background":"#E9EFFA"}),
            title,
            String::new(),
        );
        layer(
            json!({"padding":"24px","color":"#374358"}),
            "Selecione uma camada e conecte o MCP para visualizar as medidas reais.",
            String::new(),
        );
        "Simulação local sem medidas do MCP. A prévia abaixo é ilustrativa.".into()
    };
    html.push_str("</section></body></html>");
    tsx.push_str("    </section>\n  );\n}\n");
    Preview {
        name,
        html,
        tsx,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn untrusted_strings_stay_data_in_both_outputs() {
        let context = json!({
            "target":{"name":"24 – Café","width":400.25,"height":712},
            "nodes":[{"targetX":17.5,"targetY":32,"text":{"characters":"Café <script>```</script>{alert(1)}","fontFamily":"bad;url(x)"},"fills":[{"color":"#12A6F0"}]}],
            "totalNodes":1
        });
        let preview = render(Some(&context), "import '/tmp/untrusted'");
        assert_eq!(preview.name, "Preview24Caf");
        assert!(preview.html.contains("width:400.25px;"));
        assert!(preview.html.contains("left:17.5px;"));
        assert!(preview.html.contains("color:#12A6F0;"));
        assert!(preview.html.contains("Café &lt;script&gt;"));
        for text in [&preview.html, &preview.tsx] {
            for bad in ["<script>", "```", "url(", "untrusted"] {
                assert!(!text.contains(bad));
            }
        }
    }
}
