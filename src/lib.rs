//! CLI Workspaces: manage the terminals you run AI coding CLIs in.
//!
//! CLI Workspaces only ever launches and watches the real CLIs. It never talks to a
//! model API, never touches a tool's login credentials, and never types into a
//! session on its own. See CLAUDE.md, "Account safety".

pub mod adapters;
pub mod cli;
pub mod clipboard;
pub mod color;
pub mod config;
pub mod detect;
pub mod doctor;
pub mod files;
pub mod folders;
pub mod git;
pub mod history;
pub mod icon;
pub mod launcher;
pub mod layout;
pub mod logging;
pub mod paths;
pub mod profiles;
pub mod pty;
pub mod state;
pub mod sync;
pub mod tabs;
pub mod term;
pub mod tui;
pub mod version;
pub mod web;
pub mod workspaces;
