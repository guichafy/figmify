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

    pub fn apply(&self, endpoint: Bridge<'_>) -> Result<String, String> {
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
            serde_json::from_str::<Value>(line.strip_prefix("FigForge target: ")?).ok()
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
    let width = if desktop { 960 } else { 390 };
    let x = if desktop { 514 } else { 24 };
    let w = if desktop { 394 } else { 342 };
    let brand = ds["brandColor"].as_str().unwrap_or("#7167EA");
    let company = ds["name"].as_str().unwrap_or("Design System");
    let entries = ds["codeConnect"]["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let component = |keywords: &[&str]| {
        entries
            .iter()
            .filter_map(|e| e["componentName"].as_str())
            .find(|name| keywords.iter().any(|key| name.to_lowercase().contains(key)))
    };
    let button = component(&["button", "btn"]);
    let input = component(&["input", "field"]);
    let card = component(&["card", "panel"]);

    let text = |name: &str, value: &str, x: i32, y: i32, size: i32, weight: i32, color: &str| json!({"nodeType":"TEXT","name":name,"text":value,"x":x,"y":y,"width":w,"height":size*3,"fontSize":size,"fontWeight":weight,"fillHex":color});
    let rect = |name: &str, x: i32, y: i32, width: i32, height: i32, radius: i32, color: &str| json!({"nodeType":"RECTANGLE","name":name,"x":x,"y":y,"width":width,"height":height,"cornerRadius":radius,"fillHex":color});
    let mut elements = vec![
        rect("Destaque", x, 46, 46, 5, 3, brand),
        text("Marca", company, x, 67, 14, 600, "#C0C6D4"),
        text("Título", &label, x, 110, 28, 700, "#FFFFFF"),
    ];
    if desktop {
        elements.push(rect("Painel", 24, 24, 430, 632, 26, "#1C202D"));
        elements.push(text(
            "Marca do produto",
            company,
            58,
            64,
            24,
            700,
            "#FFFFFF",
        ));
        for (i, h) in [84, 126, 105, 182, 216, 266].into_iter().enumerate() {
            elements.push(rect(
                "Indicador",
                58 + i as i32 * 62,
                592 - h,
                48,
                h,
                10,
                if i == 5 { brand } else { "#353C50" },
            ));
        }
    }
    let (subtitle, rows, cta) = if dashboard {
        (
            "Visão geral deste mês",
            [("Receita", "R$ 24.890,50"), ("Pedidos", "1.248 pedidos")],
            "Ver relatório",
        )
    } else if lower.contains("pix") || lower.contains("transfer") {
        (
            "Informe os dados da transferência.",
            [("Destinatário", "Chave Pix"), ("Valor", "R$ 0,00")],
            "Revisar transferência",
        )
    } else if lower.contains("checkout") || lower.contains("pagamento") {
        (
            "Revise os dados para concluir.",
            [
                ("Cartão", "0000 0000 0000 0000"),
                ("Titular", "Nome no cartão"),
            ],
            "Revisar pagamento",
        )
    } else if lower.contains("login") || lower.contains("entrar") || lower.contains("acesso") {
        (
            "Entre com os dados da sua conta.",
            [("E-mail", "nome@exemplo.com"), ("Senha", "••••••••")],
            "Entrar",
        )
    } else {
        (
            "Confira seus dados para continuar.",
            [("Nome", "Seu nome"), ("E-mail", "nome@exemplo.com")],
            "Continuar",
        )
    };
    elements.push(text("Instrução", subtitle, x, 208, 15, 400, "#B3BCCE"));
    for (index, (field, hint)) in rows.into_iter().enumerate() {
        let y = 274 + index as i32 * 108;
        elements.push(text("Rótulo", field, x, y, 14, 600, "#FFFFFF"));
        if let Some(control) = if dashboard { card } else { input } {
            elements.push(json!({"componentName":control,"labelText":hint,"x":x,"y":y+30,"width":w,"height":58}));
        } else {
            elements.push(rect(field, x, y + 30, w, 54, 10, "#242B3A"));
            elements.push(text("Valor", hint, x + 14, y + 45, 14, 500, "#C0C6D4"));
        }
    }
    if let Some(button) = button {
        elements.push(
            json!({"componentName":button,"labelText":cta,"x":x,"y":520,"width":w,"height":50}),
        );
    } else {
        elements.push(rect("Ação", x, 520, w, 50, 10, brand));
        elements.push(text("Ação principal", cta, x + 18, 534, 15, 600, "#FFFFFF"));
    }
    elements.push(rect("Divisor", x, 602, w, 1, 0, "#31374A"));
    elements.push(text(
        "Rodapé",
        if dashboard {
            "Resumo mensal"
        } else {
            "Etapa 1 de 2"
        },
        x,
        621,
        12,
        500,
        "#98A1B7",
    ));
    let args = json!({"name":name,"width":width,"height":680,"cornerRadius":20,"fillHex":"#10131C","elements":elements});
    Draft {
        name,
        args,
        destination: "Novo documento · Rascunhos.fig".into(),
        design_system: company.to_string(),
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
