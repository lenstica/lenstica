// The website's build: its Markdown renderer, the downloads, the pages and the link check.
// Examples, and properties over generated text (fast-check). `bun test scripts`.
import { describe, expect, test } from "bun:test";
import fc from "fast-check";
import { escape, inline, render, safeUrl, slug } from "./markdown";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { brokenLinks, downloadsHtml, fingerprint, fingerprinted, headTags, page, repositoryLinks, roadmapHtml, sitemap, starCount, withDownloads, withStars, type GitHubRelease } from "./site";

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
    expect(render("## [0.1.0-alpha.1](https://example.com/tag) (2026-11-30)")).toBe(
      '<h2 id="0.1.0-alpha.1"><a href="https://example.com/tag">0.1.0-alpha.1</a> (2026-11-30)</h2>',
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

const asset = (name: string) => ({ name, browser_download_url: `https://github.com/lenstica/lenstica/releases/download/v0.2.0/${name}` });
const release = (names: string[]): GitHubRelease => ({
  tag_name: "v0.2.0",
  html_url: "https://github.com/lenstica/lenstica/releases/tag/v0.2.0",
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
    expect(html).toContain('class="btn primary" href="https://github.com/lenstica/lenstica/releases/download/v0.2.0/lenstica_0.2.0_macos_universal.dmg"');
    expect(html).toContain('class="btn secondary" href="https://github.com/lenstica/lenstica/releases/download/v0.2.0/lenstica_0.2.0_windows_x64.msi"');
    // Only the Windows app opens with a warning.
    expect(html.match(/Run anyway/g)).toHaveLength(1);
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

  describe("the roadmap", () => {
    const roadmap = [
      "# Roadmap",
      "",
      "Ideas are welcome.",
      "",
      "<!-- a note for whoever edits it -->",
      "",
      "## Now",
      "",
      "- **Signing.** A signed app.",
      "",
      "## Next",
      "",
      "- **Startup items.** What starts at login.",
      "",
      "## Later",
      "",
      "- **A registry:** to share lenses, `lenstica lens`.",
      "",
      "## Done",
      "",
      "- **Lenses.** Packages & <secrets>.",
      "",
    ].join("\n");

    test("is a board: Planned (Next then Later), Working on, Complete, a card per item", () => {
      const html = roadmapHtml(roadmap);
      const columns = [...html.matchAll(/<h2 id="(\w+)">.*?<span class="count">(\d+)<\/span><\/h2>/g)].map((m) => [m[1], Number(m[2])]);
      expect(columns).toEqual([
        ["planned", 2],
        ["working", 1],
        ["complete", 1],
      ]);
      expect(html.indexOf("Startup items")).toBeLessThan(html.indexOf("A registry"));
      expect(html).toContain('<li class="card"><h3>Lenses</h3><p>Packages &amp; &lt;secrets&gt;.</p></li>');
      expect(html).toContain("<h3>A registry</h3><p>to share lenses, <code>lenstica lens</code>.</p>");
      expect(html).toContain("<p>Ideas are welcome.</p>");
      expect(html).not.toContain("note for whoever");
    });

    test("a column with nothing in it still shows, empty", () => {
      expect(roadmapHtml("# Roadmap\n\n## Done\n\n- **A.** B.\n")).toContain('<h2 id="working"><span class="stage-dot"></span>Working on <span class="count">0</span></h2>');
    });

    test("an item or a section the page can't show fails the build", () => {
      expect(() => roadmapHtml("# Roadmap\n\n## Now\n\n- Signing, with no title\n")).toThrow(/isn't/);
      expect(() => roadmapHtml("# Roadmap\n\n## Someday\n\n- **A.** B.\n")).toThrow(/no place/);
    });

    test("ROADMAP.md itself makes a board", () => {
      const html = roadmapHtml(readFileSync(join(import.meta.dir, "..", "ROADMAP.md"), "utf8"));
      expect(html.match(/<li class="card">/g)!.length).toBeGreaterThan(5);
    });
  });

  test("links to files in the repository go to GitHub", () => {
    expect(repositoryLinks("[a](docs/releasing.md) [b](../SPEC.md#8) [c](./x.md) [d](https://e.com) [e](/changelog/) [f](#now)")).toBe(
      "[a](https://github.com/lenstica/lenstica/blob/main/docs/releasing.md) [b](https://github.com/lenstica/lenstica/blob/main/SPEC.md#8) [c](https://github.com/lenstica/lenstica/blob/main/x.md) [d](https://e.com) [e](/changelog/) [f](#now)",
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

/** The value of `<meta name|property="key" content="…">` in a page's head. */
const meta = (html: string, key: string) => new RegExp(`<meta (?:name|property)="${key}" content="([^"]*)"`).exec(html)?.[1];

describe("search and sharing", () => {
  const site = join(import.meta.dir, "..", "site");
  const home = readFileSync(join(site, "index.html"), "utf8");

  test("the home page can be found and shared: title, description, address, card", () => {
    const title = /<title>([^<]+)<\/title>/.exec(home)?.[1] ?? "";
    expect(title.length).toBeGreaterThan(10);
    // Search results cut a title at about 60 characters and a description at about 160.
    expect(title.length).toBeLessThanOrEqual(60);
    const description = meta(home, "description") ?? "";
    expect(description.length).toBeGreaterThan(50);
    expect(description.length).toBeLessThanOrEqual(160);
    expect(home).toContain('<link rel="canonical" href="https://lenstica.com/">');
    expect(meta(home, "og:url")).toBe("https://lenstica.com/");
    expect(meta(home, "twitter:card")).toBe("summary_large_image");
    for (const key of ["og:title", "og:description", "og:image:alt", "og:site_name"]) expect(meta(home, key)).toBeTruthy();
  });

  test("the card it shares is in the site, at the size it says", () => {
    const image = meta(home, "og:image") ?? "";
    expect(image).toStartWith("https://lenstica.com/");
    const file = join(site, image.replace("https://lenstica.com/", ""));
    expect(existsSync(file)).toBe(true);
    // A PNG's width and height are in its header, at bytes 16 and 20.
    const png = readFileSync(file);
    expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual([Number(meta(home, "og:image:width")), Number(meta(home, "og:image:height"))]);
    // GitHub's social preview takes up to 1 MB.
    expect(png.length).toBeLessThan(1_000_000);
  });

  test("its structured data is valid JSON describing the app", () => {
    const json = /<script type="application\/ld\+json">([\s\S]*?)<\/script>/.exec(home)?.[1];
    expect(json).toBeDefined();
    const data = JSON.parse(json!);
    expect(data["@type"]).toBe("SoftwareApplication");
    expect(data.name).toBe("Lenstica");
    for (const key of ["description", "url", "applicationCategory", "operatingSystem", "downloadUrl"]) expect(data[key]).toBeTruthy();
  });

  test("robots.txt lets everything be read and names the sitemap", () => {
    const robots = readFileSync(join(site, "robots.txt"), "utf8");
    expect(robots).toContain("User-agent: *");
    expect(robots).not.toMatch(/^Disallow: \/\s*$/m);
    expect(robots).toContain("Sitemap: https://lenstica.com/sitemap.xml");
  });

  test("a Markdown page has its own address and the same card", () => {
    const html = page("<header></header><footer></footer>", { path: "/changelog/", title: "Changelog", description: "Every release", markdown: "# Changelog" });
    expect(meta(html, "og:url")).toBe("https://lenstica.com/changelog/");
    expect(meta(html, "og:title")).toBe("Changelog · Lenstica");
    expect(meta(html, "og:image")).toBe(meta(home, "og:image"));
    expect(html).not.toContain("noindex");
  });

  test("a page kept out of search says so, and has no canonical address", () => {
    const tags = headTags({ path: "/404.html", title: "Page not found", description: "x", index: false });
    expect(tags).toContain('<meta name="robots" content="noindex">');
    expect(tags).not.toContain("canonical");
  });

  test("tags are escaped, whatever the title and description", () => {
    fc.assert(
      fc.property(fc.string(), fc.string(), (title, description) => {
        const tags = headTags({ path: "/", title, description });
        // Every tag is still a single, whole meta or link tag.
        for (const line of tags.split("\n")) expect(line).toMatch(/^<(meta|link) [^<>]*>$/);
        expect(meta(tags, "og:title")).toBe(escape(title));
        expect(meta(tags, "description")).toBe(escape(description));
      }),
    );
  });

  test("the sitemap lists each page's full address, in order", () => {
    const xml = sitemap(["/", "/changelog/", "/roadmap/"]);
    expect(xml).toStartWith('<?xml version="1.0" encoding="UTF-8"?>');
    expect([...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1])).toEqual([
      "https://lenstica.com/",
      "https://lenstica.com/changelog/",
      "https://lenstica.com/roadmap/",
    ]);
  });
});

describe("stars", () => {
  test("counted as GitHub shows them", () => {
    expect([0, 7, 999, 1000, 1049, 1250, 9999, 12_400, 120_000].map(starCount)).toEqual(["0", "7", "999", "1k", "1k", "1.2k", "9.9k", "12k", "120k"]);
  });

  test("a count is never longer than four characters, and never rounds up", () => {
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 999_999 }), (n) => {
        const shown = starCount(n);
        expect(shown.length).toBeLessThanOrEqual(4);
        const value = shown.endsWith("k") ? Number(shown.slice(0, -1)) * 1000 : Number(shown);
        expect(value).toBeLessThanOrEqual(n);
      }),
    );
  });

  test("they follow GitHub's logo in the header, named for what they are", () => {
    const header = '<a class="github" href="https://github.com/lenstica/lenstica" aria-label="Lenstica on GitHub" title="Lenstica on GitHub"><svg></svg><!-- stars --><!-- /stars --></a>';
    const filled = withStars(header, 1250);
    expect(filled).toContain('<span class="stars" aria-hidden="true">1.2k</span>');
    expect(filled).toContain('aria-label="Lenstica on GitHub, 1250 stars" title="Lenstica on GitHub, 1250 stars"');
    expect(withStars(header, 1)).toContain('aria-label="Lenstica on GitHub, 1 star"');
    // Filling again replaces the count rather than adding one.
    expect(withStars(filled, 3).match(/class="stars"/g)).toHaveLength(1);
    expect(withStars(filled, 3)).toContain('aria-label="Lenstica on GitHub, 3 stars"');
    expect(withStars(header, null)).toBe(header);
    expect(() => withStars("<nav></nav>", 3)).toThrow();
  });

  test("the home page has the place for them", () => {
    const home = readFileSync(join(import.meta.dir, "..", "site", "index.html"), "utf8");
    expect(home).toContain("<!-- stars --><!-- /stars -->");
  });
});

describe("cache", () => {
  test("styles and script are asked for by their version", () => {
    const html = '<link rel="stylesheet" href="/style.css"><script src="/mark.js" defer></script><link rel="icon" href="/icon.svg"><a href="https://x.com/style.css">x</a>';
    const out = fingerprinted(html, { "/style.css": "aaaa", "/mark.js": "bbbb" });
    expect(out).toContain('href="/style.css?v=aaaa"');
    expect(out).toContain('src="/mark.js?v=bbbb"');
    // Other files, and other sites, as they were.
    expect(out).toContain('href="/icon.svg"');
    expect(out).toContain('href="https://x.com/style.css"');
  });

  test("a version changes with the file, and only then", () => {
    fc.assert(
      fc.property(fc.string(), fc.string(), (a, b) => {
        expect(fingerprint(a)).toMatch(/^[0-9a-f]{10}$/);
        expect(fingerprint(a)).toBe(fingerprint(a));
        if (a !== b) expect(fingerprint(a)).not.toBe(fingerprint(b));
      }),
    );
  });

  test("a link with a version still leads to its file", () => {
    const pages = new Map([["/", '<link href="/style.css?v=aaaa"><a href="/roadmap/?x=1#now">r</a>'], ["/roadmap/", '<h2 id="now"></h2>']]);
    expect(brokenLinks(pages, new Set(["/style.css"]))).toEqual([]);
  });
});

describe("links", () => {
  test("only web, mail and the site's own paths become links", () => {
    for (const ok of ["https://lenstica.com", "http://x.io/a", "mailto:a@b.c", "/changelog/", "#now", "docs/releasing.md", "../SPEC.md#8", "./x.md", "a/b:c"]) {
      expect(safeUrl(ok)).toBe(true);
    }
    for (const bad of ["javascript:alert(1)", " JavaScript:x", "data:text/html;base64,PHNjcmlwdD4=", "vbscript:msgbox", "file:///etc/passwd", "x:y"]) {
      expect(safeUrl(bad)).toBe(false);
      expect(inline(`[x](${bad.trim()})`)).not.toContain("<a ");
    }
  });

  test("no scheme but http(s) and mailto ever becomes a link", () => {
    fc.assert(
      fc.property(fc.stringMatching(/^[a-z][a-z0-9+.-]{0,10}$/), fc.string(), (scheme, rest) => {
        fc.pre(!["http", "https", "mailto"].includes(scheme));
        const html = inline(`[x](${scheme}:${rest.replace(/[\s)]/g, "")})`);
        expect(html).not.toContain("<a ");
      }),
    );
  });
});
