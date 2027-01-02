//! The command line: commands, options and their help.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::assets;
use crate::managers::ManagerId;
use crate::undo::Setting;

#[derive(Parser)]
#[command(
    name = "lenstica",
    version,
    about = "Secure your dev machine - set package cooldowns, find malicious packages, exposed secrets, poisoned AI-agent instructions, and more.",
    after_help = "Settings live in ~/.config/lenstica/lenstica.toml (created on first run).\nWith no command, `lenstica` prints `status`."
)]
pub(crate) struct Cli {
    /// Use this settings file instead of ~/.config/lenstica/lenstica.toml (also: LENSTICA_CONFIG)
    #[arg(long, global = true, value_name = "FILE")]
    pub(crate) config: Option<PathBuf>,
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Overview of every lens; runs the ones whose results are out of date
    Status {
        #[arg(long)]
        json: bool,
        /// Only show stored results; run nothing
        #[arg(long)]
        no_run: bool,
    },
    /// Run lenses now and exit 1 if anything reaches monitor.alert_severity (for scripts and CI)
    Check {
        /// Only these lenses (see `lenstica lenses`)
        lenses: Vec<String>,
        #[arg(long)]
        json: bool,
        #[arg(long, short)]
        quiet: bool,
        /// Use cached data only; no network
        #[arg(long)]
        offline: bool,
        /// Also send desktop notifications for new findings
        #[arg(long)]
        notify: bool,
    },
    /// List findings with details and remedies; exits 1 when any needs attention
    Findings {
        /// Only this lens
        #[arg(long)]
        lens: Option<String>,
        /// Only this category: agents, packages, software, secrets, malware, network, privacy
        #[arg(long)]
        category: Option<lenstica_lens::Category>,
        /// Minimum severity: info, low, medium, high, critical (default: low)
        #[arg(long)]
        severity: Option<lenstica_lens::Severity>,
        #[arg(long)]
        json: bool,
    },
    /// List the lenses: built-in, plugin crates and external tools
    Lenses,
    /// Fix one finding through its lens (the key is in `lenstica findings`)
    Fix { lens: String, key: String },
    /// Write the cooldown into every detected package manager's user-level config
    Apply {
        /// Only these package managers (ids: npm, pnpm, yarn, bun, uv, pip, poetry, cargo)
        managers: Vec<ManagerId>,
        /// Show what would change without writing anything
        #[arg(long, short = 'n')]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Put back the settings of your tools that Lenstica changed, and leave them alone from then on
    Undo {
        /// Only these (ids: npm, pnpm, yarn, bun, uv, pip, poetry, cargo, npm-scripts, yarn-scripts, homebrew)
        settings: Vec<Setting>,
        /// Show what would be put back without writing anything
        #[arg(long, short = 'n')]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Change the minimum age in the settings file, then apply it everywhere
    Set {
        /// Minimum age in days (1-365); 7 is recommended
        days: u32,
        /// Only update the settings file
        #[arg(long)]
        no_apply: bool,
    },
    /// Run the dependency lenses now: package ages, vulnerabilities and malware, deprecations
    Audit {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        offline: bool,
    },
    /// Find project-level configs that weaken the cooldown (never edits them)
    Scan {
        #[arg(long)]
        json: bool,
    },
    /// Print, show, or edit the settings file
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// List the package managers Lenstica configures and how
    Managers,
    /// List the programs accepting network connections, and whether other devices can reach them
    Network {
        #[arg(long)]
        json: bool,
    },
    /// List what is on this machine: identities (accounts, never their keys),
    /// repositories, applications, containers, virtual machines and extensions
    Assets {
        /// Only this kind: identities, repositories, applications, containers, virtual-machines, extensions
        kind: Option<assets::Kind>,
        #[arg(long)]
        json: bool,
    },
    /// Run the lenses continuously in the foreground with notifications, no icon
    Watch {
        /// Run one pass and exit
        #[arg(long)]
        once: bool,
    },
    /// Run the menu bar / system tray app
    Tray,
    /// Open the Lenstica window: every category's lenses and findings, and settings
    Window {
        /// Page to open on: overview, a category (agents, packages, software, secrets, malware, network, privacy), assets/<kind> (identities, repositories, applications, containers, virtual-machines, extensions) or settings; settings/<section> (general, notifications, managers, projects, checks, agents) opens one section
        page: Option<String>,
    },
    /// Start the monitor automatically at login
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },
    /// Print a short brief for an AI coding agent: everything that needs
    /// attention, one lens's findings, or one finding
    Prompt {
        /// Only this lens
        lens: Option<String>,
        /// Only this finding (the key is in `lenstica findings --json`)
        key: Option<String>,
    },
    /// Show a test notification, to check that notifications appear
    TestNotification,
    /// Run the MCP server on stdin/stdout, for AI agents (Claude Code, Cursor, ...)
    Mcp {
        /// Print how to register it with an agent instead
        #[arg(long)]
        setup: bool,
    },
    /// Print the agent skill (SKILL.md) that teaches the CLI, or install it
    Skill {
        /// Write it to ~/.claude/skills/lenstica/SKILL.md (or --dir)
        #[arg(long)]
        install: bool,
        /// Install into this directory instead
        #[arg(long, value_name = "DIR", requires = "install")]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ConfigAction {
    /// Print the settings file path
    Path,
    /// Print the settings file
    Show,
    /// Open the settings file in $VISUAL / $EDITOR (or the system default)
    Edit,
}

#[derive(Subcommand)]
pub(crate) enum AutostartAction {
    /// Install the login item and start it now
    Install {
        /// Run `lenstica watch` (notifications only) instead of the menu bar app
        #[arg(long)]
        headless: bool,
    },
    /// Remove the login item and stop it
    Uninstall,
    /// Show whether the login item is installed
    Status,
}
