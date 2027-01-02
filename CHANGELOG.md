# Changelog

## [0.1.0-alpha.5](https://github.com/lenstica/lenstica/compare/v0.1.0-alpha.4...v0.1.0-alpha.5) (2027-01-02)

**Lenstica asks first.** The first launch opens one screen: which package managers should hold back new versions, which folders to search, and whether to turn on two checks that use a third party. Nothing is checked or set until you choose Start.

**Everything can be undone.** Settings → Package managers lists each setting Lenstica changed in your tools, with what was there before. Undo one or all, or run `lenstica undo`.

**uv and pip are left alone unless you choose them.** Their cooldown can break a shared `uv.lock`, or pip 26.0 itself.

**Updating from an earlier alpha?** Your settings stay as they are. Lenstica tells you once which cooldowns it had set without asking, and offers to undo the one in uv. What may be your own, as in pip, is undone one by one in Settings.

Known limits:

- The Windows and Linux apps have only been tested automatically, not tried by hand.
- On Windows, a settings file Lenstica changes takes its folder's access rules, and loses any of its own ([#211](https://github.com/lenstica/lenstica/issues/211)).
- Where an environment variable decides a setting, Lenstica says so but still offers a fix, which it then refuses ([#212](https://github.com/lenstica/lenstica/issues/212)).

### Features

- **app:** the first launch asks before anything is set ([#205](https://github.com/lenstica/lenstica/pull/205))
- **packages:** uv and pip are set only when chosen ([#204](https://github.com/lenstica/lenstica/pull/204))
- **packages:** undo every setting Lenstica changed ([#202](https://github.com/lenstica/lenstica/pull/202))

## [0.1.0-alpha.4](https://github.com/lenstica/lenstica/compare/v0.1.0-alpha.3...v0.1.0-alpha.4) (2026-12-03)

### Features

- **site:** tell search engines through IndexNow after each deploy ([#174](https://github.com/lenstica/lenstica/pull/174))

### Fixes

- **release:** no second release pull request for an untagged version, and a pinned Rust ([#182](https://github.com/lenstica/lenstica/pull/182))
- crashes, races and stale state in the menu bar app and the window ([#181](https://github.com/lenstica/lenstica/pull/181))
- **release:** releases built from checked sources only, and never half-published ([#180](https://github.com/lenstica/lenstica/pull/180))
- **security:** repositories can't steer curl or git, no secrets in findings, a narrower window ([#179](https://github.com/lenstica/lenstica/pull/179))

## [0.1.0-alpha.3](https://github.com/lenstica/lenstica/compare/v0.1.0-alpha.2...v0.1.0-alpha.3) (2026-12-01)

### Features

- **window:** consistent controls, and motion for what opens and closes ([#168](https://github.com/lenstica/lenstica/pull/168))
- **updates:** show an update in the menu, and open the window after one ([#147](https://github.com/lenstica/lenstica/pull/147))
- **window:** the sidebar's links as icons, the version in Settings → About ([#146](https://github.com/lenstica/lenstica/pull/146))
- **packages:** too-new packages in a section of their own ([#165](https://github.com/lenstica/lenstica/pull/165))
- **site:** the sharing card says "Secure your dev machine." ([#148](https://github.com/lenstica/lenstica/pull/148))

## [0.1.0-alpha.2](https://github.com/lenstica/lenstica/compare/v0.1.0-alpha.1...v0.1.0-alpha.2) (2026-12-01)

### Features

- **app:** Lenstica Dev, a build that runs beside the released app ([#129](https://github.com/lenstica/lenstica/pull/129))
- **site:** alpha label, a section on privacy, GitHub's stars, buttons as pills ([#140](https://github.com/lenstica/lenstica/pull/140))

### Fixes

- **site:** link an alpha's notes on the changelog by its version ([#131](https://github.com/lenstica/lenstica/pull/131))

## [0.1.0-alpha.1](https://github.com/lenstica/lenstica/releases/tag/v0.1.0-alpha.1) (2026-11-30)

The first alpha of Lenstica, a security monitor for your development machine: a menu bar app, a window and a CLI for macOS, Windows and Linux.

- **A 7-day cooldown in every package manager.** npm, pnpm, Yarn, Bun, uv, pip, Poetry and Cargo only install versions at least a week old, and Lenstica puts the setting back if something resets it.
- **Lenses for what slips through:** too-new, deprecated, vulnerable and malicious packages in every lockfile and global install; exposed credentials, found without storing or showing their values; poisoned AI-agent instructions and risky agent settings; services other devices on your network can reach; and software installed before it was a week old.
- **An inventory of the machine:** signed-in accounts (names only), repositories, apps with the permissions each holds, containers, virtual machines, and editor and browser extensions, each with the findings about it.
- **Fixes and AI agents:** one-click fixes that back up every file they edit; a prompt for your coding agent on any finding; a skill and an MCP server.
- **Updates that wait too:** the app updates itself from GitHub releases, and, like the packages it guards, only once a release has been out for your cooldown.
- **Local first:** no account and no telemetry. Lenses that ask a third party are off until you turn them on.

### Features

- **release:** alpha versions, 0.1.0-alpha.N ([#125](https://github.com/lenstica/lenstica/pull/125))
- **site:** the logo's lenses in the header, and GitHub's star count
- **menu:** open findings in Lenstica from the menu and from notifications
- **site:** Secure your dev machine, built on standard tools ([#120](https://github.com/lenstica/lenstica/pull/120))
- **site:** show the product, not the cooldown ([#118](https://github.com/lenstica/lenstica/pull/118))
- **menu:** list new findings until each is opened
- **assets:** start a container engine from its blind spot
- **site:** sharing card, sitemap, structured data and 404 page
- **release:** releases, auto-updates, downloads, changelog and roadmap

### Fixes

- **app:** bundle id com.lenstica.Lenstica ([#124](https://github.com/lenstica/lenstica/pull/124))
- **window:** rebuild assets/ui without the menu's old texts
- **site:** ask for the styles and script by their version
- **window:** a lighter selection in the light theme
- **windows:** build files into the app with LF line endings
- **scan:** leave out a repository's worktrees when git spells its path differently
- **menu:** build the menu on Linux and Windows
