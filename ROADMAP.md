# Roadmap

What Lenstica is working on now, what comes next, and what might come later. It changes as we learn: ideas are welcome as [GitHub issues](https://github.com/olekslitus/lenstica/issues/new?template=idea.yml), and the [changelog](https://lenstica.com/changelog/) says what has shipped. The designs behind these items are in [SPEC.md](https://github.com/olekslitus/lenstica/blob/main/SPEC.md#8-roadmap-and-backlog).

## Now

- **Releases and updates.** Installers for macOS, Windows and Linux on every release, downloads on lenstica.com, and an app that updates itself once a release has been out for your cooldown.
- **Signed and notarized apps.** A Mac app signed with a Developer ID and notarized by Apple, so it opens without a warning and keeps its permissions across updates; a signed Windows app; Homebrew and winget packages after that.

## Next

- **System settings lens.** Whether FileVault, System Integrity Protection, Gatekeeper, automatic security updates and a password after sleep are on, each opening the right pane of System Settings.
- **Installing community lenses.** `lenstica lens install <repository>`: lenses pinned to a commit, held to the same cooldown as packages, shown with what they may read and reach before their first run, and sandboxed to it.
- **Agent session logs.** Secrets left in Claude Code, Codex and other agents' session transcripts, and hidden instructions an agent received from a web page or an MCP server.
- **Containers.** Dockerfiles, compose files and dev containers with unpinned base images, `curl | sh`, mounted Docker sockets or privileged containers.
- **Startup items.** What starts on its own at login or boot, flagging new, unsigned or oddly placed items.
- **Developer tool telemetry.** Tools that send usage data unless told not to (Homebrew, Next.js, Turborepo, VS Code and more), with each one's own opt-out.

## Later

- **A lens registry** to find and share lenses, with verified publishers and malware reports.
- **A stable lens API** (`lenstica-lens` 1.0) with a JSON schema and templates for writing lenses in Rust, Go, Python and TypeScript.
- **Editor integration:** findings for the open repository inline in VS Code, Cursor and JetBrains IDEs.
- **More lenses:** CI workflows (actions pinned by tag, risky triggers), git hooks, editor and browser extensions, container images, firewalls and network connections to known-bad addresses.

## Done

- **Cooldown everywhere:** a minimum release age in npm, pnpm, Yarn, Bun, uv, pip, Poetry and Cargo, kept in place.
- **Lenses** for packages (too new, deprecated, vulnerable, malicious), exposed secrets, AI-agent instructions, network exposure and installed software.
- **Assets:** accounts, repositories, apps and their permissions, containers, virtual machines and extensions.
- **The menu bar app, the window and the CLI**, on macOS, Windows and Linux, in light and dark, ready for translation.
- **AI agents:** prompts, a skill and an MCP server.
- **Your own lenses:** a Rust crate, or any tool that prints JSON.
