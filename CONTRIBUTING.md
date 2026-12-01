# Contributing

Issues and pull requests are welcome. Please open an issue before a large change, and report vulnerabilities through [private vulnerability reporting](https://github.com/lenstica/lenstica/security/advisories/new), not in public issues.

What you contribute is under [Apache 2.0](LICENSE), the project's licence, as its section 5 sets out; there is no CLA to sign.

## Issues

New issues start with `status/needs-triage`. Triage gives each one:

- a **type**: Bug, Feature, or Task (docs, releases and repository work)
- one **status**: `status/idea` (worth recording, not yet agreed), `status/later` or `status/next` (agreed, as in [ROADMAP.md](ROADMAP.md)), `status/now` (being built), or `status/needs-decision`
- a **category** for what it finds, matching the app's categories (`category/packages`, `category/secrets`…), and an **area** for where the work lands (`area/window`, `area/cli`, `area/core`…)
- `os/macos`, `os/windows` or `os/linux` only when it's specific to one system

An issue that waits on another is marked as blocked by it. Closing one says why: completed, not planned, or a duplicate.

## Building

```sh
cargo build                                   # the CLI and the menu bar app
cargo build --no-default-features --features secrets   # the CLI alone (no GTK needed on Linux)
cargo build && HOME=$(mktemp -d) target/debug/lenstica apply   # try a change without touching your real configs
```

The Rust version is pinned in `rust-toolchain.toml`; rustup fetches it on the first build.

To try a change in the menu bar app while keeping the released one, build **Lenstica Dev**, which runs beside it:

```sh
bun run dev-app    # builds the window and the app, installs ~/Applications/Lenstica Dev.app and opens it
```

It has its own name and bundle id (so its own notifications, permissions and login item), its own settings (`~/.config/lenstica-dev/`), state and monitor lock, blue lenses in the menu bar (always; its tooltip says when something needs attention), and it never updates itself (`src/flavor.rs`, `tauri.dev.conf.json`). Both check the same machine, so each notifies; turn the dev copy's notifications off in its Settings if that's too much.

On Linux, the app needs `libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`, the packages CI installs.

The window is a Svelte app in `ui/`. Its build in `assets/ui/` is committed, so building Lenstica needs no Node; after changing `ui/`, rebuild it and commit both (the checks fail if they differ):

```sh
cd ui && bun install && bun run check && bun run test && bun run build
```

`bun run check` type-checks with TypeScript 7, the Go compiler (`svelte-check --tsgo`, with TypeScript 7 installed as `@typescript/native`); TypeScript 6 stays installed as `typescript` because svelte-check's Svelte support still uses its API. Vite only strips the types, so the build needs neither.

Build pages from the components in `ui/src/lib/components/`, and put any text the app shows in `i18n/en.json` rather than in the code: `t("key")` in the window, `t!("key")` in Rust ([docs/translating.md](docs/translating.md)).

## Tests

Every change comes with tests, of the kinds that fit it:

| Kind | Where | For |
|------|-------|-----|
| Unit tests | `#[cfg(test)] mod tests` beside the code | One function's behaviour, with examples that read as a specification |
| Property tests | `proptest!` in the same modules; `fc.assert` in `scripts/*.test.ts` | Rules that hold for every input: a parser never panics, a round trip gives back what went in, an order is total, applying a setting twice is applying it once |
| Integration tests | `tests/` | The real `lenstica` binary, run in a throwaway home: `apply`, `check`'s exit codes, the MCP server, that no secret value is ever printed |
| Static checks | tests that read the source | Every translation key used exists; the settings template parses to the defaults |
| Tooling tests | `scripts/*.test.ts` | Release notes, versions, download names, the update manifest, the website's Markdown, downloads and links |
| Window tests | `ui/src/**/*.test.ts` | What the window reads from a finding: its package, advisories and listening program |

```sh
cargo test --workspace                        # unit, property and integration tests
cargo test --workspace --no-default-features --features secrets   # the same without the app
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
bun install && bun test scripts               # the release and website tooling
(cd ui && bun run test)                       # the window's own logic
bun scripts/site.ts                           # the website, into dist-site/, every link checked
```

Property tests run 256 cases each (`PROPTEST_CASES`) and fast-check's 100 (`FC_NUM_RUNS`) on every pull request; `deep-tests.yml` runs them weekly with tens of thousands. When one fails, it prints the smallest failing input: add that input as a regular test with the fix.

Tests must never touch your real configuration or need the network: integration tests set `HOME`, the XDG folders and `LENSTICA_CONFIG` to a temporary folder. Never print, log or store a secret value, even in a test: plant obviously fake tokens, and assert they are absent without putting them in the assertion's message.

## Commits and pull requests

Each pull request becomes one commit on main, titled by the [Conventional Commits](https://www.conventionalcommits.org) convention, and that title becomes a line in the release notes:

```
type(scope): what changed, in plain words
```

- **type**: `feat` (something new people can use), `fix` (something that was wrong), `perf` (faster), or `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `style`, `revert`, which don't call for a release.
- **scope** (optional): the part it's in: `menu`, `window`, `updates`, `secrets`, `vulnerabilities`, `cli`, `mcp`…
- A **breaking change** has `!` after the type (`feat(config)!: …`) and a `BREAKING CHANGE:` paragraph in the description saying what to do.
- At most 100 characters, no full stop. `bun scripts/release.ts check-title "<title>"` checks one, as the `conventions` check does.

Highlights for the next release can be written by hand under `## Unreleased` in `CHANGELOG.md`; the release puts the generated notes below them. [docs/releasing.md](docs/releasing.md) has the whole release process.

## Checks

Every pull request and push to main runs `checks.yml`:

- **conventions**: the title follows the convention.
- **rust** on macOS, Windows and Linux: formatting, Clippy with warnings as errors, and every test.
- **headless**: Clippy and the tests for the CLI built without the app.
- **window**: the window's types, and that `assets/ui` is the build of `ui/`.
- **tools**: the tooling's tests, the website built with its links checked, and the next release as it stands.

## Rules

- **Dependencies** are pinned to a release at least 7 days old, the cooldown Lenstica sets for its users: `cargo add`, then `cargo update -p <crate> --precise <version>` if the newest is younger; `bunfig.toml` holds Bun to it. Prefer crates already in `Cargo.lock`. Actions are pinned to a commit.
- **Secrets**: findings name the file and the kind of credential, never its value, in every lens, log, test and prompt.
- **Docs**: keep the README, `docs/`, `ROADMAP.md` and `SPEC.md` current with every change people will see.
