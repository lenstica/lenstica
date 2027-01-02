//! Running a command: the dispatcher and one function per command.

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use lenstica_lens::{Category, Finding, Severity};

use super::args::{Command, ConfigAction};
use super::commands::{assets_cmd, autostart_cmd, edit, network_cmd};
use super::output::{
    Style, print_findings_detail, print_lenses, print_managers, print_outcomes, print_overview,
    print_undone,
};
use crate::config::Config;
use crate::lenses::Query;
use crate::lenses::store::RunResult;
use crate::managers::{Action, Ctx, ManagerId, Mode};
use crate::paths::tilde;
use crate::prompt::FindingRef;
use crate::undo::{self, Setting};
use crate::{agent, config, i18n, lenses, managers, mcp, notify, prompt, system};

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
        Command::Status { json, no_run } => status(json, no_run),
        Command::Check {
            lenses,
            json,
            quiet,
            offline,
            notify,
        } => check(&lenses, json, quiet, offline, notify),
        Command::Findings {
            lens,
            category,
            severity,
            json,
        } => findings(lens, category, severity, json),
        Command::Lenses => lenses_cmd(),
        Command::Fix { lens, key } => fix(&lens, &key),
        Command::Apply {
            managers,
            dry_run,
            json,
        } => apply(&managers, dry_run, json),
        Command::Undo {
            settings,
            dry_run,
            json,
        } => undo_cmd(&settings, dry_run, json),
        Command::Set { days, no_apply } => set(days, no_apply),
        Command::Audit { json, offline } => audit(json, offline),
        Command::Scan { json } => scan(json),
        Command::Config { action } => config_cmd(action),
        Command::Managers => managers_cmd(),
        Command::Network { json } => network_cmd(json),
        Command::Assets { kind, json } => assets_cmd(kind, json),
        Command::Watch { once } => watch(once),
        Command::Tray => tray(),
        Command::Window { page } => window(page),
        Command::Autostart { action } => autostart_cmd(action),
        Command::Prompt { lens, key } => prompt_cmd(lens, key),
        Command::Mcp { setup } => mcp_cmd(setup),
        Command::TestNotification => test_notification(),
        Command::Skill { install, dir } => skill(install, dir),
    }
}

/// The exit code for a command that found something (1) or nothing (0).
fn exit(problems: bool) -> ExitCode {
    if problems {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Once: an earlier version set cooldowns without asking, and how to undo it.
fn tell_unasked() -> Result<()> {
    let unasked = undo::unasked();
    if unasked.is_empty() {
        return Ok(());
    }
    let names = |unsure: bool| -> Vec<String> {
        let of = unasked.iter().filter(|c| c.unsure == unsure);
        of.map(|c| c.setting.to_string()).collect()
    };
    let all: Vec<String> = unasked.iter().map(|c| c.setting.to_string()).collect();
    eprintln!("{}", i18n::t!("unasked.text", names = all.join(", ")));
    let (sure, unsure) = (names(false), names(true));
    if !sure.is_empty() {
        eprintln!("To put it back: `lenstica undo {}`.", sure.join(" "));
    }
    if !unsure.is_empty() {
        eprintln!(
            "{} To put one back, name it: `lenstica undo {}`.",
            i18n::t!("unasked.unsure", names = unsure.join(", ")),
            unsure[0]
        );
    }
    eprintln!();
    undo::told()
}

fn status(json: bool, no_run: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    if !no_run {
        // It asks the package managers their version.
        undo::note_earlier(&cfg, &Ctx::new(&cfg))?;
    }
    if !json {
        tell_unasked()?;
    }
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

fn check(ids: &[String], json: bool, quiet: bool, offline: bool, notify: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    for id in ids {
        enabled_lens(&cfg, id)?;
    }
    let ran = run_lenses(&cfg, true, ids, offline);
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

fn findings(
    lens: Option<String>,
    category: Option<Category>,
    severity: Option<Severity>,
    json: bool,
) -> Result<ExitCode> {
    let cfg = Config::load()?;
    if let Some(id) = &lens {
        lenses::find(&cfg, id)?;
    }
    let query = Query {
        lens,
        category,
        min: severity.unwrap_or(Severity::Low),
        text: None,
    };
    let results = lenses::store::load();
    let list = query.matching(&cfg, &results);
    if json {
        print_json(&list)?;
    } else if list.is_empty() {
        println!(
            "No findings at {} or above. `lenstica status` runs any lens that is due.",
            query.min.label()
        );
    } else {
        print_findings_detail(&list);
    }
    Ok(exit(list.iter().any(|f| lenses::is_alert(&cfg, f))))
}

fn lenses_cmd() -> Result<ExitCode> {
    print_lenses(&Config::load()?);
    Ok(ExitCode::SUCCESS)
}

fn fix(lens: &str, key: &str) -> Result<ExitCode> {
    let cfg = Config::load()?;
    println!("{}", lenses::fix(&cfg, lens, key)?.0);
    Ok(ExitCode::SUCCESS)
}

fn apply(only: &[ManagerId], dry_run: bool, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let ctx = Ctx::new(&cfg);
    let outcomes = managers::apply_all(&cfg, &ctx, only, Mode::Exact, dry_run);
    for id in only.iter().filter(|id| !cfg.is_enabled(**id)) {
        eprintln!(
            "{id} is left alone: take it off `managers.disabled` in {} first.",
            tilde(&config::path())
        );
    }
    let all_off = !only.is_empty() && !only.iter().any(|id| cfg.is_enabled(*id));
    if all_off && !json {
        return Ok(ExitCode::SUCCESS);
    }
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

fn undo_cmd(only: &[Setting], dry_run: bool, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let ctx = Ctx::new(&cfg);
    let done = if dry_run {
        undo::preview(only, &cfg, &ctx)?
    } else {
        undo::note_earlier(&cfg, &ctx)?;
        undo::undo(only, None)?
    };
    if json {
        print_json(&done)?;
    } else {
        print_undone(&done);
        if only.is_empty() && !dry_run {
            println!("Automatic cooldowns are off now (`monitor.auto_apply`).");
        }
    }
    Ok(exit(done.iter().any(|u| {
        matches!(u.outcome, undo::Outcome::Failed { .. })
    })))
}

fn set(days: u32, no_apply: bool) -> Result<ExitCode> {
    config::set_min_days(days)?;
    println!("min_days = {days} in {}", tilde(&config::path()));
    if no_apply {
        return Ok(ExitCode::SUCCESS);
    }
    apply(&[], false, false)
}

fn audit(json: bool, offline: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let ids: Vec<String> = lenses::registry(&cfg)
        .iter()
        .filter(|r| r.group == lenses::Group::Dependencies && lenses::enabled(&cfg, r))
        .map(|r| r.id().to_string())
        .collect();
    run_and_show(&cfg, &ids, json, offline)
}

fn scan(json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let id = enabled_lens(&cfg, "project-settings")?.id().to_string();
    run_and_show(&cfg, &[id], json, false)
}

fn config_cmd(action: Option<ConfigAction>) -> Result<ExitCode> {
    // Not loaded: a file with an invalid value must still open for repair.
    let path = config::ensure_exists()?;
    match action.unwrap_or(ConfigAction::Path) {
        ConfigAction::Path => println!("{}", path.display()),
        ConfigAction::Show => print!("{}", std::fs::read_to_string(&path)?),
        ConfigAction::Edit => edit(&path)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn managers_cmd() -> Result<ExitCode> {
    print_managers();
    Ok(ExitCode::SUCCESS)
}

fn prompt_cmd(lens: Option<String>, key: Option<String>) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let results = lenses::store::load();
    if let Some(id) = &lens {
        lenses::find(&cfg, id)?;
    }
    let key_given = key.is_some();
    let items: Vec<FindingRef> = lens
        .map(|lens| FindingRef { lens, key })
        .into_iter()
        .collect();
    let list = prompt::collect(&cfg, &results, &items);
    if key_given && list.is_empty() {
        bail!("no current finding with that key; `lenstica findings --json` lists them");
    }
    print!("{}", prompt::for_findings(&cfg, &list));
    Ok(ExitCode::SUCCESS)
}

fn mcp_cmd(setup: bool) -> Result<ExitCode> {
    if !setup {
        mcp::serve()?;
        return Ok(ExitCode::SUCCESS);
    }
    println!("Claude Code:\n  {}\n", agent::mcp_command());
    println!(
        "Other MCP clients (Claude Desktop, Cursor, ...), in their mcpServers settings:\n{}",
        agent::mcp_json()
    );
    Ok(ExitCode::SUCCESS)
}

fn test_notification() -> Result<ExitCode> {
    notify::send(&i18n::t!("notify.title"), &i18n::t!("notify.test"))?;
    // The framework delivers asynchronously; give it a moment before exiting.
    thread::sleep(Duration::from_secs(2));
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

fn skill(install: bool, dir: Option<PathBuf>) -> Result<ExitCode> {
    if !install {
        print!("{}", agent::SKILL);
        return Ok(ExitCode::SUCCESS);
    }
    let path = agent::install_skill(dir)?;
    println!("Installed the Lenstica skill at {}", tilde(&path));
    Ok(ExitCode::SUCCESS)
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
