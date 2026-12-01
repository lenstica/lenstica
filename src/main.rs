//! Lenstica - keep every package manager from installing versions newer than
//! N days, and watch what is already installed: too-new, vulnerable,
//! malicious and deprecated packages, and secrets a supply-chain attack
//! could steal. Each check is a pluggable lens (see `checks`).

mod agent;
mod apps;
mod assets;
mod audit;
mod autostart;
mod cli;
mod config;
mod duration;
mod exec;
mod files;
mod flavor;
mod http;
mod i18n;
mod lenses;
mod managers;
mod mcp;
mod migrate;
mod network;
mod notify;
mod paths;
mod prompt;
mod report;
mod scan;
mod system;
mod version;

#[cfg(feature = "tray")]
mod gui;
#[cfg(feature = "tray")]
mod icon;

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use lenstica_lens::{Finding, Severity};

use crate::config::Config;
use crate::duration::{DAY, HOUR, MINUTE};
use crate::lenses::store::RunResult;
use crate::managers::{Action, Ctx, Mode};
use crate::paths::tilde;

use cli::*;

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(path) = cli.config {
        config::set_path_override(path);
    } else {
        migrate::run();
    }
    // Launched with no arguments and no terminal (the app bundle from Finder, or a
    // login item), run the menu bar app; from a terminal, print the status.
    let launched_as_app = cli.command.is_none() && cfg!(feature = "tray") && !from_terminal();
    let command = match cli.command {
        Some(c) => c,
        None if launched_as_app => Command::Tray,
        None => Command::Status {
            json: false,
            no_run: false,
        },
    };
    // A command that prints dies quietly on a closed pipe (`lenstica findings
    // | head`) like other CLI tools, instead of panicking inside println!. One
    // that keeps running (the app, `watch`, the MCP server) gets an error from
    // a write to a closed pipe instead, so a child or client that goes away
    // can't kill it.
    #[cfg(unix)]
    if !matches!(
        command,
        Command::Tray | Command::Window { .. } | Command::Watch { .. } | Command::Mcp { .. }
    ) {
        // SAFETY: restoring the default disposition of one signal before any thread starts.
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        }
    }
    match run(command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("lenstica: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Whether a person ran this from a terminal (as opposed to Finder, Explorer
/// or a login item starting the app).
fn from_terminal() -> bool {
    #[cfg(windows)]
    {
        // Double-clicking a console program gives it a console of its own; only
        // a terminal leaves other processes (the shell) attached to it.
        unsafe extern "system" {
            fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        }
        let mut ids = [0u32; 2];
        // SAFETY: the buffer and its length match; the call only writes into it.
        let attached = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) };
        attached > 1
    }
    // Any terminal stream: `lenstica | less` and `$(lenstica)` still come from one.
    #[cfg(not(windows))]
    {
        std::io::stdin().is_terminal()
            || std::io::stdout().is_terminal()
            || std::io::stderr().is_terminal()
    }
}

fn exit(problems: bool) -> ExitCode {
    if problems {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
