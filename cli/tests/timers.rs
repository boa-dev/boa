//! Tests for timers in the CLI.

use std::process::Command;

#[test]
fn timer_in_second_script_runs_before_exit() {
    let output = Command::new(env!("CARGO_BIN_EXE_boa"))
        .args([
            "tests/fixtures/define_timer.js",
            "tests/fixtures/call_timer.js",
        ])
        .output()
        .expect("failed to run Boa");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(output.stdout, b"fired\n");
}
