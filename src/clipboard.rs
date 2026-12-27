//! Files on the clipboard: what Copy and Paste in the Files view share with
//! File Explorer. Only their paths are on it, and it is read only when the
//! user pastes. No path is logged.

use std::io;
use std::path::PathBuf;

/// Where copied files wait to be pasted.
#[derive(Debug, Clone)]
pub enum Clipboard {
    /// The one all programs share. Outside Windows it's one of our own, which
    /// other programs don't see.
    System,
    /// A file with a path on each line, for tests: the real clipboard is the
    /// user's.
    StandIn(PathBuf),
}

impl Clipboard {
    /// Put `files` on it, in place of what is there.
    pub fn put(&self, files: &[PathBuf]) -> io::Result<()> {
        match self {
            Self::System => system::put(files),
            Self::StandIn(file) => {
                let lines: Vec<_> = files.iter().map(|path| path.to_string_lossy()).collect();
                std::fs::write(file, lines.join("\n"))
            }
        }
    }

    /// The files on it. None when it's empty or holds something else.
    pub fn files(&self) -> io::Result<Vec<PathBuf>> {
        match self {
            Self::System => system::files(),
            Self::StandIn(file) => match std::fs::read_to_string(file) {
                Ok(text) => Ok(text.lines().map(PathBuf::from).collect()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
                Err(err) => Err(err),
            },
        }
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::ptr::{copy_nonoverlapping, null_mut};
    use std::thread::sleep;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::UI::Shell::DragQueryFileW;

    use super::*;

    /// A list of files, as File Explorer copies them.
    const CF_HDROP: u32 = 15;

    /// The clipboard, open until this is dropped. No other program can use it
    /// meanwhile.
    struct Open;

    impl Open {
        fn new() -> io::Result<Self> {
            // Another program may have it open, for a moment.
            for _ in 0..20 {
                // SAFETY: it can be opened without a window.
                if unsafe { OpenClipboard(null_mut()) } != 0 {
                    return Ok(Self);
                }
                sleep(Duration::from_millis(25));
            }
            Err(io::Error::other("another program is using it"))
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: we have it open.
            unsafe { CloseClipboard() };
        }
    }

    pub fn put(files: &[PathBuf]) -> io::Result<()> {
        let bytes = file_list(files);
        let _open = Open::new()?;
        // SAFETY: the clipboard is open. The memory is ours, and as long as
        // `bytes`, until `SetClipboardData` takes it over.
        unsafe {
            if EmptyClipboard() == 0 {
                return Err(io::Error::last_os_error());
            }
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if memory.is_null() {
                return Err(io::Error::last_os_error());
            }
            let start = GlobalLock(memory).cast::<u8>();
            if !start.is_null() {
                copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
                GlobalUnlock(memory);
                if !SetClipboardData(CF_HDROP, memory).is_null() {
                    return Ok(());
                }
            }
            let error = io::Error::last_os_error();
            GlobalFree(memory);
            Err(error)
        }
    }

    pub fn files() -> io::Result<Vec<PathBuf>> {
        let _open = Open::new()?;
        // SAFETY: the clipboard is open, and what it hands out is its own and
        // stays until it's closed. Each buffer is as long as we say, with room
        // for the NUL at the end.
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return Ok(Vec::new());
            }
            let list = GetClipboardData(CF_HDROP);
            if list.is_null() {
                return Err(io::Error::last_os_error());
            }
            let count = DragQueryFileW(list, u32::MAX, null_mut(), 0);
            let file = |nth| {
                let mut name = vec![0; DragQueryFileW(list, nth, null_mut(), 0) as usize + 1];
                let length = DragQueryFileW(list, nth, name.as_mut_ptr(), name.len() as u32);
                PathBuf::from(OsString::from_wide(&name[..length as usize]))
            };
            Ok((0..count).map(file).collect())
        }
    }

    /// The bytes of a `DROPFILES`: where the names start, a point nobody looks
    /// at, that the names are UTF-16, and the names, each ending in a NUL, with
    /// one more at the end.
    fn file_list(files: &[PathBuf]) -> Vec<u8> {
        let head = [20_u32, 0, 0, 0, 1];
        let names = files
            .iter()
            .flat_map(|file| usual(file).encode_wide().chain([0]).collect::<Vec<_>>());
        let mut bytes: Vec<u8> = head.iter().flat_map(|part| part.to_le_bytes()).collect();
        bytes.extend(names.chain([0]).flat_map(u16::to_le_bytes));
        bytes
    }

    /// `\\server\share` for `\\?\UNC\server\share`, which other programs don't expect.
    fn usual(file: &Path) -> OsString {
        let text = file.to_string_lossy();
        match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}").into(),
            None => file.as_os_str().to_owned(),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_file_on_a_server_is_named_as_other_programs_do() {
            let bytes = file_list(&[r"\\?\UNC\nas\docs\a.txt".into()]);
            let names: Vec<u16> = bytes[20..]
                .chunks(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let names = String::from_utf16(&names).unwrap();
            assert_eq!(names, "\\\\nas\\docs\\a.txt\0\0");
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::sync::{Mutex, PoisonError};

    use super::*;

    static FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub fn put(files: &[PathBuf]) -> io::Result<()> {
        *FILES.lock().unwrap_or_else(PoisonError::into_inner) = files.to_vec();
        Ok(())
    }

    pub fn files() -> io::Result<Vec<PathBuf>> {
        Ok(FILES.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
}
