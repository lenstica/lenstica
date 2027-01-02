//! The `lenstica` command line: reading the arguments and running the command.

mod args;
mod commands;
mod output;
mod run;

use std::process::ExitCode;

use clap::Parser;

use crate::{config, migrate};
use args::{Cli, Command};

pub(crate) fn main() -> ExitCode {
    let cli = Cli::parse();
    // Asked only what undoing would do: nothing is written, settings included.
    let only_looks = matches!(cli.command, Some(Command::Undo { dry_run: true, .. }));
    if let Some(path) = cli.config {
        config::set_path_override(path);
    } else if !only_looks {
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
    // The settings file is created on first run, and settings added since it
    // was written are filled in. Not by `set`, which does that in its edit once
    // the new value is known to be valid, nor `config`, which only creates the
    // file so that a broken one still opens for repair.
    if !(only_looks || matches!(command, Command::Set { .. } | Command::Config { .. }))
        && let Err(e) = config::prepare_file()
    {
        eprintln!("lenstica: {e:#}");
        return ExitCode::from(2);
    }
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
    match run::run(command) {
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
        use std::io::IsTerminal;
        std::io::stdin().is_terminal()
            || std::io::stdout().is_terminal()
            || std::io::stderr().is_terminal()
    }
}
