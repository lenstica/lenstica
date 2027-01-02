<p align="center">
  <img src="icons/128x128@2x.png" width="128" height="128" alt="Lenstica logo">
</p>

<h1 align="center">Lenstica</h1>

<p align="center">
  Secure your dev machine.<br>
  <a href="https://lenstica.com"><strong>lenstica.com</strong></a> · <a href="https://lenstica.com/#download">Download</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="ROADMAP.md">Roadmap</a>
</p>

<p align="center">
  <a href="https://github.com/lenstica/lenstica/releases/latest"><img src="https://img.shields.io/github/v/release/lenstica/lenstica?label=release" alt="Latest release"></a>
  <a href="https://github.com/lenstica/lenstica/actions/workflows/checks.yml"><img src="https://github.com/lenstica/lenstica/actions/workflows/checks.yml/badge.svg?branch=main" alt="Checks"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg" alt="Platforms: macOS, Linux, Windows">
</p>

Lenstica is a security monitor for your development machine. It finds
malicious and vulnerable packages, exposed credentials, poisoned AI-agent
instructions and services other devices on your network can reach, and keeps
your package managers from installing versions that are only days old.

> **Lenstica is an alpha**: it will change, and some things may break.
> Please [report](https://github.com/lenstica/lenstica/issues) what does.

Each check is a **lens** that looks for one kind of risk. Findings appear in
the menu bar, the window, the CLI and your AI agent, each with a remedy and
often a one-click fix.

## Features

| Feature | What it does |
|---------|--------------|
| **Dependency audit** | Finds malicious, vulnerable, deprecated and too-new packages in every lockfile, worktree and global install (malware and vulnerability lookups once you turn them on) |
| **Exposed secrets** | Finds credentials that malware running as you could steal, without storing or showing their values |
| **AI-agent instructions** | Flags hidden text, prompt injection and risky settings in CLAUDE.md, AGENTS.md, skills, hooks and MCP configs |
| **Network exposure** | Shows what accepts connections and flags debuggers, databases, container ports and dev servers that other devices on your Wi-Fi can reach |
| **Inventory** | Lists what is on your machine: signed-in accounts (names only, never keys), repositories, apps with the permissions each holds (Full Disk Access, Accessibility, Screen Recording… on macOS; Flatpak sandboxes on Linux), containers, virtual machines, and editor and browser extensions, each with the findings about it |
| **Package cooldown** | Sets a minimum release age (7 days by default) in npm, pnpm, Yarn, Bun, Poetry and Cargo, and in uv and pip [if you choose](docs/cooldown.md#what-lenstica-configures), and restores it if something resets it ([why](#why-a-cooldown)) |
| **Software ages** | Flags package managers, Homebrew formulae and casks, Rust toolchains and Node.js releases that are too new |
| **One-click fixes** | Fixes findings from the menu or the CLI; every setting it changes in your tools can be put back with `lenstica undo` |
| **Your own lenses** | Runs your own checks: a Rust crate, any CLI that prints JSON, or gitleaks, osv-scanner and trufflehog |
| **Local first** | Runs on your machine, with no account and no telemetry |

## Built on

Lenstica builds on the tools and data security teams already use:

- [OSV.dev](https://osv.dev/), Google's open vulnerability database, with the
  [GitHub Advisory Database](https://github.com/advisories),
  [RustSec](https://rustsec.org/), PyPI's advisories and the
  [OpenSSF malicious-packages](https://github.com/ossf/malicious-packages) list
- [Aikido Intel](https://intel.aikido.dev/)'s malware lists, and
  [Aikido Safe Chain](https://github.com/AikidoSec/safe-chain) to block
  malicious packages at install
- [gitleaks](https://github.com/gitleaks/gitleaks),
  [TruffleHog](https://github.com/trufflesecurity/trufflehog) and
  [OSV-Scanner](https://github.com/google/osv-scanner), run as lenses
- npm, pnpm, Yarn, Bun, uv, pip, Poetry and Cargo's own minimum-release-age
  settings, and the npm, PyPI and crates.io registries

[docs/related-tools.md](docs/related-tools.md) lists more, and what Lenstica
uses from each.

## Installation

Download the app for macOS, Windows or Linux from
[lenstica.com](https://lenstica.com/#download) or the
[releases](https://github.com/lenstica/lenstica/releases), and open it.
The Mac app is signed and notarized. The Windows app isn't signed yet: if
SmartScreen stops it, choose More info, then Run anyway.

The app updates itself, installing each new release once it has been out for
your cooldown, as it asks of your packages. For Linux servers and CI there is
also the CLI alone, `lenstica-cli_<version>_linux_<arch>.tar.gz`.

To build it from source instead, with [Rust](https://rustup.rs) 1.90 or newer:

```sh
git clone https://github.com/lenstica/lenstica.git && cd lenstica
cargo install --path .
```

- **Linux**: first install `libgtk-3-dev libayatana-appindicator3-dev
  libwebkit2gtk-4.1-dev`, or build the CLI without the menu bar app:
  `cargo install --path . --no-default-features --features secrets`.
- **Native packages** (`.app`/`.dmg`, `.msi`, `.deb`/`.rpm`/`.AppImage`): run
  `bun install && bun run tauri build`.
- A copy built from source doesn't update itself.

## Quick start

```sh
lenstica status             # run the lenses and show what needs attention
lenstica apply              # set the 7-day cooldown in each supported package manager
lenstica autostart install  # start the menu bar app at every login
lenstica undo               # put back every setting it changed
```

- The app asks what to set when it first opens, and checks nothing before. From a
  terminal nothing in your tools changes until you run `lenstica apply`, `set`
  or `fix`.
- The app finds the folders that hold your repositories. Used only from a
  terminal, Lenstica searches whichever of `~/Developer`, `~/Projects`, `~/src`,
  `~/code`, `~/dev`, `~/repos`, `~/source` and `~/workspace` exist. To change
  that, open Settings in the window or edit `scan.roots` in
  `~/.config/lenstica/lenstica.toml`.
- To change the cooldown, run `lenstica set <days>`.
- `lenstica network` lists what accepts connections, and from where.
- `lenstica assets` lists what is on this machine: accounts, repositories,
  apps, containers, virtual machines and extensions.
- `lenstica check` exits with status 1 when something needs attention, for
  scripts and CI.
- `lenstica --help` lists every command.

## Lenses

Each lens looks for one kind of risk and belongs to one or more categories,
which organise the window and the menu bar menu. `lenstica lenses` lists
them, and [docs/lenses.md](docs/lenses.md) describes each one.

| Category | Lens | Finds |
|----------|------|-------|
| AI agents | `agent-instructions` | Poisoned AI-agent instructions and risky agent settings |
| Packages | `package-managers` | Missing or weaker cooldown settings |
| Packages | `project-settings` | Repository files that lower the cooldown |
| Packages | `package-age` | Locked or installed versions younger than the cooldown |
| Packages | `install-scripts` | Package managers that run install scripts |
| Packages | `deprecated` | Deprecated (npm) or yanked (PyPI, crates.io) versions |
| Packages, Malware | `vulnerabilities`\* | Known vulnerabilities and malware, from OSV.dev |
| Software | `software` | Installed software younger than the cooldown |
| Software | `homebrew-updates` | Homebrew auto-updating before every install |
| Secrets | `secrets` | Credentials malware could steal |
| Malware, Privacy | `aikido-malware`\* | Packages on Aikido Intel's malware and telemetry lists |
| Malware | `safe-chain`\* | Whether Aikido Safe Chain is set up |
| Network | `listening-ports` | Debuggers, databases, container ports and dev servers reachable from your network |

\* Relies on a third party, so it is off until you turn it on in its
category (or with `enabled = true` under `[lenses.<id>]`).

### Why a cooldown?

- Most malicious package versions are caught and pulled within hours or days.
- Of ten prominent supply-chain attacks in 2024 and 2025,
  [eight were live for less than a week](https://blog.yossarian.net/2025/11/21/We-should-all-be-using-dependency-cooldowns),
  so a 7-day cooldown would have kept them out.
- The major JavaScript, Python and Rust package managers all support a
  minimum release age now, but each has its own setting name, unit and config
  file. Lenstica sets them all and keeps them set.
- To set them by hand instead, see [docs/cooldown.md](docs/cooldown.md).

## AI agents

Lenstica can hand its findings to Claude Code and other coding agents:

- **Prompt**: click **Copy Prompt for AI Agent** on any finding, or run
  `lenstica prompt`. The prompts are templates you can change in Settings.
- **Skill**: `lenstica skill --install` teaches Claude Code the CLI.
- **MCP server**: `claude mcp add --scope user lenstica -- lenstica mcp`, or
  `lenstica mcp --setup` for other agents.

## Privacy

Lenstica has no account and no telemetry. It sends only what it needs to look
things up:

- Names of packages, with the version for PyPI, to npm, PyPI and crates.io
- Names and versions of installed software, to their release sites, to date
  them
- Only if you turn on the `vulnerabilities` lens: package names and
  versions to OSV.dev
- Only if you turn on the `aikido-malware` lens: a download of Aikido's
  malware lists, whole
- To update the app: a request for the list of Lenstica's releases to
  GitHub, every six hours (none with `[updates] automatic = false`)

It never sends:

- Package names to Aikido
- Anything about a lockfile's git or local dependencies
- Secret values, which it never stores, logs, shows or puts in prompts
- What is on your machine: its list of accounts, repositories, apps,
  containers, virtual machines and extensions stays on it

**Private packages:** Lenstica skips the ones it recognises by the registry in
their lockfile. Yarn 2+ and pnpm lockfiles don't always name it, and Lenstica
doesn't check it for globally installed packages, so those may be looked up as
if they were public ([#30](https://github.com/lenstica/lenstica/issues/30)).
Until that is fixed, add such a package by its full name
(`@yourcompany/package`) to `audit.ignore` in the settings: the package lenses
then neither look it up nor check it.

## Documentation

- [The cooldown](docs/cooldown.md): each package manager's setting
- [Lenses](docs/lenses.md): every lens in detail
- [Configuration](docs/configuration.md): the settings file
- [The app](docs/app.md): menu bar, window and notifications, and [uninstalling](docs/app.md#uninstalling)
- [AI agents](docs/ai-agents.md): prompts, skill and MCP server
- [Writing lenses](docs/writing-lenses.md): how to add your own
- [Translating](docs/translating.md): how to add a language
- [Related tools](docs/related-tools.md): other tools in the same space, and which ones Lenstica uses
- [Releasing](docs/releasing.md): how releases and updates work
- [Changelog](CHANGELOG.md) and [roadmap](ROADMAP.md)
- [SPEC.md](SPEC.md): architecture and designs

## Contributing

Issues and pull requests are welcome; please open an issue before a large
change. [CONTRIBUTING.md](CONTRIBUTING.md) covers building, the tests, the
commit convention release notes are written from, and the checks.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
bun install && bun test scripts
```

## Security

Please report vulnerabilities through
[private vulnerability reporting](https://github.com/lenstica/lenstica/security/advisories/new),
not in public issues.

## Thanks

Thanks to [Tim Mikeladze](https://github.com/TimMikeladze) for the script that
inspired Lenstica.

## License

[Apache 2.0](LICENSE), see [NOTICE](NOTICE). Icons are from
[Lucide](https://lucide.dev) (ISC).
