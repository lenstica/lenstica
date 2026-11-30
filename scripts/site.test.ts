// The website's build: its Markdown renderer, the downloads, the pages and the link check.
// Examples, and properties over generated text (fast-check). `bun test scripts`.
import { describe, expect, test } from "bun:test";
import fc from "fast-check";
import { escape, inline, render, slug } from "./markdown";
import { brokenLinks, downloadsHtml, page, repositoryLinks, withDownloads, type GitHubRelease } from "./site";

const OUR_TAGS = /<\/?(?:p|h[1-4]|ul|ol|li|a|strong|em|code|pre|blockquote|hr)(?:\s[^<>]*)?>/g;

describe("markdown", () => {
  test("blocks", () => {
    expect(render("# Title\n\nSome *text* and **bold**.\n\n- one\n- two\n  continued\n\n1. first\n2. second")).toBe(
      [
        '<h1 id="title">Title</h1>',
        "<p>Some <em>text</em> and <strong>bold</strong>.</p>",
        "<ul><li>one</li><li>two continued</li></ul>",
        "<ol><li>first</li><li>second</li></ol>",
      ].join("\n"),
    );
    expect(render("```sh\nlenstica apply <x>\n```")).toBe('<pre><code class="language-sh">lenstica apply &lt;x&gt;</code></pre>');
    expect(render("> quoted\n> more")).toBe("<blockquote><p>quoted more</p></blockquote>");
    expect(render("---")).toBe("<hr>");
  });

  test("a changelog's version heading is known by its version", () => {
    expect(render("## [0.2.0](https://example.com/compare) (2026-12-01)")).toBe(
      '<h2 id="0.2.0"><a href="https://example.com/compare">0.2.0</a> (2026-12-01)</h2>',
    );
  });

  test("headings get unique ids", () => {
    expect(render("## Fixes\n\n## Fixes")).toBe('<h2 id="fixes">Fixes</h2>\n<h2 id="fixes-1">Fixes</h2>');
    expect(slug("**Releases** and `updates`!")).toBe("releases-and-updates");
  });

  test("inline: code is kept as written, links only to web pages", () => {
    expect(inline("run `a **b** <c>` now")).toBe("run <code>a **b** &lt;c&gt;</code> now");
    expect(inline("[site](https://lenstica.com) [x](javascript:alert(1))")).toBe(
      '<a href="https://lenstica.com">site</a> [x](javascript:alert(1))',
    );
    expect(inline("2 * 3 * 4 and snake_case_name")).toBe("2 * 3 * 4 and snake_case_name");
  });

  test("never panics, and nothing in the text becomes HTML", () => {
    const text = fc.string({ unit: fc.constantFrom(..."ab <>&\"'`*_-#>[]()/:.1\n".split("")), maxLength: 200 });
    fc.assert(
      fc.property(text, (md) => {
        const html = render(md);
        // Take out the tags the renderer writes: no other `<` or `>` is left.
        const left = html.replace(OUR_TAGS, "");
        expect(left).not.toMatch(/[<>]/);
        expect(html).not.toMatch(/<a href="javascript:/i);
      }),
    );
  });

  test("every word of the text is on the page", () => {
    const words = fc.array(fc.stringMatching(/^[A-Za-z0-9]{1,10}$/), { minLength: 1, maxLength: 20 });
    const lines = fc.array(fc.tuple(fc.constantFrom("", "# ", "## ", "- ", "1. ", "> "), words), { maxLength: 8 });
    fc.assert(
      fc.property(lines, (ls) => {
        const md = ls.map(([prefix, ws]) => prefix + ws.join(" ")).join("\n\n");
        const text = render(md).replace(OUR_TAGS, " ");
        for (const [, ws] of ls) for (const w of ws) expect(text).toContain(w);
      }),
    );
  });

  test("ids are unique on any page", () => {
    const headings = fc.array(fc.stringMatching(/^[A-Za-z ]{1,12}$/), { maxLength: 10 });
    fc.assert(
      fc.property(headings, (hs) => {
        const ids = [...render(hs.map((h) => `## ${h}`).join("\n")).matchAll(/id="([^"]+)"/g)].map((m) => m[1]);
        expect(new Set(ids).size).toBe(ids.length);
      }),
    );
  });

  test("escape covers what HTML gives meaning to", () => {
    expect(escape(`<a href="x">&</a>`)).toBe("&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;");
  });
});

const asset = (name: string) => ({ name, browser_download_url: `https://github.com/olekslitus/lenstica/releases/download/v0.2.0/${name}` });
const release = (names: string[]): GitHubRelease => ({
  tag_name: "v0.2.0",
  html_url: "https://github.com/olekslitus/lenstica/releases/tag/v0.2.0",
  published_at: "2026-12-01T10:00:00Z",
  assets: names.map(asset),
});

describe("downloads", () => {
  test("a card for each system with its installers, the first one primary", () => {
    const html = downloadsHtml(
      release([
        "lenstica_0.2.0_macos_universal.dmg",
        "lenstica_0.2.0_macos_universal.app.tar.gz",
        "lenstica_0.2.0_macos_universal.app.tar.gz.sig",
        "lenstica_0.2.0_windows_x64-setup.exe",
        "lenstica_0.2.0_windows_x64-setup.exe.sig",
        "lenstica_0.2.0_windows_x64.msi",
        "lenstica_0.2.0_linux_amd64.AppImage",
        "lenstica_0.2.0_linux_amd64.deb",
        "lenstica_0.2.0_linux_x86_64.rpm",
        "latest.json",
      ]),
    )!;
    expect(html).toContain("Lenstica 0.2.0, released 1 December 2026.");
    expect(html).toContain('href="/changelog/#0.2.0"');
    for (const os of ["macos", "windows", "linux"]) expect(html).toContain(`data-os="${os}"`);
    expect(html).toContain('class="btn primary" href="https://github.com/olekslitus/lenstica/releases/download/v0.2.0/lenstica_0.2.0_macos_universal.dmg"');
    expect(html).toContain('class="btn secondary" href="https://github.com/olekslitus/lenstica/releases/download/v0.2.0/lenstica_0.2.0_windows_x64.msi"');
    // Signatures and the update manifest aren't downloads for people.
    expect(html).not.toContain(".sig");
    expect(html).not.toContain("latest.json");
  });

  test("a system without installers has no card; a release without any, no section", () => {
    const html = downloadsHtml(release(["lenstica_0.2.0_linux_amd64.deb"]))!;
    expect(html).toContain('data-os="linux"');
    expect(html).not.toContain('data-os="macos"');
    expect(downloadsHtml(release(["latest.json"]))).toBeNull();
  });

  test("they replace what the home page says until there's a release", () => {
    const index = "<main><!-- downloads: here --><p>none yet</p><!-- /downloads --></main>";
    expect(withDownloads(index, "<b>$& $1</b>")).toBe("<main><b>$& $1</b></main>");
    expect(withDownloads(index, null)).toBe(index);
    expect(() => withDownloads("<main></main>", "<b></b>")).toThrow();
  });
});

describe("pages", () => {
  const index = '<html><header><a href="/">Lenstica</a></header><main></main><footer><a href="/roadmap/">Roadmap</a></footer></html>';

  test("a Markdown page has the home page's header and footer, and its title once", () => {
    const html = page(index, { path: "/roadmap/", title: "Roadmap", description: "What's next & why", markdown: "# Roadmap\n\n## Now\n\n- a" });
    expect(html).toContain('<header><a href="/">Lenstica</a></header>');
    expect(html).toContain('<footer><a href="/roadmap/">Roadmap</a></footer>');
    expect(html).toContain('<link rel="canonical" href="https://lenstica.com/roadmap/">');
    expect(html).toContain(`content="What's next &amp; why"`);
    expect(html.match(/<h1>/g)).toHaveLength(1);
    expect(html).toContain('<h2 id="now">Now</h2>');
  });

  test("links to files in the repository go to GitHub", () => {
    expect(repositoryLinks("[a](docs/releasing.md) [b](../SPEC.md#8) [c](./x.md) [d](https://e.com) [e](/changelog/) [f](#now)")).toBe(
      "[a](https://github.com/olekslitus/lenstica/blob/main/docs/releasing.md) [b](https://github.com/olekslitus/lenstica/blob/main/SPEC.md#8) [c](https://github.com/olekslitus/lenstica/blob/main/x.md) [d](https://e.com) [e](/changelog/) [f](#now)",
    );
  });

  test("broken links are found, working ones aren't", () => {
    const pages = new Map([
      ["/", '<a href="/changelog/#0.2.0">new</a> <a href="#download">d</a> <section id="download"></section> <img src="/icon.svg">'],
      ["/changelog/", '<h2 id="0.2.0"></h2> <a href="/roadmap/">r</a> <a href="/#nope">x</a> <a href="https://github.com">g</a>'],
    ]);
    expect(brokenLinks(pages, new Set(["/icon.svg"]))).toEqual(["/changelog/: /roadmap/ (no /roadmap/)", "/changelog/: /#nope (no #nope there)"]);
  });
});
