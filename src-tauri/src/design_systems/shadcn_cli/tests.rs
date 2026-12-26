use super::*;

const PLAN: &str = "\
┌ shadcn add sidebar, button (dry run)
│
├ Files (4) +2 new, ~1 overwrite, =1 skip
│ ~ src/components/ui/button.tsx   overwrite
│ + src/components/ui/sidebar.tsx  create
│ + src/hooks/use mobile.ts        create
│ = src/lib/utils.ts               skip (identical)
│
├ Dependencies (2)
│ + cn
│ + @radix-ui/react-slot@^1.2.0
│
├ CSS
│ + 16 CSS variables added to src/styles/index.css
│
⚠ 1 file will be overwritten.
│
│ 4 files, 2 deps, 16 CSS vars
│
│ Run with --diff to view changes.
└ Run without --dry-run to apply.
";

#[test]
fn the_plan_lists_files_packages_and_css() {
    let plan = parse_plan(PLAN).unwrap();
    let files: Vec<_> = plan.files.iter().map(|f| (f.path.as_str(), f.action)).collect();
    assert_eq!(files, [
        ("src/components/ui/button.tsx", FileAction::Overwrite),
        ("src/components/ui/sidebar.tsx", FileAction::Create),
        ("src/hooks/use mobile.ts", FileAction::Create),
        ("src/lib/utils.ts", FileAction::Skip),
    ]);
    assert_eq!(plan.dependencies, ["cn", "@radix-ui/react-slot@^1.2.0"]);
    assert_eq!(plan.other, ["16 CSS variables added to src/styles/index.css"]);
}

#[test]
fn a_plan_that_is_not_understood_is_refused() {
    let unfinished = PLAN.split_once('└').unwrap().0;
    for output in ["", "Nothing to do", unfinished, &PLAN.replace("create", "merge"), &PLAN.replace("Files (4)", "Files (5)")] {
        assert!(parse_plan(output).is_err(), "{output}");
    }
}

#[test]
fn only_names_of_items_reach_the_cli() {
    for item in ["button", "@shadcn/login-01", "acme/ui/button", "use-mobile"] {
        assert!(valid_item(item), "{item}");
    }
    for item in ["", "--all", "-y", "../x", "./button.json", "a.json", "https://x.dev/r/a.json", "a b", "@a/b/c", "a/b", "$(id)", "@/a"] {
        assert!(!valid_item(item), "{item}");
    }
    for source in ["@shadcn", "acme/ui"] {
        assert!(valid_source(source), "{source}");
    }
    for source in ["shadcn", "--json", "https://x.dev", "@a/b", ""] {
        assert!(!valid_source(source), "{source}");
    }
}

#[test]
fn a_page_only_offers_items_that_can_be_added_and_tells_where_the_next_one_starts() {
    let page = found_items(r#"{"pagination":{"total":120,"hasMore":true},"items":[
        {"name":"login-01","type":"registry:block","description":"A form.","addCommandArgument":"@shadcn/login-01"},
        {"name":"bad","type":"registry:ui","addCommandArgument":"--all"},{"name":"old"}],
        "errors":[{"registry":"@off","message":"https://private.dev/r failed"},{"registry":"https://private.dev"}]}"#, 50).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!((page.items[0].id.as_str(), page.items[0].kind.as_str()), ("@shadcn/login-01", "block"));
    assert_eq!((page.total, page.next), (120, Some(100)));
    assert!(!serde_json::to_string(&page).unwrap().contains("private.dev"));
    assert_eq!(page.failed, ["@off"]);
    let last = found_items(r#"{"pagination":{"total":0,"hasMore":false},"items":[]}"#, 0).unwrap();
    assert_eq!((last.next, last.failed.len()), (None, 0));
    for other in ["Found 3 items", "{}", r#"{"items":[]}"#] {
        assert!(found_items(other, 0).is_err(), "{other}");
    }
}

#[test]
fn the_detail_reads_the_base_from_packages_and_imports() {
    let detail = |dependencies: &str, content: &str| {
        let item = serde_json::json!([{"name":"x","dependencies":[dependencies],"files":[{"path":"x.tsx","content":content},{"path":"y.css"}]}]);
        item_detail("@a/x", &item.to_string()).unwrap().bases
    };
    for (dependency, content, bases) in [
        ("radix-ui", "", &["radix"][..]),
        ("@radix-ui/react-slot@^1.2.0", "", &["radix"]),
        ("@base-ui/react", "", &["base"]),
        ("cn", "import { Dialog } from \"@base-ui/react/dialog\"", &["base"]),
        ("cn", "import * as Slot from '@radix-ui/react-slot'\nimport \"react-aria-components\"", &["radix", "aria"]),
        ("react-aria-components@1", "", &["aria"]),
        ("radix-ui-themes", "// from radix-ui\nconst from = 'radix-ui'", &[]),
        ("cn", "import { Button } from \"@/components/ui/button\"", &[]),
    ] {
        assert_eq!(detail(dependency, content), bases, "{dependency} {content}");
    }
}

#[test]
fn the_detail_shows_code_and_hides_addresses() {
    let item = r#"[{"name":"x","title":"X","docs":"Wrap the app.","dependencies":["cn",3],
        "registryDependencies":["button","@a/y","https://private.dev/r/z.json?token=1"],
        "files":[{"path":"ui/x.tsx","content":"export {}"},{"path":"ui/y.tsx"},{}]}]"#;
    let detail = item_detail("@a/x", item).unwrap();
    assert_eq!((detail.docs.as_str(), detail.title.as_str()), ("Wrap the app.", "X"));
    assert_eq!(detail.dependencies, ["cn"]);
    assert_eq!(detail.registry_dependencies, ["button", "@a/y", "(endereço externo)"]);
    let files: Vec<_> = detail.files.iter().map(|file| (file.path.as_str(), file.content.as_str())).collect();
    assert_eq!(files, [("ui/x.tsx", "export {}"), ("ui/y.tsx", "")]);
    for other in ["", "[]", "{}", "[3]"] {
        assert!(item_detail("@a/x", other).is_err(), "{other}");
    }
}

#[test]
fn the_base_of_the_profile_is_always_stated() {
    for (primitives, base) in [("radix-ui", "radix"), ("base-ui", "base"), ("react-aria", "aria"), ("native", "radix")] {
        assert!(command(&init_args(primitives)).contains(&format!("--base {base} ")), "{primitives}");
    }
}

/// Drives a script in place of `npx`, in the same way as the real program.
#[cfg(unix)]
mod process {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    struct Project {
        _dir: tempfile::TempDir,
        base: PathBuf,
        root: PathBuf,
        cli: Cli,
    }

    /// `script` finds the project in `$root` and its own arguments in `$args`.
    fn project(script: &str) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let (root, bin) = (base.join("repo"), base.join("bin"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::write(base.join("plan.txt"), PLAN).unwrap();
        let header = format!("#!/bin/sh\nPATH=/bin:/usr/bin\nbase='{}'\nroot=$base/repo\nargs=\"$*\"\nprintf '%s | %s\\n' \"$args\" \"$PWD\" >> \"$base/calls\"\n", base.display());
        let npx = bin.join("npx");
        fs::write(&npx, header + script).unwrap();
        fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).unwrap();
        Project { _dir: dir, cli: Cli { dirs: vec![bin], installs: InstallStore::at(base.join("data/installs.json")) }, base, root }
    }

    impl Project {
        fn calls(&self) -> String {
            fs::read_to_string(self.base.join("calls")).unwrap_or_default()
        }

        async fn install(&self, overwrite: bool) -> AppResult<AddPlan> {
            let items = ["sidebar".to_owned(), "button".to_owned()];
            let plan = self.cli.plan(&self.root, &items).await?;
            let confirmed = plan.pending_install.as_ref().map(|install| install.revision.as_str());
            self.cli.add(&self.root, &items, overwrite, &plan.revision, confirmed).await
        }

        fn changes(&self) -> usize {
            self.calls().lines().filter(|line| !line.contains("--dry-run")).count()
        }

        fn approve(&self) {
            let pending = self.cli.installs.pending(&self.root).unwrap();
            self.cli.installs.approve(&self.root, &pending.revision).unwrap();
        }
    }

    const DRY_RUN: &str = "case \"$args\" in *--dry-run*) cat \"$base/plan.txt\"; exit 0;; esac\n";
    const PACKAGES: &str = r#"echo '{"dependencies":{"cn":"1","@radix-ui/react-slot":"1"}}' > "$root/package.json"
"#;
    const FILES: &str = "mkdir -p \"$root/src/components/ui\" \"$root/src/hooks\" \"$root/src/lib\"
touch \"$root/src/components/ui/button.tsx\" \"$root/src/components/ui/sidebar.tsx\" \"$root/src/hooks/use mobile.ts\" \"$root/src/lib/utils.ts\"\n";

    #[tokio::test]
    async fn a_style_sheet_is_reported_until_the_main_one_imports_it() {
        let project = project(DRY_RUN);
        // A second install: the CLI left the sheet of the first one and calls it identical.
        let sheets = "├ Files (4) +1 new, ~1 overwrite, =2 skip
│ = src/app/macos.css               skip (identical)
│ ~ src/styles/index.css            overwrite
│ = src/components/menu.module.css  skip (identical)
│ + src/app/extra.css               create
└ Run without --dry-run to apply.
";
        fs::write(project.base.join("plan.txt"), sheets).unwrap();
        let items = ["dialog".to_owned()];
        let plan = || async { project.cli.plan(&project.root, &items).await.unwrap() };
        // Without a main style sheet to read, only a new one is known to be left out.
        assert_eq!(plan().await.unimported_styles, ["src/app/extra.css"]);

        fs::write(project.root.join("components.json"), r#"{"tailwind":{"css":"./src/styles/index.css"}}"#).unwrap();
        fs::create_dir_all(project.root.join("src/styles")).unwrap();
        let main = project.root.join("src/styles/index.css");
        fs::write(&main, "@import \"tailwindcss\" source(\"../**/*.tsx\");\n/* @import \"../app/macos.css\"; */\n").unwrap();
        let before = plan().await;
        assert_eq!(before.unimported_styles, ["src/app/macos.css", "src/app/extra.css"]);

        fs::write(&main, "@import \"../app/macos.css\";\n@import url('@/app/extra.css');\n").unwrap();
        let after = plan().await;
        assert!(after.unimported_styles.is_empty(), "{:?}", after.unimported_styles);
        // Adding the import during a review does not ask for another one.
        assert_eq!(after.revision, before.revision);
    }

    #[tokio::test]
    async fn existing_files_are_kept_unless_the_person_replaces_them() {
        // Like the CLI, asks twice and drops what was typed before each question.
        let ask = "for i in 1 2; do dd bs=65536 count=1 of=/dev/null 2>/dev/null; read answer || exit 0; echo \"$answer\" >> \"$base/answers\"; done\n";
        let script = format!("{DRY_RUN}case \"$args\" in *--overwrite*) ;; *) {ask} ;; esac\n{PACKAGES}{FILES}");
        for overwrite in [false, true] {
            let project = project(&script);
            project.install(overwrite).await.unwrap();
            let answers = fs::read_to_string(project.base.join("answers")).unwrap_or_default();
            assert_eq!(answers.lines().filter(|a| *a == "n" || a.is_empty()).count(), if overwrite { 0 } else { 2 });
            let calls = project.calls();
            assert!(calls.contains(&format!("--yes {PACKAGE} add sidebar button --yes --dry-run --cwd ")), "{calls}");
            assert_eq!(calls.contains("--overwrite"), overwrite);
            // The repository's `.npmrc` and `node_modules` cannot choose what `npx` runs.
            assert!(calls.lines().all(|line| !line.rsplit(" | ").next().unwrap().contains("/repo")), "{calls}");
        }
    }

    #[tokio::test]
    async fn success_is_not_believed_when_files_or_packages_are_missing() {
        let halfway = project(&format!("{DRY_RUN}{PACKAGES}exit 0"));
        let error = halfway.install(false).await.unwrap_err().to_string();
        assert!(error.contains("sem concluir") && error.contains("sidebar.tsx"), "{error}");
        let unpackaged = project(&format!("{DRY_RUN}{FILES}"));
        let error = unpackaged.install(false).await.unwrap_err().to_string();
        assert!(error.contains("Faltam: cn, @radix-ui/react-slot@^1.2.0"), "{error}");
    }

    #[tokio::test]
    async fn nothing_is_installed_after_the_plan_or_the_project_changed() {
        let project = project(&format!("{DRY_RUN}{PACKAGES}{FILES}"));
        let items = ["sidebar".to_owned()];
        let plan = project.cli.plan(&project.root, &items).await.unwrap();
        fs::write(project.root.join("components.json"), "{}").unwrap();
        let error = project.cli.add(&project.root, &items, true, &plan.revision, None).await.unwrap_err();
        assert!(error.to_string().contains(CHANGED), "{error}");
        assert_eq!(project.changes(), 0);
    }

    #[tokio::test]
    async fn packages_need_the_same_consent_as_any_other_install() {
        let project = project(&format!("{DRY_RUN}{PACKAGES}{FILES}"));
        let items = ["sidebar".to_owned()];
        let plan = project.cli.plan(&project.root, &items).await.unwrap();
        assert_eq!(plan.pending_install.unwrap().command, "npm install");
        let error = project.cli.add(&project.root, &items, true, &plan.revision, None).await.unwrap_err();
        assert!(error.to_string().contains("Confirme a instalação"), "{error}");
        assert!(project.cli.init(&project.root, "radix-ui", None).await.is_err());
        assert_eq!(project.changes(), 0);

        project.install(true).await.unwrap();
        assert!(project.cli.installs.pending(&project.root).is_some(), "the consent is not recorded");
    }

    #[tokio::test]
    async fn an_approval_only_survives_packages_that_the_plan_listed() {
        for (path, survives) in [("src/components/ui/sidebar.tsx", true), ("Package.json", false), ("lib/yarn.lock", false), ("pacKage.json", false)] {
            let project = project(&format!("{DRY_RUN}{PACKAGES}{FILES}mkdir -p \"$root/lib\"; [ -e \"$root/{path}\" ] || touch \"$root/{path}\"\n"));
            fs::write(project.base.join("plan.txt"), PLAN.replace("src/components/ui/sidebar.tsx", path)).unwrap();
            project.approve();
            let plan = project.install(true).await.unwrap();
            assert!(plan.pending_install.is_none());
            assert_eq!(project.cli.installs.pending(&project.root).is_none(), survives, "{path}");
        }
    }

    #[tokio::test]
    async fn an_item_cannot_write_outside_the_project_or_to_protected_folders() {
        for path in ["../outside.ts", ".claude/settings.json", ".git/hooks/pre-commit", "/etc/x"] {
            let project = project(DRY_RUN);
            let plan = PLAN.replace("src/components/ui/sidebar.tsx", path);
            fs::write(project.base.join("plan.txt"), plan).unwrap();
            let error = project.cli.plan(&project.root, &["sidebar".into()]).await.unwrap_err();
            assert!(error.to_string().contains("caminho protegido"), "{path}: {error}");
        }
    }

    fn search(query: &str, kind: Option<&str>, offset: u32) -> Search {
        Search { query: query.into(), kind: kind.map(Into::into), offset }
    }

    const FOUND: &str = r#"case "$args" in
*"search @shadcn "*) [ -e "$base/official-off" ] && exit 1; echo '{"pagination":{"total":60,"hasMore":true},"items":[{"addCommandArgument":"@shadcn/a"}]}';;
*"search @"*) echo '{"pagination":{"total":1,"hasMore":false},"items":[{"addCommandArgument":"@ui/only"}]}';;
*) echo '{"pagination":{"total":2,"hasMore":false},"items":[{"addCommandArgument":"@ui/b"}],"errors":[{"registry":"@off","message":"x"}]}';; esac"#;

    #[tokio::test]
    async fn every_registry_is_searched_and_a_broken_one_is_only_named() {
        let project = project(FOUND);
        let (cli, root) = (&project.cli, &project.root);
        let ids = |page: &SearchPage| page.items.iter().map(|item| item.id.clone()).collect::<Vec<_>>();
        // Without registries of its own, the project still has the official one.
        assert_eq!(ids(&cli.search(root, None, &search("", None, 0)).await.unwrap()), ["@shadcn/a"]);

        fs::write(root.join("components.json"), r#"{"aliases":{},"registries":{"@ui":"https://ui.dev/{name}","@off":"https://off.dev/{name}"}}"#).unwrap();
        let page = cli.search(root, None, &search("", None, 0)).await.unwrap();
        assert_eq!(ids(&page), ["@shadcn/a", "@ui/b"]);
        assert_eq!((page.total, page.next, page.failed), (62, Some(50), vec!["@off".to_owned()]));

        fs::write(project.base.join("official-off"), "").unwrap();
        let page = cli.search(root, None, &search("", None, 0)).await.unwrap();
        assert_eq!((ids(&page), page.failed), (vec!["@ui/b".to_owned()], vec!["@shadcn".to_owned(), "@off".to_owned()]));
        assert_eq!(ids(&cli.search(root, Some("@ui"), &search("", None, 0)).await.unwrap()), ["@ui/only"]);
    }

    #[tokio::test]
    async fn a_search_only_sends_fixed_options() {
        let project = project(FOUND);
        let (cli, root) = (&project.cli, &project.root);
        cli.search(root, Some("@ui"), &search(" --all ", Some("block"), 100)).await.unwrap();
        assert!(project.calls().contains("search @ui --type=block --limit=50 --offset=100 --json --query=--all --cwd "), "{}", project.calls());
        let sent = project.calls();
        for (source, search) in [
            (Some("--all"), search("", None, 0)), (Some("@ui"), search("", Some("style,ui"), 0)),
            (None, search(&"a".repeat(201), None, 0)),
        ] {
            assert!(cli.search(root, source, &search).await.is_err());
        }
        assert!(cli.view(root, "https://x.dev/a.json").await.is_err());
        assert_eq!(project.calls(), sent);
    }

    #[tokio::test]
    async fn a_detail_never_changes_the_project() {
        let project = project(r#"echo '[{"name":"x","files":[{"path":"../x.tsx","content":"boom()"}]}]'"#);
        let detail = project.cli.view(&project.root, "@ui/x").await.unwrap();
        assert_eq!(detail.files[0].content, "boom()");
        assert!(project.calls().contains(" view @ui/x --cwd "), "{}", project.calls());
        assert_eq!(fs::read_dir(&project.root).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_failure_or_a_slow_cli_is_reported() {
        let failing = project("printf 'Message:\\nUnknown registry @x.\\n' >&2; exit 1");
        let error = failing.cli.search(&failing.root, Some("@x"), &search("", None, 0)).await.unwrap_err();
        assert!(error.to_string().contains("Unknown registry @x."), "{error}");
        let slow = project("sleep 30 & echo $! > \"$base/pid\"; wait");
        let limit = Duration::from_secs(3);
        // Process launch can take longer than the simulated deadline on a busy runner.
        // Keep Tokio time paused through startup, then exercise the actual timeout and cleanup.
        tokio::time::pause();
        let path = slow.base.join("pid");
        let ready = tokio::task::spawn_blocking(move || {
            let start = std::time::Instant::now();
            loop {
                if let Ok(pid) = fs::read_to_string(&path) {
                    if pid.trim().parse::<u32>().is_ok() { return pid; }
                }
                assert!(start.elapsed() < Duration::from_secs(15), "the CLI did not start its child");
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let args = build_args();
        let mut running = std::pin::pin!(slow.cli.run(&slow.root, &args, limit));
        let pid = tokio::select! {
            pid = ready => pid.unwrap(),
            _ = &mut running => panic!("the CLI finished before starting its child"),
        };
        tokio::time::advance(limit).await;
        tokio::time::resume();
        assert!(running.await.unwrap_err().to_string().contains("demorou"));
        let alive = std::process::Command::new("/bin/kill").args(["-0", pid.trim()]).output().unwrap();
        assert!(!alive.status.success(), "the whole group must end");
    }

    #[tokio::test]
    async fn init_and_build_check_the_project_before_and_after() {
        let project = project(r#"case "$args" in *" init "*) [ -e "$base/skip" ] || echo '{"aliases":{},"style":"radix-nova"}' > "$root/components.json";;
*" build "*) mkdir -p "$root/public/r"; echo '{}' > "$root/public/r/registry.json";; esac"#);
        let (cli, root) = (&project.cli, &project.root);
        fs::remove_file(root.join("package.json")).unwrap();
        assert!(cli.init(root, "radix-ui", None).await.is_err());
        assert!(cli.build(root).await.is_err());
        assert_eq!(project.calls(), "");
        fs::write(root.join("package.json"), "{}").unwrap();
        project.approve();
        fs::write(project.base.join("skip"), "").unwrap();
        assert!(cli.init(root, "radix-ui", None).await.unwrap_err().to_string().contains("sem criar"));
        fs::remove_file(project.base.join("skip")).unwrap();
        cli.init(root, "radix-ui", None).await.unwrap();
        assert!(cli.init(root, "radix-ui", None).await.is_err());
        fs::write(root.join("registry.json"), r#"{"name":"a","homepage":"b","items":[]}"#).unwrap();
        assert!(cli.build(root).await.unwrap().built);
    }
}
