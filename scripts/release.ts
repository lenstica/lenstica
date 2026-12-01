// Versions and releases (docs/releasing.md). Run with Bun (`bun scripts/release.ts …`):
//
//   check-title "<title>"   whether a pull request's title (or a commit's subject) follows the
//                           commit convention (CONTRIBUTING.md); exits 1, saying why, if not
//   version                 the version Cargo.toml has
//   msi-version <version>   the Windows installer's version for an alpha (0.1.0-alpha.3 → 0.1.0.3), or
//                           nothing for a release
//   next                    the next version and its notes, worked out from the commits since the
//                           last release
//   prepare                 writes that version into the files that carry it and adds its notes to
//                           CHANGELOG.md; prints `version=…` (for GitHub Actions), or nothing when
//                           nothing since the last release calls for one
//   notes <version>         that version's notes from CHANGELOG.md, for its GitHub release
//   manifest <version> <dir>
//                           the update manifest (latest.json) the apps check for that version, from
//                           its packages' signatures (the .sig files) in <dir>
//   name-downloads <version> <dir>
//                           names the installers and update packages Tauri built under <dir> (its
//                           bundle folders) by the system they're for: lenstica_0.2.0_macos_universal.dmg
//   check-mac-signature <dir> <identity> [notarized]
//                           whether the Mac app Tauri built under <dir> (the .app, the app in its
//                           update package, and the .dmg) is signed with <identity>, ready to notarize,
//                           and with `notarized`, notarized and stapled; exits 1, saying what isn't
//
// The version is in Cargo.toml and Cargo.lock (tauri.conf.json has none, so Tauri takes Cargo's);
// releases are tagged `v0.2.0`.

import { existsSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dir, "..");
export const REPO = "https://github.com/lenstica/lenstica";
const CHANGELOG = join(root, "CHANGELOG.md");

export const TYPES = ["feat", "fix", "perf", "refactor", "docs", "test", "build", "ci", "chore", "revert", "style"];
/** `type(scope)!: subject`, the scope and `!` optional. */
const CONVENTIONAL = /^(?<type>[a-z]+)(?:\((?<scope>[a-z0-9][a-z0-9 ,/-]*)\))?(?<breaking>!)?: (?<subject>\S.*)$/;
export const MAX_TITLE = 100;
/** A release's own commit, which the release workflow tags (` (#45)` is GitHub's, on a squash merge). */
export const RELEASE_TITLE = /^chore\(release\): v(?<version>\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)(?: \(#\d+\))?$/;
/** What GitHub adds to a squash-merged pull request's title. */
const PR_NUMBER = /\s*\(#(\d+)\)$/;

export interface Commit {
  hash?: string;
  subject: string;
  body: string;
  type?: string;
  scope?: string;
  breaking: boolean;
}

/** What a git command printed; throws if it failed. */
function git(...args: string[]): string {
  const { success, stdout } = Bun.spawnSync(["git", ...args], { cwd: root, stdin: "ignore", stdout: "pipe", stderr: "ignore" });
  if (!success) throw new Error(`git ${args.join(" ")} failed`);
  return stdout.toString().trim();
}
const read = (path: string) => readFileSync(join(root, path), "utf8");
const write = (path: string, text: string) => writeFileSync(join(root, path), text);
/** Runs a program, returning whether it succeeded and everything it printed (or why it couldn't start). */
function run(program: string, args: string[]): { ok: boolean; output: string } {
  try {
    const { success, stdout, stderr } = Bun.spawnSync([program, ...args], { stdout: "pipe", stderr: "pipe" });
    return { ok: success, output: `${stdout.toString()}${stderr.toString()}` };
  } catch (e) {
    return { ok: false, output: e instanceof Error ? e.message : String(e) };
  }
}

/** Why `title` doesn't follow the convention, or null if it does. */
export function titleProblem(title: string): string | null {
  const match = CONVENTIONAL.exec(title);
  if (!match) return `"${title}" isn't "type(scope): what changed", e.g. "fix(menu): keep the counts right-aligned".`;
  if (!TYPES.includes(match.groups!.type)) return `"${match.groups!.type}" isn't one of the types: ${TYPES.join(", ")}.`;
  if (title.replace(PR_NUMBER, "").length > MAX_TITLE) return `It's ${title.length} characters; keep it to ${MAX_TITLE}, and put the rest in the description.`;
  if (title.endsWith(".")) return "Leave out the full stop at the end.";
  return null;
}

/** A commit's subject and body, read by the convention. */
export function parseCommit(subject: string, body = "", hash?: string): Commit {
  const match = CONVENTIONAL.exec(subject);
  // Only the convention's own types: "Lenstica: …", from before it, is a plain subject.
  if (!match || !TYPES.includes(match.groups!.type)) return { hash, subject, body, breaking: false };
  const breaking = !!match.groups!.breaking || /^BREAKING[ -]CHANGE: /m.test(body);
  return { hash, subject: match.groups!.subject, body, type: match.groups!.type, scope: match.groups!.scope, breaking };
}

/** The last release's tag (`v0.2.0`), if there's been one. */
function lastTag(): string | null {
  try {
    return git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*");
  } catch {
    return null;
  }
}

/**
 * The last release, as `v<version>` and the commit or tag it starts after: its tag, or its
 * release commit when that came after the tag. release.yml tags a release once its checks pass,
 * and anything merged meanwhile must not prepare the same version again.
 */
function lastRelease(): { tag: string; from: string } | null {
  const tag = lastTag();
  const since = git("log", "--format=%H%x1f%s", ...(tag ? [`${tag}..HEAD`] : []))
    .split("\n")
    .filter(Boolean)
    .map((line) => {
      const [hash, subject] = line.split("\x1f");
      return { hash, subject };
    });
  return releaseBase(tag, since);
}

/** [lastRelease] from the last tag and the commits since it, newest first. */
export function releaseBase(tag: string | null, since: { hash: string; subject: string }[]): { tag: string; from: string } | null {
  for (const { hash, subject } of since) {
    const version = RELEASE_TITLE.exec(subject)?.groups?.version;
    if (version) return { tag: `v${version}`, from: hash };
  }
  return tag ? { tag, from: tag } : null;
}

/** The commits since `from` (every one, before the first release), newest first, less release commits. */
function commitsSince(from: string | null): Commit[] {
  const log = git("log", "--format=%H%x1f%s%x1f%b%x1e", ...(from ? [`${from}..HEAD`] : []));
  return log
    .split("\x1e")
    .map((entry) => entry.trim())
    .filter(Boolean)
    .map((entry) => {
      const [hash, subject, body = ""] = entry.split("\x1f");
      return { raw: subject, commit: parseCommit(subject, body, hash) };
    })
    .filter(({ raw }) => !RELEASE_TITLE.test(raw))
    .map(({ commit }) => commit);
}

/**
 * `commits` less the changes reverted among them, and those reverts: neither is in the release.
 * A revert names what it undoes as "a revert of #386", GitHub's "Reverts #386" or git's
 * "This reverts commit <sha>."; one of a change released before stays.
 */
export function withoutReverted(commits: Commit[]): Commit[] {
  const gone = new Set<Commit>();
  for (const revert of commits.filter((c) => c.type === "revert")) {
    const text = `${revert.subject}\n${revert.body}`;
    const prs = new Set([...text.matchAll(/\brevert(?:s|ing)?(?: of)? #(\d+)/gi)].map((m) => m[1]));
    const shas = [...text.matchAll(/\bThis reverts commit ([0-9a-f]{7,40})/g)].map((m) => m[1]);
    const undone = commits.filter(
      (c) => c !== revert && (prs.has(PR_NUMBER.exec(c.subject)?.[1] ?? "") || shas.some((sha) => c.hash?.startsWith(sha))),
    );
    if (undone.length) for (const c of [revert, ...undone]) gone.add(c);
  }
  return commits.filter((c) => !gone.has(c));
}

/** A version's release numbers, `0.1.0-alpha.2` → [0, 1, 0]. */
export const parse = (version: string) => version.split("-")[0].split(".").map(Number) as [number, number, number];

/** A version's pre-release identifiers, `0.1.0-alpha.2` → ["alpha", 2]; none for a release. */
const preRelease = (version: string): (string | number)[] => {
  const at = version.indexOf("-");
  return at < 0 ? [] : version.slice(at + 1).split(".").map((id) => (/^\d+$/.test(id) ? Number(id) : id));
};

/**
 * -1, 0 or 1 as `a` is older than, the same as or newer than `b`, as semver orders them: a
 * pre-release before its release (0.1.0-alpha.9 < 0.1.0), and alpha.2 before alpha.10.
 */
export function compare(a: string, b: string): number {
  const [x, y] = [parse(a), parse(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
  const [p, q] = [preRelease(a), preRelease(b)];
  if (!p.length || !q.length) return p.length === q.length ? 0 : p.length ? -1 : 1;
  for (let i = 0; i < Math.min(p.length, q.length); i++) {
    if (p[i] === q[i]) continue;
    if (typeof p[i] !== typeof q[i]) return typeof p[i] === "number" ? -1 : 1;
    return p[i] < q[i] ? -1 : 1;
  }
  return Math.sign(p.length - q.length);
}

/** An alpha's version without its number and its number: `0.1.0-alpha.2` → ["0.1.0-alpha.", 2]. */
const ALPHA = /^(\d+\.\d+\.\d+-[0-9A-Za-z.]*\.)(\d+)$/;

/**
 * The version after `current` that `commits` call for, or null for none. After an alpha, any of
 * them makes the next alpha (0.1.0-alpha.2 → 0.1.0-alpha.3). Before 1.0, a breaking change or a
 * feature makes a minor release (0.2.0 → 0.3.0) and a fix a patch; from 1.0 on, a breaking change
 * makes a major one.
 */
export function bump(current: string, commits: Commit[]): string | null {
  const alpha = ALPHA.exec(current);
  if (alpha) {
    const calls = commits.some((c) => c.breaking || c.type === "feat" || c.type === "fix" || c.type === "perf");
    return calls ? `${alpha[1]}${Number(alpha[2]) + 1}` : null;
  }
  const [major, minor, patch] = parse(current);
  if (commits.some((c) => c.breaking)) return major === 0 ? `0.${minor + 1}.0` : `${major + 1}.0.0`;
  if (commits.some((c) => c.type === "feat")) return `${major}.${minor + 1}.0`;
  if (commits.some((c) => c.type === "fix" || c.type === "perf")) return `${major}.${minor}.${patch + 1}`;
  return null;
}

/**
 * The Windows installer's version for `version`, or null when it's a release: an .msi's version is
 * numbers only, so an alpha's number goes in the fourth place (0.1.0-alpha.3 → 0.1.0.3).
 */
export function msiVersion(version: string): string | null {
  const alpha = ALPHA.exec(version);
  return alpha ? `${parse(version).join(".")}.${alpha[2]}` : null;
}

/** A commit as a line of release notes, its pull request linked. */
function noteLine({ scope, subject }: Commit): string {
  const text = subject.replace(PR_NUMBER, (_, n) => ` ([#${n}](${REPO}/pull/${n}))`);
  return `- ${scope ? `**${scope}:** ` : ""}${text}`;
}

/**
 * The notes for a release: its breaking changes, features, fixes and speed-ups. Commits from
 * before the convention aren't listed: the first release's notes say what it has, by hand.
 */
export function notes(commits: Commit[]): string {
  const sections: [string, Commit[]][] = [
    ["Breaking changes", commits.filter((c) => c.breaking)],
    ["Features", commits.filter((c) => c.type === "feat" && !c.breaking)],
    ["Fixes", commits.filter((c) => c.type === "fix" && !c.breaking)],
    ["Performance", commits.filter((c) => c.type === "perf" && !c.breaking)],
  ];
  return sections
    .filter(([, list]) => list.length)
    .map(([title, list]) => `### ${title}\n\n${list.map(noteLine).join("\n")}`)
    .join("\n\n");
}

export interface Release {
  version: string;
  previous: string | null;
  notes: string;
}

/** The version Cargo.toml has. */
export function cargoVersion(cargoToml: string): string {
  const match = /\[package\][^[]*?\nversion = "([^"]+)"/.exec(cargoToml);
  if (!match) throw new Error("No [package] version in Cargo.toml");
  return match[1];
}

/**
 * The next release from the last tag and the commits since: its version and notes, or null. The
 * first release is the version Cargo.toml has, and so is one set there by hand, newer than the last
 * release: how the alphas end (0.1.0-alpha.7, then 0.1.0).
 */
export function nextRelease(tag: string | null, current: string, commits: Commit[]): Release | null {
  const kept = withoutReverted(commits);
  const version = !tag || compare(current, tag.slice(1)) > 0 ? current : bump(tag.slice(1), kept);
  if (!version) return null;
  return { version, previous: tag, notes: notes(kept) };
}

const next = () => {
  const last = lastRelease();
  return nextRelease(last?.tag ?? null, cargoVersion(read("Cargo.toml")), commitsSince(last?.from ?? null));
};

/** `version` written into Cargo.toml's [package] and the lenstica entry in Cargo.lock. */
export function withVersion(files: { cargoToml: string; cargoLock: string }, version: string) {
  const replace = (text: string, pattern: RegExp, label: string) => {
    if (!pattern.test(text)) throw new Error(`No ${label}`);
    return text.replace(pattern, `$1${version}$2`);
  };
  return {
    cargoToml: replace(files.cargoToml, /(\[package\][^[]*?\nversion = ")[^"]+(")/, "[package] version in Cargo.toml"),
    cargoLock: replace(files.cargoLock, /(\nname = "lenstica"\nversion = ")[^"]+(")/, "lenstica package in Cargo.lock"),
  };
}

function setVersion(version: string) {
  const files = withVersion({ cargoToml: read("Cargo.toml"), cargoLock: read("Cargo.lock") }, version);
  write("Cargo.toml", files.cargoToml);
  write("Cargo.lock", files.cargoLock);
}

// A new changelog's start. How it is written is in docs/releasing.md, not on the page people read.
export const HEADER = "# Changelog\n";
/** A section written by hand for the next release; `prepare` gives it the version's heading. */
const UNRELEASED = "## Unreleased";

/**
 * `changelog` with a release's notes at the top, dated `date`, under what the Unreleased section
 * says by hand (it's taken in). A section already there for the version is replaced, so preparing
 * again gives the same file.
 */
export function addToChangelog(changelog: string | null, { version, previous, notes: body }: Release, date: string): string {
  let text = changelog ?? HEADER;
  let written = "";
  const unreleased = sectionRange(text, UNRELEASED);
  if (unreleased) {
    written = text.slice(unreleased.bodyStart, unreleased.end).trim();
    text = text.slice(0, unreleased.start) + text.slice(unreleased.end);
  }
  const existing = sectionRange(text, `## [${version}]`);
  if (existing) text = text.slice(0, existing.start) + text.slice(existing.end);
  const link = previous ? `${REPO}/compare/${previous}...v${version}` : `${REPO}/releases/tag/v${version}`;
  const content = [written, body].filter(Boolean).join("\n\n") || "Maintenance.";
  const section = `## [${version}](${link}) (${date})\n\n${content}\n`;
  const at = text.indexOf("\n## ");
  return at < 0 ? `${text.trimEnd()}\n\n${section}` : `${text.slice(0, at + 1)}${section}\n${text.slice(at + 1)}`;
}

/** Where the section whose heading starts with `heading` is: from its heading to the next `## `. */
function sectionRange(text: string, heading: string) {
  let start = 0;
  if (!text.startsWith(heading)) {
    const at = text.indexOf(`\n${heading}`);
    if (at < 0) return null;
    start = at + 1;
  }
  const eol = text.indexOf("\n", start);
  const bodyStart = eol < 0 ? text.length : eol + 1;
  const next = text.indexOf("\n## ", bodyStart - 1);
  const end = next < 0 ? text.length : next + 1;
  return { start, bodyStart, end };
}

/** A version's notes, as the changelog has them. */
export function notesOf(changelog: string, version: string): string {
  const range = sectionRange(changelog, `## [${version}]`);
  if (!range) throw new Error(`CHANGELOG.md has no ${version}`);
  return changelog.slice(range.bodyStart, range.end).trim();
}

/**
 * Every installer and update package a release has, by how Tauri's name for it ends: the system
 * it's for; for an update package, the installs it updates, as the app looks for them in the
 * manifest (`{os}-{arch}-{installer}`, tauri-plugin-updater; one Mac app is for both); and for an
 * installer, how its download's name ends once named (downloadName) and what the website calls it,
 * the first of a system's being its main download.
 */
export const INSTALLERS: { end: string; system: "macos" | "windows" | "linux"; updates?: (arch: string) => string[]; download?: string; label?: string }[] = [
  { end: ".dmg", system: "macos", download: "_macos_universal.dmg", label: "Download .dmg" },
  { end: ".app.tar.gz", system: "macos", updates: () => ["darwin-aarch64-app", "darwin-x86_64-app"] },
  { end: "-setup.exe", system: "windows", updates: (arch) => [`windows-${arch}-nsis`], download: "_windows_x64-setup.exe", label: "Installer (.exe)" },
  { end: ".msi", system: "windows", updates: (arch) => [`windows-${arch}-msi`], download: "_windows_x64.msi", label: ".msi" },
  { end: ".AppImage", system: "linux", updates: (arch) => [`linux-${arch}-appimage`], download: "_linux_amd64.AppImage", label: "AppImage" },
  { end: ".deb", system: "linux", updates: (arch) => [`linux-${arch}-deb`], download: "_linux_amd64.deb", label: ".deb" },
  { end: ".rpm", system: "linux", updates: (arch) => [`linux-${arch}-rpm`], download: "_linux_x86_64.rpm", label: ".rpm" },
];
/** The installer or update package a file is, by how its name ends. */
const installerOf = (file: string) => INSTALLERS.find(({ end }) => file.endsWith(end));

export interface Manifest {
  version: string;
  pub_date: string;
  platforms: Record<string, { url: string; signature: string }>;
}

/** The update manifest for `version` from its signed packages: name → signature. */
export function manifestOf(version: string, signatures: Record<string, string>, now = new Date()): Manifest {
  const platforms: Manifest["platforms"] = {};
  for (const [name, signature] of Object.entries(signatures)) {
    if (!name.endsWith(".sig")) continue;
    const file = name.slice(0, -".sig".length);
    const targets = installerOf(file)?.updates;
    if (!targets) continue;
    const arch = /aarch64|arm64/.test(file) ? "aarch64" : "x86_64";
    const url = `${REPO}/releases/download/v${version}/${encodeURIComponent(file)}`;
    for (const target of targets(arch)) platforms[target] = { url, signature: signature.trim() };
  }
  const missing = expectedPlatforms(version).filter((p) => !platforms[p]);
  if (missing.length) throw new Error(`No signed update package for ${missing.join(", ")}: a build is missing, so this release isn't published`);
  return { version, pub_date: now.toISOString(), platforms };
}

/** Every kind of install a release must update: an alpha has no .rpm, as an RPM's version can't hold "-". */
export function expectedPlatforms(version: string): string[] {
  const all = INSTALLERS.flatMap((i) => i.updates?.("x86_64") ?? []);
  return version.includes("-") ? all.filter((p) => !p.endsWith("-rpm")) : all;
}

/**
 * A download's name with the system it's for after the version, as Tauri names it otherwise, in
 * lower case (Tauri names it after the app, `Lenstica_0.2.0_universal.dmg`):
 * `lenstica_0.2.0_macos_universal.dmg`, `lenstica_0.2.0_windows_x64-setup.exe`,
 * `lenstica_0.2.0_linux_amd64.deb`, and `lenstica_0.2.0_linux_x86_64.rpm` (Tauri's
 * `Lenstica-0.2.0-1.x86_64.rpm`). The Mac's update package, `Lenstica.app.tar.gz`, gets the version
 * and `universal` too: the Mac app is one for both kinds of Mac. Signatures (`.sig`) follow their
 * file. Other files keep their names, and a name already given is kept.
 */
export function downloadName(file: string, version: string): string {
  const system = installerOf(file.replace(/\.sig$/, ""))?.system;
  if (!system) return file;
  const lower = file.replace(/^Lenstica(?=[_.-])/, "lenstica");
  const named = lower.startsWith("lenstica.app.tar.gz") ? `lenstica_${version}_universal${lower.slice("lenstica".length)}` : lower;
  const versioned = new RegExp(`^lenstica[_-]${version.replaceAll(".", "\\.")}(?:-1)?[_.](?!${system}_)`);
  return named.replace(versioned, `lenstica_${version}_${system}_`).replace("_en-US", "");
}

/** The folders in `dir`, if it's there. */
const folders = (dir: string) => (existsSync(dir) ? readdirSync(dir).map((name) => join(dir, name)).filter((path) => statSync(path).isDirectory()) : []);

/** Where Tauri puts the apps it built under `target`: `release/bundle/`, and `<target triple>/release/bundle/`. */
const bundleFolders = (target: string) => [join(target, "release", "bundle"), ...folders(target).map((dir) => join(dir, "release", "bundle"))];

function nameDownloads(version: string, target: string) {
  for (const folder of bundleFolders(target).flatMap(folders)) {
    for (const file of readdirSync(folder)) {
      const name = downloadName(file, version);
      if (name !== file && statSync(join(folder, file)).isFile()) {
        renameSync(join(folder, file), join(folder, name));
        console.log(`${file} → ${name}`);
      }
    }
  }
}

/**
 * Checks the Mac app Tauri built under `target`: that the .app, the app in the update package
 * (`.app.tar.gz`) and the .dmg are signed with `identity` and a secure timestamp, the apps with the
 * hardened runtime, as notarization needs. With `notarized`, also that Gatekeeper accepts them as
 * notarized and that their tickets are stapled to them, so they open offline too. Exits 1, saying
 * what's wrong, if anything is, or if any of the three is missing.
 */
function checkMacSignature(target: string, identity: string, notarized: boolean) {
  const team = /\(([A-Z0-9]{10})\)$/.exec(identity)?.[1];
  if (!team) throw new Error(`"${identity}" doesn't end with its team, as "Developer ID Application: Name (TEAMID1234)"`);
  const bundled = (kind: string, end: string) =>
    bundleFolders(target)
      .map((dir) => join(dir, kind))
      .filter((dir) => existsSync(dir))
      .flatMap((dir) => readdirSync(dir).filter((name) => name.endsWith(end)).map((name) => join(dir, name)));
  /** What was checked about the app or disk image at `path`, whether it holds, and what the tool said. */
  const checks = (path: string): { what: string; ok: boolean; output: string }[] => {
    const app = path.endsWith(".app");
    const verified = run("codesign", ["--verify", "--deep", "--strict", "--verbose=2", path]);
    const { output } = run("codesign", ["--display", "--verbose=2", path]);
    const signed = [
      { what: "valid", ...verified },
      { what: `signed by ${identity}`, ok: output.includes(`Authority=${identity}\n`) && output.includes(`TeamIdentifier=${team}\n`), output },
      { what: "timestamped", ok: /^Timestamp=/m.test(output), output },
      ...(app ? [{ what: "hardened", ok: /^CodeDirectory .*flags=0x[0-9a-f]+\([^)]*runtime/m.test(output), output }] : []),
    ];
    if (!notarized) return signed;
    const context = app ? ["--type", "execute"] : ["--type", "open", "--context", "context:primary-signature"];
    const assessed = run("spctl", ["--assess", "--verbose=2", ...context, path]);
    const stapled = run("xcrun", ["stapler", "validate", path]);
    return [
      ...signed,
      { what: "notarized", ok: assessed.ok && assessed.output.includes("source=Notarized Developer ID"), output: assessed.output },
      { what: "stapled", ...stapled },
    ];
  };

  const packages = bundled("macos", ".app.tar.gz");
  const unpacked = mkdtempSync(join(tmpdir(), "lenstica-update-"));
  let wrong = 0;
  try {
    const updates = packages.flatMap((file) => {
      const into = mkdtempSync(join(unpacked, "package-"));
      const unpacking = run("tar", ["-xzf", file, "-C", into]);
      if (!unpacking.ok) throw new Error(`${file} couldn't be unpacked: ${unpacking.output}`);
      return readdirSync(into).filter((name) => name.endsWith(".app")).map((name) => join(into, name));
    });
    const apps = bundled("macos", ".app");
    const images = bundled("dmg", ".dmg");
    if (!apps.length || !images.length || !packages.length || updates.length !== packages.length) {
      throw new Error(`No .app, update package with its app, and .dmg in ${target}'s bundle folders`);
    }
    for (const path of [...apps, ...updates, ...images]) {
      const all = checks(path);
      const failed = all.filter((c) => !c.ok);
      if (failed.length) {
        wrong++;
        const said = [...new Set(failed.map((c) => c.output.trim()))].join("\n");
        console.error(`${path} isn't ${failed.map((c) => c.what).join(", ")}\n${said}`);
      } else {
        console.log(`${path}: ${all.map((c) => c.what).join(", ")}`);
      }
    }
  } finally {
    rmSync(unpacked, { recursive: true, force: true });
  }
  if (!notarized) console.log("Notarization wasn't checked: the build had no App Store Connect key to notarize with.");
  if (wrong) process.exit(1);
}

if (import.meta.main) {
  const [command, arg, arg2, arg3] = process.argv.slice(2);
  if (command === "check-title") {
    const problem = titleProblem(arg ?? "");
    if (problem) {
      console.error(`${problem}\nSee "Commits and pull requests" in CONTRIBUTING.md.`);
      process.exit(1);
    }
    console.log(`"${arg}" follows the convention.`);
  } else if (command === "version") {
    console.log(cargoVersion(read("Cargo.toml")));
  } else if (command === "msi-version") {
    console.log(msiVersion(arg) ?? "");
  } else if (command === "next" || !command) {
    const release = next();
    console.log(release ? `${release.version}\n\n${release.notes || "(no notes from commits)"}` : "Nothing since the last release calls for a new one.");
  } else if (command === "prepare") {
    const release = next();
    if (release) {
      setVersion(release.version);
      const changelog = existsSync(CHANGELOG) ? readFileSync(CHANGELOG, "utf8") : null;
      writeFileSync(CHANGELOG, addToChangelog(changelog, release, new Date().toISOString().slice(0, 10)));
      console.log(`version=${release.version}`);
    }
  } else if (command === "notes") {
    console.log(notesOf(readFileSync(CHANGELOG, "utf8"), arg));
  } else if (command === "manifest") {
    const signatures = Object.fromEntries(
      readdirSync(arg2)
        .filter((name) => name.endsWith(".sig"))
        .map((name) => [name, readFileSync(join(arg2, name), "utf8")]),
    );
    console.log(JSON.stringify(manifestOf(arg, signatures), null, 2));
  } else if (command === "name-downloads") {
    nameDownloads(arg, arg2);
  } else if (command === "check-mac-signature") {
    checkMacSignature(arg, arg2, arg3 === "notarized");
  } else {
    console.error(`Unknown command "${command}". See the top of scripts/release.ts.`);
    process.exit(1);
  }
}
