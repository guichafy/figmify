use super::theme::{package_name, readable_on, theme_css};
use super::*;
use crate::design_systems::{CreateDesignSystemInput, DesignSystemStore};
use crate::figma::tokens::DesignToken;
use crate::storybook::{scan_repository_components, ComponentCatalog, ScannedComponent};
use serde_json::Value;
use std::path::Path;

fn builtin(id: &str) -> DesignSystemProfile {
    DesignSystemStore::with_builtin_presets()
        .profiles
        .into_iter()
        .find(|ds| ds.id == id)
        .unwrap()
}

fn custom(spec: &str, styling: &str) -> DesignSystemProfile {
    DesignSystemStore::with_builtin_presets()
        .create_profile(CreateDesignSystemInput {
            name: "Estúdio UI".into(),
            description: String::new(),
            brand_color: "#1560BD".into(),
            spec: spec.into(),
            registry_url: None,
            package_scope: "@studio/ui".into(),
            utils_import: None,
            primitives: "native".into(),
            styling: styling.into(),
            prompt_guidelines: String::new(),
            clone_from_id: None,
        })
        .unwrap()
}

fn token(css_var: &str, token_type: &str, value: &str) -> DesignToken {
    DesignToken::profile_token(
        css_var, css_var, css_var, "Teste", token_type, value, "Teste",
    )
}

fn text(files: &[WebFile], path: &str) -> String {
    let file = files.iter().find(|file| file.path == path);
    String::from_utf8(
        file.unwrap_or_else(|| panic!("missing {path}"))
            .bytes
            .clone(),
    )
    .unwrap()
}

fn write_all(root: &Path, files: &[WebFile]) {
    for file in files {
        let path = root.join(&file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &file.bytes).unwrap();
    }
}

#[test]
fn package_names_are_valid_for_npm() {
    for (input, expected) in [
        ("Portal da Ação", "portal-da-acao"),
        ("Portal da Ac\u{327}a\u{303}o", "portal-da-acao"),
        ("  Loja_2.0 ", "loja_2.0"),
        ("Vendas (2026) & Cia", "vendas-2026-cia"),
        ("../x", "x"),
        ("🚀", "projeto-web"),
        ("", "projeto-web"),
        ("node_modules", "projeto-web"),
        ("favicon.ico", "projeto-web"),
    ] {
        assert_eq!(package_name(input), expected, "{input}");
    }
    assert!(package_name(&"a".repeat(400)).len() <= 214);
    assert!(!package_name(&format!("{} b", "a".repeat(213))).ends_with('-'));
}

#[test]
fn hostile_names_and_tokens_never_become_code() {
    let mut ds = builtin("acme-ds");
    ds.brand_color = "red;}</style><script>".into();
    ds.reference_tokens = vec![
        token("--ok", "color", "#12AB78"),
        token("--x;}body{", "color", "#000000"),
        token("--url", "color", "url(https://x.invalid)"),
    ];
    let files = render(r#"</title><script>alert("x")</script>`${1}`"#, &ds).unwrap();
    let css = text(&files, "src/styles/theme.css");
    assert!(css.contains("--ok: #12AB78;") && css.contains("--brand: #6366F1;"));
    assert!(!css.contains("url(") && !css.contains("body{") && !css.contains("<"));
    assert!(!text(&files, "index.html").contains("<script>alert"));
    assert!(!text(&files, "README.md").contains("<script>"));
    assert!(text(&files, "src/project.ts").contains(r##"brand: "#6366F1""##));
    serde_json::from_str::<Value>(&text(&files, "package.json")).unwrap();
}

#[test]
fn project_values_are_written_as_json_strings() {
    let name = "Aspas \" barra \\ e {{name}} `${1}`";
    let mut ds = custom("local-custom", "tailwind");
    ds.name = "DS \"x\"\n".into();
    let source = text(&render(name, &ds).unwrap(), "src/project.ts");
    let value = |key: &str| {
        let prefix = format!("  {key}: ");
        let line = source.lines().find_map(|line| line.strip_prefix(&prefix));
        serde_json::from_str::<String>(line.unwrap().trim_end_matches(',')).unwrap()
    };
    assert_eq!(value("name"), name);
    assert_eq!(value("designSystem"), ds.name);
    assert_eq!(value("brand"), "#1560BD");
    assert_eq!(value("brandForeground"), "#FFFFFF");
}

#[test]
fn light_brands_receive_dark_text() {
    assert_eq!(readable_on("#E4E4E7"), "#000000");
    assert_eq!(readable_on("#1560BD"), "#FFFFFF");
    assert_eq!(readable_on("#fff"), "#000000");
    assert_eq!(readable_on("#00F8"), "#FFFFFF");
    assert_eq!(readable_on("#FFFF00CC"), "#000000");
}

#[test]
fn theme_keeps_only_values_that_css_can_use() {
    let mut ds = custom("local-custom", "tailwind");
    let accepted = [
        ("--hex-3", "color", "#abc"),
        ("--hex-4", "color", "#abcd"),
        ("--hex-8", "color", "#11223344"),
        ("--rgb", "color", "rgb(1, 2, 3)"),
        ("--hsl", "color", "hsl(210 40% 98% / 0.5)"),
        ("--oklch", "color", "oklch(0.7 0.1 -20)"),
        ("--space", "dimension", "16px"),
        ("--tight", "dimension", "-0.5rem"),
        ("--half", "dimension", "50%"),
    ];
    let long = format!("--{}", "a".repeat(65));
    let rejected = [
        ("--hex-5", "color", "#12345"),
        ("--named", "color", "red"),
        ("--var", "color", "var(--ok)"),
        ("--comment", "color", "rgb(1,2,3)/*"),
        ("--newline", "color", "#123456\n"),
        ("--unitless", "dimension", "16"),
        ("--calc", "dimension", "calc(1px + 2px)"),
        ("--mismatch", "dimension", "#123456"),
        ("--type", "string", "#123456"),
        ("no-dashes", "color", "#123456"),
        ("---x", "color", "#123456"),
        ("--ação", "color", "#123456"),
        ("--trailing\n", "color", "#123456"),
        (long.as_str(), "color", "#123456"),
        ("--space", "dimension", "99px"),
        ("--brand", "color", "#000000"),
    ];
    let tokens = accepted.iter().chain(&rejected);
    ds.reference_tokens = tokens
        .map(|(name, kind, value)| token(name, kind, value))
        .collect();
    let mut expected =
        String::from(":root {\n  --brand: #1560BD;\n  --brand-foreground: #FFFFFF;\n");
    for (name, _, value) in accepted {
        expected += &format!("  {name}: {value};\n");
    }
    assert_eq!(theme_css(&ds), expected + "}\n");
}

#[test]
fn profiles_choose_their_stack() {
    for (id, stack) in [
        ("acme-ds", Stack::Tailwind),
        ("shadcn-ui", Stack::Shadcn),
        ("cupertino-ui", Stack::Cupertino),
        ("material-design-3", Stack::Mui),
    ] {
        assert_eq!(stack_for(&builtin(id)), stack, "{id}");
    }
    assert_eq!(
        stack_for(&custom("material-design", "tokens_css")),
        Stack::Mui
    );
    assert_eq!(stack_for(&custom("npm-package", "mui_sx")), Stack::Mui);
    assert_eq!(
        stack_for(&custom("shadcn-registry", "tailwind")),
        Stack::Tailwind
    );
    assert_eq!(
        stack_for(&custom("npm-package", "css_modules")),
        Stack::Tailwind
    );
}

#[test]
fn only_the_acme_profile_ships_acme_components() {
    let button = |files: &[WebFile]| {
        files
            .iter()
            .any(|f| f.path == "src/components/ui/Button.tsx")
    };
    let acme = render("Loja", &builtin("acme-ds")).unwrap();
    assert!(button(&acme) && text(&acme, "src/components/Examples.tsx").contains("MetricCard"));

    let plain = render("Loja", &custom("local-custom", "tailwind")).unwrap();
    assert!(!plain
        .iter()
        .any(|file| file.path.starts_with("src/components/ui/")));
    assert!(!text(&plain, "src/components/Examples.tsx").contains("import"));
}

// The components also accept native attributes, which must not reach the catalog.
#[test]
fn acme_components_are_scanned_with_the_catalog_props() {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &render("Loja", &builtin("acme-ds")).unwrap());
    let scanned = scan_repository_components(dir.path()).unwrap();
    let summary = |component: &ScannedComponent| {
        let props = component.props.iter();
        let props: Vec<_> = props
            .map(|prop| (prop.name.clone(), prop.required, prop.options.clone()))
            .collect();
        (
            component.import_path.clone(),
            component.export_type.clone(),
            props,
        )
    };
    for expected in ComponentCatalog::sample_workbench_catalog().local_components {
        let found = scanned.iter().find(|c| c.name == expected.name);
        let found = found.unwrap_or_else(|| panic!("missing {}", expected.name));
        assert_eq!(summary(found), summary(&expected), "{}", expected.name);
    }
}

#[test]
fn fast_refresh_is_already_configured() {
    for ds in [builtin("acme-ds"), custom("local-custom", "tailwind")] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write_all(&root, &render("Loja", &ds).unwrap());
        let plan = crate::fast_refresh::inspect(&root);
        assert!(matches!(plan, Ok(None)), "{}: {plan:?}", ds.id);
    }
}

#[test]
fn each_file_is_written_once_with_its_final_name() {
    let files = render("Loja", &builtin("acme-ds")).unwrap();
    let mut paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    for path in [
        ".env.example",
        ".gitignore",
        "AGENTS.md",
        "README.md",
        "api/openapi.yaml",
        "src/mocks/handlers.ts",
        "src/project.ts",
        THEME_FILE,
    ] {
        assert!(paths.contains(&path), "{path}");
    }
    assert!(!paths.iter().any(|path| path.starts_with('_')));
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), files.len());
    for file in &files {
        let content = String::from_utf8_lossy(&file.bytes);
        assert!(!content.contains("{{name}}"), "{}", file.path);
    }
}

// npm rewrites a lock whose keys were reordered, so only the name may differ.
#[test]
fn manifests_only_differ_from_the_template_in_the_name() {
    let files = render("Portal da Ação", &builtin("acme-ds")).unwrap();
    for (file, names) in [("package.json", 1), ("package-lock.json", 2)] {
        let source = TEMPLATES
            .get_file(format!("stacks/tailwind/{file}"))
            .and_then(|file| file.contents_utf8())
            .unwrap();
        let rendered = text(&files, file);
        let name = r#""name": "portal-da-acao""#;
        assert_eq!(rendered.matches(name).count(), names, "{file}");
        assert_eq!(rendered.replace(name, r#""name": "projeto-web""#), source);
    }
}

#[test]
fn templates_never_ship_build_output() {
    fn check(dir: &include_dir::Dir<'_>) {
        for entry in dir.entries() {
            for part in entry.path() {
                let part = part.to_string_lossy();
                assert!(
                    !["node_modules", "dist", ".DS_Store"].contains(&part.as_ref()),
                    "{}",
                    entry.path().display()
                );
            }
            if let Some(dir) = entry.as_dir() {
                check(dir);
            }
        }
    }
    check(&TEMPLATES);
}

// Type-checked by the build of the generated app.
#[cfg(feature = "integration-inputs")]
const NATIVE_ATTRIBUTES: &str = r#"
import { Button } from "@/components/ui/Button";
import { MetricCard } from "@/components/ui/MetricCard";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { TextField } from "@/components/ui/TextField";

export const usage = (
  <form>
    <TextField label="E-mail" name="email" type="email" value="" onChange={(e) => e.target.value} required />
    <Button type="submit" className="w-full" onClick={(e) => e.preventDefault()} aria-label="Enviar">Enviar</Button>
    <StatusBadge title="Plano" className="ml-2">Ativo</StatusBadge>
    <MetricCard label="Pedidos" value="10" id="orders" onClick={() => {}} />
  </form>
);
// @ts-expect-error the catalog only allows text
export const badge = <StatusBadge><b>Ativo</b></StatusBadge>;
// @ts-expect-error the catalog defines the variants
export const button = <Button variant="link">Abrir</Button>;
// @ts-expect-error browser code has no Node.js globals
export const node = process;
"#;

// Opt-in only. Installs, builds and opens each app like a person would, in a
// folder whose name has spaces and accents and with Vite's default port taken.
#[cfg(feature = "integration-inputs")]
#[test]
#[ignore = "requires npm, package registry and Playwright Chromium"]
fn generated_apps_install_build_and_run() {
    // Held for the whole test, so an app that finishes first cannot free the port for the other.
    let _ports =
        ["127.0.0.1:5173", "[::1]:5173"].map(|host| std::net::TcpListener::bind(host).ok());
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/test-web-app.mjs");
    let temp = tempfile::tempdir().unwrap();
    let mut plain = custom("npm-package", "tokens_css");
    plain.id = "personalizado".into();
    // Synced Figma variables can have the names of Tailwind's own ones.
    plain.reference_tokens = vec![
        token("--spacing", "dimension", "16px"),
        token("--font-weight-bold", "dimension", "700px"),
    ];
    let runs: Vec<_> = [builtin("acme-ds"), plain]
        .into_iter()
        .map(|ds| {
            let name = format!("Portal da Ação {}", ds.id);
            let root = temp.path().join(&name);
            write_all(&root, &render(&name, &ds).unwrap());
            if ds.id == "acme-ds" {
                std::fs::write(root.join("src/native.check.tsx"), NATIVE_ATTRIBUTES).unwrap();
            }
            let script = script.clone();
            std::thread::spawn(move || {
                let output = std::process::Command::new("node")
                    .arg(script)
                    .arg(&root)
                    .output();
                (name, output.unwrap())
            })
        })
        .collect();
    // Join every thread before asserting: a failure must not leave the others running.
    let results: Vec<_> = runs.into_iter().map(|run| run.join().unwrap()).collect();
    for (name, output) in &results {
        println!(
            "== {name}\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for (name, output) in results {
        assert!(output.status.success(), "{name}");
    }
}
