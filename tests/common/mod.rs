//! Shared helpers for the end-to-end tests: each test drives the real
//! `lenstica` binary inside a throwaway sandbox (its own home, XDG and
//! Windows profile directories, settings file and PATH), so nothing reads or
//! writes the real user's files, and nothing needs the network.
//!
//! Package managers are fakes written into the sandbox's `bin`: they answer
//! `--version`, and the ones Lenstica configures through their own CLI (npm,
//! pnpm, pip, Poetry) keep `config get`/`config set` values in a file and log
//! every call, so a test can check exactly what Lenstica asked for.

#![allow(dead_code)] // Each test file uses a different part of this.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const BIN: &str = env!("CARGO_BIN_EXE_lenstica");

/// Settings every sandbox starts with: every package manager configured (uv and
/// pip too), no automatic re-apply (so a missing cooldown stays visible), no notifications, one search root, and every lens
/// that would reach the network or depend on the machine turned off.
pub const BASE_CONFIG: &str = r#"min_days = 7

[monitor]
auto_apply = false
notify = false

[managers]
disabled = []

[scan]
roots = ["~/code"]
worktrees = false

[audit]
enabled = false
global = false

[window]
language = "en"

[lenses.software]
enabled = false

[lenses.homebrew-updates]
enabled = false

[lenses.listening-ports]
enabled = false
"#;

/// A package manager Lenstica configures, and the fake that stands in for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fake {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Uv,
    Pip,
    Poetry,
    Cargo,
}

impl Fake {
    pub const ALL: [Fake; 8] = [
        Fake::Npm,
        Fake::Pnpm,
        Fake::Yarn,
        Fake::Bun,
        Fake::Uv,
        Fake::Pip,
        Fake::Poetry,
        Fake::Cargo,
    ];

    /// The ones Lenstica configures by editing a file itself; the others go
    /// through the tool's own `config` command.
    pub const FILE_BASED: [Fake; 4] = [Fake::Yarn, Fake::Bun, Fake::Uv, Fake::Cargo];

    /// The id `lenstica apply <id>` takes.
    pub fn id(self) -> &'static str {
        match self {
            Fake::Npm => "npm",
            Fake::Pnpm => "pnpm",
            Fake::Yarn => "yarn",
            Fake::Bun => "bun",
            Fake::Uv => "uv",
            Fake::Pip => "pip",
            Fake::Poetry => "poetry",
            Fake::Cargo => "cargo",
        }
    }

    /// The executable's name (pip is found as `pip3` first).
    pub fn binary(self) -> &'static str {
        match self {
            Fake::Pip => "pip3",
            other => other.id(),
        }
    }

    /// What `--version` prints: the first release that supports the setting.
    pub fn supported_version(self) -> &'static str {
        match self {
            Fake::Npm => "11.10.0",
            Fake::Pnpm => "11.0.0",
            Fake::Yarn => "4.10.0",
            Fake::Bun => "1.3.0",
            Fake::Uv => "uv 0.9.17 (fake 2026-01-01)",
            Fake::Pip => "pip 26.1 from /fake/site-packages/pip (python 3.13)",
            Fake::Poetry => "Poetry (version 2.4.0)",
            Fake::Cargo => "cargo 1.100.0 (fake 2026-01-01)",
        }
    }

    /// The value that enforces `days` in this manager's own unit and syntax.
    pub fn target(self, days: u32) -> String {
        let minutes = u64::from(days) * 24 * 60;
        match self {
            Fake::Npm | Fake::Poetry => days.to_string(),
            Fake::Pnpm | Fake::Yarn => minutes.to_string(),
            Fake::Bun => (minutes * 60).to_string(),
            Fake::Uv | Fake::Cargo => format!("{days} {}", if days == 1 { "day" } else { "days" }),
            Fake::Pip => format!("P{days}D"),
        }
    }

    /// The setting's key as Lenstica asks the tool for it (CLI-based ones).
    pub fn cli_key(self) -> Option<&'static str> {
        match self {
            Fake::Npm => Some("min-release-age"),
            // pnpm 11 reads `config.yaml`, with camelCase keys.
            Fake::Pnpm => Some("minimumReleaseAge"),
            Fake::Pip => Some("install.uploaded-prior-to"),
            Fake::Poetry => Some("solver.min-release-age"),
            _ => None,
        }
    }

    /// The shell that answers `config` for the CLI-based managers, after
    /// `get KEY` (sets `$value`) and `put KEY VALUE` are defined.
    fn config_handler(self) -> &'static str {
        match self {
            // npm config get KEY | npm config set KEY=VALUE --location=user | npm config delete KEY
            Fake::Npm => {
                r#"case "$1 $2" in
  "config get") get "$3"; echo "${value:-undefined}" ;;
  "config set") put "${3%%=*}" "${3#*=}" ;;
  "config delete") del "$3" ;;
esac"#
            }
            // pnpm config get KEY | pnpm config set --global KEY VALUE | pnpm config delete --global KEY
            Fake::Pnpm => {
                r#"case "$1 $2" in
  "config get") get "$3"; echo "${value:-undefined}" ;;
  "config set") put "$4" "$5" ;;
  "config delete") del "$4" ;;
esac"#
            }
            // pip config get KEY (fails when unset) | pip config --user set KEY VALUE
            Fake::Pip => {
                r#"case "$1 $2" in
  "config get") get "$3"
    if [ -z "$value" ]; then echo "ERROR: No such key - $3" >&2; exit 1; fi
    echo "$value" ;;
  "config --user")
    case "$3" in set) put "$4" "$5" ;; unset) del "$4" ;; esac ;;
esac"#
            }
            // poetry config KEY (0 when unset) | poetry config KEY VALUE
            Fake::Poetry => {
                r#"if [ "$1" = config ]; then
  if [ "$3" = --unset ]; then del "$2"
  elif [ $# -ge 3 ]; then put "$2" "$3"
  else get "$2"; echo "${value:-0}"; fi
fi"#
            }
            _ => "",
        }
    }

    /// How a CLI-based fake's file is written, as the real one's: what leads
    /// its one section, and what is between a key and its value.
    fn format(self) -> (&'static str, &'static str) {
        match self {
            Fake::Npm => ("", "="),
            Fake::Pnpm => ("", ": "),
            Fake::Pip => ("[install]", " = "),
            Fake::Poetry => ("[solver]", " = "),
            _ => ("", ""),
        }
    }
}

/// A finished run of the binary.
pub struct Run {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    fn from(out: Output) -> Self {
        Self {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// Everything the run printed.
    pub fn all(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }

    /// Fail unless the run exited with `code`, showing what it printed.
    #[track_caller]
    pub fn expect_code(&self, code: i32) -> &Self {
        assert_eq!(
            self.code,
            Some(code),
            "unexpected exit status\n--- stdout\n{}\n--- stderr\n{}",
            self.stdout,
            self.stderr
        );
        self
    }

    #[track_caller]
    pub fn ok(&self) -> &Self {
        self.expect_code(0)
    }

    /// stdout as JSON, failing with the text when it is not.
    #[track_caller]
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| {
            panic!("stdout is not JSON ({e}):\n{}", self.stdout);
        })
    }
}

/// A throwaway home for one test, removed when it is dropped.
pub struct Sandbox {
    pub root: PathBuf,
    pub home: PathBuf,
    pub config_home: PathBuf,
    pub state_home: PathBuf,
    pub cache_home: PathBuf,
    pub appdata: PathBuf,
    pub local_appdata: PathBuf,
    pub cargo_home: PathBuf,
    pub bin: PathBuf,
    /// Where the fakes log their calls.
    pub fakes: PathBuf,
    /// The settings file (`LENSTICA_CONFIG`).
    pub config: PathBuf,
}

impl Sandbox {
    /// A sandbox with the base settings and a fake for every package manager
    /// (on Windows, only the ones Lenstica configures through a file).
    pub fn new(name: &str) -> Self {
        let sb = Self::empty(name);
        sb.write_config(BASE_CONFIG);
        for fake in Self::platform_fakes() {
            sb.fake(fake, fake.supported_version());
        }
        sb
    }

    /// The fakes this platform can run: on Windows only those answering
    /// `--version`, as batch files.
    pub fn platform_fakes() -> Vec<Fake> {
        if cfg!(windows) {
            Fake::FILE_BASED.to_vec()
        } else {
            Fake::ALL.to_vec()
        }
    }

    /// Directories only: no settings file, no fakes.
    pub fn empty(name: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = format!(
            "lenstica-it-{}-{}-{name}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let root = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let sb = Self {
            config_home: root.join("xdg-config"),
            state_home: root.join("xdg-state"),
            cache_home: root.join("xdg-cache"),
            appdata: root.join("appdata-roaming"),
            local_appdata: root.join("appdata-local"),
            cargo_home: home.join(".cargo"),
            bin: root.join("bin"),
            fakes: root.join("fakes"),
            config: root.join("lenstica.toml"),
            home,
            root,
        };
        for dir in [
            &sb.home,
            &sb.config_home,
            &sb.state_home,
            &sb.cache_home,
            &sb.appdata,
            &sb.local_appdata,
            &sb.bin,
            &sb.fakes,
            &sb.home.join("code"),
        ] {
            std::fs::create_dir_all(dir).expect("create sandbox directory");
        }
        sb
    }

    pub fn write_config(&self, text: &str) {
        std::fs::write(&self.config, text).expect("write settings");
    }

    pub fn read_config(&self) -> String {
        read(&self.config)
    }

    /// Write a file under the sandbox's home, creating its folders.
    pub fn write_home(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.home.join(rel);
        write(&path, contents);
        path
    }

    /// Write a file under the sandbox's `XDG_CONFIG_HOME`, creating its folders.
    pub fn write_config_home(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.config_home.join(rel);
        write(&path, contents);
        path
    }

    /// Put a fake `fake` that reports `version` on the sandbox's PATH,
    /// replacing any earlier one.
    pub fn fake(&self, fake: Fake, version: &str) {
        let store = self.manager_file(fake);
        let (header, between) = fake.format();
        let log = self.fakes.join(format!("{}.log", fake.id()));
        if cfg!(windows) {
            assert!(
                fake.cli_key().is_none(),
                "the {} fake needs a shell",
                fake.id()
            );
            let script = format!("@echo off\r\necho {version}\r\n");
            write(&self.bin.join(format!("{}.cmd", fake.binary())), &script);
            return;
        }
        let script = format!(
            r#"#!/bin/sh
# A fake {id} for Lenstica's tests.
store='{store}'
header='{header}'
between='{between}'
printf '%s\n' "$*" >> '{log}'
get() {{
  value=''
  key="${{1##*.}}$between"
  if [ -f "$store" ]; then
    while IFS= read -r line; do
      case "$line" in "$key"*) value="${{line#"$key"}}" ;; esac
    done < "$store"
  fi
}}
del() {{
  key="${{1##*.}}$between"
  mkdir -p "${{store%/*}}"
  [ -f "$store" ] || printf '%s' "${{header:+$header
}}" > "$store"
  while IFS= read -r line; do
    case "$line" in "$key"*) ;; *) printf '%s\n' "$line" ;; esac
  done < "$store" > "$store.tmp"
  mv "$store.tmp" "$store"
}}
put() {{
  del "$1"
  printf '%s\n' "$key$2" >> "$store"
}}
if [ "$1" = "--version" ]; then
  echo '{version}'
  exit 0
fi
{handler}
exit 0
"#,
            id = fake.id(),
            store = store.display(),
            log = log.display(),
            handler = fake.config_handler(),
        );
        let path = self.bin.join(fake.binary());
        write(&path, &script);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("make the fake executable");
        }
    }

    /// The value a CLI-based fake holds for `key`, as Lenstica set it.
    pub fn fake_value(&self, fake: Fake, key: &str) -> Option<String> {
        let store = std::fs::read_to_string(self.manager_file(fake)).ok()?;
        let key = key.rsplit('.').next()?;
        store
            .lines()
            .filter_map(|l| l.strip_prefix(key)?.strip_prefix(fake.format().1))
            .next_back()
            .map(str::to_string)
    }

    /// Every command line a fake was run with, one per line.
    pub fn fake_log(&self, fake: Fake) -> String {
        std::fs::read_to_string(self.fakes.join(format!("{}.log", fake.id()))).unwrap_or_default()
    }

    /// The user-level file a manager keeps the setting in.
    pub fn manager_file(&self, fake: Fake) -> PathBuf {
        match fake {
            Fake::Yarn => self.home.join(".yarnrc.yml"),
            // `$XDG_CONFIG_HOME/.bunfig.toml` when that variable is set.
            Fake::Bun => self.config_home.join(".bunfig.toml"),
            Fake::Uv if cfg!(windows) => self.appdata.join("uv").join("uv.toml"),
            Fake::Uv => self.config_home.join("uv").join("uv.toml"),
            Fake::Cargo => self.cargo_home.join("config.toml"),
            Fake::Npm => self.home.join(".npmrc"),
            Fake::Pnpm => self.config_home.join("pnpm").join("config.yaml"),
            // Elsewhere than the other settings on macOS, whatever XDG_CONFIG_HOME says.
            Fake::Pip if cfg!(target_os = "macos") => self.home.join(".config/pip/pip.conf"),
            Fake::Pip => self.config_home.join("pip").join("pip.conf"),
            Fake::Poetry => self.config_home.join("pypoetry").join("config.toml"),
        }
    }

    /// The setting as it stands now, wherever this manager keeps it.
    pub fn setting(&self, fake: Fake) -> Option<String> {
        if let Some(key) = fake.cli_key() {
            return self.fake_value(fake, key);
        }
        let text = std::fs::read_to_string(self.manager_file(fake)).ok()?;
        match fake {
            Fake::Yarn => text
                .lines()
                .filter_map(|l| l.strip_prefix("npmMinimalAgeGate:"))
                .map(|v| v.trim().to_string())
                .next_back(),
            Fake::Bun => toml_at(&text, &["install", "minimumReleaseAge"]),
            Fake::Uv => toml_at(&text, &["exclude-newer"]),
            Fake::Cargo => toml_at(&text, &["registry", "global-min-publish-age"]),
            _ => unreachable!(),
        }
    }

    /// The command, with the sandbox's environment and nothing else.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.args(args)
            .current_dir(&self.home)
            .env_clear()
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_STATE_HOME", &self.state_home)
            .env("XDG_CACHE_HOME", &self.cache_home)
            .env("APPDATA", &self.appdata)
            .env("LOCALAPPDATA", &self.local_appdata)
            .env("CARGO_HOME", &self.cargo_home)
            .env("LENSTICA_CONFIG", &self.config)
            .env("PATH", self.path_var())
            .env("NO_COLOR", "1")
            .env("LANG", "en_US.UTF-8")
            .stdin(Stdio::null());
        // What a process needs to start at all, and its temp directory.
        for var in [
            "TMPDIR",
            "TEMP",
            "TMP",
            "SystemRoot",
            "SYSTEMROOT",
            "windir",
            "ComSpec",
            "PATHEXT",
        ] {
            if let Some(v) = std::env::var_os(var) {
                cmd.env(var, v);
            }
        }
        cmd
    }

    /// The fakes first, then only the system's own directories.
    fn path_var(&self) -> std::ffi::OsString {
        let mut dirs = vec![self.bin.clone()];
        if cfg!(windows) {
            if let Some(root) = std::env::var_os("SystemRoot") {
                dirs.push(PathBuf::from(root).join("System32"));
            }
        } else {
            dirs.extend(["/usr/bin", "/bin"].map(PathBuf::from));
        }
        std::env::join_paths(dirs).expect("valid PATH")
    }

    pub fn run(&self, args: &[&str]) -> Run {
        let out = self
            .command(args)
            .output()
            .unwrap_or_else(|e| panic!("cannot start {BIN}: {e}"));
        Run::from(out)
    }

    /// Run with `input` on stdin (closed afterwards).
    pub fn run_with_input(&self, args: &[&str], input: &str) -> Run {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start {BIN}: {e}"));
        let mut stdin = child.stdin.take().expect("piped stdin");
        stdin.write_all(input.as_bytes()).expect("write stdin");
        drop(stdin);
        Run::from(child.wait_with_output().expect("wait for lenstica"))
    }

    /// Every file under the sandbox whose contents include `needle`.
    pub fn files_containing(&self, needle: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if std::fs::read(&path)
                    .is_ok_and(|b| String::from_utf8_lossy(&b).contains(needle))
                {
                    found.push(path);
                }
            }
        }
        found
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn write(path: &Path, contents: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create parent directory");
    }
    std::fs::write(path, contents).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

#[track_caller]
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// A TOML value at `keys` as text (strings without their quotes).
pub fn toml_at(text: &str, keys: &[&str]) -> Option<String> {
    let table: toml::Value = text.parse::<toml::Table>().ok()?.into();
    let mut value = &table;
    for key in keys {
        value = value.get(key)?;
    }
    Some(match value {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

/// The outcome of `lenstica apply --json` for one manager.
pub fn outcome<'a>(outcomes: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    outcomes
        .as_array()
        .expect("apply --json prints a list")
        .iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no outcome for {id} in {outcomes:#}"))
}
