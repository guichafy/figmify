//! Exercise the binary, including paths and exit status, without launching Tauri.
use serde_json::Value;
use std::process::Command;

#[test]
fn cli_reads_scoped_designs_and_exports_without_overwriting_by_default() {
    let root = tempfile::tempdir().unwrap();
    let input = "screen.fig";
    std::fs::write(
        root.path().join(input),
        include_bytes!("fixtures/figma/laranjapay.fig"),
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_figmify-cli"))
            .arg("--root")
            .arg(root.path())
            .arg("--json")
            .args(args)
            .output()
            .unwrap()
    };
    let result = |args: &[&str]| {
        let output = run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert!(result(&["info", input])["nodeCount"].as_u64().unwrap() > 0);
    assert!(result(&["tree", input])[0]["children"].is_array());
    assert!(result(&["lint", input, "--preset", "strict"])["findings"].is_array());
    assert!(result(&["tokens", input])["tokens"].is_array());
    let full = result(&["tokens", input, "--all-tokens"]);
    assert!(full["tokens"].is_array());
    assert!(
        !run(&["export", input, "--out", "screen.png", "--all-tokens"])
            .status
            .success()
    );
    result(&["export", input, "--out", "all.css", "--all-tokens"]);
    assert_eq!(
        std::fs::read_to_string(root.path().join("all.css")).unwrap(),
        full["cssVariables"]
    );
    let frames = result(&["query", input, "//FRAME[@width > 0]", "--limit", "1"]);
    let frame = frames["nodes"][0]["nodeId"].as_str().unwrap();
    assert_eq!(
        result(&["diff", input, input, "--node", frame]),
        serde_json::json!({"added":[],"removed":[],"changed":[]})
    );
    for (out, magic) in [
        ("out.svg", b"<?xml".as_slice()),
        ("out.png", b"\x89PNG"),
        ("out.pdf", b"%PDF"),
        ("out.json", b"{"),
    ] {
        let mut args = vec!["export", input, "--out", out];
        if out != "out.json" {
            args.extend(["--node", frame]);
        }
        assert!(result(&args)["bytesWritten"].as_u64().unwrap() > 0);
        assert!(std::fs::read(root.path().join(out))
            .unwrap()
            .starts_with(magic));
        assert!(!run(&args).status.success());
    }
    assert!(!run(&["info", "../screen.fig"]).status.success());
    assert!(!run(&["export", input, "--out", ".git/out.svg"])
        .status
        .success());
    assert!(!run(&["export", input, "--out", input, "--force"])
        .status
        .success());
}
