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

#[cfg(target_os = "linux")]
#[test]
fn invalid_history_file_is_not_overwritten_on_exit() {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let id = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("boa-cli-history-{}-{id}", std::process::id()));
    fs::create_dir_all(&dir).expect("failed to create temporary directory");
    let history = dir.join(".boa_history");
    let original = b"#V2\n1+1\n\xff\n2+2\n";
    fs::write(&history, original).expect("failed to create history file");

    // Use `script` to provide a pseudo-terminal so `boa` starts its REPL.
    let command = format!("\"{}\" --quiet", env!("CARGO_BIN_EXE_boa"));
    let mut child = Command::new("script")
        .args(["-qefc", &command, "/dev/null"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run boa under a pseudo-terminal");

    let mut stdin = child.stdin.take().expect("missing stdin pipe");
    let mut stdout = child.stdout.take().expect("missing stdout pipe");
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut seen = Vec::new();
        let mut buf = [0_u8; 256];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    seen.extend_from_slice(&buf[..n]);
                    if tx.send(seen.clone()).is_err() {
                        break;
                    }
                }
            }
        }
        seen
    });

    // Wait for the REPL prompt before typing `.exit`, so raw-mode setup does not discard input.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            remaining > Duration::ZERO,
            "timed out waiting for the REPL prompt"
        );
        let seen = rx
            .recv_timeout(remaining)
            .expect("timed out waiting for the REPL prompt");
        if String::from_utf8_lossy(&seen).contains(">> ") {
            break;
        }
    }

    stdin
        .write_all(b".exit\r")
        .expect("failed to write `.exit`");
    stdin.flush().expect("failed to flush `.exit`");
    drop(stdin);

    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().expect("failed to check boa status") {
            break status;
        }
        if Instant::now() >= deadline {
            drop(child.kill());
            drop(child.wait());
            panic!("timed out waiting for boa to exit");
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    let output = reader.join().expect("failed to read REPL output");
    let output = String::from_utf8_lossy(&output);
    assert!(status.success(), "boa failed:\n{output}");
    assert!(
        output.contains("could not load history file"),
        "expected a history load warning:\n{output}"
    );

    let after = fs::read(&history).expect("failed to read history file");
    assert_eq!(after, original, "the history file was overwritten on exit");
    drop(fs::remove_dir_all(&dir));
}
