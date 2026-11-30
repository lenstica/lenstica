// Renders, with Chrome, headless:
// - assets/social/card.html to site/social-card.png (1280×640), the picture shown when
//   lenstica.com or the repository is shared; upload it in the repository's Settings → General →
//   Social preview as well;
// - assets/social/avatar.svg to assets/social/avatar.png (1024×1024), the logo with no margin,
//   for the GitHub organisation's profile picture and other avatars.
// Run it after changing either.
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

const pictures: [string, string, number, number][] = [
  [join(root, "assets", "social", "card.html"), join(root, "site", "social-card.png"), 1280, 640],
  [join(root, "assets", "social", "avatar.svg"), join(root, "assets", "social", "avatar.png"), 1024, 1024],
];
for (const [from, out, width, height] of pictures) {
  const run = Bun.spawnSync([
    chrome,
    "--headless",
    "--disable-gpu",
    "--hide-scrollbars",
    "--force-device-scale-factor=1",
    "--default-background-color=00000000",
    `--window-size=${width},${height}`,
    `--screenshot=${out}`,
    pathToFileURL(from).href,
  ]);
  if (run.exitCode !== 0) throw new Error(`Chrome failed: ${run.stderr.toString()}`);
  console.log(`Rendered ${out}`);
}
