// Builds "Lenstica Dev" from this checkout and installs it beside the released app, which it
// leaves alone: `bun run dev-app`. The dev build has its own name, bundle id, settings
// (~/.config/lenstica-dev), state and lock, and never updates itself (src/flavor.rs).
//
// It rebuilds the window from ui/, then the app with LENSTICA_FLAVOR=dev and
// tauri.dev.conf.json into target/dev (so it doesn't rebuild the regular target each
// time), and on macOS replaces ~/Applications/Lenstica Dev.app and opens it.

import { existsSync, renameSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const NAME = "Lenstica Dev";

function run(cmd: string[], opts: { cwd?: string; env?: Record<string, string> } = {}) {
  console.log(`$ ${cmd.join(" ")}`);
  const done = Bun.spawnSync(cmd, { cwd: opts.cwd ?? root, env: { ...process.env, ...opts.env }, stdout: "inherit", stderr: "inherit" });
  if (done.exitCode !== 0) throw new Error(`${cmd[0]} failed (${done.exitCode})`);
}

// Tauri's `app` bundle, and installing it beside the released app, are macOS only.
if (process.platform !== "darwin") {
  console.error("bun run dev-app builds and installs the Mac app; on Linux and Windows, run `cargo build` and the CLI (CONTRIBUTING.md).");
  process.exit(1);
}

// The Tauri CLI (the root's packages), and the window, from ui/.
run(["bun", "install", "--frozen-lockfile"]);
run(["bun", "install", "--frozen-lockfile"], { cwd: join(root, "ui") });
run(["bun", "run", "build"], { cwd: join(root, "ui") });

// The app, as the dev flavour, in its own target folder.
const target = join(root, "target", "dev");
run(["bun", "run", "tauri", "build", "--bundles", "app", "--config", "tauri.dev.conf.json"], {
  env: { LENSTICA_FLAVOR: "dev", CARGO_TARGET_DIR: target },
});

const built = join(target, "release", "bundle", "macos", `${NAME}.app`);
if (!existsSync(built)) throw new Error(`no ${built}`);
const installed = join(homedir(), "Applications", `${NAME}.app`);
const lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

// Quit the running copy, replace it, and keep only the installed one registered, so
// notifications take their name and icon from it.
Bun.spawnSync(["osascript", "-e", `quit app "${NAME}"`]);
const running = () => Bun.spawnSync(["pgrep", "-f", `${NAME}.app/Contents/MacOS/`]).exitCode === 0;
for (let i = 0; i < 40 && running(); i++) await Bun.sleep(250);
if (running()) throw new Error(`${NAME} is still running: quit it, then run this again`);
// Copied beside it first, then swapped in, so a failed copy leaves the installed app as it was.
const fresh = `${installed}.new`;
rmSync(fresh, { recursive: true, force: true });
run(["ditto", built, fresh]);
rmSync(installed, { recursive: true, force: true });
renameSync(fresh, installed);
Bun.spawnSync([lsregister, "-u", built]);
Bun.spawnSync([lsregister, "-f", installed]);
run(["open", installed]);
console.log(`${NAME} installed in ${installed} and opened.`);
