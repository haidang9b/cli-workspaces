//! Files on the real Windows clipboard. The one of whoever runs this is left
//! alone: it belongs to their window station, and this process moves to another
//! first. That holds for this process only: a program started from here would be
//! back on the user's.
#![cfg(windows)]

use std::path::PathBuf;
use std::ptr::{null, null_mut};

use cli_workspaces::clipboard::Clipboard;
use windows_sys::Win32::Foundation::GENERIC_ALL;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard};
use windows_sys::Win32::System::StationsAndDesktops::{
    CreateWindowStationW, SetProcessWindowStation,
};

fn leave_the_users_clipboard() {
    // SAFETY: no names or attributes are given. The handle stays open until the
    // process ends.
    unsafe {
        let station = CreateWindowStationW(null(), 0, GENERIC_ALL, null());
        assert!(!station.is_null(), "there is no other window station");
        assert_ne!(SetProcessWindowStation(station), 0, "still on the user's");
    }
}

/// As another program does it. What's on it can be from an earlier run.
fn empty_it() {
    // SAFETY: it's closed again right away.
    unsafe {
        assert_ne!(OpenClipboard(null_mut()), 0);
        assert_ne!(EmptyClipboard(), 0);
        CloseClipboard();
    }
}

/// The only test in this file: the others would be on the same clipboard.
#[test]
fn files_are_on_it_until_something_else_is() {
    leave_the_users_clipboard();
    let clipboard = Clipboard::System;
    empty_it();
    assert_eq!(clipboard.files().unwrap(), Vec::<PathBuf>::new());

    // Windows itself reads the names back, as for File Explorer.
    let files = [r"C:\some where\chào bạn 🚀.txt", r"D:\a folder"].map(PathBuf::from);
    clipboard.put(&files).unwrap();
    assert_eq!(clipboard.files().unwrap(), files);
    clipboard.put(&files[1..]).unwrap();
    assert_eq!(clipboard.files().unwrap(), files[1..]);

    empty_it();
    assert_eq!(clipboard.files().unwrap(), Vec::<PathBuf>::new());
}
