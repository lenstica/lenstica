# Configuration

Lenstica has one settings file, created with comments on first run:
`~/.config/lenstica/lenstica.toml` (`$XDG_CONFIG_HOME/lenstica/lenstica.toml`
when set; override with `--config FILE` or `LENSTICA_CONFIG`). Everything in
it can also be changed from the window's **Settings** page, which keeps the
file's comments.

Settings added in newer versions are written into an existing file, with
their comments, the first time it is loaded; values already there are never
changed.

- [The settings file](#the-settings-file)
- [Where things live](#where-things-live)
- [Things to know](#things-to-know)

## The settings file

```toml
min_days = 7

[monitor]
started = true             # false until the app's first screen is answered; it checks nothing before
interval_minutes = 15
auto_apply = false         # keep the cooldown set, in managers installed later too; the first screen turns it on
notify = true              # desktop notifications at all
alert_severity = "medium"  # lowest severity for the icon, counts and `lenstica check`
notify_severity = ""       # lowest severity notified; empty: alert_severity
notify_fixes = true        # also announce settings Lenstica restored by itself

[managers]
disabled = ["uv", "pip"]   # left alone; take one off to set its cooldown
extra_path = []            # more places to look for binaries, beyond PATH

[scan]
roots = ["~/Developer"]    # include: folders to search, or single repositories
exclude = []               # paths ("~/Developer/old") or folder names ("fixtures") to leave out
worktrees = true           # also every git worktree of the repositories found there
max_depth = 6

[audit]                    # the dependency lenses
enabled = true
interval_minutes = 30
global = true              # npm -g, pnpm -g, uv tools, pip --user
ignore = []                # "name" or "name@version" you have checked and accept
npm_registry = "https://registry.npmjs.org"
pypi_url = "https://pypi.org"

[install_scripts]
block = false

[homebrew]
no_auto_update = false     # true: keep HOMEBREW_NO_AUTO_UPDATE=1 in ~/.homebrew/brew.env

[software]                 # the software-age lens
package_managers = true
homebrew = true
casks = true
rust_toolchains = true
node = true
ignore = []                # "name" or "name@version"

[window]
appearance = "system"      # "light" or "dark" overrides the system setting
language = "system"        # or a language code the window speaks: "en"

[updates]
automatic = true           # install new releases once they are min_days old; false: look only when asked

[prompts]                  # templates for prompts handed to AI agents; empty: Lenstica's own
finding = ""               # see docs/ai-agents.md#prompt-templates
findings = ""
item = ""

[lenses.safe-chain]
enabled = true             # opt in: recommend Aikido Safe Chain

[lenses.agent-instructions]
ignore = []                # files or folders you have reviewed, e.g. ["~/.agents/skills/mine"]

[lenses.deprecated]
notify = false             # list a lens's findings without notifying them

[lenses.listening-ports]
ignore = []                # ports ("5432"), programs ("Orca") or both ("node:3000") you accept

[lenses.vulnerabilities]
enabled = true             # opt in: sends package names and versions to OSV.dev
refresh_hours = 6
ignore_advisories = []     # e.g. ["GHSA-xxxx-xxxx-xxxx"]
```

Every lens also accepts `enabled` and `interval_minutes` under
`[lenses.<id>]`. Lenses that rely on a third party (`vulnerabilities`,
`aikido-malware`, `safe-chain`) are off unless `enabled = true`; see
[Lenses](lenses.md#third-party-lenses-are-opt-in). External lenses are
declared with `[[external]]`, with `categories = [...]` saying where they
appear; see [Writing lenses](writing-lenses.md).

## Where things live

| What | Where |
|------|-------|
| Settings | `~/.config/lenstica/lenstica.toml` (`$XDG_CONFIG_HOME`, `LENSTICA_CONFIG`) |
| Results and caches | `~/.local/state/lenstica/` (`$XDG_STATE_HOME`) |
| Backups of files Lenstica edits, but for npm's, pnpm's, pip's and Poetry's | `<name>.lenstica-backup`, next to the file, made once |
| What it changed in your tools, to undo | `~/.local/state/lenstica/changes.json` |
| Agent skill | `~/.claude/skills/lenstica/SKILL.md` (only when you install it) |
| Login item | see [Start at login](app.md#start-at-login) |

## Undoing

Lenstica keeps what each setting of your tools was before it changed it: the
package managers' cooldowns, npm's and Yarn's install scripts, and Homebrew's
auto-update.

```sh
lenstica undo --dry-run     # what would go back to what
lenstica undo               # put everything back
lenstica undo uv pip        # only these
```

The window has the same under Settings → Package managers → Changed by
Lenstica. What is put back is left alone from then on: a package manager is
added to `managers.disabled`, and undoing everything also turns
`monitor.auto_apply` off. A setting you changed after Lenstica did stays as you
left it.

What to know:

- Lenstica sets and undoes a value by changing that one line in the tool's own
  file, so undoing works after the tool is uninstalled. The other settings and
  comments stay; a comment beside the value is lost, and blank lines around it
  may be.
- It leaves a file alone, and says so, when it can't be sure to read it as the
  tool does (the setting twice or over several lines, or YAML beyond plain
  `name: value` lines), or when an environment variable such as
  `NPM_CONFIG_MIN_RELEASE_AGE` takes its place. Undoing also stops when the file
  has moved since, for example to another linked folder.
- Only the value and the file it is in are kept, not a copy of the file, as
  `.npmrc` can hold tokens.
- npm's and Yarn's install scripts share one switch (`install_scripts.block`):
  undoing either turns it off for both.
- Versions before 0.1.0-alpha.5 kept no note. A cooldown they set is known for
  sure when the file's backup differs in nothing else. Otherwise, and always in
  npm, pnpm, pip and Poetry, one that is exactly Lenstica's is listed as most
  likely its own, and is undone only when you ask for it by name:
  `lenstica undo npm`. What those versions set for install scripts and Homebrew
  isn't listed.
- By name means in every file Lenstica changed for that setting; the window's
  button undoes the one file its row shows.
- Files other than npm's, pnpm's, pip's and Poetry's also have a `.lenstica-backup`, which goes
  once the file is the original again. Invisible characters removed from an
  agent's instructions come back from that backup by hand.

## Things to know

- **To search only some repositories**, list them in `scan.roots` (include),
  or keep a broad root and leave folders out with `scan.exclude`. Excluding a
  repository excludes its worktrees too, wherever they live. Exclusions apply
  to every search: project settings, lockfiles and secrets. External tools are
  not run on an excluded root, but search everything inside the roots they get.
- **Project settings win.** A repository's own `pnpm-workspace.yaml` or
  `.npmrc` can lower the cooldown for that repository; `project-settings`
  reports those, it does not edit other people's repos.
- **Lockfiles are not re-checked by the package managers.** The cooldown
  applies when a version is resolved; `npm ci` and frozen-lockfile installs
  take what is pinned. That gap is what `package-age` covers.
- **An urgent fix younger than N days is blocked too.** Use the manager's own
  escape hatch for a one-off (`npm install --min-release-age=0 …`, pnpm
  `minimumReleaseAgeExclude`, uv `--exclude-newer-package`), or add the
  package to `audit.ignore` once checked.
- **"Locked while too new" is an upper bound.** Lockfiles do not record when a
  version was added; the file's last change (commit time when it matches git,
  else its mtime) is used, so a reported version really was too young, and
  one added well before the last change can be missed.
- **Yarn Classic** (1.x) has no age gate; Lenstica still writes
  `~/.yarnrc.yml`, which projects on Yarn 4.10+ read.
- Files Lenstica edits are backed up once as `<name>.lenstica-backup`, but for
  npm's, pnpm's, pip's and Poetry's, where it keeps only the value it changed.
- `LENSTICA_DEBUG=1 lenstica tray` logs each action the window sends.
