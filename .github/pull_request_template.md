<!--
The title becomes the commit on main and a line in the release notes: type(scope): what changed,
e.g. fix(menu): keep the counts right-aligned. See CONTRIBUTING.md.
-->

## What and why

<!-- What changes for people using Lenstica, and why. "Closes #123" if it does. -->

## How it was checked

<!-- What you ran, and what you tried where: macOS, Windows, Linux; the menu, the window, the CLI. Say what wasn't tried. -->

## Checklist

- [ ] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` pass
- [ ] Tests for the change: a unit test, a property where an invariant holds, an integration test (`tests/`) for CLI behaviour
- [ ] After changing `ui/`: `cd ui && bun run check && bun run test && bun run build`, and the build in `assets/ui` committed
- [ ] Text the app shows is in `i18n/en.json`
- [ ] No secret value printed, logged or stored, even in tests
- [ ] New dependencies pinned to a release at least 7 days old
- [ ] README, `docs/`, `ROADMAP.md` and `SPEC.md` updated where people will see the change
- [ ] A breaking change has `!` in the title and a `BREAKING CHANGE:` paragraph saying what to do
