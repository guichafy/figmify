//! Headless entry points share parsing, checks, path restrictions and export with the desktop.
use super::parser::{find_node, parse_fig_file, DocumentRole, FigNode};
use super::{exporter, lint, query, tokens};
use crate::acp::files::{scoped_entry, write_scoped_bytes};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const HELP: &str = "figmify-cli <comando> <arquivo.fig> --root <pasta> [--json]
  info | tree | tokens [--all-tokens]
  query <expressão> [--offset N] [--limit 1..500]
  find <nome exato>
  diff <revisão.fig> --node ID
  lint [--node ID] [--preset recommended|strict|accessibility]
  export --out <arquivo.svg|png|pdf|json|css> [--node ID | --all-tokens] [--force]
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
                "--force" | "--json" | "--all-tokens" => "",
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
        "info" | "tree" if rest.is_empty() => &[],
        "tokens" if rest.is_empty() => &["--all-tokens"],
        "diff" if rest.len() == 1 => &["--node"],
        "lint" if rest.is_empty() => &["--node", "--preset"],
        "query" | "find" if rest.len() == 1 => &["--offset", "--limit"],
        "export" if rest.is_empty() => &["--node", "--out", "--force", "--all-tokens"],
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
    let tokens = || {
        let docs = std::slice::from_ref(&doc);
        let mut bundle = tokens::extract_design_tokens(docs);
        let exported = bundle.mark_in_use(&super::screens::tokens_in_use(docs), &[]);
        if !options.contains_key("--all-tokens") {
            bundle.export_only(&exported, None);
        }
        bundle
    };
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
                    return Err("A exportação de tokens não aceita --node.".into())
                }
                "json" => tokens().dtcg_json.into_bytes(),
                "css" => tokens().css_variables.into_bytes(),
                "svg" | "png" | "pdf" => {
                    if options.contains_key("--all-tokens") {
                        return Err("Use --all-tokens apenas para tokens CSS ou JSON.".into());
                    }
                    let node = match node_id {
                        Some(id) => find_node(&doc, id),
                        None => doc
                            .pages
                            .iter()
                            .flat_map(|p| &p.children)
                            .find(|c| c.visible),
                    }
                    .ok_or("Camada não encontrada.")?;
                    render(node, &doc.images, format)?
                }
                _ => return Err("Use um destino .svg, .png, .pdf, .css ou .json.".into()),
            };
            write_scoped_bytes(root, out, &bytes)?;
            Ok(json!({"format":format,"bytesWritten":bytes.len()}))
        }
        _ => Err(HELP.into()),
    }
}

fn render(
    node: &FigNode,
    images: &std::collections::HashMap<String, String>,
    format: &str,
) -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let svg = exporter::render_with_images(node, Some(images))?;
    if format == "svg" {
        return Ok(svg.into_bytes());
    }
    let mut options = usvg::Options {
        font_family: "Inter".into(),
        ..Default::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    *options.fontdb_mut() = super::fonts::export_database();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::{
        parser::{GradientStop, RgbaColor},
        shadcn_kit::make_frame,
    };
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use resvg::tiny_skia::{Color, Pixmap};
    use std::collections::HashMap;

    #[test]
    fn headless_export_preserves_embedded_raster_and_translucent_gradient_order() {
        let mut node = make_frame(
            "1".into(),
            "d",
            "Screen",
            0.,
            0.,
            32.,
            32.,
            Some("#000000"),
            None,
        );
        let mut image = Pixmap::new(32, 32).unwrap();
        image.fill(Color::WHITE);
        let uri = format!(
            "data:image/png;base64,{}",
            STANDARD.encode(image.encode_png().unwrap())
        );
        let mut images = HashMap::from([("asset".to_owned(), uri)]);
        let mut photo = node.fills[0].clone();
        photo.paint_type = "IMAGE".into();
        photo.image_hash = Some("asset".into());
        photo.color = None;
        let mut gradient = photo.clone();
        gradient.paint_type = "GRADIENT_LINEAR".into();
        gradient.gradient_transform = Some([1., 0., 0., 0., 1., 0.]);
        gradient.opacity = 0.5;
        gradient.gradient_stops = [0., 1.]
            .into_iter()
            .map(|position| GradientStop {
                position,
                color: RgbaColor {
                    r: 1. - position,
                    g: 0.,
                    b: position,
                    a: 1.,
                },
            })
            .collect();
        node.fills.extend([photo, gradient]);
        let png = render(&node, &images, "png").unwrap();
        let pixels = Pixmap::decode_png(&png).unwrap();
        let left = &pixels.data()[4 * (16 * 32 + 4)..][..4];
        let right = &pixels.data()[4 * (16 * 32 + 28)..][..4];
        assert!(
            left[0] > 220 && right[2] > 220 && (125..=130).contains(&left[1]),
            "{left:?} {right:?}"
        );
        assert!(!exporter::render_node_to_svg_rust(&node).contains("data:image"));
        images.insert("asset".to_owned(), "file:local".into());
        let svg = String::from_utf8(render(&node, &images, "svg").unwrap()).unwrap();
        assert!(!svg.contains("<image") && !svg.contains("file:local"));
    }
}
