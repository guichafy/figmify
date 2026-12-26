//! Renders the runnable React app written next to the design of a new project.
//! The files come from `templates/web`, embedded in the binary. Later layers
//! replace earlier ones: common, shared by some stacks, stack, profile.
pub(crate) mod color;
mod export;
mod imports;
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

pub(crate) use imports::unresolved_imports;
pub(crate) use export::{complete_export, is_figmify_app};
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
    Cupertino,
    Mui,
}

pub(crate) fn stack_for(ds: &DesignSystemProfile) -> Stack {
    match ds.id.as_str() {
        "shadcn-ui" => Stack::Shadcn,
        "cupertino-ui" => Stack::Cupertino,
        _ if ds.spec == "material-design" || ds.styling == "mui_sx" => Stack::Mui,
        _ => Stack::Tailwind,
    }
}

pub(crate) fn render(name: &str, ds: &DesignSystemProfile) -> AppResult<Vec<WebFile>> {
    let mut files = Files::new();
    add_layer(&mut files, "common");
    let stack = stack_for(ds);
    let layers: &[&str] = match stack {
        Stack::Tailwind => &["shared/tailwind", "stacks/tailwind"],
        Stack::Shadcn => &["shared/tailwind", "shared/shadcn", "stacks/shadcn"],
        Stack::Cupertino => &["shared/tailwind", "shared/shadcn", "stacks/cupertino"],
        Stack::Mui => &["stacks/mui"],
    };
    for layer in layers {
        add_layer(&mut files, layer);
    }
    if stack == Stack::Shadcn {
        files.get_mut("AGENTS.md").expect("template file").extend(SHADCN_GUIDE.as_bytes());
    }
    if ds.id == "acme-ds" {
        add_layer(&mut files, "profiles/acme-ds");
    }

    let theme = scheme::theme(ds, stack);
    if theme.light {
        for (file, from, to) in light_changes(stack) {
            replace(&mut files, file, from, to);
        }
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

/// What a light page needs besides the colors in `theme.css`. The templates are dark, except for Tailwind.
fn light_changes(stack: Stack) -> &'static [(&'static str, &'static str, &'static str)] {
    match stack {
        Stack::Tailwind => &[],
        Stack::Shadcn | Stack::Cupertino => &[("index.html", r#" class="dark""#, "")],
        // The mode stays a literal: with a variable, the app would seem to have two modes.
        Stack::Mui => &[
            (
                "src/theme.ts",
                "    mode: \"dark\",\n",
                r##"    mode: "light",
    secondary: {
      main: "var(--md-sys-color-secondary, #7B1FA2)",
      dark: "var(--md-sys-color-secondary, #7B1FA2)",
      contrastText: "var(--md-sys-color-on-secondary, #FFFFFF)",
    },
    // Darker than the defaults, which are hard to read as text or behind white text.
    success: { main: "#1B5E20", contrastText: "#FFFFFF" },
    warning: { main: "#6F3C00", contrastText: "#FFFFFF" },
    info: { main: "#0842A0", contrastText: "#FFFFFF" },
    action: { disabled: "rgba(0, 0, 0, 0.5)" },
"##,
            ),
            (
                "src/theme.ts",
                "    MuiInputBase: {\n",
                r##"    MuiOutlinedInput: {
      styleOverrides: { notchedOutline: { borderColor: "var(--md-sys-color-outline, #747775)" } },
    },
    MuiInputBase: {
"##,
            ),
        ],
    }
}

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

fn escape_markdown(value: &str) -> String {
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
