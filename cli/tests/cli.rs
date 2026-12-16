//! Integration tests for the `boa` command-line interface.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

fn boa() -> Command {
    Command::new(env!("CARGO_BIN_EXE_boa"))
}

fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
    let id = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("boa-cli-{}-{id}-{name}", std::process::id()));
    fs::write(&path, contents).expect("failed to create temporary test file");
    path
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_graceful_failure(output: &Output, expected_error: &str) -> String {
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(output);
    assert!(!stderr.contains("panicked"), "the CLI panicked:\n{stderr}");
    assert!(
        stderr.contains(expected_error),
        "unexpected stderr:\n{stderr}"
    );
    stderr
}

#[test]
fn missing_file_reports_an_error_with_its_path() {
    let path = std::env::temp_dir().join(format!("boa-cli-{}-missing.js", std::process::id()));
    drop(fs::remove_file(&path));

    let output = boa().arg(&path).output().expect("failed to run boa");
    let stderr = assert_graceful_failure(&output, "failed to read file");
    assert!(
        stderr.contains(&path.file_name().unwrap().to_string_lossy().to_string()),
        "stderr should contain the file name:\n{stderr}"
    );
}

#[test]
fn dump_ast_missing_file_reports_an_error_with_its_path() {
    let path = std::env::temp_dir().join(format!("boa-cli-{}-missing-dump.js", std::process::id()));
    drop(fs::remove_file(&path));

    let output = boa()
        .args(["--dump-ast", "json"])
        .arg(&path)
        .output()
        .expect("failed to run boa");
    let stderr = assert_graceful_failure(&output, "failed to read file");
    assert!(
        stderr.contains(&path.file_name().unwrap().to_string_lossy().to_string()),
        "stderr should contain the file name:\n{stderr}"
    );
}

#[test]
fn malformed_script_reports_a_syntax_error_with_its_path() {
    let path = temp_file("malformed.js", b"function (\n");
    let output = boa().arg(&path).output().expect("failed to run boa");
    drop(fs::remove_file(&path));

    let stderr = assert_graceful_failure(&output, "SyntaxError");
    assert!(
        stderr.contains("malformed.js"),
        "stderr should contain the file name:\n{stderr}"
    );
}

#[test]
fn malformed_module_reports_a_syntax_error_with_its_path() {
    let path = temp_file("malformed.mjs", b"export const = 1;\n");
    let output = boa().arg(&path).output().expect("failed to run boa");
    drop(fs::remove_file(&path));

    let stderr = assert_graceful_failure(&output, "SyntaxError");
    assert!(
        stderr.contains("malformed.mjs"),
        "stderr should contain the file name:\n{stderr}"
    );
}

#[test]
fn invalid_expression_with_flowgraph_exits_with_an_error() {
    let output = boa()
        .args(["-e", "function (", "--flowgraph"])
        .output()
        .expect("failed to run boa");

    assert_graceful_failure(&output, "SyntaxError");
}

#[test]
fn valid_script_runs_normally() {
    let path = temp_file("valid.js", b"console.log(1 + 2);\n");
    let output = boa().arg(&path).output().expect("failed to run boa");
    drop(fs::remove_file(&path));

    assert!(
        output.status.success(),
        "unexpected stderr:\n{}",
        stderr(&output)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "3");
}
