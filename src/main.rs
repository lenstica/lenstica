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
mod git;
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
mod undo;
mod version;

#[cfg(feature = "tray")]
mod gui;
#[cfg(feature = "tray")]
mod icon;
#[cfg(feature = "tray")]
mod welcome;

fn main() -> std::process::ExitCode {
    cli::main()
}
