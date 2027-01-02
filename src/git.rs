//! What Lenstica reads of the repositories it finds: their worktrees, and when
//! a file in one last changed.
//!
//! A repository is read as data. Its git folder's files are read here, and git
//! is asked only for objects, from a git folder of Lenstica's own: the
//! repository's settings, attributes, hooks and index never take part. Keep it
//! that way: never point git at a folder that was searched, and read nothing in
//! one that isn't a plain file of a sensible size.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{self, Component, Path, PathBuf, Prefix};

use anyhow::Result;
use chrono::{DateTime, Utc};
use walkdir::WalkDir;

use crate::exec;
use crate::files;

/// `HEAD`, a ref, or a file naming another folder: one short line.
const MAX_LINE_FILE: u64 = 64 * 1024;
const MAX_PACKED_REFS: u64 = 64 * 1024 * 1024;
const MAX_CONFIG: u64 = 4 * 1024 * 1024;
/// Files and folders among a repository's objects; git packs them long before.
const MAX_OBJECTS: usize = 200_000;
/// Links to links, as many as Windows follows.
const MAX_LINKS: usize = 63;

/// A checkout: a repository's own, or a linked worktree of one.
pub struct Checkout {
    root: PathBuf,
    /// Its git folder, with its `HEAD`: `.git`, or `.git/worktrees/<id>` of
    /// the repository a linked worktree belongs to.
    dir: PathBuf,
    /// The git folder its branches and objects are in, shared by every worktree.
    common: PathBuf,
}

impl Checkout {
    /// The checkout whose top folder is `root`.
    pub fn at(root: &Path) -> Option<Self> {
        let root = path::absolute(root).ok()?;
        let git = root.join(".git");
        let (dir, common) = if fs::symlink_metadata(&git).ok()?.is_dir() {
            (git.clone(), git)
        } else {
            let dir = named_folder(&git)?;
            let common = match read_short(&dir, "commondir") {
                Some(named) => follow(&dir, &named)?,
                None => dir.clone(),
            };
            (dir, common)
        };
        Some(Self { root, dir, common })
    }

    /// The checkout `file` is in.
    fn containing(file: &Path) -> Option<Self> {
        file.ancestors()
            .skip(1)
            .find(|dir| is_checkout(dir))
            .and_then(Self::at)
    }

    /// The main checkout's top folder (the git folder itself for a bare repository).
    pub fn main(&self) -> &Path {
        match self.common.parent() {
            Some(parent) if self.common.ends_with(".git") => parent,
            _ => &self.common,
        }
    }

    /// Every linked worktree of this repository that is still there, and that
    /// names this repository as its own.
    pub fn worktrees(&self) -> Vec<PathBuf> {
        let entries = plain(&self.common, "worktrees").map(fs::read_dir);
        let Some(Ok(entries)) = entries else {
            return Vec::new();
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|entry| {
                let dir = entry.path();
                let git = follow(&dir, &read_short(&dir, "gitdir")?)?;
                let root = git.parent().filter(|_| git.ends_with(".git"))?;
                let back = named_folder(&git)?.canonicalize().ok()?;
                (back == dir.canonicalize().ok()?).then(|| root.to_path_buf())
            })
            .collect();
        found.sort();
        found
    }

    /// The commit checked out. `None` before the first commit, and where refs
    /// are kept in a way not read here (reftable, SHA-256).
    fn head(&self) -> Option<String> {
        let head = read_short(&self.dir, "HEAD")?;
        let Some(name) = head.strip_prefix("ref:").map(str::trim) else {
            return commit_id(&head);
        };
        if !name.starts_with("refs/") {
            return None;
        }
        if let Some(id) = read_short(&self.common, name) {
            return commit_id(&id);
        }
        read_up_to(&plain(&self.common, "packed-refs")?, MAX_PACKED_REFS)?
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(_, packed)| *packed == name)
            .and_then(|(id, _)| commit_id(id))
    }
}

/// Whether a checkout's top folder is `dir`: `.git` is a folder in a
/// repository's own, and a file in a linked worktree.
pub fn is_checkout(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(".git")).is_ok_and(|m| m.is_dir() || m.is_file())
}

/// The text of `name` (`config`, `HEAD`) in the git folder of the repository at `root`.
pub fn read(root: &Path, name: &str) -> Option<String> {
    read_up_to(&plain(&plain(root, ".git")?, name)?, MAX_CONFIG)
}

/// Dates files by the history of the repositories they are in.
pub struct History {
    git: PathBuf,
    search: OsString,
    /// The git folder git is run from.
    own: PathBuf,
    /// Whether a repository's objects can be read, by their folder.
    readable: HashMap<PathBuf, bool>,
}

impl History {
    /// With `own` as the folder for a git folder of Lenstica's; `None` without git.
    pub fn new(own: PathBuf, search: &OsStr) -> Option<Self> {
        Some(Self {
            git: exec::find("git", search)?,
            search: search.to_os_string(),
            own,
            readable: HashMap::new(),
        })
    }

    /// When `file` last changed in its repository's history; `None` when it is
    /// not as committed there.
    pub fn committed_at(&mut self, file: &Path) -> Option<DateTime<Utc>> {
        let file = path::absolute(file).ok()?;
        let checkout = Checkout::containing(&file)?;
        let head = checkout.head()?;
        let objects = plain(&checkout.common, "objects")?;
        // Only files of its own: none borrowed from a folder it names, no links.
        let readable = self.readable.entry(objects.clone()).or_insert_with(|| {
            only_files(&objects) && !objects.join("info").join("alternates").exists()
        });
        if !*readable {
            return None;
        }
        let name = file
            .strip_prefix(&checkout.root)
            .ok()?
            .iter()
            .map(OsStr::to_str)
            .collect::<Option<Vec<_>>>()?
            .join("/");
        prepare(&self.own).ok()?;
        let shallow = plain(&checkout.common, "shallow").filter(|p| p.is_file());
        let ask = |args: &[&str]| {
            let out = exec::run_with(&self.git, args, &self.search, |command| {
                // None of what this process may have inherited from a git it runs under.
                for (key, _) in std::env::vars_os() {
                    // In any case, as Windows names them.
                    if key
                        .to_string_lossy()
                        .to_ascii_uppercase()
                        .starts_with("GIT_")
                    {
                        command.env_remove(key);
                    }
                }
                command
                    .env("GIT_DIR", &self.own)
                    .env("GIT_OBJECT_DIRECTORY", &objects)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", self.own.join("config"))
                    .env("GIT_LITERAL_PATHSPECS", "1");
                if let Some(shallow) = &shallow {
                    command.env("GIT_SHALLOW_FILE", shallow);
                }
            })
            .ok()?;
            out.success.then_some(out.stdout)
        };
        let blob = format!("{head}:{name}");
        let current = fs::read(&file).ok()?;
        let current = String::from_utf8_lossy(&current);
        // Git for Windows checks text out with its own line endings.
        let unix = current.replace("\r\n", "\n");
        // Its size first: what was committed may be far larger than the file is now.
        let size: usize = ask(&["cat-file", "-s", &blob])?.trim().parse().ok()?;
        if size != current.len() && size != unix.len() {
            return None;
        }
        let committed = ask(&["cat-file", "blob", &blob])?;
        if committed != current && committed != unix {
            return None;
        }
        let last = ask(&["rev-list", "-1", "--timestamp", &head, "--", &name])?;
        let (seconds, _) = last.trim().split_once(' ')?;
        DateTime::from_timestamp(seconds.parse().ok()?, 0)
    }
}

/// An empty git folder at `own`, for git to run from.
fn prepare(own: &Path) -> Result<()> {
    for dir in ["objects", "refs"] {
        fs::create_dir_all(own.join(dir))?;
    }
    for (name, text) in [
        (
            "config",
            "[core]\n\trepositoryformatversion = 0\n\tbare = true\n\tcommitGraph = false\n",
        ),
        ("HEAD", "ref: refs/heads/none\n"),
    ] {
        let path = own.join(name);
        if files::read_optional(&path)?.as_deref() != Some(text) {
            files::write_state(&path, text)?;
        }
    }
    Ok(())
}

/// The folder a `.git` file names (`gitdir: <folder>`).
fn named_folder(git: &Path) -> Option<PathBuf> {
    let folder = git.parent()?;
    follow(folder, read_short(folder, ".git")?.strip_prefix("gitdir:")?)
}

/// `named`, as a file in `base` gives it: absolute, or from `base`. Only on
/// this computer: reading from a Windows network share signs in to it.
fn follow(base: &Path, named: &str) -> Option<PathBuf> {
    let named = Path::new(named.trim());
    if named.as_os_str().is_empty() || on_a_share(named) {
        return None;
    }
    let mut path = PathBuf::new();
    for part in base.join(named).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::CurDir => {}
            part => path.push(part),
        }
        if cfg!(windows) && links_to_a_share(&path) {
            return None;
        }
    }
    Some(path)
}

/// Whether `path` is a link, or a link to one, to a share. Each link is read
/// without going where it points.
fn links_to_a_share(path: &Path) -> bool {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let Ok(to) = fs::read_link(&path) else {
            return false;
        };
        if on_a_share(&to) {
            return true;
        }
        path.pop();
        path.push(to);
    }
    true
}

/// Whether a path is on a Windows network share, or is a device.
fn on_a_share(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(c, Component::Prefix(p) if !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    })
}

fn commit_id(text: &str) -> Option<String> {
    (text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.to_string())
}

/// `name` under `dir`, with no link on the way to it or at its end.
fn plain(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut path = dir.to_path_buf();
    for part in Path::new(name).components() {
        let Component::Normal(part) = part else {
            return None;
        };
        path.push(part);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
    }
    Some(path)
}

/// Whether everything under `dir` is a file or a folder, and not too much of it.
fn only_files(dir: &Path) -> bool {
    let mut entries = WalkDir::new(dir).into_iter();
    let plain = entries
        .by_ref()
        .take(MAX_OBJECTS)
        .all(|entry| entry.is_ok_and(|e| e.file_type().is_file() || e.file_type().is_dir()));
    plain && entries.next().is_none()
}

fn read_short(dir: &Path, name: &str) -> Option<String> {
    let text = read_up_to(&plain(dir, name)?, MAX_LINE_FILE)?;
    Some(text.trim().to_string())
}

/// A file's text, unless it is longer than `max` bytes.
fn read_up_to(path: &Path, max: u64) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= max).then_some(text)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// A folder for one test, removed when it is dropped.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("lenstica-git-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            // As git gives it: macOS's temp folder is behind a link.
            #[cfg(unix)]
            let dir = dir.canonicalize().unwrap();
            Self(dir)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        fn committed_at(&self, file: &Path) -> Option<i64> {
            let search = exec::search_path(&[]);
            let mut history = History::new(self.0.join("own"), &search).expect("git is installed");
            history.committed_at(file).map(|t| t.timestamp())
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Run git in `dir`, committing at `time`; what it printed.
    fn git(dir: &Path, time: i64, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .env("GIT_COMMITTER_DATE", format!("{time} +0000"))
            .output()
            .expect("git is installed");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    const FIRST: i64 = 1_700_000_000;
    const SECOND: i64 = 1_710_000_000;

    /// `app`, with a lockfile from its first commit and another from its second.
    fn app(dir: &Dir) -> PathBuf {
        dir.write("app/web [1]/package-lock.json", "{}\n");
        let app = dir.0.join("app");
        git(&app, FIRST, &["init", "-q"]);
        git(&app, FIRST, &["add", "."]);
        git(&app, FIRST, &["commit", "-qm", "one"]);
        dir.write("app/Cargo.lock", "version = 4\n");
        git(&app, SECOND, &["add", "."]);
        git(&app, SECOND, &["commit", "-qm", "two"]);
        app
    }

    #[test]
    fn a_files_own_last_commit_dates_it() {
        let dir = Dir::new("dates");
        let app = app(&dir);
        let (web, cargo) = (
            app.join("web [1]/package-lock.json"),
            app.join("Cargo.lock"),
        );
        let both = || (dir.committed_at(&web), dir.committed_at(&cargo));
        assert_eq!(both(), (Some(FIRST), Some(SECOND)));
        // Packed objects and refs, a detached HEAD, and a linked worktree.
        git(&app, SECOND, &["gc", "-q"]);
        git(&app, SECOND, &["pack-refs", "--all"]);
        assert_eq!(both(), (Some(FIRST), Some(SECOND)));
        let linked = dir.0.join("linked");
        git(
            &app,
            SECOND,
            &["worktree", "add", "-q", linked.to_str().unwrap()],
        );
        assert_eq!(dir.committed_at(&linked.join("Cargo.lock")), Some(SECOND));
        git(&app, SECOND, &["checkout", "-q", "--detach"]);
        assert_eq!(both(), (Some(FIRST), Some(SECOND)));
        // The same text with Windows line endings is still as committed.
        fs::write(&cargo, "version = 4\r\n").unwrap();
        assert_eq!(dir.committed_at(&cargo), Some(SECOND));
    }

    #[test]
    fn a_file_not_as_committed_has_no_commit_date() {
        let dir = Dir::new("changed");
        let app = app(&dir);
        fs::write(app.join("Cargo.lock"), "version = 3\n").unwrap();
        assert_eq!(dir.committed_at(&app.join("Cargo.lock")), None);
        let untracked = dir.write("app/yarn.lock", "# yarn\n");
        assert_eq!(dir.committed_at(&untracked), None);
        // Ignored now, and deleted by an earlier commit.
        git(
            &app,
            SECOND,
            &["rm", "-q", "--cached", "web [1]/package-lock.json"],
        );
        dir.write("app/.gitignore", "package-lock.json\n");
        git(&app, SECOND, &["add", ".gitignore"]);
        git(&app, SECOND, &["commit", "-qm", "three"]);
        assert_eq!(
            dir.committed_at(&app.join("web [1]/package-lock.json")),
            None
        );
        // No repository, and one without commits.
        assert_eq!(dir.committed_at(&dir.write("loose/Cargo.lock", "")), None);
        let empty = dir.write("empty/Cargo.lock", "");
        git(empty.parent().unwrap(), FIRST, &["init", "-q"]);
        assert_eq!(dir.committed_at(&empty), None);
    }

    #[test]
    fn a_shallow_clone_dates_from_its_oldest_commit() {
        let dir = Dir::new("shallow");
        app(&dir);
        git(
            &dir.0,
            SECOND,
            &["clone", "-q", "--no-local", "--depth=1", "app", "clone"],
        );
        let clone = dir.0.join("clone");
        assert_eq!(
            dir.committed_at(&clone.join("web [1]/package-lock.json")),
            Some(SECOND)
        );
    }

    #[test]
    fn objects_kept_in_another_folder_are_not_read() {
        let dir = Dir::new("borrowed");
        app(&dir);
        git(&dir.0, SECOND, &["clone", "-q", "--shared", "app", "clone"]);
        assert!(dir.0.join("clone/.git/objects/info/alternates").exists());
        assert_eq!(dir.committed_at(&dir.0.join("clone/Cargo.lock")), None);
    }

    #[test]
    fn worktrees_are_the_ones_that_name_the_repository_back() {
        let dir = Dir::new("worktrees");
        let app = app(&dir);
        let (kept, gone, taken) = (dir.0.join("kept"), dir.0.join("gone"), dir.0.join("taken"));
        for path in [&kept, &gone, &taken] {
            let path = path.to_str().unwrap();
            git(&app, SECOND, &["worktree", "add", "-q", "--detach", path]);
        }
        fs::remove_dir_all(&gone).unwrap();
        // Another repository is at `taken` now.
        fs::remove_dir_all(&taken).unwrap();
        fs::create_dir(&taken).unwrap();
        git(&taken, SECOND, &["init", "-q"]);
        let real = |paths: Vec<PathBuf>| -> Vec<PathBuf> {
            paths.iter().map(|p| p.canonicalize().unwrap()).collect()
        };
        let checkout = Checkout::at(&app).unwrap();
        assert_eq!(checkout.main(), app);
        assert_eq!(real(checkout.worktrees()), real(vec![kept.clone()]));
        // From the worktree, the same; and with its folders named relative to it.
        let linked = Checkout::at(&kept).unwrap();
        assert_eq!(
            linked.main().canonicalize().unwrap(),
            app.canonicalize().unwrap()
        );
        assert_eq!(real(linked.worktrees()), real(vec![kept.clone()]));
        fs::write(kept.join(".git"), "gitdir: ../app/.git/worktrees/kept\n").unwrap();
        fs::write(
            app.join(".git/worktrees/kept/gitdir"),
            "../../../../kept/.git\n",
        )
        .unwrap();
        assert_eq!(real(checkout.worktrees()), real(vec![kept]));
    }

    /// Only plain files of a repository's own are read, and its history only
    /// when there is nothing else among its objects.
    #[cfg(unix)]
    #[test]
    fn links_and_pipes_in_a_git_folder_are_not_read() {
        use std::os::unix::fs::symlink;
        let pipe = |path: &Path| {
            let made = Command::new("mkfifo").arg(path).status().unwrap();
            assert!(made.success());
        };
        let dir = Dir::new("links");
        let app = app(&dir);
        let (git_dir, lockfile) = (app.join(".git"), app.join("Cargo.lock"));
        assert_eq!(dir.committed_at(&lockfile), Some(SECOND));
        for name in [
            "objects/info/commit-graph",
            "objects/pack/a.idx",
            "objects/other",
        ] {
            let path = git_dir.join(name);
            pipe(&path);
            assert_eq!(dir.committed_at(&lockfile), None, "{name}");
            fs::remove_file(&path).unwrap();
            symlink("/dev/zero", &path).unwrap();
            assert_eq!(dir.committed_at(&lockfile), None, "{name}");
            fs::remove_file(&path).unwrap();
        }
        for name in ["HEAD", "config", "refs", "objects"] {
            let (path, kept) = (git_dir.join(name), dir.0.join(name));
            fs::rename(&path, &kept).unwrap();
            symlink(&kept, &path).unwrap();
            assert_eq!(read(&app, name), None, "{name}");
            if name != "config" {
                assert_eq!(dir.committed_at(&lockfile), None, "{name}");
            }
            fs::remove_file(&path).unwrap();
            pipe(&path);
            assert_eq!(read(&app, name), None, "{name}");
            fs::remove_file(&path).unwrap();
            fs::rename(&kept, &path).unwrap();
        }
        assert_eq!(dir.committed_at(&lockfile), Some(SECOND));
        // Nor is the git folder itself, when it is a link or a pipe.
        assert!(is_checkout(&app) && read(&app, "config").is_some());
        let kept = dir.0.join("kept");
        fs::rename(&git_dir, &kept).unwrap();
        symlink(&kept, &git_dir).unwrap();
        assert!(!is_checkout(&app) && read(&app, "config").is_none());
        assert_eq!(dir.committed_at(&lockfile), None);
        fs::remove_file(&git_dir).unwrap();
        pipe(&git_dir);
        assert!(!is_checkout(&app) && Checkout::at(&app).is_none());
    }

    #[test]
    fn a_file_that_was_far_larger_is_not_read_whole() {
        let dir = Dir::new("large");
        let app = app(&dir);
        dir.write("app/Cargo.lock", &"x".repeat(1 << 20));
        git(&app, SECOND, &["commit", "-qam", "large"]);
        assert_eq!(dir.committed_at(&app.join("Cargo.lock")), Some(SECOND));
        dir.write("app/Cargo.lock", "version = 4\n");
        assert_eq!(dir.committed_at(&app.join("Cargo.lock")), None);
    }

    #[test]
    fn a_ref_outside_refs_is_not_read() {
        let dir = Dir::new("refs");
        let app = app(&dir);
        let id = git(&app, SECOND, &["rev-parse", "HEAD"]);
        dir.write("app/.git/elsewhere", &id);
        for name in ["elsewhere", "refs/../elsewhere", "../../id", "/id"] {
            fs::write(app.join(".git/HEAD"), format!("ref: {name}\n")).unwrap();
            assert!(Checkout::at(&app).unwrap().head().is_none(), "{name}");
        }
    }

    #[test]
    fn folders_are_followed_on_this_computer_only() {
        let base = std::env::temp_dir();
        assert_eq!(
            follow(&base.join("a/b"), "../c\n"),
            Some(base.join("a").join("c"))
        );
        assert_eq!(follow(&base, " \n"), None);
        #[cfg(windows)]
        for share in [
            r"\\server\share\x",
            "//server/share/x",
            r"\\?\UNC\server\share\x",
            r"\\.\pipe\x",
        ] {
            assert_eq!(follow(&base, share), None, "{share}");
        }
    }
}
