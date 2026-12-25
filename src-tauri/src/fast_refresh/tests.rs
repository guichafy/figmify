use super::*;
use serde_json::json;
use std::fs;

fn project(manifest: serde_json::Value) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
    dir
}

fn app() -> serde_json::Value {
    json!({"dependencies":{"react":"19"}, "devDependencies":{"vite":"^6.4.0"}})
}

#[test]
fn manager_declaration_and_its_lock_agree() {
    for (manager, lock) in [("pnpm", "pnpm-lock.yaml"), ("npm", "package-lock.json")] {
        let mut pkg = app();
        pkg["packageManager"] = json!(format!("{manager}@10.0.0"));
        let d = project(pkg);
        let root = d.path().canonicalize().unwrap();
        fs::write(root.join(lock), "").unwrap();
        let plan = inspect(&root).unwrap().unwrap();
        assert_eq!(plan.lock_file, Some(lock));
        assert!(plan.command.unwrap().starts_with(manager));
    }
}

#[test]
fn npm_by_default_and_vite_8_uses_a_compatible_plugin() {
    let mut manifest = app();
    manifest["devDependencies"]["vite"] = json!("~8.0.0");
    let d = project(manifest);
    let plan = inspect(&d.path().canonicalize().unwrap()).unwrap().unwrap();
    let cmd = plan.command.unwrap();
    assert!(cmd.starts_with("npm install ") && cmd.contains("@vitejs/plugin-react@6.0.1"));
}

#[test]
fn does_not_guess_a_manager_or_overwrite_nonstandard_configurations() {
    let d = project(app());
    let root = d.path().canonicalize().unwrap();
    fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
    fs::write(root.join("package-lock.json"), "{}").unwrap();
    assert!(inspect(&root).is_err());
    for settings in [
        json!({"scripts":{"dev":"vite --config ./tools/vite.ts"}}),
        json!({"scripts":{"dev":"vite web"}}),
        json!({"packageManager":"yarn@4.1.0"}),
        json!({"workspaces":["app/*"]}),
        json!({"devDependencies":{"vite":"workspace:*"}}),
    ] {
        let mut manifest = app();
        manifest
            .as_object_mut()
            .unwrap()
            .extend(settings.as_object().unwrap().clone());
        let d = project(manifest);
        assert!(
            inspect(&d.path().canonicalize().unwrap()).is_err(),
            "{settings}"
        );
    }
    for files in [
        vec!["vite.config.ts", "vite.config.js"],
        vec!["vite.config.cts"],
        vec!["vite.config.cjs"],
    ] {
        let d = project(app());
        for name in files {
            fs::write(d.path().join(name), "export default {}").unwrap();
        }
        assert!(inspect(&d.path().canonicalize().unwrap()).is_err());
    }
}

#[tokio::test]
async fn a_confirmation_is_bound_to_the_folder_and_reviewed_files() {
    let mut pkg = app();
    pkg["devDependencies"]["@vitejs/plugin-react"] = json!("4.7.0");
    let d = project(pkg.clone());
    let root = d.path().canonicalize().unwrap();
    let second = project(pkg.clone());
    let plan = inspect(&root).unwrap().unwrap();
    assert!(
        configure(&second.path().canonicalize().unwrap(), &plan.revision)
            .await
            .is_err()
    );
    pkg["scripts"] = json!({"dev":"vite"});
    fs::write(root.join("package.json"), pkg.to_string()).unwrap();
    assert!(configure(&root, &plan.revision).await.is_err());
    assert!(!root.join(plan.config_file).exists());
    let plan = inspect(&root).unwrap().unwrap();
    fs::write(
        root.join("vite.config.mjs"),
        "export default {base:'/mine/'}",
    )
    .unwrap();
    assert!(configure(&root, &plan.revision).await.is_err());
    assert_eq!(
        fs::read_to_string(root.join("vite.config.mjs")).unwrap(),
        "export default {base:'/mine/'}"
    );
}

#[cfg(unix)]
#[test]
fn links_and_dangling_links_cannot_be_used_for_setup() {
    for file in [
        "package.json",
        "vite.config.ts",
        "package-lock.json",
        "node_modules",
    ] {
        let d = project(app());
        let root = d.path().canonicalize().unwrap();
        let dest = root.join(file);
        if dest.exists() {
            fs::remove_file(&dest).unwrap();
        }
        std::os::unix::fs::symlink(root.join("absent"), dest).unwrap();
        assert!(inspect(&root).is_err(), "{file}");
    }
}

#[test]
fn offers_the_project_manager_and_a_new_config_without_writing_anything() {
    let dir = project(app());
    let root = dir.path().canonicalize().unwrap();
    fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
    let plan = inspect(&root).unwrap().unwrap();
    assert!(plan.create_config);
    assert_eq!(plan.config_file, "vite.config.mjs");
    let cmd = plan.command.unwrap();
    assert!(cmd.starts_with("pnpm add ") && cmd.contains("--ignore-scripts"));
    assert!(cmd.contains("@vitejs/plugin-react@4.7.0"));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
}

#[test]
fn skips_other_stacks_and_active_react_or_swc_configs() {
    for pkg in [
        json!({}),
        json!({"dependencies":{"vite":"7","vue":"3"}}),
        json!({"devDependencies":{"react":"18"}}),
        json!({"scripts":{"dev":"next dev"},"dependencies":{"react":"19","vite":"7"}}),
        json!({"scripts":{"dev":"react-router dev"},"dependencies":{"react":"19","vite":"7"}}),
    ] {
        let d = project(pkg);
        assert!(inspect(&d.path().canonicalize().unwrap())
            .unwrap()
            .is_none());
    }
    for plugin in ["@vitejs/plugin-react", "@vitejs/plugin-react-swc"] {
        let mut pkg = app();
        pkg["devDependencies"][plugin] = json!("*");
        let d = project(pkg);
        let root = d.path().canonicalize().unwrap();
        fs::write(
            root.join("vite.config.ts"),
            format!("import r from '{plugin}'; export default {{plugins:[r()]}}"),
        )
        .unwrap();
        assert!(inspect(&root).unwrap().is_none());
    }
}

#[test]
fn unsupported_syntax_never_falls_back_to_an_empty_config() {
    for text in [
        "export default { server: { hmr: false } }",
        "export default { plugins: [loadPlugins()] }\nfunction loadPlugins() {return [require('@vitejs/plugin-react')()]}",
        "import { reactRouter } from '@react-router/dev/vite'; export default { plugins: [reactRouter()] }",
        "export default { plugins: [custom], ...base }",
    ] {
        let d = project(app());
        let root = d.path().canonicalize().unwrap();
        fs::write(root.join("vite.config.js"),text).unwrap();
        assert!(inspect(&root).is_err(), "{text}");
    }
}

// Opt-in only. Run native detection and installation in disposable projects
// and verify a real component edit in the browser, rather than relying on
// package.json or the presence of an import as proof of live updates.
#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "requires npm, pnpm, package registry and Playwright Chromium"]
async fn setup_and_edit_a_live_react_component() {
    for (manager, vite) in [("npm", "8.0.1"), ("pnpm", "6.4.6")] {
        let d = project(json!({
            "name":"figmify-refresh-test","private":true,"type":"module",
            "scripts":{"dev":"vite","postinstall":"node -e \"require('fs').writeFileSync('ran-script','')\""},
            "dependencies":{"react":"19.2.4","react-dom":"19.2.4"},
            "devDependencies":{"vite":vite}
        }));
        let root = d.path().canonicalize().unwrap();
        if manager == "pnpm" {
            fs::write(
                root.join("pnpm-workspace.yaml"),
                "allowBuilds:\n  esbuild: true\n",
            )
            .unwrap();
        } else {
            fs::write(
                root.join("vite.config.ts"),
                "export default { server: { host: '127.0.0.1' } };",
            )
            .unwrap();
        }
        let plan = inspect(&root).unwrap().unwrap();
        println!("{}", plan.command.unwrap());
        configure(&root, &plan.revision).await.unwrap();
        assert!(inspect(&root).unwrap().is_none());
        assert!(!root.join("ran-script").exists());
        assert!(root.join(plan.lock_file.unwrap()).is_file());
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/test-fast-refresh.mjs");
        assert!(std::process::Command::new("node")
            .arg(script)
            .arg(&root)
            .status()
            .unwrap()
            .success());
    }
}

#[tokio::test]
async fn declared_swc_is_reused_and_custom_vite_options_survive() {
    let mut pkg = app();
    pkg["devDependencies"]["@vitejs/plugin-react-swc"] = json!("3");
    let dir = project(pkg.clone());
    let root = dir.path().canonicalize().unwrap();
    let config = root.join("vite.config.ts");
    fs::write(
        &config,
        "export default { server: { port: 5100 }, plugins: [other()] }",
    )
    .unwrap();
    let plan = inspect(&root).unwrap().unwrap();
    assert!(plan.command.is_none() && !plan.create_config);
    configure(&root, &plan.revision).await.unwrap();
    let saved = fs::read_to_string(config).unwrap();
    assert!(
        saved.contains("port: 5100")
            && saved.contains("other()")
            && saved.contains("@vitejs/plugin-react-swc")
    );
    assert!(inspect(&root).unwrap().is_none());
    assert!(configure(&root, &plan.revision).await.is_err());
    assert_eq!(
        fs::read_to_string(root.join("package.json")).unwrap(),
        pkg.to_string()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn setup_never_runs_programs_through_the_repository() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let script = |path: &Path, body: &str| {
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let (root, outside) = (base.join("repo"), base.join("outside"));
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(root.join("package.json"), app().to_string()).unwrap();
    // The manager is a shim that finds `node` by `PATH`, like the real ones.
    script(&outside.join("npm"), "#!/usr/bin/env node\n");
    script(&outside.join("node"), "#!/bin/sh\necho \"outside $1 $PATH\" >> ran\n");
    script(&root.join("bin/node"), "#!/bin/sh\necho repository >> ran\n");
    symlink(outside.join("npm"), root.join("bin/npm")).unwrap();

    let install = inspect(&root).unwrap().unwrap().install.unwrap();
    let dirs = [root.join("bin"), outside.clone()];
    install.run_from(&dirs, &root).await.unwrap();

    let ran = fs::read_to_string(root.join("ran")).unwrap();
    let (npm, path) = (outside.join("npm"), outside.display());
    assert_eq!(ran, format!("outside {} {path}\n", npm.display()));
}
