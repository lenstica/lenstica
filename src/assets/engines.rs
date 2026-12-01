//! Starting a container engine a look found not running, when the person asks
//! (the Start button on a blind spot). Each is started with its own tool, as
//! its app would be, and then Lenstica waits until the engine answers, so what
//! it holds can be listed. Nothing is started without being asked.

// Only the app starts engines; the CLI notes them as not running.
#![cfg_attr(not(feature = "tray"), allow(dead_code))]

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::discover::Ctx;
use crate::config::Config;
use crate::exec;

/// How long a start command may take: `colima start` boots a virtual machine.
const START_TIMEOUT: Duration = Duration::from_secs(180);
/// How long to wait, after that, for the engine to answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);

/// One way to start an engine: a program and its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Way {
    program: &'static str,
    args: &'static [&'static str],
}

const fn way(program: &'static str, args: &'static [&'static str]) -> Way {
    Way { program, args }
}

/// The ways to start `engine`, named as a look names it, on `os`
/// (`std::env::consts::OS`), in the order to try them. None for an engine
/// that only an administrator starts (Docker Engine on Linux, a system
/// service) or that has nothing to start (Podman on Linux runs without one).
fn ways(engine: &str, os: &str) -> Vec<Way> {
    let mac = os == "macos";
    match engine {
        // `docker desktop` since Docker Desktop 4.37; the app itself before that.
        "Docker Desktop" => {
            let mut ways = vec![way("docker", &["desktop", "start", "--detach"])];
            match os {
                "macos" => ways.push(way("open", &["-a", "Docker"])),
                "linux" => ways.push(way("systemctl", &["--user", "start", "docker-desktop"])),
                _ => {}
            }
            ways
        }
        "OrbStack" if mac => vec![way("orb", &["start"]), way("open", &["-a", "OrbStack"])],
        "Colima" if os != "windows" => vec![way("colima", &["start"])],
        "Rancher Desktop" => {
            let mut ways = vec![way("rdctl", &["start"])];
            if mac {
                ways.push(way("open", &["-a", "Rancher Desktop"]));
            }
            ways
        }
        "Podman" if os != "linux" => vec![way("podman", &["machine", "start"])],
        _ => Vec::new(),
    }
}

/// What answers once `engine` is up: Podman's tool for Podman, Docker's for
/// the engines behind it.
fn probe(engine: &str) -> Way {
    if engine == "Podman" {
        way("podman", &["info"])
    } else {
        way("docker", &["info"])
    }
}

/// Whether Lenstica can start `engine` here: a way to start it, and the tool
/// that tells when it's up, are both installed.
pub(super) fn can_start(ctx: &Ctx, engine: &str) -> bool {
    ctx.find(probe(engine).program).is_some()
        && ways(engine, std::env::consts::OS)
            .iter()
            .any(|w| ctx.find(w.program).is_some())
}

/// Start `engine` and wait until it answers. Blocks for up to a few minutes.
pub fn start(cfg: &Config, engine: &str) -> Result<()> {
    let ctx = Ctx::new(cfg);
    let probe = probe(engine);
    let tool = ctx
        .find(probe.program)
        .with_context(|| format!("`{}` isn't installed", probe.program))?;
    let answers = || ctx.run(&tool, probe.args).is_ok_and(|o| o.success);
    if answers() {
        return Ok(());
    }
    let mut failures = Vec::new();
    let mut started = false;
    for w in ways(engine, std::env::consts::OS) {
        let Some(program) = ctx.find(w.program) else {
            continue;
        };
        match exec::run_timeout(&program, w.args, &ctx.search, START_TIMEOUT) {
            Ok(out) if out.success => {
                started = true;
                break;
            }
            Ok(out) => failures.push(format!("{}: {}", w.program, out.error_text())),
            Err(e) => failures.push(format!("{}: {e:#}", w.program)),
        }
    }
    if !started {
        if failures.is_empty() {
            bail!("Lenstica doesn't know how to start {engine} here");
        }
        bail!("{}", failures.join("; "));
    }
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    while Instant::now() < deadline {
        if answers() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    bail!(
        "it was started, but didn't answer within {} minutes",
        ANSWER_TIMEOUT.as_secs() / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINES: [&str; 5] = [
        "Docker Desktop",
        "OrbStack",
        "Colima",
        "Rancher Desktop",
        "Podman",
    ];

    #[test]
    fn every_app_engine_can_be_started_on_a_mac() {
        for engine in ENGINES {
            assert!(!ways(engine, "macos").is_empty(), "{engine}");
        }
        // Its own tool first, the app as a fallback.
        assert_eq!(ways("OrbStack", "macos")[0].program, "orb");
        assert_eq!(
            ways("Docker Desktop", "macos")[1],
            way("open", &["-a", "Docker"])
        );
    }

    #[test]
    fn engines_only_an_administrator_starts_have_no_way() {
        // Docker Engine on Linux is a system service; Podman on Linux has no machine.
        assert!(ways("Docker", "linux").is_empty());
        assert!(ways("Docker", "macos").is_empty());
        assert!(ways("Podman", "linux").is_empty());
        // Nor do engines that don't run there, or that a look never names.
        assert!(ways("OrbStack", "linux").is_empty());
        assert!(ways("Colima", "windows").is_empty());
        assert!(ways("VirtualBox", "macos").is_empty());
    }

    #[test]
    fn each_engine_is_probed_with_the_tool_that_lists_it() {
        assert_eq!(probe("Podman").program, "podman");
        for engine in ["Docker Desktop", "OrbStack", "Colima", "Rancher Desktop"] {
            assert_eq!(probe(engine), way("docker", &["info"]), "{engine}");
        }
    }

    #[test]
    fn starting_never_runs_anything_but_the_engines_own_tools() {
        let allowed = [
            "docker",
            "open",
            "systemctl",
            "orb",
            "colima",
            "rdctl",
            "podman",
        ];
        for os in ["macos", "linux", "windows"] {
            for engine in ENGINES {
                for w in ways(engine, os) {
                    assert!(
                        allowed.contains(&w.program),
                        "{engine} on {os}: {}",
                        w.program
                    );
                    // `systemctl` only for the person's own services, never the system's.
                    if w.program == "systemctl" {
                        assert_eq!(w.args[0], "--user");
                    }
                }
            }
        }
    }
}
