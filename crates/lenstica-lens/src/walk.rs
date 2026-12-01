//! Walking the search roots for files the way every lens should: without
//! following links, never into a folder the user left out, and past the
//! folders nothing worth finding lives in.

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

pub use walkdir::DirEntry;

use crate::Exclude;

/// Folders never worth descending into: dependency trees, build output and
/// caches. Hidden folders (`.git`, `.venv`, `.next`) are left out as well,
/// by [`is_skipped`].
pub const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "vendor",
    "venv",
    "env",
    "__pycache__",
    "site-packages",
    "bower_components",
    "Pods",
    "DerivedData",
    "Library",
];

/// Whether a folder called `name` is one to pass by: hidden, or one of [`SKIP_DIRS`].
pub fn is_skipped(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

/// Every file under `roots`, at most `max_depth` below its root, with the
/// root it was found under. Roots that are not folders, or are excluded, are
/// passed by; below a root, a folder is entered when `exclude` does not
/// skip it and `enter(root, folder)` agrees. Links are not followed.
pub fn files<'a, F>(
    roots: &'a [PathBuf],
    exclude: &'a Exclude,
    max_depth: usize,
    enter: F,
) -> impl Iterator<Item = (&'a Path, DirEntry)> + 'a
where
    F: Fn(&Path, &DirEntry) -> bool + Clone + 'a,
{
    roots
        .iter()
        .filter(move |r| r.is_dir() && !exclude.skips(r))
        .flat_map(move |root| {
            let enter = enter.clone();
            WalkDir::new(root)
                .max_depth(max_depth)
                .follow_links(false)
                .into_iter()
                .filter_entry(move |e| {
                    e.depth() == 0
                        || !e.file_type().is_dir()
                        || (!exclude.skips(e.path()) && enter(root, e))
                })
                .flatten()
                .filter(|e| e.file_type().is_file())
                .map(move |e| (root.as_path(), e))
        })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn finds_files_past_skipped_and_excluded_folders() {
        let root = std::env::temp_dir().join(format!("lenstica-walk-{}", std::process::id()));
        for dir in [
            "app/src",
            "app/node_modules/x",
            "app/.git",
            "old",
            "deep/a/b",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "app/.env",
            "app/src/a",
            "app/node_modules/x/b",
            "app/.git/c",
            "old/d",
            "deep/a/b/e",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        let roots = [root.clone(), root.join("missing")];
        let exclude = Exclude::new([PathBuf::from("old")]);
        let enter = |_: &Path, e: &DirEntry| !is_skipped(&e.file_name().to_string_lossy());
        let mut found: Vec<String> = files(&roots, &exclude, 3, enter)
            .map(|(r, e)| {
                assert_eq!(r, root);
                let rel = e.path().strip_prefix(&root).unwrap();
                rel.to_string_lossy().replace('\\', "/")
            })
            .collect();
        found.sort();
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, ["app/.env", "app/src/a"]);
    }
}
