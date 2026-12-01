# Lenstica: product and engineering spec

This file is where we track what Lenstica is, what has been built, how we
build it, and what comes next. Write a future feature down here first;
building it is a separate decision. Update the status of an item when its
work lands, and add a line to the [work log](#9-work-log) when something
ships.

| Status | Meaning |
|--------|---------|
| ✅ | Done and shipped in the current build |
| 🚧 | Being built |
| 📋 | Planned: agreed, designed here, not started |
| 💡 | Idea: worth recording, not yet agreed |

- Website: [lenstica.com](https://lenstica.com)
- Source (public, Apache 2.0): [github.com/lenstica/lenstica](https://github.com/lenstica/lenstica)

---

## Contents

1. [Vision](#1-vision)
2. [Principles](#2-principles)
3. [Features and repositories](#3-features-and-repositories)
4. [Architecture](#4-architecture)
5. [Lenses](#5-lenses)
6. [Requirements](#6-requirements)
7. [Development process](#7-development-process)
8. [Roadmap and backlog](#8-roadmap-and-backlog)
9. [Work log](#9-work-log)
10. [Decisions](#10-decisions)
11. [Open questions](#11-open-questions)
12. [Glossary](#12-glossary)

---

## 1. Vision

Developer machines are where supply-chain attacks land: a malicious package
version, a poisoned AI-agent instruction, a stolen token in a dotfile. Each
risk needs a different way of looking. **Lenstica is a library of security
lenses you look through**: every lens is a focused check for one kind of risk,
and every lens reports in the same format, so the menu bar, the window,
notifications, the CLI and AI agents show all of them without knowing which
lens found what.

- **For developers:** a free, local tool that is useful on its own
  from the first minute. It sets safe defaults (a 7-day cooldown on every
  package manager) and keeps watching.
- **For the community:** anyone can write a lens. Later, people can publish
  lenses and install other people's from a registry.

## 2. Principles

1. **Local first.** Everything runs on the machine. What leaves it is listed in
   the README (package names and versions to public registries; to OSV.dev and
   Aikido only from lenses the user turns on). Nothing is sent to Lenstica.
2. **Never store or show a secret value.** Findings name the file, the setting
   or variable name and the kind of credential, never the contents. This
   applies to every lens, to logs, and to prompts handed to AI agents.
3. **One finding format.** A new lens appears everywhere (menu, window,
   notifications, CLI, MCP, prompts) without UI changes.
4. **Useful without setup.** Safe defaults; one settings file
   (`~/.config/lenstica/lenstica.toml`) with comments; everything also in the
   Settings window.
5. **Fix, don't just report.** Each finding has a remedy; where Lenstica can
   fix it safely it does it on a click, and keeps a `.lenstica-backup` of any
   file it edits.
6. **Practise what we preach.** Lenstica's own dependencies are held to the
   7-day cooldown (`cargo update --precise` to a version at least 7 days old).
7. **Patterns are hints, not verdicts.** Heuristic lenses (agent instructions)
   say "read these lines", show only the matched words, and are tuned against
   real machines for false positives before they ship.
8. **Third parties are opt-in.** A lens that sends data to a third party, or
   runs or recommends a third party's tool, is off until the user turns it on
   (`Lens::third_party`).

## 3. Features and repositories

### 3.1 Features (Apache 2.0)

| Feature | Status |
|---------|--------|
| Local scanning and monitoring: every built-in lens ([§5](#5-lenses)) | ✅ |
| Menu bar app and window (macOS, Windows, Linux) | ✅ |
| CLI for scripts and CI (`lenstica check` exits 1 on findings) | ✅ |
| AI-agent integration: copy-a-prompt, the skill, the MCP server | ✅ |
| Your own lenses: Rust crate or any executable (`[[external]]`) | ✅ |
| Installing community lenses (`lenstica lens install`) | 📋 [F-10](#f-10-lens-installation) |
| IDE integration (VS Code / JetBrains extension showing findings for the open repository) | 💡 [F-14](#f-14-ide-integration) |

### 3.2 Repositories

| Repository | Visibility | Contents |
|------------|------------|----------|
| `lenstica/lenstica` | Public, Apache 2.0 | The app and CLI, the `lenstica-lens` API crate, built-in lenses |
| `lenstica/lenses` | Public 💡 | The community lens registry index ([F-11](#f-11-lens-registry)) |
| `lenstica/lenstica`, in `site/` | Public | The website, lenstica.com |

## 4. Architecture

### 4.1 Components

```
lenstica (one binary: CLI + menu bar app + MCP server)
├── crates/lenstica-lens      public lens API: Finding, Report, Context, Lens trait
├── crates/lenstica-secrets   the secrets lens, a plugin crate built on that API
├── src/lenses/               built-in lenses, registry, runner, result store
├── src/assets/               what is on the machine: identities, repositories, applications, containers, virtual machines, extensions
├── src/managers/             package-manager adapters (npm, pnpm, Yarn, Bun, uv, pip, Poetry, Cargo)
├── src/audit/                lockfile and global-install inventory, registry publish times
├── src/gui/                  tray menu, window (Tauri), scheduler
├── src/mcp.rs, src/agent.rs, src/prompt.rs   AI-agent integrations
├── src/config.rs             the settings file (template, validation, migration of new keys)
├── src/migrate.rs            moving over from the pre-rename `cooldown` paths
├── i18n/                     the app's text, one JSON file per language (window, menu, notifications)
├── ui/                       the window: Svelte 5 + Vite + Tailwind CSS + Bits UI, design tokens in ui/src/app.css
├── assets/ui/                the window as built by `bun run build` (committed; rendered by the system web view)
├── site/                     the website, lenstica.com: plain HTML; scripts/site.ts adds the downloads, changelog, roadmap, 404 page and sitemap
├── scripts/                  release and website tooling (Bun, TypeScript): release.ts, site.ts, social-card.ts (the shared-link picture, from assets/social/), screenshot.ts (the website's window screenshots, from assets/screenshot/), with their tests
├── tests/                    integration tests that run the binary in a throwaway home
└── .github/workflows/        checks, release pull request, release, website, weekly deep tests
```

### 4.2 How a lens runs

1. The registry (`src/lenses/mod.rs`) lists every lens: built-in, plugin crate,
   or external executable from `[[external]]`.
2. The scheduler runs each enabled lens when it is due (per-lens interval, or
   at once when a file in its `watch` list changes).
3. The lens gets a `Context` (minimum age, search roots and exclusions, its
   `[lenses.<id>]` settings, a state directory, the shared package inventory)
   and returns a `Report` (findings, summary, passing checks, actions taken,
   files to watch).
4. The store (`~/.local/state/lenstica/findings.json`) keeps the latest result
   per lens and notifies each new finding once (by key).
5. Everything that shows results reads the store: menu, window, CLI, MCP.

### 4.3 Where things live

| What | Where |
|------|-------|
| Settings | `~/.config/lenstica/lenstica.toml` (`$XDG_CONFIG_HOME`, `LENSTICA_CONFIG`) |
| Results and caches | `~/.local/state/lenstica/` (`$XDG_STATE_HOME`) |
| macOS app | `Lenstica.app`, bundle id `com.lenstica.Lenstica` |
| macOS login item | Lenstica.app under Open at Login (`SMAppService.mainApp`); headless or without the app, `~/Library/LaunchAgents/com.lenstica.agent.plist`, log `~/Library/Logs/lenstica.log` |
| Linux login item | `~/.config/autostart/lenstica.desktop` or `systemd --user lenstica.service` |
| Windows login item | `HKCU\…\Run\Lenstica` |
| Agent skill | `~/.claude/skills/lenstica/SKILL.md` (only when the user installs it) |

### 4.4 Platforms

macOS (primary, tested on the author's machine), Windows and Linux (compile
checks in development; native bundles built by `.github/workflows/release.yml`).
Headless Linux runs `lenstica watch` as a systemd user service.

### 4.5 Assets

Lenses say what is risky; **assets** say what there is. `src/assets/` lists,
on demand, six kinds: **identities** (git's author, SSH keys, and the accounts
signed in to the GitHub CLI, AWS, Google Cloud, Azure, Kubernetes, Docker
registries, npm, PyPI, Cargo, `.netrc`, Claude Code and Codex), **repositories**
(the project picker's, with remote, branch and worktrees), **applications**
(macOS app bundles with their source: App Store, Homebrew, Apple, and their
permissions; Linux desktop entries, Flatpaks and AppImages), **containers** (Docker's current context and Podman),
**virtual machines** (Lima, Colima, Podman, Multipass, Tart, Parallels,
VirtualBox, VMware Fusion, UTM, Vagrant) and **extensions** (VS Code and its
forks, Zed, Chromium browsers per profile, Firefox).

- **Read only, local only.** Files are read and listing commands run
  (`docker ps`, `limactl list`); nothing is started, changed or sent.
- **Names, never secrets.** An identity is an account's name and where its
  key is kept; a token, password or private key is never kept, only that one
  is in a plain file (tag `credentialsInFile`).
- **Not stored.** Each look is fresh: when the window opens, when an asset
  page opens, on Check now, and from `lenstica assets` or the MCP server's
  `lenstica_assets`.
- **Linked to findings.** The window shows, per asset, the findings with a
  location in its file or folder (a repository: its project's findings).
- **What macOS protects.** Browser profiles are readable only with Full Disk
  Access; without it the page says which sources were left out and opens the
  setting. Another app's sandbox (UTM's) is read only with Full Disk Access,
  since reading it otherwise makes macOS ask.

- **Permissions per app.** On macOS, the grants Privacy & Security spreads
  over a dozen panes (Full Disk Access, Accessibility, Screen Recording,
  Input Monitoring, Automation, Developer Tools, App Management, camera,
  microphone, folders…), read from the system's and the user's TCC databases
  (`sqlite3 -readonly`), which macOS opens only to apps with Full Disk
  Access. macOS 27 moved the user's database (camera, microphone, contacts,
  folders, Automation…) into a protected system container that no other app
  may open, even with Full Disk Access; the page says so rather than asking
  for access that would not help, so there only the system database's grants
  show (Full Disk Access, Accessibility, Screen Recording, Input Monitoring,
  Developer Tools…); and the system extensions an app installed (network, endpoint
  security, driver, camera), from `systemextensionsctl list`. Each
  permission links to its pane in System Settings. A program or helper that
  holds a grant but is no app in Applications (Terminal, a Homebrew binary)
  gets an entry of its own, and one whose app is gone is tagged Not found.
  Elevated permissions (reaching other apps, every file, the screen, the
  keyboard, or the system) tag the app, and the page filters by them. On
  Linux, a Flatpak's permissions are its manifest's `[Context]` and bus
  policy with the system's and the user's overrides applied (home or every
  file, `org.freedesktop.Flatpak` to run commands outside the sandbox, SSH
  and GPG agents, X11, all devices…); an AppImage has no sandbox, which is
  what it shows. Location Services keeps its list where only root can read
  it, so it is not shown.

Later, lenses can build on assets (L-5 and L-6 on extensions, L-11 on
startup items).

## 5. Lenses

A **lens** is one focused check. Each registers with one or more
**categories** (AI agents, Packages, Software, Secrets, Malware, Network,
Privacy), which organise the window and the menu bar menu; each finding names
a category and a **topic** within it (Cooldown, Prompt injection, Exposed, …).
Kinds:

- **Built-in:** compiled into Lenstica (`src/lenses/`).
- **Plugin crate:** a Rust crate implementing `lenstica_lens::Lens`, compiled in
  behind a feature (`lenstica-secrets` is the example).
- **External:** any executable declared under `[[external]]`, printing
  Lenstica's JSON report (`format = "lenstica"`), or a known scanner whose
  output Lenstica translates (`gitleaks`, `osv-scanner`, `trufflehog`).
- **Installed (planned):** an external lens installed from a git repository or
  the registry ([F-10](#f-10-lens-installation)).

### 5.1 Current lenses

| Id | Looks for | Status |
|----|-----------|--------|
| `package-managers` | A package manager without the cooldown (minimum release age), a weaker one, or too old to have it; re-applies it automatically | ✅ |
| `project-settings` | Repository files that lower the cooldown (`.npmrc`, `pnpm-workspace.yaml`, `uv.toml`, …) | ✅ |
| `package-age` | Locked or installed versions younger than the cooldown, or that young when their lockfile changed | ✅ |
| `vulnerabilities` | Known vulnerabilities and malicious releases from OSV.dev (opt-in) | ✅ |
| `aikido-malware` | Packages on Aikido Intel's malware, protestware and telemetry lists (opt-in) | ✅ |
| `deprecated` | Deprecated (npm) or yanked (PyPI, crates.io) versions | ✅ |
| `software` | Installed software younger than the cooldown: package managers, Homebrew formulae and casks, Rust toolchains, Node.js | ✅ |
| `install-scripts` | Package managers that run dependencies' install scripts | ✅ |
| `homebrew-updates` | Homebrew updating itself before every install | ✅ |
| `safe-chain` | Whether Aikido Safe Chain is installed and loaded (opt-in) | ✅ |
| `secrets` | Credentials on disk: cloud keys, registry tokens, SSH keys without a passphrase, `.env` files, shell history (plugin crate) | ✅ |
| `agent-instructions` | CLAUDE.md, AGENTS.md, rules, skills, plugins, hooks and MCP configs with hidden text, prompt injection, credential-leak or remote-code instructions, weak agent settings | ✅ |
| `listening-ports` | Programs other devices on the network can connect to: debuggers, the Docker API, databases, container ports and dev servers bound to every interface instead of localhost; feeds the window's Network page | ✅ |

### 5.2 Planned and proposed lenses

| Id | Looks for | Status |
|----|-----------|--------|
| `agent-sessions` | [L-1](#l-1-agent-session-logs): secrets in AI-agent session logs; hidden instructions an agent received in tool results | 📋 |
| `containers` | [L-2](#l-2-containers): Dockerfiles, compose and devcontainer files with unpinned or `:latest` images, `curl \| sh`, unpinned features | 📋 |
| `container-images` | [L-3](#l-3-container-images): local images younger than the cooldown; image vulnerabilities through Trivy or Grype | 💡 |
| `ci-workflows` | [L-4](#l-4-ci-workflows): GitHub Actions pinned by tag instead of SHA, `pull_request_target` with checkout, secrets in logs | 💡 |
| `editor-extensions` | [L-5](#l-5-editor-extensions): VS Code / Cursor / JetBrains extensions younger than the cooldown or known malicious | 💡 |
| `browser-extensions` | [L-6](#l-6-browser-extensions): browser extensions with broad permissions installed recently | 💡 |
| `git-hooks` | [L-7](#l-7-git-hooks): repository hooks and `core.hooksPath` running downloaded code | 💡 |
| `connections` | [L-8](#l-8-network-connections): established outbound connections to addresses on threat-intel blocklists | 💡 |
| `outbound-firewall` | [L-9](#l-9-firewalls): the OS firewall, and an open-source outbound firewall (LuLu, OpenSnitch, simplewall) installed and running | 💡 |
| `system-settings` | [L-10](#l-10-system-settings): disk encryption, system integrity protection, app verification, automatic security updates and screen lock turned off | 💡 |
| `startup-items` | [L-11](#l-11-startup-items): launch agents, launch daemons and login items that are new, unsigned, or run code from temporary folders, Downloads or a URL | 💡 |
| `tool-telemetry` | [L-12](#l-12-developer-tool-telemetry): developer tools sending usage data (Homebrew, Next.js, .NET, Azure CLI, VS Code, …) | 💡 |

## 6. Requirements

### 6.1 Functional

| Id | Requirement | Status |
|----|-------------|--------|
| R-1 | Set a minimum release age (default 7 days, 1–365) in every supported package manager's user-level config, and keep it there | ✅ |
| R-2 | Turn each package manager on or off in Settings, and each lens in its category | ✅ |
| R-3 | Limit searching to chosen folders (`scan.roots`) and exclude folders or names (`scan.exclude`); include git worktrees | ✅ |
| R-4 | Every finding: severity, category and topic, title, details, locations, remedy, links, fixable; stable key; notified once | ✅ |
| R-5 | Menu bar: new findings not opened yet, counts by severity, a submenu per category with its lenses and findings (clicking a finding opens it in Lenstica, where it is fixed, opened or copied as a prompt), Copy Prompt for All; Open Lenstica ⌘O, Settings ⌘,, Quit ⌘Q | ✅ |
| R-6 | Window: overview, a page per kind of asset, a page per category (its lenses, findings with topic, severity and text filters, deep links), a project picker (All projects, This Mac, each repository), settings; the logo's design in light and dark | ✅ |
| R-7 | Notifications: on/off, minimum severity, per lens, for automatic fixes; show the app's name and icon | ✅ |
| R-8 | AI agents: copy a prompt per finding or for all, written from templates the user can edit in Settings; a skill; an MCP server (status, findings, finding, prompt, assets, run, fix) | ✅ |
| R-9 | Start at login on every platform | ✅ |
| R-10 | Accept a finding: `audit.ignore`, `software.ignore`, `[lenses.<id>] ignore`, advisory ignores | ✅ |
| R-11 | Install, update and remove third-party lenses safely | 📋 F-10 |
| R-12 | Lenses that rely on a third party (a service, or a tool they run or recommend) are off until the user turns them on | ✅ |
| R-13 | Assets: list identities (names only), repositories, applications, containers, virtual machines and extensions, each linked to its findings, in the window, the CLI and the MCP server ([4.5](#45-assets)) | ✅ |

### 6.2 Non-functional

| Id | Requirement | Status |
|----|-------------|--------|
| N-1 | No secret value is ever stored, logged, displayed, notified or put in a prompt | ✅ |
| N-2 | A lens run must not stall the app: per-tree file limits, size caps, caches with TTLs, incremental work where data is large | ✅ |
| N-3 | Works offline with cached data; network lenses report a failure instead of a false all-clear | ✅ |
| N-4 | Files Lenstica edits keep a one-time `.lenstica-backup` | ✅ |
| N-5 | Builds on macOS, Windows and Linux; headless build without GUI libraries | ✅ |
| N-6 | Dependencies at least 7 days old when added or updated | ✅ |
| N-7 | Prompts and findings about agent instructions carry no payload text beyond the matched phrase, and tell the agent the file is untrusted | ✅ |
| N-8 | Signed and notarised builds (Apple Developer ID, Windows code signing) | 📋 [F-20](#f-20-signing-and-notarisation) |

## 7. Development process

### 7.1 How a change is made

1. **Request**: the change is described (in chat, an issue, or this file).
   If it is a future feature, it goes in [§8](#8-roadmap-and-backlog) first.
2. **Decide what is the user's call.** Licence, naming, scope and anything
   outward-facing are asked about, with a recommendation, before building.
3. **Implement** in the existing patterns: a lens for a new kind of check, the
   finding format for output, the settings file plus the Settings window for
   options.
4. **Test on a sandbox first.** Run against a throwaway home
   (`HOME=$(mktemp -d)` or `XDG_STATE_HOME=/tmp/...`) so real configs and
   stored results are not touched; plant the bad case (a malicious skill, an
   old config) and check it is found.
5. **Tune against the real machine.** Run the lens on the author's machine,
   read what it flags, and remove false positives before shipping (the
   agent-instructions lens went from 200 findings to 7 this way).
6. **Verify**: `cargo test --workspace`, `cargo clippy --all-targets
   --workspace` clean, Windows and Linux compile checks, and the UI in a
   browser preview where it changed.
7. **Install and restart**: build the app bundle, sign it (ad hoc for now),
   install it, restart the login item, and check the running app.
8. **Report** what changed, what was verified, and what was not.
9. **Record**: update the status here and add a work-log line.

### 7.2 Rules

- **Commit and push only when asked.**
- **Titles by the convention**: `type(scope): what changed` (`feat`, `fix`,
  `perf`, `docs`, …); release notes and versions are made from them
  ([CONTRIBUTING.md](CONTRIBUTING.md#commits-and-pull-requests)).
- **Never print or store secret values**, also while developing: inspect
  config files by key names, never `cat` a credentials file.
- **Pin new dependencies** to a release at least 7 days old (`cargo add`, then
  `cargo update -p <crate> --precise <version>` if the newest is younger).
- **Prefer crates already in `Cargo.lock`** over new ones.
- **No unrequested side effects** on the user's machine (installing skills,
  registering MCP servers, changing settings); offer them instead.
- **Keep the README, `docs/` and this file current** with every user-visible change.

### 7.3 Commands

```sh
cargo test --workspace
cargo clippy --all-targets --workspace
LENSTICA_CROSS_CHECK=1 cargo check --target x86_64-pc-windows-msvc --no-default-features --features secrets   # the app needs a Windows C toolchain (ring); CI builds it natively
cargo check --target x86_64-unknown-linux-gnu --no-default-features --features secrets
cargo tauri build --bundles app            # macOS app bundle
codesign -s - -f --deep target/release/bundle/macos/Lenstica.app
LENSTICA_DEBUG=1 lenstica tray             # log window actions and the menu tree
lenstica test-notification                 # check notifications and their icon
```

### 7.4 Releases

Releases follow the commits: titles use the Conventional Commits convention
(checked on every pull request), `release-pr.yml` keeps a `chore(release):
v…` pull request with the next version and its `CHANGELOG.md` notes, and
merging it runs `release.yml`, which tags, builds the apps on each platform
and the Linux CLI, adds the signed update manifest, publishes the release and
redeploys the website. The app updates itself to a release once it has been
out for the cooldown (`src/gui/updates.rs`). Versioning: semantic, `0.x` until
the lens API is declared stable ([F-12](#f-12-stable-lens-api)), in alpha
for now: 0.1.0-alpha.1, 0.1.0-alpha.2… ([D-21](#10-decisions)).
[docs/releasing.md](docs/releasing.md) has the details.

### 7.5 Tests

Unit tests beside the code; property tests (`proptest`, and `fast-check` for
the tooling) for invariants; integration tests in `tests/` that drive the real
binary in a throwaway home; static tests over the sources (translation keys,
the settings template). `checks.yml` runs them on macOS, Windows and Linux,
with and without the app, on every pull request; `deep-tests.yml` runs the
properties weekly with many more cases. [CONTRIBUTING.md](CONTRIBUTING.md#tests)
says which kind fits which change.

## 8. Roadmap and backlog

[ROADMAP.md](ROADMAP.md) is the public summary of this section (Now, Next,
Later, Done), shown at lenstica.com/roadmap/; keep the two in step when an
item's status changes.

### 8.1 Next up

#### F-1 Publish the repository
🚧 Pushed to `github.com/lenstica/lenstica` (public, `main`, 2026-11-02; under the author's account, `olekslitus/lenstica`, on 2026-11-29, and back in the `lenstica` organisation on 2026-11-30, [D-19](#10-decisions); old links redirect). CI (`checks.yml`: formatting, Clippy and every test on macOS, Windows and Linux, the CLI alone, the window's build, the tooling), issue templates, a pull request template, Dependabot with a 7-day cooldown and `CONTRIBUTING.md` are in. The CLA ([D-22](#10-decisions)) is asked for on a contributor's first pull request. Still to do: CodeRabbit review on every PR, branch protection, `SECURITY.md` with a disclosure address
at lenstica.com.

#### F-21 Releases and updates
✅ Release pull requests, changelog and releases from the commit titles, as in Lines ([§7.4](#74-releases)); installers for macOS (universal), Windows and Linux and the Linux CLI on every release; downloads, the changelog and the roadmap on lenstica.com; the app updating itself once a release has been out for the cooldown, from packages signed with Lenstica's own key ([docs/releasing.md](docs/releasing.md)). First release: 0.1.0-alpha.1.

#### F-2 Website
🚧 A landing page (what it is, the main features, install) lives in `site/`
and is published to lenstica.com on GitHub Pages by
`.github/workflows/pages.yml`, with HTTPS enforced; `www.lenstica.com`
redirects to it. lenstica.net and lenstica.org (and their `www.`) redirect to
https://lenstica.com with a 301 that keeps the path, by Porkbun URL
forwarding; all three domains are registered at Porkbun, and lenstica.com is
verified for GitHub Pages on the `olekslitus` account (to verify on the `lenstica` organisation as well, now that the repository is there). Still to do: the lens catalogue, docs
generated from the README. Done: downloads from the latest release, and
`/changelog/` and `/roadmap/` from `CHANGELOG.md` and `ROADMAP.md`, built by
`scripts/site.ts` and published by `.github/workflows/website.yml`; for search and sharing,
a 1280×640 card (Open Graph, X and GitHub's social preview), structured data, `robots.txt`,
`sitemap.xml` and a 404 page, all checked by `scripts/site.test.ts`.

#### F-20 Signing and notarisation
📋 Apple Developer ID and notarisation, so the app opens without Gatekeeper
warnings and can use Apple's User Notifications API (ad-hoc builds are refused
permission; they use the older NSUserNotification path today). Windows code
signing. Homebrew cask and winget manifests once signed.

#### F-14 IDE integration
💡 A VS Code / Cursor extension and a JetBrains plugin that read the same
store (or the MCP server) and show the findings for the open repository
inline, with Fix and Copy Prompt.

### 8.2 Lenses to build

#### L-1 Agent session logs
📋 Session transcripts (Claude Code `~/.claude/projects/*/*.jsonl`, Codex
`~/.codex/sessions`, Gemini, Copilot, Cursor) keep everything an agent printed,
forever, in plain text.
- **Secrets in session logs**: reuse the secrets lens's token shapes (GitHub,
  npm, AWS, Anthropic, OpenAI, Slack, Stripe, private keys). Report counts and
  kinds per session file, never values. Remedy: delete or redact the session,
  rotate the credential.
- **Hidden instructions received**: invisible tag characters or known
  exfiltration endpoints inside tool results (web pages, MCP replies). No
  phrase matching here; ordinary sessions are full of quoted injection text.
- **Incremental**: remember size and offset per file; logs here are 4+ GB.

#### L-2 Containers
📋 In each repository: Dockerfiles, compose files, `devcontainer.json`.
Base images `:latest` or not pinned to a digest, `curl | sh` in `RUN`,
unpinned devcontainer features, `docker.sock` mounts, `--privileged`. No
daemon needed.

#### L-3 Container images
💡 Local images created less than the cooldown ago (Docker has no age gate).
Image vulnerabilities through Trivy, Grype or Docker Scout as external
formats.

#### L-4 CI workflows
💡 GitHub Actions referenced by tag instead of commit SHA, actions younger
than the cooldown, `pull_request_target` with a checkout of the PR,
`permissions: write-all`.

#### L-5 Editor extensions
💡 VS Code, Cursor, JetBrains extensions: version age, known-malicious lists,
auto-update settings.

#### L-6 Browser extensions
💡 Recently installed or updated extensions with access to all sites.

#### L-7 Git hooks
💡 `.git/hooks`, `core.hooksPath`, husky and lefthook configs that download
and run code.

#### L-8 Network connections
💡 Second lens on the Network page, after `listening-ports`. A snapshot of
established TCP connections per process, with remote addresses matched
against blocklists downloaded whole (abuse.ch Feodo Tracker and URLhaus,
Spamhaus DROP, FireHOL level 1), so nothing about the machine is sent. A
match is high-confidence and high-severity. Needs remote addresses, which the
`listeners` crate does not give: `netstat2` does, but runs bindgen against a
hard-coded Command Line Tools SDK path at build time, so prefer a small
native reader per OS or a fix upstream. Blocklist CIDRs parse with `ipnet`;
a sorted vector with binary search is fast enough for lookups.

#### L-9 Firewalls
💡 Whether the OS firewall is on (macOS application firewall, Windows
Defender Firewall, ufw/firewalld), and whether an open-source outbound
firewall is installed and running: LuLu (macOS), OpenSnitch (Linux),
simplewall (Windows). Offer to install one, as part of making open-source
security tools one click. osquery, Zeek and Suricata are later, opt-in
options for people who want deeper monitoring: they need administrator
rights or a network sensor.

#### L-10 System settings
💡 The operating system's own protections, all readable without
administrator rights on macOS: FileVault off (`fdesetup status`, Privacy),
System Integrity Protection off (`csrutil status`, Malware), Gatekeeper off
(`spctl --status`, Malware), XProtect definitions not updated recently
(`XProtect.bundle`'s version and modification date, Software), automatic
security and macOS updates off
(`/Library/Preferences/com.apple.SoftwareUpdate`, Software → Auto updates),
and no password soon after sleep or the screen saver
(`sysadminctl -screenLock status`, Privacy). The firewall belongs to
[L-9](#l-9-firewalls). Remedies open the right System Settings pane; nothing
is changed for the user. Windows (BitLocker, Defender, Windows Update) and
Linux (LUKS, unattended upgrades) later.

#### L-11 Startup items
💡 What starts on its own is where malware stays. `~/Library/LaunchAgents`,
`/Library/LaunchAgents`, `/Library/LaunchDaemons`, and login and background
items from `sfltool dumpbtm` (which works without root). Report items that
are new since the last run, whose program is unsigned or ad-hoc signed
(`codesign`), or that run from `/tmp`, `/Users/Shared`, Downloads, or a
shell or script interpreter fetching a URL. Signed items from known vendors
pass. Category Malware, a new topic "Startup items". Remedy: what the item
runs and how to remove it (`launchctl bootout`, delete the plist).

#### L-12 Developer tool telemetry
💡 Developer tools that send usage data unless told not to: Homebrew
analytics (`brew analytics`), Next.js, Gatsby, Astro, Turborepo, Vercel CLI,
Wrangler, .NET CLI, Azure CLI, VS Code and Cursor
(`telemetry.telemetryLevel`), and Go only when set to `on` (the default,
`local`, uploads nothing). Only for tools that are installed. Each tool's own
setting is in a config file or an environment variable; the app runs as a
login item and does not see variables exported in shell profiles, so read
`export` lines from `~/.zshrc`, `~/.zprofile`, `~/.bashrc` and fish config,
and honour `DO_NOT_TRACK=1` where the tool does. Category Privacy, topic
Telemetry. Remedy: the tool's own opt-out command; offering to apply it, as
the package-managers lens applies the cooldown, is a later step.

### 8.3 The lens ecosystem

#### F-10 Lens installation
📋 Designed, not built ([D-6](#10-decisions)). Today any executable already
runs as a lens through `[[external]]`. Installation adds discovery, pinning
and trust.

- **Manifest** `lens.toml` at the root of a lens repository:
  ```toml
  id = "acme-terraform"            # unique; registry names are namespaced: publisher/id
  name = "Terraform state"
  version = "1.2.0"
  description = "Terraform state files with secrets in plain text"
  license = "Apache-2.0"
  command = ["bin/lens", "--root", "{root}"]   # or a script run by a declared interpreter
  format = "lenstica"              # or gitleaks / osv-scanner / trufflehog
  per_root = true
  interval_minutes = 240
  platforms = ["macos", "linux", "windows"]
  [permissions]
  network = ["api.example.com"]    # hosts it may contact; none by default
  read = ["{roots}", "~/.terraform.d"]
  write = []                       # lenses do not write by default
  ```
- **Commands**: `lenstica lens install <git-url>[@tag] | <registry-id>`,
  `lens list`, `lens update`, `lens remove`, `lens search`, `lens info`.
- **Pinning**: install resolves a tag to a commit SHA and records it with a
  content checksum in `~/.config/lenstica/lenses.lock`. Updates are explicit.
- **Cooldown for lenses**: a lens release younger than `min_days` is not
  installed or updated unless asked with `--allow-young`. Lenstica applies
  its own rule to its plugins.
- **Trust prompt**: before the first run, show publisher, licence, the
  command, and the permissions requested. In the window and the CLI.
- **Sandboxing**: run installed lenses with only the permissions they declare
  (macOS `sandbox-exec` profile, Linux Landlock and seccomp, Windows AppContainer
  where possible); no network unless declared; never the user's credential
  files unless declared and approved.
- **Output rules**: installed lenses' findings go through the same filter as
  external tools (secret values discarded; size limits).
- **Signing** (later): releases signed with Sigstore or minisign; verified
  publishers in the registry.

#### F-11 Lens registry
💡 A public index (`github.com/lenstica/lenses`, like the crates.io index):
one file per lens with publisher, repository, released versions with commit
SHAs, checksums and release dates, licence, permissions, platforms. Browsed on
lenstica.com and with `lenstica lens search`. Verified publishers, yanking,
malware reports.

#### F-12 Stable lens API
💡 Declare `lenstica-lens` 1.0: the `Lens` trait, `Finding`, `Report`,
`Context`, and the JSON report format, with a compatibility promise and a
schema file for non-Rust lens authors. A lens SDK and template repositories
for Rust, Go, Python and TypeScript.

#### F-13 Lens authoring docs
💡 "Write a lens" guide, the JSON schema, test harness (`lenstica lens test`
runs a lens against fixtures and validates its report).

### 8.4 Smaller items

| Id | Item | Status |
|----|------|--------|
| S-1 | "Accept" a finding from the window (writes the right ignore list) | 💡 |
| S-2 | Settings UI for `[lenses.agent-instructions] ignore` | 💡 |
| S-3 | Dedicated Settings page per lens, generated from a lens's declared options | 💡 |
| S-4 | `lenstica doctor`: explain why a package manager is not configured | 💡 |
| S-5 | Localisation: the window, menu bar menu, notifications and the app's messages are translatable, one file per language in `i18n/` ([docs/translating.md](docs/translating.md)); text lenses write and the CLI are still English | 🚧 |
| S-6 | Remove the migration from `cooldown` after a few releases | 📋 |

## 9. Work log

Newest last. Dates are when the work landed in the local build.

| Date | Work |
|------|------|
| 2026-10 | First version as `cooldown`: minimum release age written into npm, pnpm, Yarn, Bun, uv, pip, Poetry and Cargo; project settings that weaken it; menu bar app (Tauri) and CLI |
| 2026-10 | Dependency audit: package age, OSV.dev vulnerabilities and malware, deprecated and yanked versions; lockfile inventory incl. git worktrees |
| 2026-10 | Secrets lens as a plugin crate on the public API; external lenses (`[[external]]`, gitleaks, osv-scanner, trufflehog formats) |
| 2026-10 | Install-scripts lens; window with overview, findings, settings |
| 2026-11 | Aikido malware lists lens; Safe Chain lens; settings toggles per lens and per package manager; include/exclude folders |
| 2026-11 | Software ages lens (package managers, Homebrew formulae and casks, Rust toolchains, Node.js); Homebrew auto-update lens |
| 2026-11 | Menu redesign (coloured state icons, severity icons, submenus per finding, ⌘O/⌘,/⌘Q); copy-a-prompt for AI agents; MCP server; agent skill; notification settings |
| 2026-11 | 7-day default documented with sources; "Recommended" tag in Settings |
| 2026-11-02 | Agent-instructions lens (hidden text, injection phrasing, credential leaks, remote code, weak agent settings; fix strips invisible characters) |
| 2026-11-02 | Notifications carry the app icon (posted as the installed app); `lenstica test-notification` and Settings → Send a test |
| 2026-11-02 | Renamed to **Lenstica** (checkers are now lenses); new logo; licence changed to Apache 2.0; settings, results and login item migrate automatically; this spec |
| 2026-11-02 | Published to github.com/lenstica/lenstica (public, Apache 2.0) |
| 2026-11-03 | Cleaner logo: three overlapping glass lenses on graphite, growing and brightening from left to right, with light where they overlap; all app icons regenerated; the menu bar icon is the same three lenses (outlined while checking) and no longer shows a count |
| 2026-11-03 | Light, dark or system appearance for the window (`window.appearance`) |
| 2026-11-03 | Categories: every lens registers with one or more (AI agents, Packages, Software, Secrets, Malware, Network, Privacy), findings carry a category and topic; the window has a page per category with its lenses and findings, a project picker (All projects, This Mac, each repository) and Settings at the bottom; the menu bar menu has a submenu per category; third-party lenses (OSV.dev, Aikido lists, Safe Chain) are opt-in; the window rebuilt on Svelte with design tokens from the logo shared with the menu icons (#33) |
| 2026-11-03 | Prompt templates: `[prompts]` `finding`, `findings` and `item`, edited in Settings → AI prompts with a live preview; the defaults write the same prompts as before |
| 2026-11-03 | Window: one component set (every button and field 32px, navigation rows 36px), translatable text with a language setting, WCAG AA text colours, keyboard-navigable findings list; Lighthouse accessibility 100 on every page |
| 2026-11-03 | Code review pass: state writes serialised (no lost or corrupt `findings.json`), menu built without holding the shared lock, no secret text in agent-lens notes or MCP URLs, OSV fix versions per advisory with real version ordering and pagination, private-registry packages kept off the network, wall-clock scheduling, safer Windows opener, pinned release workflow; shared helpers replace duplicated code |
| 2026-11-03 | Listening-ports lens and the window's Network page: what accepts connections, and from where (this machine or the network), through the `listeners` crate; known services (debuggers, Docker API, databases) per port with their own remedies, container ports and dev servers per program, other apps informational; `[lenses.listening-ports] ignore`; `lenstica network` |
| 2026-11-03 | Permissions per app under Assets → Applications: macOS Privacy & Security grants (both TCC databases, with Full Disk Access) and system extensions, each with a link to its System Settings pane, programs and helpers holding grants listed too, elevated ones tagged and filterable; Linux Flatpak permissions (manifest and overrides) and AppImages as unsandboxed |
| 2026-11-03 | Assets: identities (names only), repositories, applications, containers, virtual machines and extensions, listed locally on demand (`src/assets/`), in the sidebar above the categories with a page per kind (grouped by source, searchable, each with its details and the findings about it), `lenstica assets` and the MCP tool `lenstica_assets`; folders macOS keeps from apps without Full Disk Access are named, not silently skipped |
| 2026-11-29 | Repository moved from the `lenstica` organisation to `olekslitus/lenstica`; old links redirect. The window is built with Bun |
| 2026-11-29 | Rounder logo: the three lenses are ovals (60% as wide as they are tall) instead of pointed lenses, the two smaller ones more transparent; the menu bar glyph is the same three lenses a little rounder (67% as wide as tall), scaled to fill the menu bar like its neighbours; app icons regenerated |
| 2026-11-29 | macOS: Start at login is a login item for Lenstica.app (`SMAppService.mainApp`), under Open at Login with its name and icon and in step with System Settings; an earlier version's launch agent moves over on first start (#44) |
| 2026-11-30 | Lighter window: pages sit in a rounded panel framed by the sidebar colour; darker dark theme; pill buttons, fields, menus and sidebar rows; severities as coloured dots; one-line finding rows from a finding's new optional `name` and `aside`; lenses behind one button on every page (an asset page's lookup is its built-in lens) with reload icons; details with the recommended fix first, a vulnerability's advisories most severe first with their GHSA and CVE links, icon actions and shortened paths; Git authors set in a repository's own config listed under Identities; menu bar: sharp 2x icon, category icons and right-aligned counts like the sidebar |
| 2026-11-30 | Releases and CI: conventional commit titles, a release pull request keeping the next version and `CHANGELOG.md`, releases built on each platform with the Linux CLI and a signed update manifest (as in Lines), starting at 0.1.0; the app updating itself once a release has been out for the cooldown; downloads, changelog and roadmap on lenstica.com; `ROADMAP.md`; checks on macOS, Windows and Linux with unit, property and integration tests, a weekly deep property run, Dependabot with a 7-day cooldown |
| 2026-11-30 | Repository moved back to the `lenstica` organisation ([D-19](#10-decisions)), the copyright staying with the author; a sharing card for the website and the repository, structured data, a sitemap and a 404 page |
| 2026-11-30 | Bundle id `com.lenstica.Lenstica` ([D-20](#10-decisions)) |
| 2026-11-30 | Alpha versions, `0.1.0-alpha.N` ([D-21](#10-decisions)): the release script, the app's updates, the Windows installer's version; 0.1.0 withdrawn |
| 2026-11-30 | Contributor License Agreement ([D-22](#10-decisions)), asked for on a contributor's first pull request |

## 10. Decisions

| Id | Date | Decision | Why |
|----|------|----------|-----|
| D-1 | 2026-10 | Default minimum age 7 days | Most malicious releases are caught within a week; 8 of 10 prominent 2024–25 attacks would have been blocked (14 days: all but one) |
| D-2 | 2026-10 | One binary for CLI, menu bar app and MCP server | One install, one version, no IPC between components |
| D-3 | 2026-11-02 | Agent-instructions lens is pattern-based, no LLM | Local, fast, deterministic; findings carry only matched words; tuned for false positives |
| D-4 | 2026-11-02 | macOS notifications via NSUserNotification posted as the app | Apple's User Notifications API refuses ad-hoc-signed apps; revisit with F-20 |
| D-5 | 2026-11-02 | Rename `cooldown` → **Lenstica**; checks are **lenses**; "cooldown" stays the name of the minimum-age feature | A platform of many lenses, not one feature; lenstica.com and the GitHub org are owned |
| D-6 | 2026-11-02 | Lens installation designed in this spec, not built yet | Running third-party code needs the trust, pinning and sandboxing design first |
| D-7 | 2026-11-02 | Licence: Apache 2.0 (was AGPL v3) | Companies often ban AGPL, which keeps developers at work from using it |
| D-9 | 2026-11-02 | Contributions under the DCO, not a CLA (proposed) | Apache 2.0 inbound = outbound is enough; lower friction for contributors. Superseded by [D-22](#10-decisions) |
| D-10 | 2026-11-02 | Bundle id `com.lenstica.app`, login item `com.lenstica.agent` | Reverse-DNS of the owned domain. Bundle id superseded by [D-20](#10-decisions) |
| D-11 | 2026-11-03 | The window and menu are organised by category, not by lens; lenses register with categories, findings carry a category and a free-form topic | Users think in risks (my agents, my packages, my secrets), not in checks; one lens can cover several (OSV: vulnerabilities and malware) |
| D-12 | 2026-11-03 | Third-party lenses are opt-in, OSV.dev included | Nothing about the user's packages leaves the machine for a third party, and no third-party tool is recommended, without their say |
| D-13 | 2026-11-03 | Window on Svelte 5 + Vite + Tailwind CSS v4 + Bits UI; the build output in `assets/ui/` is committed | Components and one design system (#33); committed output keeps `cargo install` and `cargo tauri build` free of Node; npm dependencies held to the 7-day cooldown by `ui/bunfig.toml` |
| D-14 | 2026-11-03 | The project picker only filters what the window shows; findings are attributed to projects by their locations' paths | No change to how lenses run; a finding in several repositories shows in each, with that repository's locations |
| D-15 | 2026-11-03 | Prompt templates use a small Mustache subset (`{{name}}`, `{{#name}}…{{/name}}`, `{{^name}}…{{/name}}`), written in-house | Enough for optional lines; no template-engine dependency; a mistake is refused when saved rather than producing a broken prompt |
| D-16 | 2026-11-03 | The app's text lives in one JSON file per language (`i18n/`), shared by the window (`t()`, plurals by `Intl.PluralRules`) and Rust (`t!`, CLDR integer rules in `src/i18n.rs`); English is source and fallback; no i18n library | One file to add a language; the window's keys are type-checked against English, and a test checks every translation's keys, shapes and placeholders; no dependency |
| D-17 | 2026-11-29 | The window's dependencies are installed and built with Bun instead of pnpm; `ui/bunfig.toml` sets the 7-day `minimumReleaseAge` and the isolated linker | One JavaScript toolchain; the cooldown is set in the repository rather than in each contributor's global config; the build output is unchanged |
| D-18 | 2026-11-29 | The repository lives under the author's personal account, `olekslitus/lenstica`; the `lenstica` organisation is kept, empty | The project is not run under an organisation for now; keeping the organisation reserves the name, so no one else can claim it and pose as the project, and keeps old links redirecting. Superseded by [D-19](#10-decisions) |
| D-19 | 2026-11-30 | The repository is back in the `lenstica` organisation, `lenstica/lenstica`, before the first release; the copyright and the licence stay with the author (`NOTICE`), as the organisation is not a legal entity | GitHub shows the organisation's avatar, the logo, beside the project wherever it's listed or shared; and the address that installed apps look for updates at, and every link, stays the project's own whoever maintains it |
| D-20 | 2026-11-30 | Bundle id `com.lenstica.Lenstica` (was `com.lenstica.app`), before the first release signed with a Developer ID | The usual domain-then-product form (`dev.zed.Zed`, `com.docker.docker`); an id ending in `.app` names folders such as `~/Library/Caches/com.lenstica.app`, which Finder shows as apps. Changed while macOS permissions have to be granted again anyway, as 0.1.0 was signed ad hoc |
| D-21 | 2026-11-30 | Releases are alphas, `0.1.0-alpha.N`, each change calling for a release making the next; the 0.1.0 release was withdrawn, as no one used it | Lenstica is still taking shape; an alpha's version says so wherever it shows. The alphas end with a version set by hand in `Cargo.toml` |
| D-22 | 2026-11-30 | Contributors sign a CLA (`CLA.md`, adapted from the Apache ICLA v2.2), not the DCO: they keep their copyright and license their contributions to Oleksandr Litus, with the right to license them under other terms and to transfer the agreement; signed once by a pull request comment, checked by CLA Assistant Lite (`cla.yml`), signatures on the `cla-signatures` branch | Each contributor states the work is theirs to give, with their employer's permission where needed, and the project can license every contribution as it chooses, beyond Apache 2.0's conditions. A licence rather than an assignment: contributors keep their copyright, and some countries don't allow assigning it |

## 11. Open questions

| Id | Question |
|----|----------|
| Q-5 | Trademark search and registration for "Lenstica" |
| Q-6 | Telemetry: none (current), or opt-in anonymous usage counts |
| Q-7 | Does the registry host lens binaries, or only point at source repositories? |

## 12. Glossary

- **Lens**: one focused security check with an id (`package-age`), producing findings.
- **Finding**: one problem a lens found: severity, category, title, details,
  locations, remedy, links, whether it can be fixed, and a stable key.
- **Key**: a finding's identity within its lens; a finding is notified once per key.
- **Severity**: info, low, medium, high, critical. Low and above are problems.
- **Category**: a kind of risk lenses register with, one page in the window:
  AI agents, Packages, Software, Secrets, Malware, Network, Privacy.
- **Asset**: something on the machine (an identity, repository, application,
  container, virtual machine or extension), listed under Assets; not a finding.
- **Cooldown**: the minimum release age: package versions younger than N days
  are not installed.
