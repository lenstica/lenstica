# The menu bar app and the window

- [The first launch](#the-first-launch)
- [The menu](#the-menu)
- [The window](#the-window)
- [Schedules and notifications](#schedules-and-notifications)
- [Start at login](#start-at-login)
- [Uninstalling](#uninstalling)

## The first launch

The window opens with one screen, and nothing is checked or set until you
choose **Start**:

- **Hold back new packages**: the package managers found here, ticked, but for
  uv and pip, whose cooldown has a catch
  ([why](cooldown.md#what-lenstica-configures)).
- **Folders with your code**: the usual names and any folder in your home folder
  with a repository in it. Desktop, Documents and the like are not looked into,
  so add those yourself.
- **More checks**: two that rely on a third party, off, each saying what it
  sends or downloads.

Everything here is in Settings afterwards. An update from an earlier version
doesn't ask, and keeps the settings you have.

## The menu

The logo's three lenses in the menu bar, fading from the solid front lens to
the faint back one. They are orange while a finding that needs attention is
new: found (and notified) but not opened yet. A finding is opened by picking it
in the window or by clicking it in the menu; opening the menu or the
window alone doesn't count. Once every new one has been opened, the icon goes
back to the bar's colour even if findings remain (the tooltip always gives the
count). A finding that goes away and comes back counts as new again. The lenses
are outlined while the first checks run.

When a newer Lenstica is out, the menu starts with it: **Update to {version}**
(installs it now, however new), **Downloading {version}…**, then **Restart to
Update to {version}**. Then **New**: the findings not opened yet, most severe first
(up to eight, then how many more); clicking one opens it in Lenstica. Then how many findings there are of each severity, from
Critical to Low, each with its coloured dot and its count in brackets
("Critical (27)"); clicking one opens the window.
When nothing needs attention it says so instead, with the cooldown. Then it
has one submenu per [category](lenses.md#categories) (AI agents,
Packages, Software, Secrets, Malware, Network, and Privacy once a lens
covers it), each with the icon the window's sidebar gives it and how many of
its findings need attention in brackets ("Packages (277)"). Inside, each of the category's lenses has a line with its own dot and summary
(a lens that is off says so, and whether it is third party), then come the
findings needing attention, each with its severity icon (filled red octagon
critical, orange triangle high, amber circle medium, blue `i` low, grey dot
info); clicking one opens it in Lenstica, where it can be fixed, its file opened
or a prompt copied. The category ends with a prompt for all
of them and Open in Lenstica. Below the categories: Open Lenstica (⌘O),
Settings (⌘,) and Quit (⌘Q). The menu always covers every project; the
window's project picker does not change it. While it's open it stays as it is:
what a check finds meanwhile shows the next time it opens.

## The window

The sidebar has the Overview, then **Assets** (a page per kind, with how many
there are), then one page per category, and at the bottom the project picker,
Settings, **GitHub** with the version (Lenstica is in alpha), and **Report an
issue**, which opens GitHub's issue forms (something is wrong, or an idea)
with the version filled in, or a private report for a security problem.
⌘[ and ⌘] go back and forward between the pages you have opened. On macOS
the window has no separate title bar: the window buttons sit at the top of
the sidebar, and dragging the top of the window moves it (double-click zooms
it). Windows and Linux keep their usual title bar. The sidebar's colour
frames the window, and the pages sit inside it in a rounded panel.

- **Overview**: how many findings need attention, by severity; a card per
  category with its state and topics; and the findings that need attention
  most. Check everything runs every lens that is on.
- **Assets**: what is on this machine, a page per kind: **Identities** (your
  git author, SSH keys, and the accounts signed in to the GitHub CLI, AWS,
  Google Cloud, Azure, Kubernetes, Docker registries, npm, PyPI, Cargo,
  `.netrc`, Claude Code and Codex: names only, never a key, tagged when a
  credential is kept in a plain file), **Repositories** (with remote, branch
  and worktrees), **Applications** (version, bundle id, where each came
  from: App Store, Homebrew, Apple, and what each is allowed to do: on macOS,
  the permissions System Settings spreads over Privacy & Security, such as
  Full Disk Access, Accessibility, Screen Recording, Input Monitoring,
  Automation, camera, microphone and folders, and its system extensions,
  each with a button to the pane that changes it; programs that hold one,
  such as Terminal or a Homebrew tool, are listed too; filter to the apps
  with elevated permissions. Reading them needs Full Disk Access; on macOS 27
  the permissions you give apps yourself (camera, microphone, folders,
  Automation…) are kept where no app can read them, which the blind spots button says. On Linux,
  each Flatpak's sandbox permissions with your overrides, and AppImages,
  which have no sandbox), **Containers** (running and stopped, in
  Docker Desktop, OrbStack, Colima, Rancher Desktop or Podman), **Virtual
  machines** (Lima, Colima, Podman, Multipass, Tart, Parallels, VirtualBox,
  VMware Fusion, UTM, Vagrant) and **Extensions** (VS Code, Cursor, Windsurf,
  VSCodium, Zed; Chrome, Brave, Edge, Arc, Vivaldi, Firefox; tagged when one
  can read every site). Each page lists them in a box per source, each row
  led by its source's icon (a warning on its corner when a finding about it
  needs attention); filters by text, and by source (and, for apps,
  permissions) from the Filter button; and shows an asset's details, its
  file or folder (in your editor, file manager or a terminal), and the findings with a location in it; a
  repository also shows its project's findings in one click. Lenstica looks again each time a page
  opens, and on the reload icon; nothing is started, changed or sent unless you ask. The look
  is the page's one built-in lens, behind the same lenses button as a
  category's, saying when it last looked. What a look could not include is
  behind the **blind spots** button beside it ("1 blind spot"): a container engine that is installed
  but not running, with a button to start it (Docker Desktop, OrbStack, Colima,
  Rancher Desktop and Podman's machine, each with its own tool; the page looks
  again once it answers), folders macOS keeps from apps
  without Full Disk Access (browser profiles, with a button to that setting),
  and sources that could not be read.
- **A category** (AI agents, Packages, …): what it covers, its state and how
  many findings there are at each severity; its **lenses** behind one button,
  with a reload icon beside it that runs them all; each lens is a card with its
  summary and last run, a reload icon and an on/off switch (third-party lenses say what they send or install, and are off
  until you turn them on); and its **findings**, in a box per topic (Prompt
  injection, Cooldown, Exposed…), the most severe topic first, one line each:
  its severity as a coloured dot, a short name and a few words such as its
  age. Filter by text, and by topic and severity from the Filter
  button. The details give its short name with its actions as icons beside it
  (fix, copy a prompt for an AI agent, and an Ignore menu: a package or one
  version of it, an advisory, a listening program or one of its ports), its
  severity, topic and lens in one line, the recommended fix, what was found
  (a vulnerability's advisories most severe first, each with its severity in
  colour and its GHSA and CVE ids linking to their pages), and every
  location (in your editor, file manager or a terminal) and reference. A prompt is shown before it is
  copied.
- Asset and category pages fit the window: only their lists scroll. Search
  and Filter head the list; the details beside it are as tall as they need.
- **Network** also lists every program **listening now** for TCP
  connections: first what other devices on your network can reach (riskiest
  first, with the severity of the `listening-ports` finding that covers it;
  click one for its finding), then, folded away, what only this machine can.
  It looks again every 10 seconds while open.
- **The project picker**: which project the window shows. **All projects**,
  **This Mac** (findings in no repository: package-manager settings,
  installed software, credentials in your home folder, global agent
  configuration), or one repository, which includes its worktrees. A finding
  belongs to every project one of its locations is in, and shows only those
  locations there. It changes only what is shown: every lens still checks
  everything.
- **Settings**: everything you would otherwise edit by hand, saved straight
  into the file with its comments kept, in sections listed beside it:
  - **General**: the cooldown, the lowest severity that needs attention, the
    appearance, the language (see [Translating](translating.md)), the apps
    that open a file (text editor), show it (file manager) and open a
    terminal in its folder, each the system's own or one installed (any other
    can be named in `[apps]`), and start at login.
  - **Notifications**: on or off, from which severity, whether automatic
    fixes are announced, and per lens.
  - **Package managers**: a switch per package manager (one switched off is
    left exactly as it is), blocking install scripts, and Homebrew's
    auto-update; and every setting of these Lenstica **changed**, with what it
    was before, to put back one by one or all at once.
  - **Projects**: which folders to include and exclude, and every
    **repository and worktree** found there, each with a switch (off adds it
    to `scan.exclude`).
  - **Checks**: what the installed-packages audit and the software lens look
    at, and what they never flag.
  - **AI agents**: install the skill, copy the MCP setup, and the
    **templates** prompts for agents are written with, with a live preview
    (see [AI agents](ai-agents.md#prompt-templates)).

`lenstica window <page>` opens it on `overview`, a category id (`packages`),
`settings`, or one section of it (`settings/projects`).

The window is a Svelte app (`ui/`, built into `assets/ui/`) rendered by the
system web view (WebKit, WebView2, WebKitGTK), so it looks the same on every
platform. Its design follows the logo: graphite and white glass in dark mode,
graphite on light grey in light mode, with the same status colours as the menu.
It is light or dark as the system is, unless Settings → App → Appearance
(`window.appearance`) picks one.

## Schedules and notifications

Lenses run on their own schedules, each on its own thread. One that watches
files (the package-manager configs, `.npmrc`) re-runs within seconds of an
edit, so a hand-weakened setting is reported and restored almost at once.
Every check also runs when the settings file changes. New findings at or
above `monitor.alert_severity` (default `medium`) are notified once each.
Clicking a notification from the menu bar app opens what it reports in the
window: the finding, when there is one, or the category of several. On macOS
only for now, and only while the app that sent it is running.

On macOS, notifications show Lenstica's name and icon when `Lenstica.app` is
installed (in `/Applications` or `~/Applications`), from the menu bar app and
the CLI alike, and are managed under System Settings → Notifications →
Lenstica. A bare binary without the app falls back to `osascript`, which shows
no icon. `lenstica test-notification` (or Settings → Notifications → Send a
test) shows one and says which way it went. Lenstica uses Apple's older
notification API, which macOS still supports and which works for builds that
aren't signed with a Developer ID too.

## Updates

The app updates itself from Lenstica's releases on GitHub, holding itself to
your cooldown: a new release is downloaded only once it has been out for
`min_days` (7 days unless changed), and installed as Lenstica quits, or at
once with **Restart to Update** in the menu or in Settings → General →
Updates. That section shows the version and what is happening (up to date, a
newer release and the day it installs itself, downloading, ready), with
**Check for Updates**, and **Install Now** for a release still inside the
cooldown; the menu bar menu offers the same at its top. The first start of a
new version opens the window on that section, saying what it was updated from.
Turning off **Update automatically** (`[updates] automatic = false`) stops
the regular checks. Only an app installed from a release updates itself; a
copy built from source or installed with `cargo install` does not.
[docs/releasing.md](releasing.md#updates) has the details.

## Start at login

Turn on **Start at login** in the window, or run `lenstica autostart install`.
It registers:

| Platform | Login item |
|----------|------------|
| macOS | a login item for Lenstica.app, listed under System Settings → General → Login Items → Open at Login with its name and icon; turning it off there turns off Start at login. `lenstica autostart install` run from elsewhere (`~/.cargo/bin`) hands it to Lenstica.app in `/Applications` or `~/Applications`. Without the app, and with `--headless`, a launchd agent, `~/Library/LaunchAgents/com.lenstica.agent.plist`, logging to `~/Library/Logs/lenstica.log` |
| Linux | an XDG autostart entry, or a systemd user unit with `--headless` |
| Windows | the `HKCU\…\Run` key |

A launch agent from an earlier version moves to a login item the first time
the app starts. Unlike the agent, a login item is not restarted if the app
crashes.

Launched with no arguments outside a terminal (Finder, Explorer, a login item)
the binary starts the menu bar app; in a terminal it prints `lenstica status`.
Opening the app again, or `lenstica window`, opens the window in the running
instance.

## Uninstalling

1. Put your tools' settings back, if you don't want to keep them: Settings →
   Package managers → **Undo all**, or `lenstica undo`. Check that nothing is
   left under Changed by Lenstica, as step 4 deletes what it remembers. The
   cooldowns work without Lenstica, so keeping them is fine too.
2. Turn off **Start at login** in Settings → General (or run
   `lenstica autostart uninstall`), then quit Lenstica from its menu.
3. Remove the app: on a Mac, move it from Applications to the Trash; on
   Windows, Settings → Apps → Installed apps; on Linux, delete the AppImage or
   run `sudo apt remove lenstica`.
4. Delete what it kept:

| What | macOS | Linux | Windows |
|------|-------|-------|---------|
| Settings | `~/.config/lenstica` | `~/.config/lenstica` | `%USERPROFILE%\.config\lenstica` |
| Results, caches and what to undo | `~/.local/state/lenstica` | `~/.local/state/lenstica` | `%USERPROFILE%\.local\state\lenstica` |
| The window's and updates' caches | `~/Library/Caches/com.lenstica.Lenstica`, `~/Library/WebKit/com.lenstica.Lenstica` | `~/.cache/com.lenstica.Lenstica`, `~/.local/share/com.lenstica.Lenstica` | `%LOCALAPPDATA%\com.lenstica.Lenstica` |
| The agent skill, if you installed it | `~/.claude/skills/lenstica` | the same | `%USERPROFILE%\.claude\skills\lenstica` |

With `XDG_CONFIG_HOME`, `XDG_STATE_HOME` or `LENSTICA_CONFIG` set, the first two
are there instead; a skill installed with `--dir` is where you put it. A
`.lenstica-backup` may remain beside a file Lenstica edited
([where](configuration.md#undoing)).

If you added the MCP server to an agent, remove it there too
(`claude mcp remove --scope user lenstica`).
