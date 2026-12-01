//! The commands with more to them: editing settings, starting at login, the network and assets.

use std::process::ExitCode;

use anyhow::{Context, Result, bail};

use super::args::AutostartAction;
use super::output::{Style, severity_tag};
use crate::config::Config;
use crate::paths::tilde;
use crate::{apps, assets, autostart, lenses, network};

pub(crate) fn edit(path: &std::path::Path) -> Result<()> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .ok()
        .filter(|e| !e.trim().is_empty());
    let Some(editor) = editor else {
        // A settings file that does not read leaves the system's own.
        let apps = Config::load().map(|c| c.apps).unwrap_or_default();
        return apps::open(&apps, apps::Role::Editor, path);
    };
    let mut parts = editor.split_whitespace();
    let program = parts.next().context("empty $EDITOR")?;
    let status = std::process::Command::new(program)
        .args(parts)
        .arg(path)
        .status()
        .with_context(|| format!("cannot start {program}"))?;
    if !status.success() {
        bail!("{program} exited with {status}");
    }
    Ok(())
}

pub(crate) fn autostart_cmd(action: AutostartAction) -> Result<ExitCode> {
    match action {
        AutostartAction::Install { headless } => {
            let kind = if headless || !cfg!(feature = "tray") {
                autostart::Kind::Headless
            } else {
                autostart::Kind::Tray
            };
            let exe = autostart::executable()?;
            if autostart::is_build_artifact(&exe) {
                eprintln!(
                    "warning: {} is a cargo build output; `cargo clean` would break the login item.\n         Install it first with `cargo install --path .` and run this again from ~/.cargo/bin.",
                    exe.display()
                );
            }
            let path = autostart::install(kind, true)?;
            if path.extension().is_some_and(|e| e == "app") {
                println!(
                    "{} opens at login (System Settings → General → Login Items) and is running now.",
                    tilde(&path)
                );
            } else {
                println!(
                    "Installed {} ({}). It starts at login and is running now.",
                    tilde(&path),
                    exe.display()
                );
            }
        }
        AutostartAction::Uninstall => {
            let removed = autostart::uninstall(true)?;
            if removed.is_empty() {
                println!("No login item was installed.");
            }
            for path in removed {
                println!("Removed {}", tilde(&path));
            }
        }
        AutostartAction::Status => match autostart::installed() {
            Some(path) => println!("Installed: {}", tilde(&path)),
            None => println!("Not installed. Run `lenstica autostart install`."),
        },
    }
    Ok(ExitCode::SUCCESS)
}

/// Everything listening, with the severity of the `listening-ports` finding
/// that covers it (the lens runs first, when it is on).
pub(crate) fn network_cmd(json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let list = network::listening()?;
    let r = lenses::find(&cfg, lenses::ports::ID)?;
    let findings = if lenses::enabled(&cfg, &r) {
        lenses::run(&cfg, &r, false).findings
    } else {
        Vec::new()
    };
    let finding = |l: &network::Listening| {
        lenses::ports::finding_key(l).and_then(|k| findings.iter().find(|f| f.key == k))
    };
    if json {
        let out: Vec<serde_json::Value> = list
            .iter()
            .map(|l| {
                serde_json::json!({
                    "process": l.process,
                    "path": l.path,
                    "pids": l.pids,
                    "port": l.port,
                    "addresses": l.addresses,
                    "reach": l.reach(),
                    "severity": finding(l).map(|f| f.severity),
                    "finding": finding(l).map(|f| &f.key),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(ExitCode::SUCCESS);
    }
    let s = Style::detect();
    for (reach, heading) in [
        (network::Reach::Network, "Reachable from your network"),
        (network::Reach::Local, "This machine only"),
    ] {
        let group: Vec<_> = list.iter().filter(|l| l.reach() == reach).collect();
        println!(
            "{} {}",
            s.bold(heading),
            s.dim(&format!("({})", group.len()))
        );
        for l in group {
            let tag = match finding(l) {
                Some(f) => severity_tag(&s, f.severity),
                None => " ".repeat(8),
            };
            println!(
                "  {tag} {:<22} {:>5}  {}",
                l.process,
                l.port,
                s.dim(&l.sockets())
            );
        }
        println!();
    }
    println!(
        "{}",
        s.dim("Only programs running as you are visible. Details and remedies: `lenstica findings --lens listening-ports`.")
    );
    Ok(ExitCode::SUCCESS)
}

/// What is on this machine, by kind, grouped by where each asset comes from.
pub(crate) fn assets_cmd(kind: Option<assets::Kind>, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let kinds: Vec<assets::Kind> = kind.map_or_else(|| assets::Kind::ALL.to_vec(), |k| vec![k]);
    let found = assets::discover(&cfg, &kinds);
    if json {
        let out: Vec<serde_json::Value> = found.iter().map(assets::Discovery::brief).collect();
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(ExitCode::SUCCESS);
    }
    let s = Style::detect();
    for d in &found {
        println!(
            "{} {}",
            s.bold(d.kind.title()),
            s.dim(&format!("({})", d.assets.len()))
        );
        if !d.supported {
            println!("  {}", s.dim("Not listed on this system yet."));
        }
        let mut source: Option<&str> = None;
        for a in &d.assets {
            if source != Some(a.source.as_str()) {
                source = Some(&a.source);
                let heading = if a.source.is_empty() {
                    d.kind.unsourced()
                } else {
                    &a.source
                };
                println!("  {heading}");
            }
            let mut about: Vec<String> = a.status.iter().map(|st| st.label().to_string()).collect();
            about.extend(a.facts.iter().take(3).map(|f| f.value.clone()));
            let tags: Vec<&str> = a.tags.iter().map(|t| t.label).collect();
            let tags = if tags.is_empty() {
                String::new()
            } else {
                format!("  [{}]", tags.join(", "))
            };
            println!("    {:<32} {}{}", a.name, s.dim(&about.join(" · ")), tags);
            // What it is allowed: elevated permissions in red.
            let allowed: Vec<String> = a
                .permissions
                .iter()
                .filter(|p| p.allowed)
                .map(|p| {
                    let name = if p.detail.is_empty() {
                        p.label.to_string()
                    } else {
                        format!("{} ({})", p.label, p.detail)
                    };
                    if p.elevated { s.red(&name) } else { name }
                })
                .collect();
            if !allowed.is_empty() {
                println!("      {}", allowed.join(", "));
            }
        }
        for name in &d.not_running {
            println!(
                "  {}",
                s.dim(&format!(
                    "{name} is not running, so what it holds is not listed."
                ))
            );
        }
        for e in &d.errors {
            println!("  {}", s.dim(&format!("Could not read {e}")));
        }
        for note in &d.notes {
            if let Some((_, text)) = assets::NOTES.iter().find(|(k, _)| k == note) {
                println!("  {}", s.dim(text));
            }
        }
        if !d.blocked.is_empty() {
            println!(
                "  {}",
                s.dim(&format!(
                    "macOS did not let Lenstica read {}: give it Full Disk Access to include them.",
                    d.blocked.join(", ")
                ))
            );
        }
        println!();
    }
    Ok(ExitCode::SUCCESS)
}
