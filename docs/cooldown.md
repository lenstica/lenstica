# The cooldown: a minimum release age for every package manager

A release cooldown is the cheapest defence against the npm/PyPI supply-chain
attacks of the last two years. Malicious versions are usually caught and
pulled within hours to a few days, so a tool that never installs anything
younger than a week rarely sees one. Every major package manager now supports
it, each with a different setting name, unit and config file. Lenstica writes
the right value into each one and keeps it there.

- [What Lenstica configures](#what-lenstica-configures)
- [Setting the minimum age by hand](#setting-the-minimum-age-by-hand)
- [What the settings cannot do](#what-the-settings-cannot-do)
- [Further reading](#further-reading)

## What Lenstica configures

The app asks which to set when it first opens, and writes nothing before you
answer. From then on the `package-managers` lens keeps the ones you chose in
place (`monitor.auto_apply`). From a terminal, nothing is written until you run
`lenstica apply` or `lenstica set`, or fix a finding.

| id | Setting it writes | Unit (7 days =) | Needs | User-level file |
|----|-------------------|-----------------|-------|-----------------|
| `npm` | `min-release-age` | days (`7`) | npm 11.10 | `~/.npmrc` (or `NPM_CONFIG_USERCONFIG`) |
| `pnpm` | `minimumReleaseAge` | minutes (`10080`) | pnpm 10.16 | pnpm's global `config.yaml` (`rc` before pnpm 11) |
| `yarn` | `npmMinimalAgeGate` | minutes (`10080`) | Yarn 4.10 | `~/.yarnrc.yml` |
| `bun` | `[install] minimumReleaseAge` | seconds (`604800`) | Bun 1.3 | `~/.bunfig.toml` (or `$XDG_CONFIG_HOME/.bunfig.toml`) |
| `uv` | `exclude-newer` | duration (`"7 days"`) | uv 0.9.17 | `~/.config/uv/uv.toml` (`%APPDATA%\uv\uv.toml`) |
| `pip` | `[install] uploaded-prior-to` | ISO 8601 (`P7D`) | pip 26.1 | pip's user config (`~/.config/pip/pip.conf`; on macOS `~/Library/Application Support/pip/pip.conf` when that folder exists; `%APPDATA%\pip\pip.ini`) |
| `poetry` | `solver.min-release-age` | days (`7`) | Poetry 2.4 | Poetry config |
| `cargo` | `[registry] global-min-publish-age` (and `[registries.crates-io] min-publish-age` if set) | duration (`"7 days"`) | Cargo 1.100 | `$CARGO_HOME/config.toml` (`~/.cargo/config.toml`) |

uv and pip are left alone until you choose them, in Settings → Package managers
or by taking them off `managers.disabled`, as their settings have a catch:

- **uv** writes the user's `exclude-newer` into each project's `uv.lock`. There,
  `uv lock --check` and `uv sync --locked` fail for everyone who doesn't have
  the same setting, CI included, and a lockfile of theirs fails for you
  ([uv#18775](https://github.com/astral-sh/uv/issues/18775)). Where a team
  agrees on it, set it in the project's `pyproject.toml` instead.
- **pip** 26.0 and 26.0.1 refuse to install while the setting is a duration, and
  every Python on the machine reads the same file. Python 3.13.13 and 3.14.4
  come with pip 26.0.1, so new virtual environments can have it.

Homebrew, RubyGems, Go, Composer, Deno, conda, pixi, NuGet, Maven, Gradle
and CocoaPods are detected and listed as not covered: none has a user-level
minimum-age setting (Deno has one per project, in `deno.json`).

`lenstica undo` puts back what each one had before, or removes the setting
where there was none, and leaves that package manager alone from then on
([Undoing](configuration.md#undoing)).

## Setting the minimum age by hand

You do not need Lenstica to get the protection: every package manager below
has the setting built in. Here is each one for **7 days**, Lenstica's default
and the figure most guidance settles on: of ten prominent open-source
supply-chain attacks in 2024-2025, eight were open for less than a week before
being caught, so a 7-day wait would have kept them out (14 days: all but one).
Shorter (3 days) still stops the many caught within hours; longer delays
urgent fixes more. pnpm 11 ships a 1-day default, so set it explicitly.

Set it once, user wide, and it applies to every project on the machine, unless
a project's own file overrides it (the second line of each entry), which
Lenstica's `project-settings` lens watches for.

**npm** 11.10+, value in days:

```sh
npm config set min-release-age=7 --location=user      # writes ~/.npmrc
```

Per project: `min-release-age=7` in the repository's `.npmrc`. One-off
exception: `npm install some-pkg --min-release-age=0`. Check:
`npm config get min-release-age`.

**pnpm** 10.16+, value in minutes:

```sh
pnpm config set --global minimumReleaseAge 10080      # pnpm 11+: global config.yaml
```

pnpm 10.x keeps global settings in INI form instead: `minimum-release-age=10080`.
Per project: `minimumReleaseAge: 10080` in `pnpm-workspace.yaml`; exceptions
in `minimumReleaseAgeExclude: [some-pkg]`. Check: `pnpm config get minimumReleaseAge`.

**Yarn** 4.10+, value in minutes (4.11+ also takes `7d`), in `~/.yarnrc.yml`:

```yaml
npmMinimalAgeGate: 10080
```

Per project: the same line in the repository's `.yarnrc.yml`; exceptions in
`npmPreapprovedPackages`. Yarn Classic (1.x) has no such setting.

**Bun** 1.3+, value in seconds, in `~/.bunfig.toml` (or `$XDG_CONFIG_HOME/.bunfig.toml`):

```toml
[install]
minimumReleaseAge = 604800
```

Per project: the same table in the repository's `bunfig.toml`.

**uv** 0.9.17+, in `~/.config/uv/uv.toml` (`%APPDATA%\uv\uv.toml` on Windows):

```toml
exclude-newer = "7 days"
```

Per project: `exclude-newer = "7 days"` under `[tool.uv]` in `pyproject.toml`,
or in the project's `uv.toml`; per-package overrides with `exclude-newer-package`.

**pip** 26.1+, an ISO 8601 duration:

```sh
pip config --user set install.uploaded-prior-to P7D   # writes the user pip.conf / pip.ini
```

One-off: `pip install --uploaded-prior-to P7D …`, or the
`PIP_UPLOADED_PRIOR_TO` environment variable. Check:
`pip config get install.uploaded-prior-to`.

**Poetry** 2.4+, value in days:

```sh
poetry config solver.min-release-age 7
```

Per project: `poetry config --local solver.min-release-age 7` (writes `poetry.toml`);
exceptions in `solver.min-release-age-exclude`.

**Cargo** 1.100+, in `~/.cargo/config.toml` (`$CARGO_HOME/config.toml`):

```toml
[registry]
global-min-publish-age = "7 days"
```

For one registry only: `min-publish-age = "7 days"` under `[registries.crates-io]`,
which overrides the global value for crates.io. Per project: the same in the
repository's `.cargo/config.toml`.

**Deno** 2.5+ has it per project only, in `deno.json`:

```json
{ "minimumDependencyAge": "P7D" }
```

One-off: `deno install --minimum-dependency-age=P7D`.

**Homebrew** has no minimum-age setting. The closest control: stop it fetching
the newest formulae before every `brew install` / `brew upgrade`, so new
versions arrive only when you run `brew update`:

```sh
mkdir -p ~/.homebrew && echo 'HOMEBREW_NO_AUTO_UPDATE=1' >> ~/.homebrew/brew.env
```

That file is read by `brew` however it is started; an `export` in `~/.zshrc`
only covers terminals. Lenstica does this with `homebrew.no_auto_update = true`.

**Update bots.** Renovate: `"minimumReleaseAge": "7 days"` in `renovate.json`.
Dependabot: under each update in `.github/dependabot.yml`,
`cooldown: { default-days: 7 }`.

## What the settings cannot do

What the settings cannot do, and Lenstica adds: notice when one is missing,
weaker or reset (by a tool, a dotfile sync or a new machine), when a project
overrides it, or when a package that is already locked is too new, vulnerable
or malicious. They also do nothing for lockfile installs (`npm ci`,
`--frozen-lockfile`), which take what is pinned.

## Further reading

- [We should all be using dependency cooldowns](https://blog.yossarian.net/2025/11/21/We-should-all-be-using-dependency-cooldowns), William Woodruff
- [Dependency Cooldowns](https://cooldowns.dev/)
- [Minimum Release Age: npm, pnpm, Yarn, Bun and Deno Settings](https://www.devanshuverma.in/blog/minimum-release-age-package-managers-complete-guide), Devanshu Verma
- [Protecting Against Compromised Packages with Minimum Release Age](https://charpeni.com/blog/protecting-against-compromised-packages-with-minimum-release-age), Nicolas Charpentier
- [Package manager release cooldown](https://craigory.dev/blog/2026-05-29/package-manager-release-cooldown/), on craigory.dev
- [PSA: How to set minimum release age for your package manager (they all do it differently)](https://www.reddit.com/r/reactjs/comments/1taqlma/psa_how_to_set_minimum_release_age_for_your/), on r/reactjs and [Lemmy](https://lemmy.zip/post/64164854)
- Gists by [mcollina](https://gist.github.com/mcollina/b294a6c39ee700d24073c0e5a4e93104) and [altryne](https://gist.github.com/altryne/233ea8c8446c1ed0aead7561aeeca213)
