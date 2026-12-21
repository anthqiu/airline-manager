//! Tauri build script: generates the app context from `tauri.conf.json` and
//! sets `APP_DISPLAY_VERSION`, the version string the app shows and records.
//!
//! Release branches carry a real semver version in the workspace `Cargo.toml`
//! and show it unchanged. The `main` branch keeps the placeholder version
//! [`DEV_VERSION`]; such builds show `git-<short commit hash>` instead (or just
//! `git` when the hash cannot be read, e.g. a source tarball without `.git`).

use std::path::PathBuf;
use std::process::Command;

/// Workspace version that marks an untagged development build from `main`.
///
/// It must stay valid semver with a numeric-only form, because the MSI and
/// other installers reject anything else.
const DEV_VERSION: &str = "0.0.0";

fn main() {
    let package_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let display_version = if package_version == DEV_VERSION {
        watch_git_head();
        match git_short_hash() {
            Some(hash) => format!("git-{hash}"),
            None => "git".to_string(),
        }
    } else {
        package_version
    };
    println!("cargo:rustc-env=APP_DISPLAY_VERSION={display_version}");

    tauri_build::build();
}

/// Returns the abbreviated hash of `HEAD`, or `None` outside a git checkout.
fn git_short_hash() -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--short=9", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let hash = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (!hash.is_empty()).then_some(hash)
}

/// Asks Cargo to rerun this script when the checked-out commit changes.
fn watch_git_head() {
    let Some(git_dir) = git_path(&["rev-parse", "--absolute-git-dir"]) else {
        return;
    };
    let head = git_dir.join("HEAD");
    println!("cargo:rerun-if-changed={}", head.display());
    // A branch checkout moves the ref file, not HEAD itself.
    if let Ok(contents) = std::fs::read_to_string(&head)
        && let Some(reference) = contents.strip_prefix("ref:")
    {
        // In a linked worktree, branch refs live in the common git dir.
        let common = git_path(&["rev-parse", "--path-format=absolute", "--git-common-dir"]).unwrap_or(git_dir);
        // Only existing files: Cargo reruns on every build for a missing path.
        for path in [common.join(reference.trim()), common.join("packed-refs")] {
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

/// Runs a git command that prints one path and returns it.
fn git_path(args: &[&str]) -> Option<PathBuf> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (!path.is_empty()).then(|| PathBuf::from(path))
}
