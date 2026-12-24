//! Renders the runnable React app written next to the design of a new project.
//! The files come from `templates/web`, embedded in the binary. Later layers
//! replace earlier ones: common, stack, profile.
mod imports;
mod theme;

#[cfg(test)]
mod tests;

use crate::design_systems::DesignSystemProfile;
use crate::error::AppResult;
use include_dir::{include_dir, Dir};
use std::collections::BTreeMap;
use std::path::Path;
use theme::{brand, package_name, readable_on, theme_css};

#[allow(unused_imports)] // Like the function itself, waits for its consumer.
pub(crate) use imports::unresolved_imports;
pub(crate) use theme::THEME_FILE;

static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/web");

type Files = BTreeMap<String, Vec<u8>>;

#[allow(dead_code)] // Read by `project::create`, like `render`.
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

#[allow(dead_code)] // Consumed by `project::create` once it writes the app with the design.
pub(crate) fn render(name: &str, ds: &DesignSystemProfile) -> AppResult<Vec<WebFile>> {
    let mut files = Files::new();
    add_layer(&mut files, "common");
    add_layer(
        &mut files,
        match stack_for(ds) {
            Stack::Tailwind => "stacks/tailwind",
            Stack::Shadcn => "stacks/shadcn",
            Stack::Cupertino => "stacks/cupertino",
            Stack::Mui => "stacks/mui",
        },
    );
    if ds.id == "acme-ds" {
        add_layer(&mut files, "profiles/acme-ds");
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
    files.insert(THEME_FILE.into(), theme_css(ds).into_bytes());

    let files = files.into_iter();
    Ok(files.map(|(path, bytes)| WebFile { path, bytes }).collect())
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
