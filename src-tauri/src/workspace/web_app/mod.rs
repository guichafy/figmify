//! Renders the runnable React app written next to the design of a new project.
//! The files come from `templates/web`, embedded in the binary. Later layers
//! replace earlier ones: common, shared by some stacks, stack, pages for the screens.
pub(crate) mod color;
mod design_colors;
mod export;
mod imports;
mod pages;
pub(crate) mod scheme;
mod theme;

#[cfg(test)]
mod tests;

use crate::design_systems::DesignSystemProfile;
use crate::error::AppResult;
use include_dir::{include_dir, Dir};
use std::collections::BTreeMap;
use std::path::Path;
use theme::{brand, package_name, readable_on, theme_css};

pub(crate) use design_colors::{look, with_design_colors, Look};
pub(crate) use imports::unresolved_imports;
pub(crate) use export::{complete_export, is_figmify_app};
pub(crate) use pages::{pages_for, Page};
pub(crate) use theme::THEME_FILE;

static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/web");

type Files = BTreeMap<String, Vec<u8>>;

pub(crate) struct WebFile {
    /// Relative to the project root, separated by `/`.
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stack {
    Tailwind,
    Shadcn,
}

pub(crate) fn stack_for(ds: &DesignSystemProfile) -> Stack {
    // There is no app with React Aria yet. The person can run `init` with that base in a plain one.
    if ds.spec == "shadcn-registry" && ds.primitives != "react-aria" {
        Stack::Shadcn
    } else {
        Stack::Tailwind
    }
}

/// The components that depend on the primitives, and how they compose. Like `init` of the shadcn
/// CLI in `shadcn_cli.rs`, everything that is not Base UI starts with Radix.
fn primitives(ds: &DesignSystemProfile) -> (&'static str, &'static str) {
    match ds.primitives.as_str() {
        "base-ui" => ("stacks/shadcn-base", BASE_UI_GUIDE),
        _ => ("stacks/shadcn", RADIX_GUIDE),
    }
}

pub(crate) fn render(name: &str, ds: &DesignSystemProfile) -> AppResult<Vec<WebFile>> {
    render_with(name, ds, &[])
}

/// The app with a page for each screen, or with its usual home page when there is none.
pub(crate) fn render_with(name: &str, ds: &DesignSystemProfile, pages: &[Page]) -> AppResult<Vec<WebFile>> {
    let mut files = Files::new();
    add_layer(&mut files, "common");
    let stack = stack_for(ds);
    let layers: &[&str] = match stack {
        Stack::Tailwind => &["shared/tailwind", "stacks/tailwind"],
        Stack::Shadcn => &["shared/tailwind", "shared/shadcn", primitives(ds).0],
    };
    for layer in layers {
        add_layer(&mut files, layer);
    }
    if stack == Stack::Shadcn {
        let guide = files.get_mut("AGENTS.md").expect("template file");
        guide.extend(SHADCN_GUIDE.as_bytes());
        guide.extend(primitives(ds).1.as_bytes());
    }
    if !pages.is_empty() {
        pages::add_pages(&mut files, pages);
    }

    let theme = scheme::theme(ds, stack);
    if theme.light && stack == Stack::Shadcn {
        // The page of the template is dark.
        replace(&mut files, "index.html", r#" class="dark""#, "");
    }

    // Replaced as text: parsing would reorder the keys, and npm would then rewrite the lock.
    let package = format!(r#""name": {}"#, json(&package_name(name)));
    for file in ["package.json", "package-lock.json"] {
        replace(&mut files, file, r#""name": "projeto-web""#, &package);
    }
    replace(&mut files, "index.html", "{{name}}", &escape_html(name));
    replace(&mut files, "README.md", "{{name}}", &escape_markdown(name));
    files.insert(
        "src/project.ts".into(),
        project_module(name, ds).into_bytes(),
    );
    files.insert(THEME_FILE.into(), theme_css(ds, &theme).into_bytes());

    let files = files.into_iter();
    Ok(files.map(|(path, bytes)| WebFile { path, bytes }).collect())
}

/// The script keeps the version that Figmify itself runs.
const SHADCN_GUIDE: &str = r#"
## Componentes do shadcn/ui

Use a CLI pelo script do projeto, que fixa a versão:

```bash
npm run shadcn -- search @shadcn --query=login
npm run shadcn -- add @shadcn/login-01 --dry-run
npm run shadcn -- add @shadcn/login-01
```

Antes de instalar, revise os arquivos e pacotes com `--dry-run`. Mesmo com `--yes`, `add` pergunta antes de substituir um arquivo e, sem resposta, para no meio sem indicar erro: confira se todos os arquivos previstos foram criados. Use `--overwrite` somente quando a substituição for pedida. O projeto já tem `components.json`: não rode `init`.
"#;

const RADIX_GUIDE: &str = r#"
A base é o Radix UI: componha com `asChild` e prefira itens de registries feitos para ele.
"#;

const BASE_UI_GUIDE: &str = r#"
A base é o Base UI (`@base-ui/react`): componha com `render`, não com `asChild`, e prefira itens de registries feitos para ele. Para um link com aparência de botão, use `buttonVariants` em um `<a>`.
"#;

fn add_layer(files: &mut Files, layer: &str) {
    let dir = TEMPLATES.get_dir(layer).expect("embedded template layer");
    add_dir(files, dir, dir.path());
}

fn add_dir(files: &mut Files, dir: &Dir<'_>, layer: &Path) {
    for file in dir.files() {
        let path = file
            .path()
            .strip_prefix(layer)
            .expect("file inside its layer");
        // Stored under another name because Git and coding agents would apply
        // the originals to this repository.
        let path = match path.to_str().expect("UTF-8 template path") {
            "_gitignore" => ".gitignore",
            "_AGENTS.md" => "AGENTS.md",
            "_CLAUDE.md" => "CLAUDE.md",
            path => path,
        };
        files.insert(path.to_owned(), file.contents().to_vec());
    }
    for dir in dir.dirs() {
        add_dir(files, dir, layer);
    }
}

fn replace(files: &mut Files, path: &str, from: &str, to: &str) {
    let bytes = files.get_mut(path).expect("template file");
    let source = std::str::from_utf8(bytes).expect("UTF-8 template");
    assert!(source.contains(from), "{path} has no {from:?}");
    *bytes = source.replace(from, to).into_bytes();
}

fn json(value: &str) -> String {
    serde_json::Value::from(value).to_string()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(crate) fn escape_markdown(value: &str) -> String {
    let mut escaped = String::new();
    for c in value.chars() {
        if r"\`*[]<>".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn project_module(name: &str, ds: &DesignSystemProfile) -> String {
    let brand = brand(ds);
    format!(
        "export const project = {{\n  name: {},\n  designSystem: {},\n  brand: {},\n  brandForeground: {},\n}} as const;\n",
        json(name),
        json(&ds.name),
        json(brand),
        json(readable_on(brand)),
    )
}
