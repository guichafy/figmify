//! Editable layouts shared by project creation and the local design simulator.
use super::ops::{dark_label_on, parse_hex_color};
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Layout {
    Login,
    Dashboard,
    Checkout,
    Transfer,
    Form,
}

pub(crate) fn frame_spec(
    name: &str,
    label: &str,
    ds: &Value,
    kind: Layout,
    desktop: bool,
) -> Value {
    let dashboard = kind == Layout::Dashboard;
    let width = if desktop { 960 } else { 390 };
    let x = if desktop { 514 } else { 24 };
    let w = if desktop { 394 } else { 342 };
    let brand = ds["brandColor"].as_str().unwrap_or("#7167EA");
    let company = ds["name"].as_str().unwrap_or("Design System");
    let entries = ds["codeConnect"]["entries"]
        .as_array()
        .into_iter()
        .flatten();
    let catalog = ds["catalogComponents"].as_array().into_iter().flatten();
    let component = |keywords: &[&str]| {
        entries
            .clone()
            .filter_map(|e| e["componentName"].as_str())
            .chain(catalog.clone().filter_map(|e| e["name"].as_str()))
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
        text("Título", label, x, 110, 28, 700, "#FFFFFF"),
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
    } else if kind == Layout::Transfer {
        (
            "Informe os dados da transferência.",
            [("Destinatário", "Chave Pix"), ("Valor", "R$ 0,00")],
            "Revisar transferência",
        )
    } else if kind == Layout::Checkout {
        (
            "Revise os dados para concluir.",
            [
                ("Cartão", "0000 0000 0000 0000"),
                ("Titular", "Nome no cartão"),
            ],
            "Revisar pagamento",
        )
    } else if kind == Layout::Login {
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
        let dark = brand.is_ascii() && parse_hex_color(brand).as_ref().is_some_and(dark_label_on);
        let ink = if dark { "#000000" } else { "#FFFFFF" };
        elements.push(text("Ação principal", cta, x + 18, 534, 15, 600, ink));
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
    json!({"name":name,"width":width,"height":680,"cornerRadius":20,"fillHex":"#10131C","elements":elements})
}
