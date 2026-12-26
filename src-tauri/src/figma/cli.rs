//! Headless entry points share parsing, checks, path restrictions and export with the desktop.
use super::parser::{find_node, parse_fig_file, DocumentRole, FigNode};
use super::{exporter, lint, query, tokens};
use crate::acp::files::{scoped_entry, write_scoped_bytes};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const HELP: &str = "figmify-cli <comando> <arquivo.fig> --root <pasta> [--json]
  info | tree | tokens
  query <expressão> [--offset N] [--limit 1..500]
  find <nome exato>
  diff <revisão.fig> --node ID
  lint [--node ID] [--preset recommended|strict|accessibility]
  export --out <arquivo.svg|png|pdf|json|css> [--node ID] [--force]
  mcp   Conectar por stdio à sessão externa habilitada no aplicativo.";

fn tree(node: &FigNode) -> Value {
    let mut value = query::summary(node);
    value["children"] = node.children.iter().map(tree).collect();
    value
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let mut options = BTreeMap::new();
    let mut positional = Vec::new();
    let mut iter = args.iter().map(String::as_str);
    while let Some(arg) = iter.next() {
        if arg.starts_with("--") {
            let value = match arg {
                "--force" | "--json" => "",
                "--root" | "--node" | "--preset" | "--out" | "--offset" | "--limit" => iter
                    .next()
                    .filter(|v| !v.starts_with("--"))
                    .ok_or_else(|| format!("Falta o valor de {arg}."))?,
                _ => return Err(format!("Opção desconhecida: {arg}")),
            };
            if options.insert(arg, value).is_some() {
                return Err(format!("Opção repetida: {arg}"));
            }
        } else {
            positional.push(arg);
        }
    }
    let [command, file, rest @ ..] = positional.as_slice() else {
        return Err(HELP.into());
    };
    let allowed: &[&str] = match *command {
        "info" | "tree" | "tokens" if rest.is_empty() => &[],
        "diff" if rest.len() == 1 => &["--node"],
        "lint" if rest.is_empty() => &["--node", "--preset"],
        "query" | "find" if rest.len() == 1 => &["--offset", "--limit"],
        "export" if rest.is_empty() => &["--node", "--out", "--force"],
        _ => return Err(HELP.into()),
    };
    if options
        .keys()
        .any(|k| !matches!(*k, "--root" | "--json") && !allowed.contains(k))
    {
        return Err("Opção incompatível com o comando.".into());
    }
    let root = Path::new(
        options
            .get("--root")
            .ok_or("Indique a pasta permitida com --root.")?,
    );
    let path = scoped_entry(root, file)?;
    if !path.is_file() || !file.to_ascii_lowercase().ends_with(".fig") {
        return Err("Escolha um arquivo .fig existente.".into());
    }
    let doc = parse_fig_file(&path, DocumentRole::Screen).map_err(|e| e.to_string())?;
    let node_id = options.get("--node").copied();
    let tokens = || tokens::extract_design_tokens(std::slice::from_ref(&doc));
    match *command {
        "info" => Ok(
            json!({"name":doc.name,"version":doc.figma_version,"pages":doc.pages.len(),"nodeCount":doc.node_count,"components":doc.components.len(),"variables":doc.variables.len()}),
        ),
        "diff" => {
            let id = node_id.ok_or("Indique a camada com --node.")?;
            let revised = scoped_entry(root, rest[0])?;
            if !revised.is_file() || !rest[0].to_ascii_lowercase().ends_with(".fig") {
                return Err("Escolha uma revisão .fig existente.".into());
            }
            let after =
                parse_fig_file(&revised, DocumentRole::Screen).map_err(|e| e.to_string())?;
            crate::workspace::baseline::compare_files(&doc, &after, id).map_err(|e| e.to_string())
        }
        "tree" => Ok(doc.pages.iter().map(tree).collect()),
        "tokens" => Ok(json!(tokens())),
        "lint" => {
            let preset =
                serde_json::from_value(json!(options.get("--preset").unwrap_or(&"recommended")))
                    .map_err(|_| "Conjunto de verificações inválido.")?;
            Ok(json!(lint::audit(&doc, node_id, preset)?))
        }
        "query" | "find" => {
            let number = |key, default| {
                options.get(key).map_or(Ok(default), |v| {
                    v.parse::<usize>().map_err(|_| "Número inválido.")
                })
            };
            let expression = if *command == "find" {
                let quote = if !rest[0].contains('"') {
                    '"'
                } else if !rest[0].contains('\'') {
                    '\''
                } else {
                    return Err("Nome com aspas incompatíveis.".into());
                };
                format!("//*[@name={quote}{}{quote}]", rest[0])
            } else {
                rest[0].to_owned()
            };
            query::query(
                &doc,
                &expression,
                number("--offset", 0)?,
                number("--limit", 100)?,
            )
        }
        "export" => {
            let out = options.get("--out").ok_or("Informe o destino com --out.")?;
            let dest = scoped_entry(root, out)?;
            if dest.exists() && !options.contains_key("--force") {
                return Err("Destino existente. Use --force para substituir.".into());
            }
            let format = dest
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let bytes = match format {
                "json" | "css" if node_id.is_some() => {
                    return Err("A exportação de tokens usa o arquivo inteiro.".into())
                }
                "json" => tokens().dtcg_json.into_bytes(),
                "css" => tokens().css_variables.into_bytes(),
                "svg" | "png" | "pdf" => {
                    let node = match node_id {
                        Some(id) => find_node(&doc, id),
                        None => doc
                            .pages
                            .iter()
                            .flat_map(|p| &p.children)
                            .find(|c| c.visible),
                    }
                    .ok_or("Camada não encontrada.")?;
                    render(node, format)?
                }
                _ => return Err("Use um destino .svg, .png, .pdf, .css ou .json.".into()),
            };
            write_scoped_bytes(root, out, &bytes)?;
            Ok(json!({"format":format,"bytesWritten":bytes.len()}))
        }
        _ => Err(HELP.into()),
    }
}

fn render(node: &FigNode, format: &str) -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let svg = exporter::render_node_to_svg_rust(node);
    if format == "svg" {
        return Ok(svg.into_bytes());
    }
    let mut options = usvg::Options {
        font_family: "Inter".into(),
        ..Default::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
        .fontdb_mut()
        .load_font_data(include_bytes!("../../fonts/Inter.ttf").to_vec());
    options.fontdb_mut().set_sans_serif_family("Inter");
    let image = usvg::Tree::from_str(&svg, &options).map_err(|_| "Não foi possível ler o SVG.")?;
    let size = image.size().to_int_size();
    let (width, height) = (size.width(), size.height());
    if width > 16_384 || height > 16_384 || width * height > 16_777_216 {
        return Err("A imagem excede o limite de 16 megapixels ou 16.384 px por eixo.".into());
    }
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or("Dimensões inválidas.")?;
    if format == "pdf" {
        pixels.fill(tiny_skia::Color::WHITE);
    }
    resvg::render(
        &image,
        tiny_skia::Transform::identity(),
        &mut pixels.as_mut(),
    );
    if format == "png" {
        return pixels.encode_png().map_err(|e| e.to_string());
    }
    use std::io::Write;
    let rgb: Vec<u8> = pixels
        .data()
        .chunks_exact(4)
        .flat_map(|px| px[..3].iter().copied())
        .collect();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&rgb).map_err(|e| e.to_string())?;
    let data = encoder.finish().map_err(|e| e.to_string())?;
    Ok(exporter::single_page_pdf(
        &data,
        "FlateDecode",
        node.width,
        node.height,
        width,
        height,
    ))
}
