// Renders assets/social/card.html to site/social-card.png (1280×640) with Chrome, headless: the
// picture shown when lenstica.com or the repository is shared. Run it after changing the card,
// and upload the PNG in the repository's Settings → General → Social preview as well.
//
// `bun scripts/social-card.ts [path to Chrome]`; CHROME works too.

import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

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

const out = join(root, "site", "social-card.png");
const run = Bun.spawnSync([
  chrome,
  "--headless",
  "--disable-gpu",
  "--hide-scrollbars",
  "--force-device-scale-factor=1",
  "--window-size=1280,640",
  `--screenshot=${out}`,
  pathToFileURL(join(root, "assets", "social", "card.html")).href,
]);
if (run.exitCode !== 0) throw new Error(`Chrome failed: ${run.stderr.toString()}`);
console.log(`Rendered ${out}`);
