use super::theme::{package_name, readable_on, theme_css};
use super::*;
use crate::design_systems::tokens_scanner::scan_repository_tokens;
use crate::design_systems::{CreateDesignSystemInput, DesignSystemStore};
use crate::figma::tokens::{extract_design_tokens_with_config, normalize_css_var, DesignToken};
use crate::storybook::{scan_repository_components, ScannedComponent};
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

/// A profile of a person without tokens, whose app is the plain Tailwind one.
fn personal() -> DesignSystemProfile {
    let mut ds = custom("local-custom", "tailwind");
    ds.id = "personal".into();
    ds.reference_tokens.clear();
    ds
}

/// One profile for each app.
fn profiles() -> [DesignSystemProfile; 3] {
    [builtin("shadcn-ui"), builtin("shadcn-base-ui"), personal()]
}

fn profile(id: &str) -> DesignSystemProfile {
    profiles().into_iter().find(|ds| ds.id == id).unwrap()
}

fn token(css_var: &str, token_type: &str, value: &str) -> DesignToken {
    DesignToken::profile_token(
        css_var, css_var, css_var, "Teste", token_type, value, "Teste",
    )
}

/// A profile after **Sincronizar** with a Figma file that has a light theme. The file has
/// only some of the tokens, under Figma names, and some are too weak for text or controls.
fn synced_light(id: &str) -> DesignSystemProfile {
    let variables: &[(&str, &str)] = match id {
        "shadcn-ui" | "shadcn-base-ui" => &[
            ("color/background", "#FFFFFF"),
            ("color/foreground", "#09090B"),
            ("color/muted-foreground", "#A1A1AA"),
            ("color/border", "#E4E4E7"),
            ("color/input", "#E4E4E7"),
            ("color/destructive", "#EF4444"),
            ("color/destructive-foreground", "#FAFAFA"),
        ],
        _ => &[("color/background", "#09090B")],
    };
    let tokens = variables.iter().map(|(name, value)| {
        let css_var = normalize_css_var(name);
        DesignToken::profile_token(
            css_var.clone(),
            *name,
            css_var,
            "Cores",
            "color",
            *value,
            "DS.fig",
        )
    });
    let mut store = DesignSystemStore::default();
    store.profiles = profiles().into();
    store.active_id = id.into();
    store.sync_reference_tokens_into_active(tokens.collect());
    store.active().clone()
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

/// What **Exportar** writes in the theme file of an app.
fn export(root: &Path, ds: &DesignSystemProfile, format: &str) {
    let bundle =
        extract_design_tokens_with_config(&[], &ds.reference_tokens, Some(&ds.token_config));
    let content = match format {
        "tailwind" => bundle.tailwind_theme,
        _ => bundle.css_variables,
    };
    // As **Tokens** shows it, and again when it is written.
    let content = complete_export(root, &content, &bundle.tokens);
    let written = complete_export(root, &content, &bundle.tokens);
    assert_eq!(written, content);
    std::fs::write(root.join(THEME_FILE), written).unwrap();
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
    let mut ds = personal();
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
    let css = theme_css(&ds, &scheme::theme(&ds, stack_for(&ds)));
    let (rule, comment) = css.split_at(css.find("\n/*").unwrap());
    assert_eq!(rule, expected + "}\n");
    let mut listed = comment.lines().filter(|line| line.starts_with(" * --"));
    for line in [
        "--hex-5: #12345 (ignored)",
        "--named: red (ignored)",
        "--var: var(--ok) (ignored)",
        "--comment: (invalid value) (ignored)",
        "--newline: (invalid value) (ignored)",
    ] {
        assert_eq!(listed.next(), Some(format!(" * {line}").as_str()));
    }
    assert_eq!(listed.next(), None);
}

#[test]
fn profiles_choose_their_stack() {
    for (id, stack) in [
        ("personal", Stack::Tailwind),
        ("shadcn-ui", Stack::Shadcn),
        ("shadcn-base-ui", Stack::Shadcn),
    ] {
        assert_eq!(stack_for(&profile(id)), stack, "{id}");
    }
    for (primitives, style, package) in [
        ("base-ui", "base-vega", "@base-ui/react"),
        ("radix-ui", "new-york", "radix-ui"),
        ("native", "new-york", "radix-ui"),
    ] {
        let mut ds = custom("shadcn-registry", "tailwind");
        ds.primitives = primitives.into();
        let files = render("Loja", &ds).unwrap();
        let json = |path: &str| serde_json::from_str::<Value>(&text(&files, path)).unwrap();
        assert_eq!(json("components.json")["style"], style, "{primitives}");
        let installed = json("package.json")["dependencies"].clone();
        for name in ["@base-ui/react", "radix-ui"] {
            assert_eq!(installed.get(name).is_some(), name == package, "{primitives}: {name}");
        }
        assert_eq!(text(&files, "AGENTS.md").contains("componha com `asChild`"), package == "radix-ui");
    }
    let mut aria = custom("shadcn-registry", "tailwind");
    aria.primitives = "react-aria".into();
    assert_eq!(stack_for(&aria), Stack::Tailwind);
    assert_eq!(
        stack_for(&custom("npm-package", "css_modules")),
        Stack::Tailwind
    );
}

#[test]
fn personal_apps_start_without_components() {
    let plain = render("Loja", &personal()).unwrap();
    assert!(!plain
        .iter()
        .any(|file| file.path.starts_with("src/components/ui/")));
    assert!(!text(&plain, "src/components/Examples.tsx").contains("import"));
}

type PropSummary = (String, bool, Vec<String>);

fn prop_summaries(component: &ScannedComponent) -> Vec<PropSummary> {
    let props = component.props.iter();
    props
        .map(|prop| (prop.name.clone(), prop.required, prop.options.clone()))
        .collect()
}

// These may have more props than the catalog lists, such as `asChild`.
#[test]
fn shadcn_components_are_scanned_with_the_catalog_props() {
    for ds in [builtin("shadcn-ui"), builtin("shadcn-base-ui")] {
        assert_eq!(ds.catalog_components.len(), 20, "{}", ds.id);
        assert_eq!(ds.code_connect.entries.len(), 20, "{}", ds.id);
        let dir = app(&ds);
        let scanned = scan_repository_components(dir.path()).unwrap();
        for expected in &ds.catalog_components {
            let found = scanned.iter().find(|c| c.name == expected.name);
            let found = found.unwrap_or_else(|| panic!("{}: missing {}", ds.id, expected.name));
            assert_eq!(found.file_path, expected.file_path);
            assert_eq!(found.import_path, expected.import_path);
            assert_eq!(found.export_type, expected.export_type);
            let props = prop_summaries(found);
            for prop in prop_summaries(expected) {
                assert!(props.contains(&prop), "{} {}: {prop:?}", ds.id, expected.name);
            }
        }
    }
}

#[test]
fn every_builtin_import_exists_in_its_own_app() {
    for ds in [builtin("shadcn-ui"), builtin("shadcn-base-ui")] {
        assert_eq!(unresolved_imports(&ds, app(&ds).path()), Vec::<String>::new(), "{}", ds.id);
    }
}

#[test]
fn another_profile_reports_what_the_app_lacks() {
    let dir = app(&builtin("shadcn-ui"));
    // The app has `button.tsx`. Only case-insensitive disks would find `Button.tsx`.
    let lacking = importing(&["@studio/ui/Button", "@/components/ui/Button", "@/components/ui/button"]);
    assert_eq!(
        unresolved_imports(&lacking, dir.path()),
        ["@/components/ui/Button", "@studio/ui/Button"]
    );
}

fn importing(paths: &[&str]) -> DesignSystemProfile {
    let mut ds = builtin("shadcn-ui");
    let component = ds.catalog_components[0].clone();
    ds.code_connect.entries.clear();
    ds.catalog_components = paths
        .iter()
        .map(|path| ScannedComponent {
            import_path: (*path).into(),
            ..component.clone()
        })
        .collect();
    ds
}

#[test]
fn imports_resolve_to_modules_and_declared_packages() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in ["a.tsx", "b.ts", "c/index.tsx", "d/index.ts", "e/other.tsx"] {
        let path = root.join("src").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    std::fs::create_dir_all(root.join("src/folder.tsx")).unwrap();
    std::fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"@studio/ui":"1.0.0","solo":"1.0.0"},
            "devDependencies":{"tool":"1.0.0"},"peerDependencies":{"peer":"1.0.0"}}"#,
    )
    .unwrap();
    let found = [
        "@/a",
        "@/b",
        "@/c",
        "@/d",
        "@studio/ui",
        "@studio/ui/x/Button",
        "solo/x",
        "tool",
    ];
    let missing = [
        "@/e",
        "@/folder",
        "@/nada",
        "@studio",
        "@studio/other",
        "peer",
        "solo2",
    ];

    let mut ds = importing(&[&found[..], &missing[..], &missing[..]].concat());
    let mut entry = builtin("shadcn-ui").code_connect.entries.remove(0);
    entry.import_path = "Aaa".into();
    ds.code_connect.entries = vec![entry.clone(), entry];
    let expected = [
        &[
            "@/e",
            "@/folder",
            "@/nada",
            "@studio",
            "@studio/other",
            "Aaa",
        ][..],
        &missing[5..],
    ];
    assert_eq!(unresolved_imports(&ds, root), expected.concat());

    for manifest in ["{", "[]", r#"{"dependencies":["solo"]}"#] {
        std::fs::write(root.join("package.json"), manifest).unwrap();
        assert_eq!(unresolved_imports(&importing(&["solo"]), root), ["solo"]);
    }
}

// Profiles are edited by hand and travel with repositories.
#[test]
fn hostile_imports_are_unresolved_and_never_leave_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    std::fs::create_dir_all(root.join("src/ui")).unwrap();
    for file in ["outside.tsx", "app/outside.tsx", "app/src/ui/a.tsx"] {
        std::fs::write(dir.path().join(file), "").unwrap();
    }
    std::fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"solo":"1.0.0","..":"1.0.0","a\\b":"1.0.0","":"1.0.0","@/x":"1.0.0"}}"#,
    )
    .unwrap();
    let absolute = dir.path().join("outside").display().to_string();
    let inside = root.join("src/ui/a").display().to_string();
    let mut hostile = vec![
        "",
        "@/",
        "@",
        "/",
        ".",
        "..",
        "./src/ui/a",
        "../outside",
        "@/../outside",
        "@/../../outside",
        "@/ui/../ui/a",
        "@/./ui/a",
        "@/ui//a",
        "@//ui/a",
        "@/ui/a/",
        "@/ui\\a",
        "@/..\\..\\outside",
        "@/ui/a\0",
        "a\\b",
        "solo/../../outside",
        "solo/..\\x",
        "solo//x",
        "solo/",
        " solo",
        "file:solo",
        absolute.as_str(),
        inside.as_str(),
    ];
    let absolute_module = format!("@/{absolute}");
    hostile.push(&absolute_module);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path(), root.join("src/link")).unwrap();
        std::os::unix::fs::symlink(root.join("src/ui/a.tsx"), root.join("src/b.tsx")).unwrap();
        hostile.extend(["@/link/outside", "@/b"]);
    }
    hostile.sort();
    assert_eq!(
        unresolved_imports(&importing(&["@/ui/a", "solo"]), &root),
        Vec::<String>::new()
    );
    assert_eq!(unresolved_imports(&importing(&hostile), &root), hostile);
}

// A profile may lack any token, and an undefined variable would leave the page without that color.
#[test]
fn tokens_used_by_the_styles_have_a_fallback() {
    let variable = regex::Regex::new(r"var\(\s*(--[\w-]+)\s*\)").unwrap();
    for ds in profiles() {
        let source = text(&render("Loja", &ds).unwrap(), "src/styles/index.css");
        for found in variable.captures_iter(&source) {
            assert!(found[1].starts_with("--brand"), "{}: {}", ds.id, &found[0]);
        }
    }
}

// Components written by hand or added by the shadcn CLI use these names.
#[test]
fn shadcn_styles_define_every_standard_color() {
    let pairs = ["card", "popover", "primary", "secondary", "accent"];
    let sidebar = ["sidebar", "sidebar-primary", "sidebar-accent"];
    let mut names: Vec<String> = [&pairs[..], &sidebar[..]]
        .concat()
        .iter()
        .flat_map(|name| [name.to_string(), format!("{name}-foreground")])
        .collect();
    names.extend((1..=5).map(|n| format!("chart-{n}")));
    names.extend(
        "background foreground muted muted-foreground destructive border input ring sidebar-border sidebar-ring"
            .split(' ')
            .map(String::from),
    );
    let styles = text(
        &render("Loja", &builtin("shadcn-ui")).unwrap(),
        "src/styles/index.css",
    );
    for name in &names {
        assert!(styles.contains(&format!("--color-{name}: ")), "{name}");
    }
}

// The `dark:` utilities and the `.dark` tokens apply only below that class.
#[test]
fn dark_stacks_only_add_the_dark_class_to_the_page() {
    let page = |ds: &str| text(&render("Loja", &profile(ds)).unwrap(), "index.html");
    let light = page("personal");
    assert!(!light.contains("class="));
    let dark = light.replace(
        "<html lang=\"pt-BR\">",
        "<html lang=\"pt-BR\" class=\"dark\">",
    );
    assert_eq!(page("shadcn-ui"), dark);
    for ds in profiles() {
        assert_eq!(ds.token_config.mode_strategy, "class-dark", "{}", ds.id);
        let styles = text(&render("Loja", &ds).unwrap(), "src/styles/index.css");
        assert!(
            styles.contains("@custom-variant dark (&:where(.dark, .dark *));"),
            "{}",
            ds.id
        );
    }
}

#[test]
fn synced_light_profiles_render_light_apps() {
    let files = render("Loja", &synced_light("shadcn-ui")).unwrap();
    assert!(!text(&files, "index.html").contains("class="));
    let theme = text(&files, THEME_FILE);
    assert!(theme.contains("  --background: #FFFFFF;\n"), "{theme}");
    assert!(
        !theme.contains("#18181B"),
        "kept a color of the dark preset: {theme}"
    );
}

/// The value of each variable on a page whose `<html>` matches only the given selectors.
fn values(css: &str, matching: &[&str]) -> std::collections::BTreeMap<String, String> {
    let comments = regex::Regex::new(r"(?s)/\*.*?\*/").unwrap();
    let rule = regex::Regex::new(r"([^{}]+)\{([^{}]*)\}").unwrap();
    let css = comments.replace_all(css, "");
    let mut found = std::collections::BTreeMap::new();
    // From the lowest to the highest specificity, in which the order of the rules decides.
    for selector in matching {
        for rule in rule.captures_iter(&css) {
            if selector
                .split(", ")
                .any(|selector| rule[1].trim() == selector)
            {
                for declaration in rule[2].split(';') {
                    if let Some((name, value)) = declaration.split_once(':') {
                        found.insert(name.trim().to_owned(), value.trim().to_owned());
                    }
                }
            }
        }
    }
    found
}

/// A light Figma file, with a dark mode for some of the tokens, on top of a built-in profile.
fn with_modes(id: &str, strategy: &str) -> DesignSystemProfile {
    let mut ds = synced_light(id);
    ds.token_config.mode_strategy = strategy.into();
    for token in &mut ds.reference_tokens {
        if token.source_doc == "DS.fig" && token.name.ends_with("background") {
            token.mode_values = [("Light", "#FFFFFF"), ("Dark", "#101014")]
                .map(|(k, v)| (k.into(), v.into()))
                .into();
        }
    }
    ds
}

const LIGHT_PAGE: [&str; 2] = [":root", ":root:not(.dark):not([data-theme])"];
const DARK_PAGE: [&str; 2] = [":root, .dark", ":root.dark:not([data-theme])"];

/// The page of a new app. The one of a personal profile is always light.
fn page_of(id: &str) -> [&'static str; 2] {
    if id == "personal" { LIGHT_PAGE } else { DARK_PAGE }
}

#[test]
fn exports_keep_what_the_app_needs() {
    for id in ["personal", "shadcn-ui"] {
        for (ds, page) in [(profile(id), page_of(id)), (synced_light(id), LIGHT_PAGE)] {
            for format in ["css", "tailwind"] {
                let dir = tempfile::tempdir().unwrap();
                let files = render("Loja", &ds).unwrap();
                write_all(dir.path(), &files);
                export(dir.path(), &ds, format);
                let css = std::fs::read_to_string(dir.path().join(THEME_FILE)).unwrap();
                let mut single = ds.clone();
                single.token_config.mode_strategy = "none".into();
                let scan = scan_repository_tokens(dir.path(), &single, &[], &[]).unwrap();
                assert_eq!(scan.detected_mode_strategy, "none", "{id} {format}");
                let created = values(&text(&files, THEME_FILE), &[":root"]);
                let exported = values(&css, &page);
                let theme = scheme::theme(&ds, stack_for(&ds));
                let sizes = ds
                    .reference_tokens
                    .iter()
                    .filter(|t| t.token_type == "dimension");
                let read = (theme.colors.keys().copied())
                    .chain(sizes.map(|token| token.css_var.as_str()))
                    .chain(["--brand", "--brand-foreground"]);
                for name in read {
                    let expected = created.get(name).or(theme.colors.get(name));
                    assert_eq!(exported.get(name), expected, "{id} {format} {name}: {css}");
                }
            }
        }
    }
}

// `index.html` may have been edited, so the export cannot make the page light.
#[test]
fn an_export_follows_the_page_that_the_app_already_has() {
    let dir = app(&builtin("shadcn-ui"));
    let css = exported(dir.path(), &synced_light("shadcn-ui"), "css");
    let value = &values(&css, &DARK_PAGE)["--background"];
    assert!(!color::Color::parse(value).unwrap().is_light(), "{css}");
    assert!(css.contains("\n * --background: "), "{css}");
}

#[test]
fn an_export_keeps_the_modes_of_the_file() {
    let ds = with_modes("shadcn-ui", "class-dark");
    for (page, matching, value) in [
        (synced_light("shadcn-ui"), LIGHT_PAGE, "#FFFFFF"),
        (builtin("shadcn-ui"), DARK_PAGE, "#101014"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_all(dir.path(), &render("Loja", &page).unwrap());
        export(dir.path(), &ds, "css");
        let css = std::fs::read_to_string(dir.path().join(THEME_FILE)).unwrap();
        assert_eq!(values(&css, &matching)["--background"], value, "{css}");
        // Another mode of the page still finds the values of the file.
        assert_eq!(values(&css, &[".dark"])["--color-background"], "#101014");
    }
}

#[test]
fn an_export_keeps_a_brand_changed_in_the_styles() {
    let dir = tempfile::tempdir().unwrap();
    let ds = personal();
    write_all(dir.path(), &render("Loja", &ds).unwrap());
    let theme = dir.path().join(THEME_FILE);
    let changed = ":root {\n  --brand: oklch(0.7 0.1 150);\n  --brand-foreground: #111;\n}\n";
    std::fs::write(&theme, changed).unwrap();
    export(dir.path(), &ds, "css");
    let css = values(&std::fs::read_to_string(theme).unwrap(), &[":root"]);
    assert_eq!(css["--brand"], "oklch(0.7 0.1 150)");
    assert_eq!(css["--brand-foreground"], "#111");
}

// A token of the file may have the name of the brand of the app, before and after an earlier export.
#[test]
fn repeated_exports_keep_the_brand_of_the_app() {
    let mut ds = personal();
    let app = render("Loja", &ds).unwrap();
    ds.token_config.css_prefix = None;
    ds.reference_tokens
        .push(token("--brand", "color", "#FF00FF"));
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &app);
    let mut written = Vec::new();
    for _ in 0..2 {
        export(dir.path(), &ds, "css");
        written.push(std::fs::read_to_string(dir.path().join(THEME_FILE)).unwrap());
    }
    let brand = &values(&text(&app, THEME_FILE), &[":root"])["--brand"];
    assert_eq!(&values(&written[0], &[":root"])["--brand"], brand);
    assert_eq!(written[0], written[1]);
}

/// Changes a file of the app like a person would.
fn edit(root: &Path, file: &str, change: impl Fn(&str) -> String) {
    let path = root.join(file);
    let source = std::fs::read_to_string(&path).unwrap();
    let changed = change(&source);
    assert_ne!(changed, source, "{file} did not change");
    std::fs::write(path, changed).unwrap();
}

fn app(ds: &DesignSystemProfile) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &render("Loja", ds).unwrap());
    dir
}

fn exported(root: &Path, ds: &DesignSystemProfile, format: &str) -> String {
    export(root, ds, format);
    std::fs::read_to_string(root.join(THEME_FILE)).unwrap()
}

// Prettier with `singleQuote` rewrites every file of the app.
#[test]
fn an_app_with_single_quotes_is_exported_like_any_other() {
    for id in ["personal", "shadcn-ui"] {
        for ds in [profile(id), synced_light(id)] {
            let (double, single) = (app(&ds), app(&ds));
            for file in ["src/styles/index.css", "src/project.ts", "index.html"] {
                edit(single.path(), file, |source| source.replace('"', "'"));
            }
            assert_eq!(
                exported(single.path(), &ds, "css"),
                exported(double.path(), &ds, "css"),
                "{id}"
            );
        }
    }
}

#[test]
fn an_export_keeps_the_brand_of_a_large_theme() {
    for id in ["personal", "shadcn-ui"] {
        let ds = profile(id);
        let dir = app(&ds);
        let edited = format!(":root {{\n  --brand: #ff0066;\n}}\n/*{}*/\n", "x".repeat(600 * 1024));
        std::fs::write(dir.path().join(THEME_FILE), edited).unwrap();
        let css = exported(dir.path(), &ds, "css");
        assert_eq!(values(&css, &[":root"])["--brand"], "#ff0066", "{id}");
    }
}

#[test]
fn an_export_keeps_any_valid_brand_and_lists_the_others() {
    for id in ["personal", "shadcn-ui"] {
        let ds = profile(id);
        let created = ds.brand_color.clone();
        let export = |brand: &str| {
            let dir = app(&ds);
            let edited = format!(
                ":root {{\n  --brand: {brand};\n  --brand-foreground: ivory;\n  --minha: #123456;\n}}\n"
            );
            std::fs::write(dir.path().join(THEME_FILE), edited).unwrap();
            let css = exported(dir.path(), &ds, "css");
            // The brand that the export wrote is the one of the app from then on.
            assert_eq!(
                exported(dir.path(), &ds, "css")
                    .matches("--brand: ")
                    .count(),
                1
            );
            css
        };
        for brand in [
            "teal",
            "var(--minha, #123456)",
            "color-mix(in oklab, #123456 40%, white)",
            "color-mix(\n    in oklab,\n    #123456 40%,\n    white\n  )",
        ] {
            let css = export(brand);
            let root = values(&css, &[":root"]);
            let written = brand.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(root["--brand"], written, "{id}: {css}");
            assert_eq!(root["--brand-foreground"], "ivory", "{id}");
            assert!(!css.contains("(ignored)"), "{id}: {css}");
        }
        for (brand, listed) in [
            ("url(a b)", "url(a b)"),
            ("teal !important", "(invalid value)"),
            // The export replaces the whole file, and the variable goes with it.
            ("var(--minha)", "var(--minha)"),
        ] {
            let css = export(brand);
            let root = values(&css, &[":root"]);
            assert_eq!(root["--brand"], created, "{id}: {css}");
            assert_eq!(root["--brand-foreground"], readable_on(&created), "{id}");
            assert!(
                css.contains(&format!("\n * --brand: {listed} (ignored)\n")),
                "{id}: {css}"
            );
        }
    }
    // This one is a token, so it is still in the file.
    let ds = builtin("shadcn-ui");
    let dir = app(&ds);
    edit(dir.path(), THEME_FILE, |css| {
        css.replace(
            &format!("--brand: {}", ds.brand_color),
            "--brand: var(--primary)",
        )
    });
    let css = exported(dir.path(), &ds, "css");
    assert_eq!(
        values(&css, &[":root"])["--brand"],
        "var(--primary)",
        "{css}"
    );
}

// The export replaces the whole file, and the variables of the person go with it.
#[test]
fn a_brand_foreground_without_its_variable_is_calculated_again() {
    let ds = builtin("shadcn-ui");
    let export = |foreground: &str| {
        let dir = app(&ds);
        let edited = format!(
            ":root {{\n  --brand: teal;\n  --brand-foreground: {foreground};\n  --minha: #123456;\n}}\n"
        );
        std::fs::write(dir.path().join(THEME_FILE), edited).unwrap();
        values(&exported(dir.path(), &ds, "css"), &[":root"])
    };
    for (foreground, written) in [
        ("var(--minha)", readable_on("teal")),
        (
            "color-mix(in oklab, var( --minha ), white)",
            readable_on("teal"),
        ),
        ("var(--brand-foreground)", readable_on("teal")),
        ("var(--minha, ivory)", "var(--minha, ivory)"),
        ("var(--background)", "var(--background)"),
    ] {
        let root = export(foreground);
        assert_eq!(root["--brand"], "teal", "{foreground}");
        assert_eq!(root["--brand-foreground"], written, "{foreground}");
    }
}

/// Maps a token of the file to the brand, as a person does in **Tokens**.
fn with_brand_token(id: &str, light: &str, dark: &str) -> DesignSystemProfile {
    let mut ds = synced_light(id);
    let mut brand = token("--cor-principal", "color", light);
    brand.mode_values = [("Light", light), ("Dark", dark)]
        .map(|(mode, value)| (mode.into(), value.into()))
        .into();
    ds.reference_tokens.push(brand);
    ds.token_config.mappings = vec![crate::design_systems::TokenMappingEntry {
        id: "brand".into(),
        figma_token_name: "--cor-principal".into(),
        figma_collection: None,
        token_type: "color".into(),
        code_token: "--brand".into(),
        usage_hint: None,
        mode_values: Default::default(),
        source: "manual".into(),
        notes: None,
    }];
    ds
}

#[test]
fn a_token_mapped_to_the_brand_becomes_the_brand_of_the_app() {
    for id in ["personal", "shadcn-ui"] {
        for format in ["css", "tailwind"] {
            let ds = with_brand_token(id, "#FDE047", "#1E3A8A");
            for (page, matching, brand, foreground) in [
                (synced_light(id), LIGHT_PAGE, "#FDE047", "#000000"),
                (profile(id), page_of(id), "#1E3A8A", "#FFFFFF"),
            ] {
                if id == "personal" && brand != "#FDE047" {
                    continue; // Its page is always light.
                }
                let dir = app(&page);
                let css = exported(dir.path(), &ds, format);
                let found = values(&css, &matching);
                assert_eq!(found["--brand"], brand, "{id} {format}: {css}");
                assert_eq!(
                    found["--brand-foreground"], foreground,
                    "{id} {format}: {css}"
                );
                // Without the mapping, this is the brand that the app already has.
                let css = exported(dir.path(), &synced_light(id), format);
                assert_eq!(
                    values(&css, &matching)["--brand"],
                    brand,
                    "{id} {format}: {css}"
                );
            }
            // A value that is not a color changes nothing.
            let dir = app(&profile(id));
            let css = exported(dir.path(), &with_brand_token(id, "azul", "azul"), format);
            assert_eq!(
                values(&css, &[":root"])["--brand"],
                profile(id).brand_color,
                "{id}"
            );
        }
    }
}

// The values for one mode would win over the ones that the page has for the other.
#[test]
fn pages_that_switch_modes_only_receive_the_brand() {
    let is_brand_only = |css: &str| {
        css.contains("  --brand: ") && !css.contains(":root:not(") && !css.contains(":root.dark")
    };
    for format in ["css", "tailwind"] {
        // A new page has one mode, whatever the project exports.
        let ds = with_modes("shadcn-ui", "media");
        let css = exported(app(&synced_light("shadcn-ui")).path(), &ds, format);
        assert!(
            css.contains("@media (prefers-color-scheme: dark)") && !is_brand_only(&css),
            "{format}: {css}"
        );
        for scheme in ["dark", "light"] {
            let dir = app(&synced_light("shadcn-ui"));
            edit(dir.path(), "src/styles/index.css", |css| {
                format!("{css}\n@media (prefers-color-scheme: {scheme}) {{\n  :root {{\n    color-scheme: {scheme};\n  }}\n}}\n")
            });
            let css = exported(dir.path(), &ds, format);
            assert!(is_brand_only(&css), "{format} {scheme}: {css}");
        }
    }
}

// A class or an attribute that the person adds to the page chooses the values of the file.
#[test]
fn values_for_the_page_give_way_to_other_modes() {
    for (ds, end) in [
        (synced_light("shadcn-ui"), "gets the class dark"),
        (builtin("shadcn-ui"), "loses the class dark"),
    ] {
        let css = exported(app(&ds).path(), &ds, "tailwind");
        let selector = if end.starts_with("gets") {
            "\n:root:not(.dark):not([data-theme]) {"
        } else {
            "\n:root.dark:not([data-theme]) {"
        };
        assert!(
            css.contains(selector) && css.contains(end),
            "{}: {css}",
            ds.id
        );
    }
}

#[test]
fn other_repositories_and_files_are_exported_as_they_are() {
    let ds = builtin("shadcn-ui");
    let bundle = extract_design_tokens_with_config(&[], &ds.reference_tokens, None);
    let dir = tempfile::tempdir().unwrap();
    let export = |content: &str| complete_export(dir.path(), content, &bundle.tokens);
    assert_eq!(export(&bundle.css_variables), bundle.css_variables);
    std::fs::create_dir_all(dir.path().join("src/styles")).unwrap();
    std::fs::write(
        dir.path().join("src/styles/index.css"),
        "@import \"./theme.css\";\nbody { background: var(--background, #fff); }",
    )
    .unwrap();
    assert_eq!(export(&bundle.css_variables), bundle.css_variables);
    write_all(dir.path(), &render("Loja", &ds).unwrap());
    assert_eq!(export(&bundle.dtcg_json), bundle.dtcg_json);
    assert_ne!(export(&bundle.css_variables), bundle.css_variables);
}

// The limits are the ones of every other file of the repository that Figmify inspects.
#[test]
fn apps_whose_files_cannot_be_inspected_are_exported_as_they_are() {
    let ds = builtin("shadcn-ui");
    let bundle = extract_design_tokens_with_config(&[], &ds.reference_tokens, None);
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &render("Loja", &ds).unwrap());
    let export = || complete_export(dir.path(), &bundle.css_variables, &bundle.tokens);
    assert_ne!(export(), bundle.css_variables);

    let styles = dir.path().join("src/styles/index.css");
    let original = std::fs::read_to_string(&styles).unwrap();
    std::fs::write(&styles, format!("{original}/*{}*/", "x".repeat(600 * 1024))).unwrap();
    assert_eq!(export(), bundle.css_variables);

    // Reading a pipe would wait forever for someone to write in it.
    #[cfg(unix)]
    {
        std::fs::remove_file(&styles).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&styles).status().unwrap();
        assert!(made.success());
        let (root, css, tokens) = (dir.path().to_owned(), bundle.css_variables.clone(), bundle.tokens.clone());
        let (done, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(complete_export(&root, &css, &tokens)));
        let written = answer.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(written, bundle.css_variables);
    }
}

// The page of these apps has fixed colors, so a profile cannot make it illegible.
#[test]
fn tailwind_apps_only_read_the_brand() {
    let variable = regex::Regex::new(r"var\(\s*(--[\w-]+)").unwrap();
    let files = render("Loja", &synced_light("personal")).unwrap();
    for file in files
        .iter()
        .filter(|file| file.path.starts_with("src/") && file.path != THEME_FILE)
    {
        for found in variable.captures_iter(&String::from_utf8_lossy(&file.bytes)) {
            assert!(
                found[1].starts_with("--brand"),
                "{}: {}",
                file.path,
                &found[0]
            );
        }
    }
}

#[test]
fn only_shadcn_apps_are_configured_for_the_shadcn_cli() {
    for ds in profiles() {
        let files = render("Loja", &ds).unwrap();
        let configured = files.iter().any(|file| file.path == "components.json");
        assert_eq!(configured, ds.id != "personal", "{}", ds.id);
        let script = format!(r#""shadcn": "npx --yes {}""#, crate::design_systems::shadcn_cli::PACKAGE);
        assert_eq!(text(&files, "package.json").contains(&script), configured, "{}", ds.id);
        assert_eq!(text(&files, "AGENTS.md").contains("npm run shadcn"), configured, "{}", ds.id);
    }
}

#[test]
fn fast_refresh_is_already_configured() {
    for ds in profiles() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write_all(&root, &render("Loja", &ds).unwrap());
        let plan = crate::fast_refresh::inspect(&root);
        assert!(matches!(plan, Ok(None)), "{}: {plan:?}", ds.id);
    }
}

#[test]
fn each_file_is_written_once_with_its_final_name() {
    for ds in profiles() {
        check_file_names(&render("Loja", &ds).unwrap());
    }
}

fn check_file_names(files: &[WebFile]) {
    let mut paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    for path in [
        ".env.example",
        ".gitignore",
        "AGENTS.md",
        "CLAUDE.md",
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
    for file in files {
        let content = String::from_utf8_lossy(&file.bytes);
        assert!(!content.contains("{{name}}"), "{}", file.path);
    }
}

// npm rewrites a lock whose keys were reordered, so only the name may differ.
#[test]
fn manifests_only_differ_from_the_template_in_the_name() {
    for (id, stack) in [
        ("personal", "tailwind"),
        ("shadcn-ui", "shadcn"),
        ("shadcn-base-ui", "shadcn-base"),
    ] {
        let files = render("Portal da Ação", &profile(id)).unwrap();
        for (file, names) in [("package.json", 1), ("package-lock.json", 2)] {
            let source = TEMPLATES
                .get_file(format!("stacks/{stack}/{file}"))
                .and_then(|file| file.contents_utf8())
                .unwrap();
            let rendered = text(&files, file);
            let name = r#""name": "portal-da-acao""#;
            assert_eq!(rendered.matches(name).count(), names, "{stack}/{file}");
            assert_eq!(rendered.replace(name, r#""name": "projeto-web""#), source);
        }
    }
}

#[test]
fn stacks_pin_the_same_shared_versions() {
    let manifest = |stack: &str| -> Value {
        let file = TEMPLATES.get_file(format!("stacks/{stack}/package.json"));
        serde_json::from_slice(file.unwrap().contents()).unwrap()
    };
    let base = manifest("tailwind");
    for stack in ["tailwind", "shadcn", "shadcn-base"] {
        let mut manifest = manifest(stack);
        // Checked in `only_shadcn_apps_are_configured_for_the_shadcn_cli`.
        manifest["scripts"].as_object_mut().unwrap().remove("shadcn");
        assert_eq!(manifest["scripts"], base["scripts"], "{stack}");
        assert_eq!(manifest["engines"], base["engines"], "{stack}");
        for group in ["dependencies", "devDependencies"] {
            for (name, version) in manifest[group].as_object().unwrap() {
                let exact = node_semver::Version::parse(version.as_str().unwrap());
                assert!(exact.is_ok(), "{stack}: {name} {version}");
                if let Some(shared) = base[group].get(name) {
                    assert_eq!(version, shared, "{stack}: {name}");
                }
            }
        }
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
const AS_CHILD: &str = r#"<Button asChild><a href="/">x</a></Button>"#;
#[cfg(feature = "integration-inputs")]
const RENDER: &str = r#"<Button nativeButton={false} render={<a href="/" />}>x</Button>"#;
#[cfg(feature = "integration-inputs")]
const SHADCN_USAGE: &str = r#"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Sidebar, SidebarNavItem } from "@/components/ui/sidebar";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

export const usage = (
  <form>
    <Label htmlFor="email" required>E-mail</Label>
    <Input id="email" name="email" type="email" value="" onChange={(e) => e.target.value} required />
    <Textarea placeholder="Notas" />
    <Checkbox aria-label="Receber avisos" />
    <Switch aria-label="Ativar alertas" />
    <Select defaultValue="a">
      <SelectTrigger aria-label="Escolha"><SelectValue placeholder="Escolha" /></SelectTrigger>
      <SelectContent><SelectItem value="a">Opção A</SelectItem><SelectItem value="b">Opção B</SelectItem></SelectContent>
    </Select>
    <Button type="submit" className="w-full" onClick={(e) => e.preventDefault()}>Enviar</Button>
    COMPOSED
    <Badge title="Plano">Ativo</Badge>
    <Avatar size="sm"><AvatarFallback>AB</AvatarFallback></Avatar>
    <Card id="orders" label="Pedidos" value="10"><CardContent>Hoje</CardContent><CardFooter>Fim</CardFooter></Card>
    <Card><CardHeader><CardTitle>Pedidos</CardTitle><CardDescription>Hoje</CardDescription></CardHeader></Card>
    <Tabs defaultValue="first">
      <TabsList><TabsTrigger value="first">Visão</TabsTrigger><TabsTrigger value="second">Detalhes</TabsTrigger></TabsList>
      <TabsContent value="first">Resumo</TabsContent><TabsContent value="second">Mais informações</TabsContent>
    </Tabs>
    <Separator orientation="horizontal" />
    <Sidebar><SidebarNavItem active>Painel</SidebarNavItem></Sidebar>
    <Table density="compact"><TableHeader><TableRow><TableHead>Item</TableHead></TableRow></TableHeader><TableBody><TableRow><TableCell>A</TableCell></TableRow></TableBody></Table>
    <Skeleton variant="line" />
    <Progress value={50} />
    <Dialog>DIALOG_TRIGGER<DialogContent><DialogHeader><DialogTitle>Título</DialogTitle><DialogDescription>Texto</DialogDescription></DialogHeader><DialogFooter>OK</DialogFooter></DialogContent></Dialog>
    <DropdownMenu>DROPDOWNMENU_TRIGGER<DropdownMenuContent><DropdownMenuItem>Item</DropdownMenuItem></DropdownMenuContent></DropdownMenu>
    <Tooltip>TOOLTIP_TRIGGER<TooltipContent>Texto</TooltipContent></Tooltip>
    <Alert id="notice"><AlertTitle>Aviso</AlertTitle><AlertDescription>Texto</AlertDescription></Alert>
  </form>
);
// @ts-expect-error the catalog defines the variants
export const button = <Button variant="primary">Abrir</Button>;
// @ts-expect-error the other primitives compose in another way
export const link = OTHER;
"#;

/// A module that renders every component of the profile: with the default props, with each option of
/// each prop, and as Code Connect describes. The build checks its types and the script opens it.
#[cfg(feature = "integration-inputs")]
fn catalog_check(ds: &DesignSystemProfile) -> String {
    type Props = Vec<(String, serde_json::Value)>;
    fn value(prop_type: &str, value: &str) -> serde_json::Value {
        match prop_type {
            "boolean" => serde_json::Value::Bool(value == "true"),
            "number" => value
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(serde_json::Value::Number)
                .unwrap_or_else(|| value.into()),
            _ => value.into(),
        }
    }
    let mut imports = String::new();
    let mut usages = String::new();
    let mut add = |name: &str, path: &str, export_type: &str, variations: Vec<Props>| {
        let id = format!("C{}", imports.lines().count());
        imports += &match export_type {
            "default" => format!("import {id} from {path:?};\n"),
            _ => format!("import {{ {name} as {id} }} from {path:?};\n"),
        };
        for props in variations {
            let (children, props): (Vec<_>, Vec<_>) =
                props.into_iter().partition(|(name, _)| name == "children");
            let props: String = props
                .iter()
                .map(|(name, v)| format!(" {name}={{{v}}}"))
                .collect();
            let children: String = children.iter().map(|(_, v)| format!("{{{v}}}")).collect();
            usages += &format!("    <{id}{props}>{children}</{id}>\n");
        }
    };
    for component in &ds.catalog_components {
        let defaults: Props = component
            .props
            .iter()
            .filter_map(|p| {
                Some((
                    p.name.clone(),
                    value(&p.prop_type, p.default_value.as_ref()?),
                ))
            })
            .collect();
        let mut variations = vec![defaults.clone()];
        for (index, prop) in component.props.iter().enumerate() {
            assert_eq!(defaults[index].0, prop.name, "{} has no example", prop.name);
            for option in &prop.options {
                let mut props = defaults.clone();
                props[index].1 = value(&prop.prop_type, option);
                variations.push(props);
            }
        }
        let c = component;
        add(&c.name, &c.import_path, &c.export_type, variations);
    }
    for entry in &ds.code_connect.entries {
        let mapped = entry.prop_mappings.iter().filter_map(|p| {
            let example = p.fixed_value.as_ref().or(p.default_value.as_ref())?;
            Some((p.code_prop.clone(), value(&p.prop_type, example)))
        });
        let mut props: Props = mapped.collect();
        let component = ds
            .catalog_components
            .iter()
            .find(|c| c.name == entry.component_name);
        for prop in component.iter().flat_map(|c| &c.props) {
            if prop.required && !props.iter().any(|(name, _)| *name == prop.name) {
                let example = prop.default_value.as_ref().unwrap();
                props.push((prop.name.clone(), value(&prop.prop_type, example)));
            }
        }
        add(
            &entry.component_name,
            &entry.import_path,
            &entry.export_type,
            vec![props],
        );
    }
    // Utilities that components from shadcn use and that depend on the styles and on the page.
    let dark = text(&render("Loja", ds).unwrap(), "index.html").contains("class=\"dark\"");
    let probe = match stack_for(ds) {
        Stack::Shadcn => format!(
            r#"<p id="dark-popover" data-dark={{{dark}}} className="bg-popover text-popover-foreground dark:underline">x</p>"#
        ),
        Stack::Tailwind => String::new(),
    };
    format!(
        r#"import {{ createRoot }} from "react-dom/client";
import {{ usage as controls }} from "./native.check";
import "./styles/index.css";
{imports}
export const usage = (
  <div id="catalog">
{usages}    {probe}
  </div>
);
createRoot(document.getElementById("root")!).render(location.search === "?controls" ? controls : usage);
"#
    )
}

// Opt-in only. Installs, builds and opens each app like a person would, in a
// folder whose name has spaces and accents and with Vite's default port taken.
#[cfg(feature = "integration-inputs")]
#[test]
#[ignore = "requires npm, package registry and Playwright Chromium"]
fn generated_apps_install_build_and_run() {
    use std::sync::Mutex;
    use std::time::Instant;

    // Each app runs npm, a build, Vite and Chromium. More at once would only compete for the CPU.
    const AT_ONCE: usize = 2;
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
    let light = ("Portal claro".to_owned(), synced_light("shadcn-ui"));
    // After **Exportar** in Tokens, whose default target is the theme file of the app.
    let mut branded = personal();
    branded.brand_color = "#0F766E".into();
    // With its prefix, no token could have the name of a Tailwind variable.
    branded.token_config.css_prefix = None;
    // Any design file has texts like these, and names that mean something else to Tailwind.
    let texts = [
        token("--slogan", "string", "Marca d'água }"),
        token("--title", "typography", "700 24px/32px \"Inter\""),
        token("--chamada", "string", "Compre agora!"),
        token("--imagem", "string", "Use url(foto !.png)"),
        token(
            "--logo",
            "string",
            "url(https://exemplo.com/@important/logo.png)",
        ),
        token("--foto", "string", "url(https://exemplo.com/a[1.png)"),
        token("--breakpoint-sm", "string", "Tablet"),
        token("--container-md", "string", "Até 640!"),
    ];
    let exported = [
        ("pessoal", branded.clone(), "css"),
        ("pessoal Tailwind", branded, "tailwind"),
        ("shadcn", synced_light("shadcn-ui"), "css"),
        (
            "shadcn com modos",
            with_modes("shadcn-ui", "class-dark"),
            "css",
        ),
        ("shadcn Tailwind", synced_light("shadcn-ui"), "tailwind"),
        (
            "shadcn com outra marca",
            with_brand_token("shadcn-ui", "#FDE047", "#1E3A8A"),
            "css",
        ),
        ("shadcn sistema", with_modes("shadcn-ui", "media"), "css"),
        (
            "shadcn Tailwind sistema",
            with_modes("shadcn-ui", "media"),
            "tailwind",
        ),
    ];
    let exported = exported.map(|(name, mut ds, format)| {
        ds.reference_tokens.extend(texts.clone());
        (format!("Exportado {name}"), ds, format)
    });
    let named = |ds: DesignSystemProfile| (format!("Portal da Ação {}", ds.id), ds);
    // The names and addresses that the script expects.
    let screens = pages_for(["Sign In", "Configurações {da} <conta>", "Sign In", "Component Type"]);
    let with_pages = [synced_light("shadcn-ui"), builtin("shadcn-base-ui"), plain.clone()]
        .map(|ds| (format!("Páginas {}", ds.id), ds));
    let pending: Vec<_> = [builtin("shadcn-ui"), builtin("shadcn-base-ui"), plain]
        .into_iter()
        .map(named)
        .chain([light])
        .chain(with_pages)
        .map(|(name, ds)| (name, ds, ""))
        .chain(exported)
        .map(|(name, ds, format)| {
            let root = temp.path().join(&name);
            let pages = if name.starts_with("Páginas") { screens.as_slice() } else { &[] };
            write_all(&root, &render_with(&name, &ds, pages).unwrap());
            if !format.is_empty() {
                export(&root, &ds, format);
            }
            let usage = if stack_for(&ds) == Stack::Shadcn {
                let base = ds.primitives == "base-ui";
                let trigger = |name: &str, label: &str| {
                    if base {
                        format!("<{name}Trigger render={{<Button />}}>{label}</{name}Trigger>")
                    } else {
                        format!("<{name}Trigger asChild><Button>{label}</Button></{name}Trigger>")
                    }
                };
                SHADCN_USAGE
                    .replace("COMPOSED", if base { RENDER } else { AS_CHILD })
                    .replace("OTHER", if base { AS_CHILD } else { RENDER })
                    .replace("DIALOG_TRIGGER", &trigger("Dialog", "Abrir"))
                    .replace("DROPDOWNMENU_TRIGGER", &trigger("DropdownMenu", "Menu"))
                    .replace("TOOLTIP_TRIGGER", &trigger("Tooltip", "Dica"))
            } else {
                "export const usage = null;".into()
            };
            // Tailwind only writes the queries of the classes that it finds, also in comments.
            let usage = format!("{usage}\n// sm:flex @md:flex\n");
            std::fs::write(root.join("src/native.check.tsx"), usage).unwrap();
            std::fs::write(root.join("src/catalog.check.tsx"), catalog_check(&ds)).unwrap();
            // Let Vite discover all primitive imports up front. Late optimization reloads the page.
            let index = std::fs::read_to_string(root.join("index.html")).unwrap();
            let catalog = index.replace("/src/main.tsx", "/src/catalog.check.tsx");
            std::fs::write(root.join("catalog.html"), catalog).unwrap();
            let brand = match name.contains("outra marca") {
                true => "#FDE047".into(),
                false => ds.brand_color.clone(),
            };
            let colors = scheme::theme(&ds, stack_for(&ds)).colors;
            let page = colors.get("--background").cloned();
            // Without a design system of its own, the page is `bg-slate-50` of Tailwind.
            let page = page.unwrap_or_else(|| "oklch(98.4% 0.003 247.858)".into());
            (name, root, [brand, page])
        })
        .collect();
    let total = pending.len();
    let pending = Mutex::new(pending);
    let results = Mutex::new(Vec::new());
    // The scope joins every thread before asserting: a failure must not leave the others running.
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| loop {
                let next = pending.lock().unwrap().pop();
                let Some((name, root, colors)) = next else {
                    break;
                };
                let start = Instant::now();
                let mut node = std::process::Command::new("node");
                let output = node.arg(&script).arg(&root).args(colors).output().unwrap();
                println!(
                    "== {name} ({:.0?})\n{}{}",
                    start.elapsed(),
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
                let result = (name, output.status.success());
                results.lock().unwrap().push(result);
            });
        }
    });
    let results = results.into_inner().unwrap();
    assert_eq!(results.len(), total);
    for (name, success) in results {
        assert!(success, "{name}");
    }
}
