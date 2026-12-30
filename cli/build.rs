//! Build script that generates the version string reported by `boa --version`.

use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=BOA_BUILD_CHANNEL");

    let mut version = env!("CARGO_PKG_VERSION").to_owned();

    // Nightly and stable binaries share the same package version, so the nightly
    // workflow has to identify itself explicitly.
    if env::var("BOA_BUILD_CHANNEL").is_ok_and(|channel| channel == "nightly") {
        version.push_str("-nightly");
    }

    if let Some(commit) = commit_info() {
        version = format!("{version} ({commit})");
    }

    println!("cargo::rustc-env=BOA_CLI_VERSION={version}");
}

/// Returns the abbreviated hash and date of the current commit, or `None` if git
/// information is not available (e.g. when installing from crates.io).
fn commit_info() -> Option<String> {
    // Only trust git if this is Boa's own checkout. Otherwise, we could pick up the
    // commit of an unrelated repository that happens to contain Boa's sources.
    if !Path::new("../.git").exists() {
        return None;
    }

    // `HEAD` changes when switching branches, and its reflog when committing.
    for file in ["HEAD", "logs/HEAD"] {
        // Cargo always reruns the build script if a watched file is missing.
        if let Some(path) = git(&["rev-parse", "--git-path", file])
            && Path::new(&path).exists()
        {
            println!("cargo::rerun-if-changed={path}");
        }
    }

    git(&[
        "log",
        "-1",
        "--no-show-signature",
        "--abbrev=9",
        "--format=%h %cs",
    ])
}

/// Runs a git command, returning its trimmed output if it was successful.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let stdout = stdout.trim();
    (!stdout.is_empty()).then(|| stdout.to_owned())
}
