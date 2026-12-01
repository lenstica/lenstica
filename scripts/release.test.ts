// The release script's rules (docs/releasing.md): examples for each, and properties checked
// against generated commits, versions and changelogs (fast-check shrinks a failure to its
// smallest case). `bun test scripts`.
import { describe, expect, test } from "bun:test";
import fc from "fast-check";
import {
  HEADER,
  MAX_TITLE,
  RELEASE_TITLE,
  REPO,
  TYPES,
  addToChangelog,
  bump,
  cargoVersion,
  compare,
  downloadName,
  manifestOf,
  msiVersion,
  nextRelease,
  releaseBase,
  notes,
  notesOf,
  parseCommit,
  titleProblem,
  withVersion,
  withoutReverted,
} from "./release";

const commit = (subject: string, body = "", hash?: string) => parseCommit(subject, body, hash);

// Generators.
const release = fc.tuple(fc.nat(30), fc.nat(30), fc.nat(30)).map(([a, b, c]) => `${a}.${b}.${c}`);
const version = fc.oneof(release, fc.tuple(release, fc.integer({ min: 1, max: 30 })).map(([v, n]) => `${v}-alpha.${n}`));
const word = fc.stringMatching(/^[a-z][a-z0-9]{0,8}$/);
const subjectText = fc.stringMatching(/^[A-Za-z0-9][A-Za-z0-9 ,'-]{0,40}[A-Za-z0-9]$/);
const conventional = fc
  .record({ type: fc.constantFrom(...TYPES), scope: fc.option(word, { nil: undefined }), bang: fc.boolean(), text: subjectText })
  .map(({ type, scope, bang, text }) => `${type}${scope ? `(${scope})` : ""}${bang ? "!" : ""}: ${text}`);
const anyCommit = fc.oneof(conventional, subjectText).map((s) => commit(s));

describe("titles", () => {
  test("follow type(scope): subject", () => {
    expect(titleProblem("feat(updates): install releases after the cooldown")).toBeNull();
    expect(titleProblem("fix: keep the menu's counts right-aligned (#45)")).toBeNull();
    expect(titleProblem("feat!: drop the old settings path")).toBeNull();
    expect(titleProblem("Lighter, calmer window")).toContain("isn't");
    expect(titleProblem("feature: new thing")).toContain("isn't one of the types");
    expect(titleProblem("fix: a full stop.")).toContain("full stop");
    expect(titleProblem(`fix: ${"x".repeat(MAX_TITLE)}`)).toContain("characters");
  });

  test("every conventional title within the limit passes", () => {
    fc.assert(fc.property(conventional, (title) => titleProblem(title) === null));
  });

  test("a title without a known type never passes", () => {
    fc.assert(
      fc.property(word.filter((w) => !TYPES.includes(w)), subjectText, (type, text) => titleProblem(`${type}: ${text}`) !== null),
    );
  });
});

describe("commits", () => {
  test("read by the convention", () => {
    expect(commit("feat(menu)!: new layout")).toMatchObject({ type: "feat", scope: "menu", subject: "new layout", breaking: true });
    expect(commit("fix: x", "BREAKING CHANGE: the config moved")).toMatchObject({ type: "fix", breaking: true });
    // From before the convention: a plain subject, with no type.
    expect(commit("Lenstica: a thing")).toEqual({ hash: undefined, subject: "Lenstica: a thing", body: "", breaking: false });
  });
});

describe("versions", () => {
  test("bump by what's in the release", () => {
    expect(bump("0.2.0", [commit("fix: x")])).toBe("0.2.1");
    expect(bump("0.2.3", [commit("feat: x")])).toBe("0.3.0");
    expect(bump("0.2.3", [commit("feat!: x")])).toBe("0.3.0");
    expect(bump("1.2.3", [commit("feat!: x")])).toBe("2.0.0");
    expect(bump("1.2.3", [commit("perf: x")])).toBe("1.2.4");
    expect(bump("1.2.3", [commit("docs: x"), commit("chore: y"), commit("Plain subject")])).toBeNull();
  });

  test("an alpha's next release is the next alpha, whatever calls for it", () => {
    expect(bump("0.1.0-alpha.1", [commit("fix: x")])).toBe("0.1.0-alpha.2");
    expect(bump("0.1.0-alpha.9", [commit("feat!: x")])).toBe("0.1.0-alpha.10");
    expect(bump("0.1.0-alpha.2", [commit("docs: x")])).toBeNull();
  });

  test("alphas come in order, before their release", () => {
    expect(compare("0.1.0-alpha.2", "0.1.0-alpha.10")).toBe(-1);
    expect(compare("0.1.0-alpha.10", "0.1.0")).toBe(-1);
    expect(compare("0.1.0", "0.1.0-alpha.10")).toBe(1);
    expect(compare("0.1.0-alpha.3", "0.0.9")).toBe(1);
  });

  test("an .msi's version carries an alpha's number in the fourth place", () => {
    expect(msiVersion("0.1.0-alpha.3")).toBe("0.1.0.3");
    expect(msiVersion("0.1.0")).toBeNull();
  });

  test("a release pull request's title carries an alpha's version", () => {
    expect(RELEASE_TITLE.exec("chore(release): v0.1.0-alpha.2 (#130)")?.groups?.version).toBe("0.1.0-alpha.2");
    expect(RELEASE_TITLE.exec("chore(release): v0.2.0")?.groups?.version).toBe("0.2.0");
  });

  test("a bump is always newer, and only feat, fix, perf or a breaking change call for one", () => {
    fc.assert(
      fc.property(version, fc.array(anyCommit, { maxLength: 8 }), (current, commits) => {
        const next = bump(current, commits);
        const calls = commits.some((c) => c.breaking || ["feat", "fix", "perf"].includes(c.type ?? ""));
        if (!calls) return next === null;
        return next !== null && compare(next, current) === 1;
      }),
    );
  });

  test("more commits never make a smaller release", () => {
    fc.assert(
      fc.property(version, fc.array(anyCommit, { maxLength: 6 }), fc.array(anyCommit, { maxLength: 6 }), (current, a, b) => {
        const one = bump(current, a);
        const both = bump(current, [...a, ...b]);
        return one === null || (both !== null && compare(both, one) >= 0);
      }),
    );
  });

  test("compare is a total order", () => {
    fc.assert(
      fc.property(version, version, version, (a, b, c) => {
        expect(compare(a, b) + compare(b, a)).toBe(0);
        expect(compare(a, a)).toBe(0);
        if (compare(a, b) <= 0 && compare(b, c) <= 0) expect(compare(a, c)).toBeLessThanOrEqual(0);
      }),
    );
  });

  test("written into Cargo.toml and Cargo.lock, and only there", () => {
    const cargoToml = '[package]\nname = "lenstica"\nversion = "0.1.0"\n\n[dependencies]\nfoo = { version = "0.1.0" }\n';
    const cargoLock = '[[package]]\nname = "foo"\nversion = "0.1.0"\n\n[[package]]\nname = "lenstica"\nversion = "0.1.0"\n';
    fc.assert(
      fc.property(version, (v) => {
        const out = withVersion({ cargoToml, cargoLock }, v);
        expect(cargoVersion(out.cargoToml)).toBe(v);
        expect(out.cargoToml).toContain('foo = { version = "0.1.0" }');
        expect(out.cargoLock).toContain(`name = "lenstica"\nversion = "${v}"`);
        expect(out.cargoLock).toContain('name = "foo"\nversion = "0.1.0"');
      }),
    );
    expect(() => withVersion({ cargoToml: "[workspace]\n", cargoLock }, "1.0.0")).toThrow();
  });

  test("a release merged but not tagged yet is the last release", () => {
    const since = [
      { hash: "c3", subject: "fix(app): three" },
      { hash: "c2", subject: "chore(release): v0.1.0-alpha.4 (#170)" },
      { hash: "c1", subject: "fix: two" },
    ];
    expect(releaseBase("v0.1.0-alpha.3", since)).toEqual({ tag: "v0.1.0-alpha.4", from: "c2" });
    expect(releaseBase("v0.1.0-alpha.3", since.slice(0, 1))).toEqual({ tag: "v0.1.0-alpha.3", from: "v0.1.0-alpha.3" });
    expect(releaseBase(null, [])).toBeNull();
    // So what was merged meanwhile goes into the next version, not the same one again.
    const release = nextRelease("v0.1.0-alpha.4", "0.1.0-alpha.4", [parseCommit("fix(app): three", "", "c3")]);
    expect(release?.version).toBe("0.1.0-alpha.5");
  });

  test("the real Cargo.toml has a version", async () => {
    expect(cargoVersion(await Bun.file(new URL("../Cargo.toml", import.meta.url)).text())).toMatch(/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$/);
  });
});

describe("reverts", () => {
  test("a change reverted before the release is left out, with its revert", () => {
    const a = commit("feat: a (#10)", "", "aaaaaaa1");
    const b = commit("fix: b (#11)", "", "bbbbbbb2");
    const byPr = commit("revert: a revert of #10");
    const bySha = commit('revert: "fix: b"', "This reverts commit bbbbbbb2.");
    expect(withoutReverted([byPr, bySha, b, a])).toEqual([]);
    // One of a change released before stays: there's nothing here to undo.
    const old = commit("revert: a revert of #3");
    expect(withoutReverted([old, a])).toEqual([old, a]);
  });

  test("leaving out what's reverted gives a subset, and doing it again changes nothing", () => {
    const withReverts = fc.array(
      fc.oneof(
        anyCommit,
        fc.nat(20).map((n) => commit(`revert: a revert of #${n}`)),
        fc.tuple(conventional, fc.nat(20)).map(([s, n]) => commit(`${s} (#${n})`)),
      ),
      { maxLength: 10 },
    );
    fc.assert(
      fc.property(withReverts, (commits) => {
        const once = withoutReverted(commits);
        expect(once.every((c) => commits.includes(c))).toBe(true);
        expect(withoutReverted(once)).toEqual(once);
      }),
    );
  });
});

describe("notes", () => {
  test("grouped, each linking its pull request", () => {
    const text = notes([commit("feat(menu): counts on the right (#12)"), commit("fix: a crash"), commit("docs: typo"), commit("feat!: new config")]);
    expect(text).toBe(
      [
        "### Breaking changes\n\n- new config",
        `### Features\n\n- **menu:** counts on the right ([#12](${REPO}/pull/12))`,
        "### Fixes\n\n- a crash",
      ].join("\n\n"),
    );
    expect(notes([commit("chore: x"), commit("Plain subject")])).toBe("");
  });

  test("the first release is Cargo's version; later ones bump the tag", () => {
    expect(nextRelease(null, "0.1.0", [])?.version).toBe("0.1.0");
    expect(nextRelease("v0.1.0", "0.1.0", [commit("fix: x")])?.version).toBe("0.1.1");
    expect(nextRelease("v0.1.0", "0.1.0", [commit("docs: x")])).toBeNull();
  });

  test("a version set by hand, newer than the last release, is the next one", () => {
    expect(nextRelease(null, "0.1.0-alpha.1", [])?.version).toBe("0.1.0-alpha.1");
    expect(nextRelease("v0.1.0-alpha.7", "0.1.0", [commit("docs: x")])?.version).toBe("0.1.0");
    expect(nextRelease("v0.1.0-alpha.7", "0.1.0-alpha.7", [commit("fix: x")])?.version).toBe("0.1.0-alpha.8");
  });
});

describe("the changelog", () => {
  const release = (v: string, body: string, previous: string | null = null) => ({ version: v, previous, notes: body });

  test("a release goes on top, under the header, linking the comparison", () => {
    let text = addToChangelog(null, release("0.1.0", "### Features\n\n- a"), "2026-12-01");
    text = addToChangelog(text, release("0.2.0", "### Fixes\n\n- b", "v0.1.0"), "2026-12-09");
    expect(text.startsWith(HEADER)).toBe(true);
    expect(text.indexOf("## [0.2.0]")).toBeLessThan(text.indexOf("## [0.1.0]"));
    expect(text).toContain(`## [0.2.0](${REPO}/compare/v0.1.0...v0.2.0) (2026-12-09)`);
    expect(text).toContain(`## [0.1.0](${REPO}/releases/tag/v0.1.0) (2026-12-01)`);
    expect(notesOf(text, "0.1.0")).toBe("### Features\n\n- a");
  });

  test("what's written by hand under Unreleased leads the release's notes", () => {
    const hand = `${HEADER}\n## Unreleased\n\nThe first release.\n`;
    const text = addToChangelog(hand, release("0.1.0", "### Fixes\n\n- b"), "2026-12-01");
    expect(text).not.toContain("## Unreleased");
    expect(notesOf(text, "0.1.0")).toBe("The first release.\n\n### Fixes\n\n- b");
  });

  test("an empty release says Maintenance", () => {
    expect(notesOf(addToChangelog(null, release("0.1.1", ""), "2026-12-01"), "0.1.1")).toBe("Maintenance.");
  });

  const body = fc
    // A line of notes is a commit's subject, which never ends in a space.
    .array(fc.stringMatching(/^[A-Za-z0-9.,'()*-](?:[A-Za-z0-9 .,'()*-]{0,28}[A-Za-z0-9.,'()*-])?$/), { minLength: 1, maxLength: 4 })
    .map((lines) => `### Features\n\n${lines.map((l) => `- ${l}`).join("\n")}`);

  test("each release's notes come back as they went in, and preparing again changes nothing", () => {
    fc.assert(
      fc.property(fc.uniqueArray(version, { minLength: 1, maxLength: 5 }), fc.array(body, { minLength: 5, maxLength: 5 }), (versions, bodies) => {
        let text: string | null = null;
        versions.forEach((v, i) => (text = addToChangelog(text, release(v, bodies[i]), "2026-12-01")));
        versions.forEach((v, i) => expect(notesOf(text!, v)).toBe(bodies[i]));
        const last = versions.length - 1;
        expect(addToChangelog(text, release(versions[last], bodies[last]), "2026-12-01")).toBe(text!);
      }),
    );
  });
});

describe("downloads", () => {
  test("named by the system they're for", () => {
    const names = {
      "Lenstica_0.2.0_universal.dmg": "lenstica_0.2.0_macos_universal.dmg",
      "Lenstica.app.tar.gz": "lenstica_0.2.0_macos_universal.app.tar.gz",
      "Lenstica.app.tar.gz.sig": "lenstica_0.2.0_macos_universal.app.tar.gz.sig",
      "Lenstica_0.2.0_x64-setup.exe": "lenstica_0.2.0_windows_x64-setup.exe",
      "Lenstica_0.2.0_x64_en-US.msi": "lenstica_0.2.0_windows_x64.msi",
      "Lenstica_0.2.0_x64_en-US.msi.sig": "lenstica_0.2.0_windows_x64.msi.sig",
      "Lenstica_0.2.0_amd64.deb": "lenstica_0.2.0_linux_amd64.deb",
      "Lenstica_0.2.0_amd64.AppImage": "lenstica_0.2.0_linux_amd64.AppImage",
      "Lenstica-0.2.0-1.x86_64.rpm": "lenstica_0.2.0_linux_x86_64.rpm",
      "Lenstica.app": "Lenstica.app",
      "latest.json": "latest.json",
    };
    for (const [from, to] of Object.entries(names)) expect(downloadName(from, "0.2.0")).toBe(to);
  });

  test("an alpha's named the same way", () => {
    const names = {
      "Lenstica_0.1.0-alpha.2_universal.dmg": "lenstica_0.1.0-alpha.2_macos_universal.dmg",
      "Lenstica.app.tar.gz": "lenstica_0.1.0-alpha.2_macos_universal.app.tar.gz",
      "Lenstica_0.1.0-alpha.2_x64-setup.exe": "lenstica_0.1.0-alpha.2_windows_x64-setup.exe",
      "Lenstica_0.1.0-alpha.2_x64_en-US.msi": "lenstica_0.1.0-alpha.2_windows_x64.msi",
      "Lenstica_0.1.0-alpha.2_amd64.AppImage": "lenstica_0.1.0-alpha.2_linux_amd64.AppImage",
    };
    for (const [from, to] of Object.entries(names)) expect(downloadName(from, "0.1.0-alpha.2")).toBe(to);
  });

  const built = fc.constantFrom(
    "Lenstica_V_universal.dmg",
    "Lenstica.app.tar.gz",
    "Lenstica_V_x64-setup.exe",
    "Lenstica_V_x64_en-US.msi",
    "Lenstica_V_amd64.deb",
    "Lenstica_V_amd64.AppImage",
    "Lenstica-V-1.x86_64.rpm",
    "Lenstica_V_aarch64.dmg",
  );

  test("naming is idempotent, keeps the extension, and a signature follows its file", () => {
    fc.assert(
      fc.property(built, version, fc.boolean(), (pattern, v, sig) => {
        const file = pattern.replace("V", v) + (sig ? ".sig" : "");
        const name = downloadName(file, v);
        expect(downloadName(name, v)).toBe(name);
        expect(name.startsWith(`lenstica_${v}_`)).toBe(true);
        expect(name.split(".").at(-1)).toBe(file.split(".").at(-1));
        if (sig) expect(name).toBe(`${downloadName(file.slice(0, -4), v)}.sig`);
      }),
    );
  });
});

/** A signature for every kind of install, its names starting with `stem`. */
const everyPackage = (stem: string): Record<string, string> => ({
  [`${stem}_macos_universal.app.tar.gz.sig`]: "s",
  [`${stem}_windows_x64-setup.exe.sig`]: "s",
  [`${stem}_windows_x64.msi.sig`]: "s",
  [`${stem}_linux_amd64.AppImage.sig`]: "s",
  [`${stem}_linux_amd64.deb.sig`]: "s",
  [`${stem}_linux_x86_64.rpm.sig`]: "s",
});

describe("the update manifest", () => {
  test("names each kind of install's package, with its signature", () => {
    const m = manifestOf(
      "0.2.0",
      {
        "lenstica_0.2.0_macos_universal.app.tar.gz.sig": "mac-sig\n",
        "lenstica_0.2.0_windows_x64-setup.exe.sig": "nsis-sig",
        "lenstica_0.2.0_windows_x64.msi.sig": "msi-sig",
        "lenstica_0.2.0_linux_amd64.AppImage.sig": "appimage-sig",
        "lenstica_0.2.0_linux_amd64.deb.sig": "deb-sig",
        "lenstica_0.2.0_linux_x86_64.rpm.sig": "rpm-sig",
        "lenstica_0.2.0_macos_universal.dmg": "not a signature",
      },
      new Date("2026-12-01T00:00:00Z"),
    );
    expect(m.version).toBe("0.2.0");
    expect(m.pub_date).toBe("2026-12-01T00:00:00.000Z");
    expect(Object.keys(m.platforms).sort()).toEqual(
      [
        "darwin-aarch64-app",
        "darwin-x86_64-app",
        "linux-x86_64-appimage",
        "linux-x86_64-deb",
        "linux-x86_64-rpm",
        "windows-x86_64-msi",
        "windows-x86_64-nsis",
      ].sort(),
    );
    expect(m.platforms["darwin-aarch64-app"]).toEqual({
      url: `${REPO}/releases/download/v0.2.0/lenstica_0.2.0_macos_universal.app.tar.gz`,
      signature: "mac-sig",
    });
    expect(m.platforms["windows-x86_64-nsis"].signature).toBe("nsis-sig");
  });

  test("refuses a release with no signed packages", () => {
    expect(() => manifestOf("0.2.0", { "notes.txt.sig": "x" })).toThrow();
  });

  test("refuses a release missing any kind of install, so it isn't published half-built", () => {
    const all = everyPackage("lenstica_0.2.0");
    expect(() => manifestOf("0.2.0", all)).not.toThrow();
    for (const name of Object.keys(all)) {
      const { [name]: _, ...without } = all;
      expect(() => manifestOf("0.2.0", without)).toThrow(/No signed update package for/);
    }
    // An alpha has no .rpm.
    const { "lenstica_0.2.0_linux_x86_64.rpm.sig": _, ...alpha } = all;
    expect(() => manifestOf("0.2.0-alpha.1", alpha)).not.toThrow();
  });

  test("every URL is a download from the version's release, encoded", () => {
    fc.assert(
      fc.property(version, fc.stringMatching(/^[a-z0-9 _+.-]{1,20}$/), (v, stem) => {
        const m = manifestOf(v, { ...everyPackage("x"), [`${stem}.AppImage.sig`]: "s" });
        const { url } = m.platforms["linux-x86_64-appimage"];
        expect(url.startsWith(`${REPO}/releases/download/v${v}/`)).toBe(true);
        expect(decodeURIComponent(url.split("/").at(-1)!)).toBe(`${stem}.AppImage`);
      }),
    );
  });
});

