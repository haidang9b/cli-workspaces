//! termdock's version. The CLI and the desktop window share one number, the
//! workspace version in the root Cargo.toml; `build.rs` adds the git commit
//! the build came from.

/// The release version, e.g. `0.2.0`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short commit id of the build, with `-dirty` if it was built from
/// uncommitted changes. Empty when built outside a git checkout.
pub const COMMIT: &str = env!("TERMDOCK_COMMIT");

/// `0.2.0 (48cf6cb)`, or just `0.2.0` without a commit: what
/// `termdock --version` prints and the logs record.
pub const LONG: &str = env!("TERMDOCK_LONG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_version_is_the_version_plus_the_commit() {
        assert!(!VERSION.is_empty());
        if COMMIT.is_empty() {
            assert_eq!(LONG, VERSION);
        } else {
            assert_eq!(LONG, format!("{VERSION} ({COMMIT})"));
        }
    }
}
