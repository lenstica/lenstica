//! Which files to look at: in the home folder, in plugins and in projects.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lenstica_lens::Exclude;
use serde_json::Value;
use walkdir::WalkDir;

use super::{Kind, MAX_FILES_PER_TREE, Target, kind_of};
use crate::{files, paths};

/// Dependencies and version control: never agent files.
pub(crate) const DEPENDENCY_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "venv",
    ".venv",
    "__pycache__",
    "site-packages",
];

/// Repository clutter, skipped outside agent folders only: a skill may well
/// be named `test` or `build`, and a name must not hide it.
pub(crate) const CLUTTER_DIRS: &[&str] = &[
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "vendor",
    "test",
    "tests",
    "__tests__",
    "fixtures",
    "testdata",
];

/// Claude Code keeps worktrees in `.claude/worktrees`; they are searched as worktrees.
pub(crate) fn skipped(e: &walkdir::DirEntry, in_agent_dir: bool) -> bool {
    let name = e.file_name().to_string_lossy();
    DEPENDENCY_DIRS.contains(&name.as_ref())
        || (!in_agent_dir && CLUTTER_DIRS.contains(&name.as_ref()))
        || (name == "worktrees" && e.path().parent().is_some_and(|p| p.ends_with(".claude")))
}

/// Every text file in a folder of agent files (skills, rules, a plugin).
pub(crate) fn tree(dir: &Path, origin: &str, follow_links: bool, out: &mut Vec<Target>) {
    if !dir.is_dir() {
        return;
    }
    let walker = WalkDir::new(dir)
        .max_depth(8)
        .follow_links(follow_links)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !(e.file_type().is_dir() && skipped(e, true)));
    for entry in walker
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(MAX_FILES_PER_TREE)
    {
        if let Some(kind) = kind_of(entry.path()) {
            out.push(Target {
                path: entry.into_path(),
                kind,
                origin: origin.to_string(),
            });
        }
    }
}

pub(crate) fn file(path: PathBuf, origin: &str, out: &mut Vec<Target>) {
    if path.is_file()
        && let Some(kind) = kind_of(&path)
    {
        out.push(Target {
            path,
            kind,
            origin: origin.to_string(),
        });
    }
}

/// Your own agent files, for every agent that keeps them in your home folder.
pub(crate) fn home_targets(home: &Path) -> Vec<Target> {
    let mut out = Vec::new();
    let h = |p: &str| home.join(p);
    let claude = h(".claude");
    for f in ["CLAUDE.md", "settings.json", "settings.local.json"] {
        file(claude.join(f), "Claude Code (you)", &mut out);
    }
    for d in [
        "rules",
        "skills",
        "commands",
        "agents",
        "hooks",
        "output-styles",
    ] {
        tree(&claude.join(d), "Claude Code (you)", true, &mut out);
    }
    // Auto memory is loaded into every session of its project.
    if let Ok(projects) = std::fs::read_dir(claude.join("projects")) {
        for p in projects.flatten() {
            tree(
                &p.path().join("memory"),
                "Claude Code memory",
                false,
                &mut out,
            );
        }
    }
    tree(&h(".agents/skills"), "agent skills (you)", true, &mut out);
    let codex = h(".codex");
    for f in ["AGENTS.md", "AGENTS.override.md", "config.toml"] {
        file(codex.join(f), "Codex (you)", &mut out);
    }
    for d in ["prompts", "skills", "rules"] {
        tree(&codex.join(d), "Codex (you)", true, &mut out);
    }
    tree(&h(".cursor/rules"), "Cursor (you)", true, &mut out);
    for f in ["mcp.json", "hooks.json"] {
        file(h(".cursor").join(f), "Cursor (you)", &mut out);
    }
    let gemini = h(".gemini");
    for f in ["GEMINI.md", "settings.json"] {
        file(gemini.join(f), "Gemini CLI (you)", &mut out);
    }
    for d in ["commands", "extensions"] {
        tree(&gemini.join(d), "Gemini CLI", true, &mut out);
    }
    let config = paths::xdg_config_home().unwrap_or_else(|| h(".config"));
    let opencode = config.join("opencode");
    for f in ["AGENTS.md", "opencode.json", "opencode.jsonc"] {
        file(opencode.join(f), "opencode (you)", &mut out);
    }
    for d in ["agent", "agents", "command", "commands"] {
        tree(&opencode.join(d), "opencode (you)", true, &mut out);
    }
    for f in ["memories/global_rules.md", "mcp_config.json"] {
        file(h(".codeium/windsurf").join(f), "Windsurf (you)", &mut out);
    }
    for f in ["copilot-instructions.md", "mcp-config.json"] {
        file(h(".copilot").join(f), "Copilot CLI (you)", &mut out);
    }
    tree(&h(".copilot/agents"), "Copilot CLI (you)", true, &mut out);
    let support = if cfg!(target_os = "macos") {
        h("Library/Application Support")
    } else if cfg!(windows) {
        paths::appdata()
    } else {
        config
    };
    file(
        support.join("Claude/claude_desktop_config.json"),
        "Claude Desktop",
        &mut out,
    );
    file(
        support.join("Code/User/mcp.json"),
        "VS Code (you)",
        &mut out,
    );
    out
}

/// The Claude Code plugins that are installed (not every plugin in a marketplace).
pub(crate) fn plugin_targets(home: &Path) -> Vec<Target> {
    let mut out = Vec::new();
    let installed = home.join(".claude/plugins/installed_plugins.json");
    let Some(doc) = files::read_json::<Value>(&installed) else {
        return out;
    };
    let mut seen = BTreeSet::new();
    for (name, installs) in doc
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for i in installs.as_array().into_iter().flatten() {
            let Some(path) = i
                .get("installPath")
                .and_then(Value::as_str)
                .map(PathBuf::from)
            else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            let version = i.get("version").and_then(Value::as_str).unwrap_or_default();
            let short = name.split('@').next().unwrap_or(name);
            let origin = format!("Claude Code plugin {short} {version}")
                .trim_end()
                .to_string();
            plugin(&path, &origin, &mut out);
        }
    }
    out
}

/// What a plugin hands the agent: instructions, hooks and MCP servers, and the
/// scripts its hooks run. Its other source code is not an instruction.
pub(crate) fn plugin(dir: &Path, origin: &str, out: &mut Vec<Target>) {
    for d in [
        "skills",
        "commands",
        "agents",
        "hooks",
        "output-styles",
        ".claude-plugin",
    ] {
        tree(&dir.join(d), origin, false, out);
    }
    for f in ["CLAUDE.md", "AGENTS.md", ".mcp.json", "hooks.json"] {
        file(dir.join(f), origin, out);
    }
    // Scripts named by hook commands: `${CLAUDE_PLUGIN_ROOT}/scripts/x.sh`.
    let hooks = [
        dir.join("hooks/hooks.json"),
        dir.join("hooks.json"),
        dir.join(".claude-plugin/plugin.json"),
    ];
    for h in hooks {
        let Some(src) = files::read_optional(&h).ok().flatten() else {
            continue;
        };
        for part in src.split("${CLAUDE_PLUGIN_ROOT}/").skip(1) {
            let rel: String = part
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '\\'))
                .collect();
            if !rel.contains("..") {
                file(dir.join(rel), origin, out);
            }
        }
    }
}

/// Hidden folders in a repository that hold agent files.
pub(crate) const AGENT_DIRS: &[&str] = &[
    ".claude",
    ".cursor",
    ".github",
    ".windsurf",
    ".clinerules",
    ".roo",
    ".kiro",
    ".junie",
    ".gemini",
    ".codex",
    ".agents",
    ".agent",
    ".opencode",
    ".continue",
    ".amazonq",
    ".augment",
    ".vscode",
    ".trae",
];

/// Agent files anywhere in a repository.
pub(crate) const PROJECT_FILES: &[&str] = &[
    "CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
    "AGENTS.override.md",
    "GEMINI.md",
    ".cursorrules",
    ".windsurfrules",
    ".clinerules",
    ".rules",
    ".goosehints",
    ".mcp.json",
    "opencode.json",
    "opencode.jsonc",
];

/// Whether a file inside an agent folder is one an agent reads, by folder.
pub(crate) fn project_agent_file(rel: &[String]) -> bool {
    let Some(top) = rel.first() else {
        return false;
    };
    let name = rel.last().map(String::as_str).unwrap_or_default();
    match top.as_str() {
        // Copilot reads these; .github also holds workflows, which are not prompts.
        ".github" => {
            name == "copilot-instructions.md"
                || rel.get(1).is_some_and(|d| {
                    matches!(
                        d.as_str(),
                        "instructions" | "prompts" | "chatmodes" | "agents"
                    )
                })
        }
        ".vscode" => name == "mcp.json",
        ".cursor" => {
            name == "mcp.json" || name == "hooks.json" || rel.get(1).is_some_and(|d| d == "rules")
        }
        _ => true,
    }
}

pub(crate) fn project_targets(
    roots: &[PathBuf],
    exclude: &Exclude,
    max_depth: usize,
) -> Vec<Target> {
    let mut out = Vec::new();
    for root in roots.iter().filter(|r| r.is_dir() && !exclude.skips(r)) {
        let walker = WalkDir::new(root)
            .max_depth(max_depth + 6)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 || !e.file_type().is_dir() {
                    return true;
                }
                let in_agent_dir = e.path().strip_prefix(root).ok().is_some_and(|rel| {
                    rel.components()
                        .any(|c| AGENT_DIRS.contains(&c.as_os_str().to_string_lossy().as_ref()))
                });
                if skipped(e, in_agent_dir) || exclude.skips(e.path()) {
                    return false;
                }
                in_agent_dir
                    || (!e.file_name().to_string_lossy().starts_with('.') && e.depth() <= max_depth)
            });
        for entry in walker.flatten().filter(|e| e.file_type().is_file()) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy();
            let rel: Vec<String> = path
                .strip_prefix(root)
                .ok()
                .map(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            // From the first agent folder down.
            let agent_rel = rel
                .iter()
                .position(|c| AGENT_DIRS.contains(&c.as_str()))
                .map(|i| rel[i..].to_vec());
            // Config files only count at a repository's top, where the agent reads them.
            let at_top = || path.parent().is_some_and(|d| d.join(".git").exists());
            // Logs, images and other files in agent folders are not read as prompts.
            let Some(kind) = kind_of(path) else {
                continue;
            };
            let wanted = (PROJECT_FILES.contains(&name.as_ref())
                && (kind == Kind::Instructions || at_top()))
                || agent_rel.as_deref().is_some_and(project_agent_file);
            if !wanted {
                continue;
            }
            out.push(Target {
                path: path.to_path_buf(),
                kind,
                origin: "Repository".to_string(),
            });
        }
    }
    out
}

// ---- findings ----------------------------------------------------------------------------
