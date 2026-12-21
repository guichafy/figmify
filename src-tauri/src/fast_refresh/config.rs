//! Inspect the config as syntax only. Never import or execute repository code.
//! Only insert text at AST boundaries, preserving all existing source bytes.
use tree_sitter::{Node, Parser};

const MANUAL: &str =
    "Não foi possível confirmar o Fast Refresh nesta configuração. Revise o Vite manualmente.";
const DISABLED: &str =
    "O Vite está com a atualização automática desativada. Revise as opções de HMR do projeto.";

#[derive(Debug, PartialEq)]
pub(super) enum Config {
    Active(&'static str),
    Change {
        plugin: &'static str,
        source: String,
    },
}

fn items(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|n| !n.is_extra())
        .collect()
}

fn field<'a>(node: Node<'a>, name: &str) -> Result<Node<'a>, &'static str> {
    node.child_by_field_name(name).ok_or(MANUAL)
}

fn expression(mut node: Node<'_>) -> Result<Node<'_>, &'static str> {
    while matches!(
        node.kind(),
        "as_expression" | "satisfies_expression" | "parenthesized_expression"
    ) {
        node = *items(node).first().ok_or(MANUAL)?;
    }
    Ok(node)
}

fn unquoted(text: &str) -> &str {
    if text.starts_with(['\'', '"']) {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

// A spread, computed property or duplicate key could override the value.
fn property<'a>(
    source: &str,
    object: Node<'a>,
    name: &str,
) -> Result<Option<Node<'a>>, &'static str> {
    if object.kind() != "object" {
        return Err(MANUAL);
    }
    let mut value = None;
    for item in items(object) {
        let key = match item.kind() {
            "shorthand_property_identifier" => item,
            "pair" => field(item, "key")?,
            _ => return Err(MANUAL),
        };
        let text = &source[key.byte_range()];
        if key.kind() == "computed_property_name" || text.contains('\\') {
            return Err(MANUAL);
        }
        if unquoted(text) == name {
            if value.is_some() {
                return Err(MANUAL);
            }
            value = Some(field(item, "value")?);
        }
    }
    Ok(value)
}

fn binding<'s>(source: &'s str, import: Node<'_>, name: &str) -> Option<&'s str> {
    let has_type = |n: Node<'_>| n.children(&mut n.walk()).any(|c| c.kind() == "type");
    if has_type(import) {
        return None;
    }
    let clause = items(import)
        .into_iter()
        .find(|n| n.kind() == "import_clause")?;
    for member in items(clause) {
        if member.kind() == "identifier" && name == "default" {
            return Some(&source[member.byte_range()]);
        }
        if member.kind() == "named_imports" {
            for spec in items(member) {
                let ident = spec.child_by_field_name("name")?;
                if &source[ident.byte_range()] == name && !has_type(spec) {
                    let local = spec.child_by_field_name("alias").unwrap_or(ident);
                    return Some(&source[local.byte_range()]);
                }
            }
        }
    }
    None
}

// Count references outside comments/strings. Do not shadow other imports or
// activate a plugin twice when it is already used indirectly.
fn identifiers<'s>(
    source: &'s str,
    root: Node<'_>,
) -> Result<std::collections::HashMap<&'s str, usize>, &'static str> {
    let mut counts = std::collections::HashMap::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.kind() == "call_expression"
            && matches!(
                &source[field(node, "function")?.byte_range()],
                "require" | "import"
            )
        {
            return Err(MANUAL);
        }
        if node.kind().ends_with("identifier")
            || node.kind() == "shorthand_property_identifier_pattern"
        {
            let text = &source[node.byte_range()];
            if text.contains('\\') {
                return Err(MANUAL);
            }
            *counts.entry(text).or_default() += 1;
        }
        if !cursor.goto_first_child() {
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return Ok(counts);
                }
            }
        }
    }
}

fn check_server(source: &str, server: Node<'_>) -> Result<(), &'static str> {
    for key in ["hmr", "watch", "ws"] {
        let Some(value) = property(source, server, key)? else {
            continue;
        };
        // Tauri projects can switch between an HMR object and the Vite default.
        let enabled = |v: Node<'_>| matches!(v.kind(), "object" | "true" | "undefined");
        if value.kind() == "ternary_expression"
            && enabled(field(value, "consequence")?)
            && enabled(field(value, "alternative")?)
        {
            continue;
        }
        if matches!(value.kind(), "false" | "null") {
            return Err(DISABLED);
        }
        if !enabled(value) {
            return Err(MANUAL);
        }
    }
    Ok(())
}

fn insert_first(out: &mut String, container: Node<'_>, value: &str) {
    let start = container.start_byte() + 1;
    let gap = &out[start..container.end_byte() - 1];
    let white = &gap[..gap.len() - gap.trim_start().len()];
    let suffix = if items(container).is_empty() { "" } else { "," };
    let pad = if white.is_empty() && !suffix.is_empty() {
        " "
    } else {
        ""
    };
    out.insert_str(start, &format!("{white}{value}{suffix}{pad}"));
}

pub(super) fn analyze(source: &str, preferred_plugin: &'static str) -> Result<Config, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        .map_err(|_| MANUAL)?;
    let tree = parser.parse(source, None).ok_or(MANUAL)?;
    let root = tree.root_node();
    if root.has_error() {
        return Err(MANUAL.into());
    }
    let mut imported = None;
    let mut define = None;
    let mut export = None;
    for node in items(root) {
        match node.kind() {
            "import_statement" => {
                let module = unquoted(&source[field(node, "source")?.byte_range()]);
                let plugin = match module {
                    "@vitejs/plugin-react" => "@vitejs/plugin-react",
                    "@vitejs/plugin-react-swc" => "@vitejs/plugin-react-swc",
                    "vite" => {
                        define = binding(source, node, "defineConfig").or(define);
                        continue;
                    }
                    // These frameworks provide their own React transform.
                    "@react-router/dev/vite" | "@remix-run/dev" | "@astrojs/react" => {
                        return Err(MANUAL.into())
                    }
                    _ if module.contains('\\') || module.contains("plugin-react") => {
                        return Err(MANUAL.into())
                    }
                    _ => continue,
                };
                if imported.is_some() {
                    return Err(MANUAL.into());
                }
                imported = Some((plugin, binding(source, node, "default").ok_or(MANUAL)?));
            }
            "export_statement" if export.is_none() => export = Some(node),
            "export_statement" => return Err(MANUAL.into()),
            _ => (),
        }
    }
    let export = export.ok_or(MANUAL)?;
    let mut config = expression(field(export, "value")?)?;
    if config.kind() == "call_expression" {
        let function = &source[field(config, "function")?.byte_range()];
        if Some(function) != define {
            return Err(MANUAL.into());
        }
        let [object] = items(field(config, "arguments")?)[..] else {
            return Err(MANUAL.into());
        };
        config = expression(object)?;
    }
    if let Some(server) = property(source, config, "server")? {
        check_server(source, server)?;
    }
    let plugins = property(source, config, "plugins")?;
    let mut active = false;
    if let Some(array) = plugins {
        if array.kind() != "array" {
            return Err(MANUAL.into());
        }
        for call in items(array) {
            if call.kind() != "call_expression" {
                return Err(MANUAL.into());
            }
            let function = field(call, "function")?;
            let name = &source[function.byte_range()];
            if imported.is_some_and(|(_, id)| id == name) {
                if active {
                    return Err(MANUAL.into());
                }
                active = true;
                match items(field(call, "arguments")?).as_slice() {
                    [] => (),
                    [args] => {
                        if let Some(refresh) = property(source, *args, "fastRefresh")? {
                            if refresh.kind() != "true" {
                                return Err(DISABLED.into());
                            }
                        }
                    }
                    _ => return Err(MANUAL.into()),
                }
            } else if function.kind() != "identifier"
                || matches!(name, "react" | "reactSwc" | "require")
            {
                return Err(MANUAL.into());
            }
        }
    }
    let names = identifiers(source, root)?;
    let (plugin, id) = if let Some((plugin, id)) = imported {
        if active {
            return Ok(Config::Active(plugin));
        }
        if names.get(id) != Some(&1) {
            return Err(MANUAL.into());
        }
        (plugin, id)
    } else {
        let id = ["react", "viteReact", "viteReactRefresh"]
            .into_iter()
            .find(|id| !names.contains_key(id))
            .ok_or(MANUAL)?;
        (preferred_plugin, id)
    };
    let mut out = source.to_owned();
    if let Some(array) = plugins {
        insert_first(&mut out, array, &format!("{id}()"));
    } else {
        insert_first(&mut out, config, &format!("plugins: [{id}()]"));
    }
    if imported.is_none() {
        let newline = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        out.insert_str(
            export.start_byte(),
            &format!("import {id} from \"{plugin}\";{newline}"),
        );
    }
    Ok(Config::Change {
        plugin,
        source: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(original: &str, expected: &'static str) -> String {
        let Config::Change { source, plugin } = analyze(original, "@vitejs/plugin-react").unwrap()
        else {
            panic!("should offer to configure Fast Refresh")
        };
        assert_eq!(plugin, expected);
        assert_eq!(
            analyze(&source, "@vitejs/plugin-react"),
            Ok(Config::Active(expected))
        );
        source
    }

    #[test]
    fn adds_to_plain_objects_preserving_indentation_and_other_options() {
        let source = "export default {\r\n\tbase: '/app',\r\n\tserver: { port: 5100 },\r\n}\r\n";
        let updated = changed(source, "@vitejs/plugin-react");
        assert!(updated
            .contains("\r\n\tplugins: [react()],\r\n\tbase: '/app',\r\n\tserver: { port: 5100 }"));
        changed("export default {}", "@vitejs/plugin-react");
    }

    #[test]
    fn edits_the_correct_list_ignoring_nested_options_and_comments() {
        let base = r#"import { defineConfig as vite } from "vite";
import css from "@tailwindcss/vite";
// import react from '@vitejs/plugin-react'
const label = 'plugins: [react()]';
export default vite({
  build: { rollupOptions: { plugins: [css()] } },
  "plugins": [
    css({ pattern: /[\]]/ }), // preserve
  ],
})"#;
        let updated = changed(base, "@vitejs/plugin-react");
        assert!(updated.contains("build: { rollupOptions: { plugins: [css()] } }"));
        assert!(updated.contains("    react(),\n    css({ pattern: /[\\]]/ }), // preserve"));
    }

    #[test]
    fn uses_existing_default_import_and_active_swc_alias() {
        let src = "import ui from '@vitejs/plugin-react-swc'; export default { plugins: [] }";
        let updated = changed(src, "@vitejs/plugin-react-swc");
        assert_eq!(updated.matches("@vitejs/plugin-react-swc").count(), 1);
        assert!(updated.contains("plugins: [ui()]"));
        let config = "import { defineConfig } from 'vite'; import { default as ui } from '@vitejs/plugin-react'; export default defineConfig({plugins:[ui({jsxRuntime:'classic'})]})";
        assert_eq!(
            analyze(config, "@vitejs/plugin-react-swc"),
            Ok(Config::Active("@vitejs/plugin-react"))
        );
    }

    #[test]
    fn prefers_declared_swc_when_neither_plugin_is_imported() {
        let Config::Change { plugin, source } =
            analyze("export default {}", "@vitejs/plugin-react-swc").unwrap()
        else {
            panic!("expected a change")
        };
        assert_eq!(plugin, "@vitejs/plugin-react-swc");
        assert_eq!(
            analyze(&source, "@vitejs/plugin-react"),
            Ok(Config::Active("@vitejs/plugin-react-swc"))
        );
    }

    #[test]
    fn avoids_conflicting_binding_names() {
        let updated = changed(
            "const react = 2; export default { base: String(react) }",
            "@vitejs/plugin-react",
        );
        assert!(!updated.contains("import react from"));
        assert!(updated.contains("base: String(react)"));
    }

    #[test]
    fn recognizes_tauri_hmr_with_both_branches_enabled_and_typed_config() {
        let config = r#"import react from '@vitejs/plugin-react';
export default {
    plugins: [react()],
    server: { hmr: host ? { host, port: 1421 } : undefined },
} satisfies UserConfig;"#;
        assert_eq!(
            analyze(config, "@vitejs/plugin-react"),
            Ok(Config::Active("@vitejs/plugin-react"))
        );
        let updated = changed("export default ({} as UserConfig);", "@vitejs/plugin-react");
        assert!(updated.contains(" as UserConfig)"));
    }

    #[test]
    fn declines_indeterminate_or_disabled_refresh() {
        for src in [
            "export default { server: { hmr: false } }",
            "export default { server: { hmr: host ? {} : false } }",
            "const ui = require('@vitejs/plugin-react'); export default { plugins: [ui()] }",
            "const ui = (await import('@vitejs/plugin-react')).default; export default { plugins: [ui()] }",
            "export default { server: { watch: null } }",
            "export default { server }",
            "export default { ...shared }",
            "export default { [name]: [] }",
            "export default { plugins: [dev && react()] }",
            "export default { plugins: [...plugins] }",
            "export default { plugins: a, plugins: [] }",
            "export default { plugins: [react()] }",
            "export default defineConfig(() => ({ plugins: [] }))",
            "export default merge({})",
            "export default { plugins: [ }",
            "module.exports = {}",
            "import react from '@vitejs/plugin-react'; export default { plugins: [react({fastRefresh: false})] }",
            "import react from '@vitejs/plugin-react'; export default { plugins: [react(), react()] }",
            "import type react from '@vitejs/plugin-react'; export default {}",
        ] {
            assert!(analyze(src, "@vitejs/plugin-react").is_err(), "{src}");
        }
    }
}
