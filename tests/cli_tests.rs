//! §15.3 CLI テスト（各コマンド・JSON・終了コード・stdout/stderr 分離・日本語/空白パス）。

use std::process::{Command, Output};

use finda_tests::{cli_path, sample_tree};

fn run(data_dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(cli_path())
        .args(args)
        .env("LOCALAPPDATA", data_dir)
        .env("XDG_DATA_HOME", data_dir)
        .output()
        .expect("failed to run finda")
}

fn stdout_json(output: &Output) -> serde_json::Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(text.trim()).unwrap_or_else(|error| panic!("invalid JSON: {error}\n{text}"))
}

#[test]
fn version_and_stats_are_json() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(dir.path(), &["version", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["success"], true);
    assert_eq!(json["command"], "version");
    assert_eq!(json["data"]["version"], "2.0.0");
    assert_eq!(json["schema_version"], "1.0");
    assert!(output.stderr.is_empty(), "success should not log to stderr");

    let output = run(dir.path(), &["stats", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout_json(&output)["command"], "stats");
}

#[test]
fn live_search_with_japanese_and_space_in_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("my docs 日本語");
    sample_tree(&root);
    let root_arg = root.to_string_lossy().into_owned();
    let output = run(
        dir.path(),
        &["search", "report", "--mode", "live", "--root", &root_arg, "--json"],
    );
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["data"]["mode"], "live");
    assert_eq!(json["data"]["total"], 2);
    let names: Vec<&str> = json["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"report.pdf"));
}

#[test]
fn verify_missing_is_success_and_info_missing_is_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("no such file").to_string_lossy().into_owned();

    let output = run(dir.path(), &["verify", &path, "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["success"], true);
    assert_eq!(json["data"]["exists"], false);

    let output = run(dir.path(), &["info", &path, "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json = stdout_json(&output);
    assert_eq!(json["success"], false);
    assert_eq!(json["error"]["code"], "NOT_FOUND");
}

#[test]
fn argument_errors_use_exit_code_two_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(dir.path(), &["search", "x", "--limit", "0", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let json = stdout_json(&output);
    assert_eq!(json["success"], false);
    assert_eq!(json["error"]["code"], "INVALID_ARGUMENT");
}

#[test]
fn root_build_and_index_search_flow() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("docs");
    sample_tree(&root);
    let root_arg = root.to_string_lossy().into_owned();

    assert_eq!(run(dir.path(), &["root", "add", &root_arg, "--json"]).status.code(), Some(0));
    assert_eq!(run(dir.path(), &["index", "build", "--json"]).status.code(), Some(0));

    let output = run(dir.path(), &["search", "report", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["data"]["mode"], "index");
    assert_eq!(json["data"]["total"], 2);

    let output = run(dir.path(), &["search", "report"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("report.pdf"));
    assert!(text.contains("2 results"));
}

#[test]
fn content_search_flag_and_snippet() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("docs");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.md"), b"alpha beta gamma").unwrap();
    let root_arg = root.to_string_lossy().into_owned();

    assert_eq!(
        run(dir.path(), &["root", "add", &root_arg, "--json"])
            .status
            .code(),
        Some(0)
    );
    let config = dir.path().join("FindA").join("config.toml");
    let contents = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        contents.replace("content_search_enabled = false", "content_search_enabled = true"),
    )
    .unwrap();

    assert_eq!(
        run(dir.path(), &["index", "build", "--json"]).status.code(),
        Some(0)
    );
    let output = run(dir.path(), &["search", "beta", "--content", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["success"], true);
    assert_eq!(json["data"]["results"][0]["name"], "a.md");
    assert!(json["data"]["results"][0]["snippet"]
        .as_str()
        .unwrap()
        .contains("beta"));
}

#[test]
fn zero_results_is_success() {
    let dir = tempfile::tempdir().unwrap();
    let root_arg = dir.path().to_string_lossy().into_owned();
    let output = run(
        dir.path(),
        &["search", "nothing-matches-here", "--mode", "live", "--root", &root_arg, "--json"],
    );
    assert_eq!(output.status.code(), Some(0));
    let json = stdout_json(&output);
    assert_eq!(json["success"], true);
    assert_eq!(json["data"]["total"], 0);
}
