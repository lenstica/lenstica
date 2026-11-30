# Releasing

Lenstica is released from GitHub. A bot keeps the next release's pull request ready, and merging it tags the version, builds the apps, publishes them and updates lenstica.com. Nobody bumps a version or writes release notes by hand: both come from the titles of the pull requests merged ([CONTRIBUTING.md](../CONTRIBUTING.md#commits-and-pull-requests)).

## Versions

Versions are [semantic](https://semver.org) (`0.2.0`), tagged `v0.2.0`. While Lenstica is 0.x, a new feature or a breaking change makes a minor release (0.2.0 → 0.3.0), and fixes and speed-ups a patch (0.2.0 → 0.2.1); from 1.0 on, a breaking change makes a major one. Only `feat`, `fix` and `perf` changes (and breaking ones) call for a release: documentation, refactoring, tests, CI and dependency updates alone don't.

**Alphas.** Lenstica is in alpha: releases are `0.1.0-alpha.1`, `0.1.0-alpha.2`…, and after an alpha any of those changes makes the next one. Semver orders them before `0.1.0`, as the app does when it looks for updates. To end the alphas, set the version in `Cargo.toml` and `Cargo.lock` by hand (`0.1.0`) in a pull request: a version there newer than the last release is the next release. An alpha's `.msi` has its number in the fourth place (`0.1.0.3`), as an `.msi`'s version is numbers only, and there's no `.rpm` of an alpha, as an RPM's version can't hold `-`; the `.deb` and the AppImage are there.

The version is in `Cargo.toml` and `Cargo.lock`; `tauri.conf.json` has none, so the app takes Cargo's. `scripts/release.ts` changes both together. The `lenstica-lens` crate is versioned on its own ([F-12](../SPEC.md#f-12-stable-lens-api)).

## How a release happens

1. **Changes are merged into main**, each as one commit titled by the convention. Every push runs the checks (`checks.yml`) and deploys the website (`website.yml`).
2. **The release pull request follows.** After each push, `release-pr.yml` works out the next version from the titles since the last release (`bun scripts/release.ts prepare`). It opens, or updates, a pull request titled `chore(release): v0.3.0` from the branch `release/next`, with the version bumped and the release's notes added to the top of `CHANGELOG.md`: what's written by hand under `## Unreleased`, then breaking changes, features, fixes and performance, each linking its pull request. A change reverted before the release is left out, and so is its revert, when the revert names it ("a revert of #386", GitHub's "Reverts #386" or git's "This reverts commit …"). GitHub holds the checks of a pull request a workflow opens until someone approves them, so the workflow approves its own; if it can't, its run shows a warning, and a maintainer approves them from the pull request's Checks tab. When nothing merged calls for a release, it closes the pull request.
3. **A maintainer merges it** when it's time for a release. It keeps up with what's merged until then; edits made to its `CHANGELOG.md` last only until the next push redoes it, so write highlights under `## Unreleased` on main instead.
4. **`release.yml` releases it.** On the merged `chore(release): v…` commit it:
   - tags `v0.3.0` and drafts a GitHub release named "Lenstica 0.3.0", with the notes from `CHANGELOG.md` under a few lines on opening the apps (whether the Mac app is signed and notarized, the Windows app being unsigned) and on updates;
   - builds the apps from the tag, each on its own system: a universal Mac app (`.dmg`, Apple silicon and Intel), Windows (`-setup.exe` and `.msi`) and Linux (`.AppImage`, `.deb`, `.rpm`, built on Ubuntu 22.04 so they run there and later), with the signed packages the apps update themselves from ([Updates](#updates)), each named by the system it's for: `lenstica_0.3.0_macos_universal.dmg`, `lenstica_0.3.0_windows_x64-setup.exe`, `lenstica_0.3.0_linux_amd64.deb` (`bun scripts/release.ts name-downloads`);
   - builds the CLI alone for Linux servers and CI, x86-64 and ARM: `lenstica-cli_0.3.0_linux_x86_64.tar.gz`, with its SHA-256;
   - adds `latest.json`, the update manifest the apps read (`bun scripts/release.ts manifest`), and publishes the release once every build has;
   - deploys the website again, so its Download section offers the new release.

If a build fails, the release stays a draft with whatever was attached: fix the cause in a pull request, then re-run the failed job from the workflow run (it builds the tagged commit), or, if the fix has to be in the release, delete the draft and the tag and merge the next release pull request.

`bun scripts/release.ts next` shows, locally, what the next release would be and its notes.

## Updates

The app updates itself from these releases (`src/gui/updates.rs`; Settings → General → Updates).

- **Which version, and when.** A little after starting and then every six hours, the app lists Lenstica's releases through GitHub's API and picks the newest one newer than itself that has been out for the cooldown, `min_days` (7 days unless changed). Lenstica holds itself to the rule it sets for packages: a release with a problem can be found, and a fix released, before most people get it. Drafts and pre-releases are skipped. A newer version still inside the cooldown shows in Settings, with Install Now.
- **Downloading.** Each release has `latest.json`, naming a package for each kind of install (`darwin-aarch64-app`, `windows-x86_64-nsis`, `linux-x86_64-appimage`…) with its signature. The app downloads its own in the background, into its cache folder, and checks the signature, and the version signed with it, against the public key in `tauri.conf.json` (`plugins.updater.pubkey`).
- **Installing.** The package is installed as Lenstica quits, however it's quit, or at once with Restart to Update (in Settings, and in the menu bar menu). On a Mac the app is swapped for the new one; on Windows the installer runs on its own; on Linux the AppImage is replaced, and a `.deb` or `.rpm` install asks for a password.
- **Only installed apps.** A debug build, or the binary from `cargo install` (not inside an app bundle), doesn't look for updates. An app built locally with `cargo tauri build` does, and updates to the next release once it has been out long enough.
- **Privacy.** A check asks GitHub for the list of releases, and downloads one; nothing about the machine or its findings is sent. With Update automatically off (`[updates] automatic = false`) there are no checks: Lenstica looks only when asked. Turning it off also drops a version already downloaded.

### The signing key

`release.yml` has Tauri make and sign the update packages (`createUpdaterArtifacts`) with a private key kept in the repository's secrets, `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; its public half is in `tauri.conf.json`. Local builds make no update packages and need neither.

The key is on the maintainer's Mac as `~/.tauri/lenstica-updater.key` (and `.key.pub`), its password in the login Keychain (`security find-generic-password -a lenstica -s "Lenstica updater signing key password" -w`). Installed apps accept only packages signed with it, so keep a copy of both somewhere safe besides. Lost, apps already installed can't update anymore and have to be downloaded again; a new pair (`cargo tauri signer generate`) then goes in the secrets and its public key in `tauri.conf.json`.

## The Mac app's signature

With a Developer ID certificate in the repository's secrets, the Mac app is signed with it (the hardened runtime, a secure timestamp), so macOS knows who made it and that it hasn't changed, and with an App Store Connect key too, it's notarized by Apple, so it opens without a warning.

- **Without them** the app is signed ad hoc, the build says so in a warning, and the release notes say how to open it (System Settings → Privacy & Security → Open Anyway). An ad hoc signature is the code's own hash, so macOS treats each version as a new app: permissions granted to one, such as Full Disk Access, have to be granted again after an update. A Developer ID's designated requirement names the identifier and the team, which every signed version meets, so permissions carry over.
- **The secrets:** `APPLE_CERTIFICATE` (the `.p12`, base64), `APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY` (`Developer ID Application: Name (TEAMID)`); for notarizing, `APPLE_API_ISSUER`, `APPLE_API_KEY` and `APPLE_API_PRIVATE_KEY` (the `.p8` file's text). Tauri imports the certificate into a keychain of its own for the build, signs the app and the `.dmg`, notarizes the app and staples its ticket before making the `.dmg` and the update package, and the job notarizes and staples the `.dmg` as well.
- **Checked.** Before attaching them, `bun scripts/release.ts check-mac-signature` checks the `.app`, the app in the update package and the `.dmg`: valid (`codesign --verify --deep --strict`), signed by that identity, timestamped, the apps hardened, and, when notarized, accepted by Gatekeeper (`spctl`) and stapled (`xcrun stapler validate`).

## Settings this relies on

Set once in the repository on GitHub:

- **Actions → General → Workflow permissions**: "Allow GitHub Actions to create and approve pull requests", for the release pull request.
- **Pages**: Source set to GitHub Actions, for the website.
- **General → Social preview**: `site/social-card.png`, the picture a shared link to the repository shows (GitHub has no API for it). The website shares the same card; after changing `assets/social/card.html`, render it again with `bun scripts/social-card.ts` and upload it here too.
- **About**: the description, `https://lenstica.com` as the website, and topics people search for (`supply-chain-security`, `dependency-cooldown`, `secret-scanning`, `npm`, `pypi`, `cargo`…).
- **Secrets**: `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` ([The signing key](#the-signing-key)); a release fails to build without them. The Mac app's certificate and notarization key are optional ([The Mac app's signature](#the-mac-apps-signature)).
- **Branch protection on main** (recommended once more people contribute): pull requests only, squash merging, the pull request's title becoming the commit, and the checks required (`conventions`, `rust` on each system, `headless`, `window`, `tools`).

## Not done yet

- **Signing the Windows app**, which needs a code-signing certificate; until then SmartScreen warns before opening a downloaded copy (More info → Run anyway).
- **Homebrew and winget** packages, once the apps are signed ([F-20](../SPEC.md#f-20-signing-and-notarisation)).
- **The app for Linux on ARM** (the CLI has it).
