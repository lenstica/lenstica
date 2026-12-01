// Markdown to HTML for the website's pages written in Markdown (CHANGELOG.md, ROADMAP.md): the
// parts of Markdown those use, and nothing else, so the site needs no dependency to build.
//
// Blocks: headings (#–####), paragraphs, lists (`-` and `1.`, one level, continued by indented
// lines), fenced code, quotes (`>`) and rules (`---`). Inline: `code`, [links](url), **bold** and
// *emphasis*. Text is escaped first, so nothing in it becomes HTML.

export const escape = (text: string) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");

/** Only links to web pages, mail or this site: an absolute http(s) or mailto link, or a
    path with no scheme (nothing before a first `:` that isn't in a path, a query or a
    fragment). Anything else (`javascript:`, `data:`, `vbscript:`) is left as text. */
export function safeUrl(raw: string): boolean {
  const url = raw.trim();
  if (/^(https?:\/\/|mailto:)/i.test(url)) return true;
  const scheme = url.indexOf(":");
  const pathEnd = url.search(/[/?#]/);
  return scheme === -1 || (pathEnd !== -1 && pathEnd < scheme);
}

/** Inline Markdown in one block's text. */
export function inline(text: string): string {
  // Code spans first, kept as they are; the rest is formatted.
  return text
    .split(/(`[^`]+`)/)
    .map((part, i) => (i % 2 ? `<code>${escape(part.slice(1, -1))}</code>` : formatted(part)))
    .join("");
}

function formatted(text: string): string {
  let html = escape(text);
  html = html.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (whole, label: string, url: string) => {
    const raw = url.replaceAll("&amp;", "&");
    return safeUrl(raw) ? `<a href="${url}">${label}</a>` : whole;
  });
  html = html.replace(/\*\*(?=\S)(.+?)(?<=\S)\*\*/g, "<strong>$1</strong>");
  html = html.replace(/(^|[^*\w])\*(?=\S)([^*]+?)(?<=\S)\*(?![*\w])/g, "$1<em>$2</em>");
  return html;
}

/** A heading's id: its words, lower case, joined by dashes (a version keeps its dots). */
export function slug(text: string): string {
  return (
    text
      .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
      .replace(/[`*]/g, "")
      .toLowerCase()
      .replace(/[^\p{L}\p{N}.]+/gu, "-")
      .replace(/^-+|-+$/g, "") || "section"
  );
}

/** A changelog's version heading, `[0.2.0](…) (2026-12-01)`, is known by its version. */
const VERSION_HEADING = /^\[(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)\]/;

export function render(markdown: string): string {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const out: string[] = [];
  const ids = new Map<string, number>();
  const unique = (id: string) => {
    const seen = ids.get(id) ?? 0;
    ids.set(id, seen + 1);
    return seen ? `${id}-${seen}` : id;
  };
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = /^```(\w*)\s*$/.exec(line);
    if (fence) {
      const code: string[] = [];
      i++;
      while (i < lines.length && !/^```\s*$/.test(lines[i])) code.push(lines[i++]);
      i++;
      out.push(`<pre><code${fence[1] ? ` class="language-${fence[1]}"` : ""}>${escape(code.join("\n"))}</code></pre>`);
      continue;
    }
    const heading = /^(#{1,4})\s+(.*?)\s*#*\s*$/.exec(line);
    if (heading) {
      const level = heading[1].length;
      const text = heading[2];
      const id = unique(VERSION_HEADING.exec(text)?.[1] ?? slug(text));
      out.push(`<h${level} id="${escape(id)}">${inline(text)}</h${level}>`);
      i++;
      continue;
    }
    if (/^(-{3,}|\*{3,})\s*$/.test(line)) {
      out.push("<hr>");
      i++;
      continue;
    }
    if (/^>\s?/.test(line)) {
      const quoted: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) quoted.push(lines[i++].replace(/^>\s?/, ""));
      out.push(`<blockquote>${render(quoted.join("\n"))}</blockquote>`);
      continue;
    }
    const item = /^(\s*)([-*]|\d+\.)\s+/.exec(line);
    if (item) {
      const ordered = /\d/.test(item[2]);
      const items: string[] = [];
      while (i < lines.length) {
        const start = /^\s*([-*]|\d+\.)\s+(.*)$/.exec(lines[i]);
        if (!start || /\d/.test(start[1]) !== ordered) break;
        let text = start[2];
        i++;
        // Indented lines carry on the item.
        while (i < lines.length && /^\s{2,}\S/.test(lines[i]) && !/^\s*([-*]|\d+\.)\s+/.test(lines[i])) text += ` ${lines[i++].trim()}`;
        items.push(`<li>${inline(text)}</li>`);
      }
      const tag = ordered ? "ol" : "ul";
      out.push(`<${tag}>${items.join("")}</${tag}>`);
      continue;
    }
    const paragraph: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^(#{1,4}\s|```|>|(-{3,}|\*{3,})\s*$|\s*([-*]|\d+\.)\s+)/.test(lines[i])
    ) {
      paragraph.push(lines[i++].trim());
    }
    // A line that looked like the start of another block but wasn't one (```` ```two words````)
    // is text: always take at least one line.
    if (!paragraph.length) paragraph.push(lines[i++].trim());
    out.push(`<p>${inline(paragraph.join(" "))}</p>`);
  }
  return out.join("\n");
}
