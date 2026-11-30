// Renders the window, as built in assets/ui, to site/window-light.webp and site/window-dark.webp:
// the screenshots on lenstica.com. The window's Tauri bridge is replaced with
// assets/screenshot/demo.js, so the findings are made up and nothing comes from this machine.
// Run it after changing the window or the demo data.
//
// `bun scripts/screenshot.ts [path to Chrome]`; CHROME works too. Needs cwebp (`brew install webp`).

import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const candidates = [
  process.argv[2],
  process.env.CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
].filter((c): c is string => !!c);
const chrome = candidates.find((c) => existsSync(c));
if (!chrome) throw new Error(`No Chrome found (tried ${candidates.join(", ")}); pass its path.`);

// The window's page with the demo bridge loaded first. Module scripts don't load from file://,
// so it is served.
const ui = join(root, "assets", "ui");
const index = readFileSync(join(ui, "index.html"), "utf8").replace("<script", '<script src="./demo.js"></script>\n  <script');
const server = Bun.serve({
  port: 0,
  hostname: "127.0.0.1",
  fetch(req) {
    const path = new URL(req.url).pathname;
    if (path === "/" || path === "/index.html") return new Response(index, { headers: { "content-type": "text/html" } });
    if (path === "/demo.js") return new Response(Bun.file(join(root, "assets", "screenshot", "demo.js")));
    const file = Bun.file(join(ui, path.slice(1)));
    return file.size ? new Response(file) : new Response("not found", { status: 404 });
  },
});

// Tall enough for the first few findings under Needs attention.
const [width, height] = [1200, 888];
const profile = mkdtempSync(join(tmpdir(), "lenstica-screenshot-"));
try {
  for (const theme of ["light", "dark"] as const) {
    const png = join(profile, `${theme}.png`);
    // Not spawnSync: the server answering Chrome runs on this thread.
    const run = Bun.spawn([
      chrome,
      "--headless=new",
      "--disable-gpu",
      "--hide-scrollbars",
      `--user-data-dir=${profile}`,
      "--force-device-scale-factor=2",
      `--window-size=${width},${height}`,
      // Time for the window to load its state and draw.
      "--virtual-time-budget=4000",
      `--blink-settings=preferredColorScheme=${theme === "dark" ? 0 : 1}`,
      `--screenshot=${png}`,
      `http://127.0.0.1:${server.port}/index.html?theme=${theme}`,
    ], { stdout: "ignore", stderr: "pipe" });
    await run.exited;
    if (!existsSync(png)) throw new Error(`Chrome failed: ${await new Response(run.stderr).text()}`);
    const out = join(root, "site", `window-${theme}.webp`);
    const webp = Bun.spawnSync(["cwebp", "-quiet", "-q", "86", png, "-o", out]);
    if (webp.exitCode !== 0) throw new Error(`cwebp failed: ${webp.stderr.toString()}`);
    console.log(`Rendered ${out}`);
  }
} finally {
  server.stop(true);
  rmSync(profile, { recursive: true, force: true });
}
