//! Design-only simulation. Build a proposal from the workspace's actual mappings,
//! then submit one editable frame to the live bridge only after ACP approval.
use crate::mcp_server::call_live_bridge;
use serde_json::{json, Value};

type Bridge<'a> = (&'a str, &'a str);

fn call((addr, token): Bridge<'_>, tool: &str, args: &Value) -> Result<Value, String> {
    let text = call_live_bridge(addr, token, tool, args)?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub(super) struct Draft {
    pub name: String,
    args: Value,
    destination: String,
    design_system: String,
}

impl Draft {
    pub fn summary(&self) -> Value {
        json!({"destino":self.destination,"designSystem":self.design_system,
            "tamanho":format!("{} × {} px", self.args["width"],self.args["height"])})
    }

    pub fn verified(&self, endpoint: Bridge<'_>, frame: &str) -> bool {
        let target=json!({"docId":self.args["docId"],"nodeId":frame});
        call(endpoint, "get_implementation_context", &target)
            .is_ok_and(|v| v["nodes"].as_array().is_some_and(|nodes| !nodes.is_empty()))
    }

    pub fn apply(&mut self, endpoint: Bridge<'_>) -> Result<String, String> {
        let mut args = self.args.clone();
        if args["docId"].is_null() {
            let doc = call(
                endpoint,
                "create_document",
                &json!({"name":"Rascunhos.fig","preset":"mobile"}),
            )?;
            args["docId"] = doc["docId"].clone();
            args["parentId"] = doc["pageId"].clone();
        }
        let created = call(endpoint, "compose_frame", &args)?;
        self.args["docId"] = args["docId"].clone();
        created["frameId"]
            .as_str()
            .map(str::to_owned)
            .ok_or("No frame id".into())
    }
}

fn title(request: &str) -> String {
    let request = request.trim();
    let quoted = request.split(['"', '“', '”']).nth(1);
    let mut rest = request;
    for prefix in [
        "crie ", "desenhe ", "monte ", "uma ", "um ", "nova ", "novo ", "tela ", "frame ",
        "mobile ", "de ", "para ",
    ] {
        if rest.to_lowercase().starts_with(prefix) {
            rest = rest[prefix.len()..].trim_start();
        }
    }
    let label = quoted.unwrap_or_else(|| rest.split(" com ").next().unwrap_or(rest));
    let name: String = label
        .chars()
        .filter(|c| !c.is_control() && *c != '`')
        .take(32)
        .collect();
    let mut chars = name.trim_matches([' ', '.', ',']).chars();
    chars
        .next()
        .map(|first| format!("{}{}", first.to_uppercase(), chars.as_str()))
        .unwrap_or_else(|| "Nova tela".into())
}

pub(super) fn prepare(prompt: &str, endpoint: Bridge<'_>) -> Result<Draft, String> {
    let request = prompt
        .strip_prefix("Pedido do usuário\n")
        .unwrap_or(prompt)
        .split("\n\n")
        .next()
        .unwrap_or_default();
    let target = prompt
        .lines()
        .find_map(|line| {
            serde_json::from_str::<Value>(line.strip_prefix("Figmify target: ")?).ok()
        })
        .unwrap_or_default();
    let docs = call(endpoint, "list_frames", &json!({}))?;
    let ds = call(endpoint, "get_active_design_system", &json!({}))?;
    let docs = docs.as_array().ok_or("Missing document list")?;
    let doc = docs
        .iter()
        .find(|d| d["docId"] == target["docId"] && d["role"] != "design_system")
        .or_else(|| docs.iter().find(|d| d["role"] == "screen"));
    let mut draft = compose(request, &ds);
    if ds["spec"] == "shadcn-registry" {
        if let Ok(sets) = call(endpoint, "list_component_sets", &json!({})) {
            if sets["componentSets"]
                .as_array()
                .is_some_and(|arr| !arr.is_empty())
            {
                draft.args["fillToken"] = json!("color/background");
                draft.args["modes"] = json!({ "Theme": "Dark", "Style": "Vega" });
            }
        }
    }
    if let Some(doc) = doc {
        let frames = doc["frames"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let frame = frames
            .iter()
            .find(|f| f["nodeId"] == target["nodeId"])
            .or_else(|| frames.first());
        let page = frame
            .map(|f| &f["pageId"])
            .unwrap_or(&doc["pages"][0]["pageId"]);
        if page.is_string() {
            draft.args["docId"] = doc["docId"].clone();
            draft.args["parentId"] = page.clone();
            draft.destination = doc["name"].as_str().unwrap_or("Canvas").to_string();
        }
    }
    Ok(draft)
}

fn compose(request: &str, ds: &Value) -> Draft {
    let label = title(request);
    let name = format!("Rascunho · {label}");
    let lower = request.to_lowercase();
    let dashboard = lower.contains("dashboard") || lower.contains("painel");
    let desktop = lower.contains("desktop") || (dashboard && !lower.contains("mobile"));
    use crate::editor::templates::{frame_spec, Layout};
    let kind = if dashboard {
        Layout::Dashboard
    } else if lower.contains("pix") || lower.contains("transfer") {
        Layout::Transfer
    } else if lower.contains("checkout") || lower.contains("pagamento") {
        Layout::Checkout
    } else if lower.contains("login") || lower.contains("entrar") || lower.contains("acesso") {
        Layout::Login
    } else {
        Layout::Form
    };
    let args = frame_spec(&name, &label, ds, kind, desktop);
    Draft {
        name,
        args,
        destination: "Novo documento · Rascunhos.fig".into(),
        design_system: ds["name"].as_str().unwrap_or("Design System").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proposal_uses_real_mappings_and_requested_title() {
        let ds = json!({"name":"Equipe","brandColor":"#D53700","codeConnect":{"entries":[{"componentName":"EquipeButton"},{"componentName":"EquipeInput"}]}});
        let draft = compose("Crie uma tela de login com e-mail e senha", &ds);
        assert_eq!(draft.name, "Rascunho · Login");
        assert_eq!(draft.args["width"], 390);
        let values = draft.args.to_string();
        for text in ["EquipeButton", "EquipeInput", "Entrar", "#D53700"] {
            assert!(values.contains(text));
        }
        let desktop = compose("Desenhe um dashboard chamado “Vendas”", &ds);
        assert_eq!(desktop.name, "Rascunho · Vendas");
        assert_eq!(desktop.args["width"], 960);
    }
}
