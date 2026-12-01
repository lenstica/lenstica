//! Running a command: the dispatcher, the menu bar app and window launchers, and `watch`.

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use lenstica_lens::{Finding, Severity};

use super::args::{Command, ConfigAction};
use super::commands::{assets_cmd, autostart_cmd, edit, network_cmd};
use super::output::{
    Style, print_findings_detail, print_lenses, print_managers, print_outcomes, print_overview,
};
use crate::config::Config;
use crate::lenses::store::RunResult;
use crate::managers::{Action, Ctx, Mode};
use crate::paths::tilde;
use crate::{agent, config, exit, i18n, lenses, managers, mcp, notify, prompt, system};

pub(crate) fn run_lenses(
    cfg: &Config,
    force: bool,
    only: &[String],
    offline: bool,
) -> Vec<RunResult> {
    let due = lenses::due(cfg, force, only);
    if std::io::stderr().is_terminal() && !due.is_empty() {
        eprintln!("Running lenses… (the first run looks up every package; later runs are quick)");
    }
    lenses::run_all(cfg, &due, offline)
}

/// The lens, which must exist and be turned on.
pub(crate) fn enabled_lens(cfg: &Config, id: &str) -> Result<lenses::Registered> {
    let r = lenses::find(cfg, id)?;
    if !lenses::enabled(cfg, &r) {
        bail!(
            "the {id} lens is turned off; turn it on with `[lenses.{id}] enabled = true` in {}",
            tilde(&config::path())
        );
    }
    Ok(r)
}

pub(crate) fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Status { json, no_run } => {
            let cfg = Config::load()?;
            if !no_run {
                run_lenses(&cfg, false, &[], false);
            }
            lenses::store::prune(&cfg)?;
            let results = lenses::store::load();
            if json {
                print_json(&results)?;
            } else {
                print_overview(&cfg, &results);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Check {
            lenses: ids,
            json,
            quiet,
            offline,
            notify,
        } => {
            let cfg = Config::load()?;
            for id in &ids {
                enabled_lens(&cfg, id)?;
            }
            let ran = run_lenses(&cfg, true, &ids, offline);
            if notify {
                for r in &ran {
                    lenses::store::notify_new(&cfg, r);
                }
            }
            let results = lenses::store::load();
            let shown: BTreeMap<String, RunResult> = results
                .into_iter()
                .filter(|(id, _)| ids.is_empty() || ids.contains(id))
                .collect();
            if json {
                print_json(&shown)?;
            } else if !quiet {
                print_overview(&cfg, &shown);
            }
            let problems = shown
                .values()
                .flat_map(|r| &r.findings)
                .any(|f| lenses::is_alert(&cfg, f));
            Ok(exit(problems))
        }
        Command::Findings {
            lens,
            category,
            severity,
            json,
        } => {
            let cfg = Config::load()?;
            let min = match &severity {
                Some(s) => {
                    lenses::parse_severity(s).with_context(|| format!("unknown severity `{s}`"))?
                }
                None => Severity::Low,
            };
            if let Some(id) = &lens {
                lenses::find(&cfg, id)?;
            }
            let results = lenses::store::load();
            let mut list: Vec<&Finding> = lenses::live_results(&cfg, &results)
                .filter(|r| lens.as_ref().is_none_or(|c| &r.id == c))
                .flat_map(|r| &r.findings)
                .filter(|f| category.is_none_or(|c| f.category == c))
                .filter(|f| f.severity >= min)
                .collect();
            list.sort_by(|a, b| lenses::by_severity(a, b));
            if json {
                print_json(&list)?;
            } else if list.is_empty() {
                println!(
                    "No findings at {} or above. `lenstica status` runs any lens that is due.",
                    min.label()
                );
            } else {
                print_findings_detail(&list);
            }
            Ok(exit(list.iter().any(|f| lenses::is_alert(&cfg, f))))
        }
        Command::Lenses => {
            let cfg = Config::load()?;
            print_lenses(&cfg);
            Ok(ExitCode::SUCCESS)
        }
        Command::Fix { lens, key } => {
            let cfg = Config::load()?;
            println!("{}", lenses::fix(&cfg, &lens, &key)?.0);
            Ok(ExitCode::SUCCESS)
        }
        Command::Apply {
            managers,
            dry_run,
            json,
        } => {
            let cfg = Config::load()?;
            for id in &managers {
                if managers::by_id(id).is_none() {
                    bail!(
                        "unknown package manager `{id}` (known: {})",
                        managers::ids().join(", ")
                    );
                }
            }
            let ctx = Ctx::new(&cfg);
            let outcomes = managers::apply_all(&cfg, &ctx, &managers, Mode::Exact, dry_run);
            if json {
                print_json(&outcomes)?;
            } else {
                print_outcomes(&outcomes, cfg.min_days, dry_run);
            }
            Ok(exit(
                outcomes
                    .iter()
                    .any(|o| matches!(o.action, Action::Failed { .. })),
            ))
        }
        Command::Set { days, no_apply } => {
            config::set_min_days(days)?;
            println!("min_days = {days} in {}", tilde(&config::path()));
            if no_apply {
                return Ok(ExitCode::SUCCESS);
            }
            run(Command::Apply {
                managers: Vec::new(),
                dry_run: false,
                json: false,
            })
        }
        Command::Audit { json, offline } => {
            let cfg = Config::load()?;
            let ids: Vec<String> = lenses::registry(&cfg)
                .iter()
                .filter(|r| r.group == lenses::Group::Dependencies && lenses::enabled(&cfg, r))
                .map(|r| r.id().to_string())
                .collect();
            run_and_show(&cfg, &ids, json, offline)
        }
        Command::Scan { json } => {
            let cfg = Config::load()?;
            let id = enabled_lens(&cfg, "project-settings")?.id().to_string();
            run_and_show(&cfg, &[id], json, false)
        }
        Command::Config { action } => {
            // Not loaded: a file with an invalid value must still open for repair.
            let path = config::ensure_exists()?;
            match action.unwrap_or(ConfigAction::Path) {
                ConfigAction::Path => println!("{}", path.display()),
                ConfigAction::Show => print!("{}", std::fs::read_to_string(&path)?),
                ConfigAction::Edit => edit(&path)?,
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Managers => {
            print_managers();
            Ok(ExitCode::SUCCESS)
        }
        Command::Network { json } => network_cmd(json),
        Command::Assets { kind, json } => assets_cmd(kind, json),
        Command::Watch { once } => watch(once),
        Command::Tray => tray(),
        Command::Window { page } => window(page),
        Command::Autostart { action } => autostart_cmd(action),
        Command::Prompt { lens, key } => {
            let cfg = Config::load()?;
            let results = lenses::store::load();
            if let Some(id) = &lens {
                lenses::find(&cfg, id)?;
            }
            let list = prompt::collect(&cfg, &results, &[(lens.as_deref(), key.as_deref())]);
            if key.is_some() && list.is_empty() {
                bail!("no current finding with that key; `lenstica findings --json` lists them");
            }
            print!("{}", prompt::for_findings(&cfg, &list));
            Ok(ExitCode::SUCCESS)
        }
        Command::Mcp { setup: true } => {
            println!("Claude Code:\n  {}\n", agent::mcp_command());
            println!(
                "Other MCP clients (Claude Desktop, Cursor, ...), in their mcpServers settings:\n{}",
                agent::mcp_json()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Mcp { setup: false } => {
            mcp::serve()?;
            Ok(ExitCode::SUCCESS)
        }
        Command::TestNotification => {
            notify::send(&i18n::t!("notify.title"), &i18n::t!("notify.test"))?;
            // The framework delivers asynchronously; give it a moment before exiting.
            std::thread::sleep(std::time::Duration::from_secs(2));
            let settings = if cfg!(target_os = "macos") {
                "System Settings → Notifications"
            } else if cfg!(windows) {
                "Settings → System → Notifications"
            } else {
                "your desktop's notification settings"
            };
            println!("Sent {}. Not seeing it? Check {settings}.", notify::route());
            Ok(ExitCode::SUCCESS)
        }
        Command::Skill { install: false, .. } => {
            print!("{}", agent::SKILL);
            Ok(ExitCode::SUCCESS)
        }
        Command::Skill { install: true, dir } => {
            let path = agent::install_skill(dir)?;
            println!("Installed the Lenstica skill at {}", tilde(&path));
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Run some lenses now and print their findings in full.
pub(crate) fn run_and_show(
    cfg: &Config,
    ids: &[String],
    json: bool,
    offline: bool,
) -> Result<ExitCode> {
    if ids.is_empty() {
        bail!("those lenses are turned off in {}", tilde(&config::path()));
    }
    let ran = run_lenses(cfg, true, ids, offline);
    if json {
        print_json(&ran)?;
    } else {
        let s = Style::detect();
        for r in &ran {
            println!(
                "{} {}",
                s.bold(&r.title),
                s.dim(&format!("· {}", r.summary))
            );
            if let Some(e) = &r.error {
                println!("  {}", s.red(&format!("! {e}")));
            }
        }
        println!();
        let mut list: Vec<&Finding> = ran
            .iter()
            .flat_map(|r| &r.findings)
            .filter(|f| f.severity.is_problem())
            .collect();
        list.sort_by(|a, b| lenses::by_severity(a, b));
        print_findings_detail(&list);
        let info = ran
            .iter()
            .flat_map(|r| &r.findings)
            .filter(|f| !f.severity.is_problem())
            .count();
        if info > 0 {
            println!(
                "{}",
                s.dim(&format!(
                    "{info} informational findings: `lenstica findings --severity info`"
                ))
            );
        }
    }
    Ok(exit(
        ran.iter()
            .flat_map(|r| &r.findings)
            .any(|f| lenses::is_alert(cfg, f)),
    ))
}

pub(crate) fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

#[cfg(feature = "tray")]
pub(crate) fn tray() -> Result<ExitCode> {
    crate::gui::run(None)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(feature = "tray"))]
pub(crate) fn tray() -> Result<ExitCode> {
    bail!(
        "this build has no menu bar support (built without the `tray` feature); use `lenstica watch`"
    )
}

#[cfg(feature = "tray")]
pub(crate) fn window(page: Option<String>) -> Result<ExitCode> {
    let page = page.unwrap_or_else(|| "overview".to_string());
    // `settings/projects` opens one section of Settings.
    if !crate::gui::pages().contains(&page.split_once('/').map_or(page.as_str(), |(p, _)| p)) {
        bail!(
            "unknown page `{page}` (pages: {})",
            crate::gui::pages().join(", ")
        );
    }
    // A second launch hands over to the running app, which opens its window.
    crate::gui::run(Some(page))?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(feature = "tray"))]
pub(crate) fn window(_page: Option<String>) -> Result<ExitCode> {
    bail!("this build has no window (built without the `tray` feature); use `lenstica findings`")
}

pub(crate) fn watch(once: bool) -> Result<ExitCode> {
    let Some(_lock) = system::acquire_lock()? else {
        eprintln!("lenstica: the monitor is already running");
        return Ok(ExitCode::SUCCESS);
    };
    // A settings file broken by an edit keeps the monitor on its last good
    // settings rather than exiting (a login item would restart it in a loop).
    let mut last_good: Option<Config> = None;
    loop {
        let cfg = match Config::load() {
            Ok(cfg) => {
                last_good = Some(cfg.clone());
                cfg
            }
            Err(e) if once => return Err(e),
            Err(e) => {
                eprintln!("lenstica: {e:#}");
                match &last_good {
                    Some(cfg) => cfg.clone(),
                    None => {
                        thread::sleep(Duration::from_secs(30));
                        continue;
                    }
                }
            }
        };
        for result in lenses::run_due(&cfg, once, &[], false) {
            let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let alerts = result
                .findings
                .iter()
                .filter(|f| lenses::is_alert(&cfg, f))
                .count();
            println!(
                "[{stamp}] {}: {} ({alerts} to look at)",
                result.title, result.summary
            );
            if let Some(e) = &result.error {
                println!("  ! {e}");
            }
            for line in lenses::store::notify_new(&cfg, &result) {
                println!("  {line}");
            }
        }
        if once {
            return Ok(ExitCode::SUCCESS);
        }
        thread::sleep(Duration::from_secs(30));
    }
}

// ---- lens output -------------------------------------------------------------
