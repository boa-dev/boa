//! Tests for the CLI flowgraph option.

use std::process::Command;

#[test]
fn malformed_expression_fails_flowgraph_generation() {
    let output = Command::new(env!("CARGO_BIN_EXE_boa"))
        .args(["--flowgraph=graphviz", "--expression", "let ="])
        .output()
        .expect("failed to run Boa");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("SyntaxError"), "{stderr}");
    assert!(output.stdout.is_empty());
}
