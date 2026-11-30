// Builds lenstica.com into dist-site/ (`bun scripts/site.ts [out]`; website.yml publishes it):
//
// - site/ as it is, with the home page's Download section filled in from the latest release on
//   GitHub (its installers, by system), or left saying none is out yet;
// - /changelog/ from CHANGELOG.md and /roadmap/ from ROADMAP.md, with the home page's header,
//   footer and styles, and a 404 page;
// - sitemap.xml listing the pages for search engines (robots.txt, in site/, points to it);
// - and checks that every link within the site leads to a page, and an anchor to a heading on it.
//
// GH_TOKEN, if set, is sent with the request for the latest release (GitHub limits requests
// without one). With no network the downloads are left out, with a warning.

import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { escape, inline, render } from "./markdown";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const API = "https://api.github.com/repos/lenstica/lenstica/releases/latest";
const REPO_API = "https://api.github.com/repos/lenstica/lenstica";
const SITE = "https://lenstica.com";

export interface Asset {
  name: string;
  browser_download_url: string;
}

export interface GitHubRelease {
  tag_name: string;
  html_url: string;
  published_at: string | null;
  assets: Asset[];
}

const ICONS = {
  macos:
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M16.37 12.6c-.02-2.3 1.88-3.4 1.96-3.46-1.07-1.56-2.73-1.78-3.32-1.8-1.41-.14-2.76.83-3.48.83-.72 0-1.83-.81-3-.79-1.55.02-2.97.9-3.77 2.28-1.6 2.79-.41 6.92 1.16 9.18.76 1.11 1.67 2.35 2.87 2.31 1.15-.05 1.58-.74 2.97-.74s1.78.74 2.99.72c1.24-.02 2.02-1.13 2.78-2.24.87-1.28 1.23-2.52 1.25-2.59-.03-.01-2.4-.92-2.41-3.67Zm-2.29-6.76c.64-.77 1.07-1.85.95-2.92-.92.04-2.03.61-2.69 1.38-.59.68-1.11 1.77-.97 2.82 1.03.08 2.07-.52 2.71-1.28Z"/></svg>',
  windows:
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 5.1 10.4 4v7.1H3V5.1Zm0 13.8L10.4 20v-7H3v5.9ZM11.3 3.9 21 2.5v8.6h-9.7V3.9Zm0 16.2 9.7 1.4v-8.5h-9.7v7.1Z"/></svg>',
  linux:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="20" height="14" x="2" y="3" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/><path d="m7 8 3 2-3 2"/><path d="M13 12h4"/></svg>',
};

/** The systems, their installers by how their names end, and what each is. */
const SYSTEMS: { os: keyof typeof ICONS; name: string; about: string; files: [string, string][] }[] = [
  { os: "macos", name: "macOS", about: "Apple silicon and Intel · macOS 11 or later", files: [["_macos_universal.dmg", "Download .dmg"]] },
  { os: "windows", name: "Windows", about: "Windows 10 or later, x64", files: [["_windows_x64-setup.exe", "Installer (.exe)"], ["_windows_x64.msi", ".msi"]] },
  { os: "linux", name: "Linux", about: "x86-64 · Ubuntu 22.04 or later, or alike", files: [["_linux_amd64.AppImage", "AppImage"], ["_linux_amd64.deb", ".deb"], ["_linux_x86_64.rpm", ".rpm"]] },
];

const plainDate = (iso: string) => new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

/** The Download section's content for `release`, or null when it has none of the installers. */
export function downloadsHtml(release: GitHubRelease): string | null {
  const version = release.tag_name.replace(/^v/, "");
  const url = (end: string) => release.assets.find((a) => a.name.endsWith(end) && !a.name.endsWith(".sig"))?.browser_download_url;
  const cards = SYSTEMS.map(({ os, name, about, files }) => {
    const links = files
      .map(([end, label], i) => {
        const href = url(end);
        return href ? `<a class="btn ${i ? "secondary" : "primary"}" href="${escape(href)}">${escape(label)}</a>` : "";
      })
      .filter(Boolean);
    if (!links.length) return "";
    return `<div class="dl" data-os="${os}"><div class="os">${ICONS[os]}${name}</div><p class="about">${escape(about)}</p><div class="files">${links.join("")}</div></div>`;
  }).filter(Boolean);
  if (!cards.length) return null;
  const date = release.published_at ? `, released ${plainDate(release.published_at)}` : "";
  return [
    `<p class="lede">Lenstica ${escape(version)}${date}. <a href="/changelog/#${escape(version)}">What's new</a></p>`,
    `<div class="downloads">${cards.join("")}</div>`,
    `<p class="note">The app updates itself, once a new release has been out for your cooldown. Every file, with its signature, is on the <a href="${escape(release.html_url)}">release page</a>.</p>`,
  ].join("\n      ");
}

/** The home page with its Download section filled in. */
export function withDownloads(index: string, downloads: string | null): string {
  if (!downloads) return index;
  const marker = /<!-- downloads:[^>]*-->[\s\S]*?<!-- \/downloads -->/;
  if (!marker.test(index)) throw new Error("site/index.html has no <!-- downloads: … --> … <!-- /downloads --> section");
  return index.replace(marker, () => downloads);
}

/** A star count as GitHub shows one: 999, 1k, 1.2k, 12k. */
export function starCount(n: number): string {
  if (n < 1000) return String(n);
  const k = n / 1000;
  return `${k < 10 ? Math.floor(k * 10) / 10 : Math.floor(k)}k`.replace(".0k", "k");
}

/** The header's GitHub link with the repository's stars after it; unchanged without a count. */
export function withStars(html: string, stars: number | null): string {
  const marker = /<!-- stars -->[\s\S]*?<!-- \/stars -->/g;
  if (!marker.test(html)) throw new Error("site/index.html has no <!-- stars --><!-- /stars --> in its header");
  if (stars === null) return html;
  const star =
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M11.48 3.5a.56.56 0 0 1 1.04 0l2.13 5.11a.56.56 0 0 0 .48.35l5.52.44a.56.56 0 0 1 .32.99l-4.2 3.6a.56.56 0 0 0-.18.56l1.28 5.39a.56.56 0 0 1-.84.61l-4.72-2.88a.56.56 0 0 0-.59 0l-4.72 2.88a.56.56 0 0 1-.84-.61l1.28-5.39a.56.56 0 0 0-.18-.56l-4.2-3.6a.56.56 0 0 1 .32-.99l5.52-.44a.56.56 0 0 0 .48-.35Z"/></svg>';
  return html.replace(
    marker,
    () => `<!-- stars --><span class="stars" title="${stars} stars on GitHub">${star}${starCount(stars)}<span class="sr-only"> stars</span></span><!-- /stars -->`,
  );
}

const BLOB = "https://github.com/lenstica/lenstica/blob/main/";

/** Markdown with links to files in the repository (`docs/x.md`, `../SPEC.md#8`) made links to them on GitHub. */
export function repositoryLinks(markdown: string): string {
  return markdown.replace(/\]\((?!https?:|mailto:|\/|#)(?:\.\/)?([^)\s]+)\)/g, (_, path: string) => `](${BLOB}${path.replace(/^(\.\.\/)+/, "")})`);
}

/** The picture shown when a page is shared, from assets/social/card.html (scripts/social-card.ts). */
const CARD = { url: `${SITE}/social-card.png`, width: 1280, height: 640, alt: "Lenstica: security monitoring for your development machine" };

/** What a page needs in its head to be found and shared: its address, and its card in Open Graph's
    terms (which X reads too). A page that shouldn't be found, such as the 404 page, says so. */
export function headTags({ path, title, description, index = true }: { path: string; title: string; description: string; index?: boolean }): string {
  const url = `${SITE}${path}`;
  return [
    `<meta name="description" content="${escape(description)}">`,
    index ? `<link rel="canonical" href="${url}">` : `<meta name="robots" content="noindex">`,
    `<meta property="og:type" content="website">`,
    `<meta property="og:site_name" content="Lenstica">`,
    `<meta property="og:url" content="${url}">`,
    `<meta property="og:title" content="${escape(title)}">`,
    `<meta property="og:description" content="${escape(description)}">`,
    `<meta property="og:image" content="${CARD.url}">`,
    `<meta property="og:image:width" content="${CARD.width}">`,
    `<meta property="og:image:height" content="${CARD.height}">`,
    `<meta property="og:image:alt" content="${escape(CARD.alt)}">`,
    `<meta name="twitter:card" content="summary_large_image">`,
  ].join("\n");
}

/** The sitemap for search engines: each page's address, in order. */
export function sitemap(paths: string[]): string {
  const urls = paths.map((path) => `  <url><loc>${escape(`${SITE}${path}`)}</loc></url>`).join("\n");
  return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`;
}

/** Each ROADMAP.md section, as the roadmap page shows it, left to right: from planned to complete. */
const STAGES = [
  { status: "planned", title: "Planned", sections: ["Next", "Later"] },
  { status: "working", title: "Working on", sections: ["Now"] },
  { status: "complete", title: "Complete", sections: ["Done"] },
] as const;

/**
 * The roadmap page's body from ROADMAP.md: its introduction, then a board of three columns,
 * Planned, Working on and Complete, with a card for every item. Items are one line each,
 * `- **Title.** What it is.`; anything else, or a section the page doesn't know, fails the build
 * rather than drop off the page.
 */
export function roadmapHtml(markdown: string): string {
  const text = markdown.replace(/\r\n?/g, "\n").replace(/<!--[\s\S]*?-->\n?/g, "").replace(/^# .*\n/, "");
  const first = text.search(/^## /m);
  const intro = first < 0 ? text : text.slice(0, first);
  const items = new Map<string, { title: string; about: string }[]>();
  for (const part of first < 0 ? [] : text.slice(first).split(/^(?=## )/m)) {
    const [heading, ...lines] = part.split("\n");
    const section = heading.slice(3).trim();
    if (!STAGES.some((s) => (s.sections as readonly string[]).includes(section))) {
      throw new Error(`ROADMAP.md: the roadmap page has no place for "## ${section}"`);
    }
    const list = lines
      .filter((l) => l.trim())
      .map((line) => {
        const item = /^- \*\*(.+?)[.:]?\*\*\s*(.*)$/.exec(line);
        if (!item) throw new Error(`ROADMAP.md: under "## ${section}", "${line}" isn't "- **Title.** What it is."`);
        return { title: item[1], about: item[2] };
      });
    items.set(section, list);
  }
  const columns = STAGES.map(({ status, title, sections }) => {
    const cards = sections
      .flatMap((s) => items.get(s) ?? [])
      .map((c) => `<li class="card"><h3>${inline(c.title)}</h3>${c.about ? `<p>${inline(c.about)}</p>` : ""}</li>`);
    return `<div class="column ${status}">\n<h2 id="${status}"><span class="stage-dot"></span>${escape(title)} <span class="count">${cards.length}</span></h2>\n<ul class="roadmap" aria-labelledby="${status}">\n${cards.join("\n")}\n</ul>\n</div>`;
  });
  return `<div class="prose">\n${render(repositoryLinks(intro))}\n</div>\n<div class="board">\n${columns.join("\n")}\n</div>`;
}

/** A page written in Markdown, with the home page's head, header and footer around it. */
export function page(
  index: string,
  {
    path,
    title,
    description,
    markdown,
    html,
    indexed = true,
  }: { path: string; title: string; description: string; markdown: string; html?: (markdown: string) => string; indexed?: boolean },
): string {
  const part = (pattern: RegExp, what: string) => {
    const found = pattern.exec(index)?.[0];
    if (!found) throw new Error(`site/index.html has no ${what}`);
    return found;
  };
  const header = part(/<header>[\s\S]*?<\/header>/, "<header>");
  const footer = part(/<footer>[\s\S]*?<\/footer>/, "<footer>");
  // Markdown pages' own first heading is the page's title; the rest follows. Links to files in
  // the repository (`docs/releasing.md`) go to them on GitHub.
  // A page with its own layout (the roadmap) makes its body from the Markdown itself.
  const body = html ? html(markdown) : `<div class="prose">\n${render(repositoryLinks(markdown.replace(/^# .*\n/, "")))}\n</div>`;
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)} · Lenstica</title>
${headTags({ path, title: `${title} · Lenstica`, description, index: indexed })}
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/icon-256.png">
<meta name="theme-color" content="#f3f3f5" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#1c1c1e" media="(prefers-color-scheme: dark)">
<meta name="color-scheme" content="light dark">
<link rel="stylesheet" href="/style.css">
<script src="/mark.js" defer></script>
</head>
<body>

${header}

<main class="page">
  <div class="wrap">
    <h1>${escape(title)}</h1>
${body}
  </div>
</main>

${footer}
</body>
</html>
`;
}

/** Every page in `dir` (`/`, `/changelog/`) and its HTML. */
function pages(dir: string): Map<string, string> {
  const found = new Map<string, string>();
  const walk = (at: string) => {
    for (const name of readdirSync(at)) {
      const path = join(at, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (name.endsWith(".html")) found.set(`/${relative(dir, path).replace(/\\/g, "/").replace(/index\.html$/, "")}`, readFileSync(path, "utf8"));
    }
  };
  walk(dir);
  return found;
}

/**
 * Links within the site that lead nowhere: to a page or file that isn't there, or to an anchor
 * no element on its page has. `files` are the other files' paths (`/style.css`).
 */
export function brokenLinks(pages: Map<string, string>, files: Set<string>): string[] {
  const ids = (html: string) => new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
  const broken: string[] = [];
  for (const [from, html] of pages) {
    for (const [, href] of html.matchAll(/\s(?:href|src)="([^"]+)"/g)) {
      if (/^(https?:|mailto:|data:)/.test(href)) continue;
      const [withQuery, anchor] = href.split("#");
      const path = withQuery.split("?")[0];
      const target = path === "" ? from : path.startsWith("/") ? path : new URL(path, `https://x${from}`).pathname;
      const html = pages.get(target) ?? pages.get(`${target}/`);
      if (!html && !files.has(target)) broken.push(`${from}: ${href} (no ${target})`);
      else if (anchor && html && !ids(html).has(decodeURIComponent(anchor))) broken.push(`${from}: ${href} (no #${anchor} there)`);
    }
  }
  return broken;
}

async function latestRelease(): Promise<GitHubRelease | null> {
  const headers: Record<string, string> = { Accept: "application/vnd.github+json", "User-Agent": "lenstica-site" };
  if (process.env.GH_TOKEN) headers.Authorization = `Bearer ${process.env.GH_TOKEN}`;
  try {
    const response = await fetch(API, { headers });
    if (response.status === 404) return null;
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
    return (await response.json()) as GitHubRelease;
  } catch (e) {
    // On GitHub Actions a failed lookup fails the build, rather than publish a page without downloads.
    if (process.env.CI) throw e;
    console.warn(`The latest release couldn't be read (${e}); the downloads are left out.`);
    return null;
  }
}

/** `html` with its links to `/style.css` and `/mark.js` stamped with their contents'
    hashes (`/style.css?v=3f9a…`): a browser that has an older copy cached fetches the
    new one along with the page, instead of pairing the new page with old styles. */
export function fingerprinted(html: string, versions: Record<string, string>): string {
  return html.replace(/(href|src)="(\/[^"?#]+)"/g, (whole, attr: string, path: string) =>
    versions[path] ? `${attr}="${path}?v=${versions[path]}"` : whole,
  );
}

/** A file's fingerprint: the first 10 hex digits of its SHA-256. */
export function fingerprint(content: string | Buffer): string {
  return createHash("sha256").update(content).digest("hex").slice(0, 10);
}

/** How many stars the repository has; null when GitHub can't be asked (offline). */
async function repositoryStars(): Promise<number | null> {
  const headers: Record<string, string> = { Accept: "application/vnd.github+json", "User-Agent": "lenstica-site" };
  if (process.env.GH_TOKEN) headers.Authorization = `Bearer ${process.env.GH_TOKEN}`;
  try {
    const response = await fetch(REPO_API, { headers });
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
    return ((await response.json()) as { stargazers_count: number }).stargazers_count;
  } catch (e) {
    console.warn(`The star count couldn't be read (${e}); the header leaves it out.`);
    return null;
  }
}

async function build(out: string) {
  rmSync(out, { recursive: true, force: true });
  cpSync(join(root, "site"), out, { recursive: true });
  // The header, stars and all, is the same on every page.
  const [release, stars] = await Promise.all([latestRelease(), repositoryStars()]);
  const index = withStars(readFileSync(join(out, "index.html"), "utf8"), stars);
  const downloads = release && downloadsHtml(release);
  writeFileSync(join(out, "index.html"), withDownloads(index, downloads));
  console.log(downloads ? `Downloads: Lenstica ${release!.tag_name}` : "Downloads: none yet; the page says so");
  if (stars !== null) console.log(`Stars: ${stars}`);

  const markdownPages = [
    { file: "CHANGELOG.md", path: "/changelog/", title: "Changelog", description: "What changed in each release of Lenstica." },
    { file: "ROADMAP.md", path: "/roadmap/", title: "Roadmap", description: "What's complete in Lenstica, what's being built and what's planned.", html: roadmapHtml },
  ];
  for (const { file, path, title, description, html } of markdownPages) {
    const markdown = existsSync(join(root, file)) ? readFileSync(join(root, file), "utf8") : `# ${title}\n\nNothing here yet.\n`;
    mkdirSync(join(out, path), { recursive: true });
    writeFileSync(join(out, path, "index.html"), page(index, { path, title, description, markdown, html }));
  }
  // GitHub Pages serves 404.html for an address with no page; its links are from the root.
  const missing = "# Page not found\n\nThere's no page at this address. The [home page](/) has what Lenstica does and its [downloads](/#download); the [changelog](/changelog/) has every release.\n";
  writeFileSync(join(out, "404.html"), page(index, { path: "/404.html", title: "Page not found", description: "There's no page at this address.", markdown: missing, indexed: false }));
  writeFileSync(join(out, "sitemap.xml"), sitemap(["/", ...markdownPages.map((p) => p.path)]));

  // Every page asks for this version of the styles and the script.
  const versions = Object.fromEntries(["/style.css", "/mark.js"].map((f) => [f, fingerprint(readFileSync(join(out, f)))]));
  for (const [path] of pages(out)) {
    const file = join(out, path.endsWith("/") ? `${path}index.html` : path);
    writeFileSync(file, fingerprinted(readFileSync(file, "utf8"), versions));
  }

  const all = pages(out);
  const files = new Set<string>();
  const walk = (at: string) =>
    readdirSync(at).forEach((name) => {
      const path = join(at, name);
      if (statSync(path).isDirectory()) walk(path);
      else files.add(`/${relative(out, path).replace(/\\/g, "/")}`);
    });
  walk(out);
  const broken = brokenLinks(all, files);
  if (broken.length) {
    console.error(`Links that lead nowhere:\n${broken.join("\n")}`);
    process.exit(1);
  }
  console.log(`Built ${all.size} pages into ${relative(root, out) || out}`);
}

if (import.meta.main) await build(join(root, process.argv[2] ?? "dist-site"));
