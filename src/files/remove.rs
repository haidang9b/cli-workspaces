//! Deleting, by way of the Recycle Bin (Trash), and showing a file in the
//! system's file manager. Both only because the user asked for it.

use std::path::Path;
use std::process::Command;

use super::guard::Root;
use super::{FilesError, Result, io, refuse};

/// Move a file or directory to the Recycle Bin.
pub fn remove(root: &Root, path: &str) -> Result<()> {
    remove_with(root, path, recycle)
}

fn remove_with(
    root: &Root,
    path: &str,
    recycle: impl FnOnce(&Path) -> std::result::Result<(), String>,
) -> Result<()> {
    if path.is_empty() {
        return refuse("the folder itself can't be deleted here");
    }
    let full = root.movable(path)?;
    full.symlink_metadata().map_err(io(path))?;
    recycle(&full).map_err(|why| {
        FilesError::Refused(format!(
            "{path} couldn't be moved to the Recycle Bin: {why}"
        ))
    })
}

#[cfg(windows)]
fn recycle(full: &Path) -> std::result::Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
    };

    // A list of names, each ending in a NUL, with one more at its end.
    let from: Vec<u16> = full.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        // We asked already. Windows still asks when there's no Recycle Bin on
        // that drive and the file would be gone for good.
        fFlags: (FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_WANTNUKEWARNING
            | FOF_SILENT
            | FOF_NOERRORUI) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: the struct is complete, and `from` outlives the call.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 {
        return Err(format!(
            "Windows refused it (error {code:#x}); it may be open in a program"
        ));
    }
    if operation.fAnyOperationsAborted != 0 {
        return Err("it was cancelled".to_owned());
    }
    Ok(())
}

#[cfg(not(windows))]
fn recycle(full: &Path) -> std::result::Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("/usr/bin/trash")
    } else {
        let mut gio = Command::new("gio");
        gio.args(["trash", "--"]);
        gio
    };
    let output = command.arg(full).output().map_err(|err| err.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

/// Show a file in the system's file manager.
pub fn reveal(root: &Root, path: &str) -> Result<()> {
    let full = root.resolve(path)?;
    full.symlink_metadata().map_err(io(path))?;
    let mut command = file_manager(&full);
    // Explorer's exit code says nothing, so only starting it can fail.
    command.spawn().map(drop).map_err(io("the file manager"))
}

#[cfg(windows)]
fn file_manager(full: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new("explorer.exe");
    // Explorer reads its command line its own way: the quotes go around the
    // path only. A name can't contain a quote.
    command.raw_arg(format!("/select,\"{}\"", full.display()));
    command
}

#[cfg(target_os = "macos")]
fn file_manager(full: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-R").arg(full);
    command
}

#[cfg(not(any(windows, target_os = "macos")))]
fn file_manager(full: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(full.parent().unwrap_or(full));
    command
}

#[cfg(test)]
mod tests {
    use super::super::testing::Dir;
    use super::*;

    /// The real Recycle Bin stays out of the tests: they'd fill the user's.
    #[test]
    fn only_what_may_be_changed_goes_to_the_recycle_bin() {
        let dir = Dir::new();
        dir.write("a b/x.txt", "x");
        dir.write(".git/config", "");
        std::fs::write(dir.temp.path().join("outside.txt"), "").unwrap();
        let root = dir.root();
        let mut gone = Vec::new();
        remove_with(&root, "a b/x.txt", |full| {
            gone.push(full.to_owned());
            Ok(())
        })
        .unwrap();
        assert!(gone[0].is_absolute() && gone[0].ends_with("a b/x.txt"));
        for path in ["", "gone.txt", "../outside.txt", ".git/config", ".git"] {
            let result = remove_with(&root, path, |_| panic!("{path:?} was deleted"));
            assert!(result.is_err());
        }
        // Nor a directory with a CLI's own in it.
        let mut own = Dir::new();
        own.write("accounts/work/config.toml", "x");
        let tool = (crate::adapters::ToolId::Codex, own.path("accounts/work"));
        own.paths.tool_dirs.push(tool);
        let result = remove_with(&own.root(), "accounts", |_| panic!("deleted"));
        assert!(result.is_err());
        let failed = remove_with(&root, "a b/x.txt", |_| Err("in use".to_owned()));
        assert!(failed.unwrap_err().to_string().contains("in use"));
    }
}
