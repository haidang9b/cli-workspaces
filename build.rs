//! Build info for `cliws --version` and the desktop window: the git commit
//! this build came from, with `-dirty` when it was built from uncommitted
//! changes. Outside a git checkout, or without git, there is no commit and the
//! version is just the one in Cargo.toml.
//!
//! Read-only: `git rev-parse` and `git --no-optional-locks status`, which never
//! write the index.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = env::var_os("CARGO_MANIFEST_DIR").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();

    // Run again when the sources change (so `-dirty` stays right) and when a
    // commit, checkout or `git add` moves HEAD or the index.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if let Some(git_dir) = git(&root, &["rev-parse", "--git-dir"]) {
        let git_dir = root.join(git_dir);
        for name in ["HEAD", "index", "packed-refs", "refs/heads"] {
            let path = git_dir.join(name);
            // A path that doesn't exist would make Cargo rerun this on every build.
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }

    let commit = match git(&root, &["rev-parse", "--short=7", "HEAD"]) {
        Some(commit) => {
            let dirty = git(
                &root,
                &[
                    "--no-optional-locks",
                    "status",
                    "--porcelain",
                    "--untracked-files=no",
                ],
            )
            .is_some();
            if dirty {
                format!("{commit}-dirty")
            } else {
                commit
            }
        }
        None => String::new(),
    };
    let long = if commit.is_empty() {
        version
    } else {
        format!("{version} ({commit})")
    };
    println!("cargo:rustc-env=CLIWS_COMMIT={commit}");
    println!("cargo:rustc-env=CLIWS_LONG_VERSION={long}");

    static_vc_runtime();
}

/// Link the Visual C++ runtime into `cliws.exe` so a downloaded copy starts on
/// a PC without the VC++ Redistributable (`vcruntime140.dll`). The Universal
/// CRT stays a DLL: it is part of Windows 10 and 11. This is what Tauri does
/// for `cliws-app.exe` (`static_vcruntime`); `scripts/dist.ps1` checks that
/// neither exe imports `vcruntime140.dll`.
fn static_vc_runtime() {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for lib in [
        "libvcruntimed.lib",
        "vcruntime.lib",
        "vcruntimed.lib",
        "libcmtd.lib",
        "msvcrt.lib",
        "msvcrtd.lib",
        "libucrt.lib",
        "libucrtd.lib",
    ] {
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:{lib}");
    }
    for lib in ["libcmt.lib", "libvcruntime.lib", "ucrt.lib"] {
        println!("cargo:rustc-link-arg=/DEFAULTLIB:{lib}");
    }
}

/// Trimmed stdout of a successful git command, or `None` if git failed, isn't
/// installed, or printed nothing.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
