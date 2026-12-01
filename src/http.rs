//! HTTP through the system `curl`: present on macOS, Windows 10+ and nearly
//! every Linux, and it keeps TLS out of this binary (which also keeps
//! cross-compiling trivial). Batches run eight transfers in parallel.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::exec;
use crate::files;

const BATCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const USER_AGENT: &str = concat!("lenstica/", env!("CARGO_PKG_VERSION"));

pub fn curl(search: &OsStr) -> Result<PathBuf> {
    exec::find("curl", search).context("`curl` is needed to reach package registries and OSV.dev")
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Options every curl run starts with. `-q` must come first: it keeps the
/// user's `~/.curlrc` from changing what curl does (turning TLS checks off,
/// writing elsewhere, printing headers into the body). Only http(s), and a
/// redirect only to https.
const SAFE: [&str; 5] = ["-q", "--proto", "=http,https", "--proto-redir", "=https"];

/// Whether `url` can be handed to curl: http(s), and nothing that could end a
/// line of a curl config file or start an option.
pub fn safe_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(char::is_control)
}

/// `text` as one segment of a URL's path: everything but unreserved
/// characters percent-encoded, so a name from a lockfile can't add path
/// segments, a query, or a line break.
pub fn segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'@') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// GET every URL, with extra curl options for each (`["--head"]`, or
/// `["--header", "Accept: ..."]`): each response's body in order, `None`
/// where that one failed (a 404 for an unpublished name, say). An error only
/// when nothing at all came back, which means the network is down.
///
/// The bodies wait in a scratch folder under `dir` and are read one at a
/// time as the iterator is used, so a batch of big documents is never all
/// in memory; the folder goes when the iterator does.
pub fn get_many(
    urls: &[String],
    extra: &[&str],
    dir: &Path,
    search: &OsStr,
) -> Result<impl Iterator<Item = Option<String>> + use<>> {
    let scratch = Scratch::new(dir, "get")?;
    if !urls.is_empty() {
        get_batch(urls, &scratch.0, search, extra)?;
    }
    Ok((0..urls.len()).map(move |i| {
        let file = scratch.0.join(i.to_string());
        let body = fs::read_to_string(&file).ok();
        let _ = fs::remove_file(&file);
        body
    }))
}

/// GET every URL, writing response `i` to `dir/i`; a URL that fails simply
/// has no file.
fn get_batch(urls: &[String], dir: &Path, search: &OsStr, extra: &[&str]) -> Result<()> {
    let curl = curl(search)?;
    let mut config = String::new();
    // A URL that isn't safe is left out: it gets no response file, as a name
    // the registry doesn't know does.
    for (i, url) in urls.iter().enumerate().filter(|(_, u)| safe_url(u)) {
        let _ = writeln!(
            config,
            "url = {}\noutput = {}",
            quote(url),
            quote(&dir.join(i.to_string()).to_string_lossy())
        );
    }
    let config_path = dir.join("batch.curlrc");
    fs::write(&config_path, config)
        .with_context(|| format!("cannot write {}", config_path.display()))?;
    let config_arg = config_path.to_string_lossy().into_owned();
    let mut args = SAFE.to_vec();
    args.extend([
        "--parallel",
        "--parallel-max",
        "8",
        "--compressed",
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "120",
        "--user-agent",
        USER_AGENT,
        "--config",
        &config_arg,
    ]);
    args.extend_from_slice(extra);
    let out = exec::run_timeout(&curl, &args, search, BATCH_TIMEOUT)?;
    let _ = fs::remove_file(&config_path);
    let any_output = (0..urls.len()).any(|i| dir.join(i.to_string()).exists());
    // curl's exit 22 is an HTTP error status: the server answered (a 404 for
    // an unknown name), so the network is fine even when nothing came back.
    let answered = out.error_text().contains("(22)");
    if !out.success && !any_output && !answered && !urls.is_empty() {
        bail!("requests failed: {}", out.error_text());
    }
    Ok(())
}

/// POST a JSON body and return the response body.
pub fn post_json(url: &str, body: &str, dir: &Path, search: &OsStr) -> Result<String> {
    if !safe_url(url) {
        bail!("not an http(s) address: {url:?}");
    }
    let curl = curl(search)?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let body_path = dir.join(format!("post-{}.json", files::unique_suffix()));
    fs::write(&body_path, body).with_context(|| format!("cannot write {}", body_path.display()))?;
    let data_arg = format!("@{}", body_path.to_string_lossy());
    let mut args = SAFE.to_vec();
    args.extend([
        "--silent",
        "--show-error",
        "--fail",
        "--compressed",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "300",
        "--user-agent",
        USER_AGENT,
        "--header",
        "Content-Type: application/json",
        "--data-binary",
        &data_arg,
        url,
    ]);
    let out = exec::run_timeout(&curl, &args, search, BATCH_TIMEOUT);
    let _ = fs::remove_file(&body_path);
    let out = out?;
    if !out.success {
        bail!("POST {url} failed: {}", out.error_text());
    }
    Ok(out.stdout)
}

/// GET `url`'s body, with extra curl options for it (`["--header", "Accept: ..."]`).
/// Any HTTP error status is an error.
#[cfg_attr(not(feature = "tray"), allow(dead_code))] // only the app uses it
pub fn get(url: &str, search: &OsStr, extra: &[&str]) -> Result<String> {
    if !safe_url(url) {
        bail!("not an http(s) address: {url:?}");
    }
    let curl = curl(search)?;
    let mut args = SAFE.to_vec();
    args.extend([
        "--silent",
        "--show-error",
        "--fail",
        "--compressed",
        "--location",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "60",
        "--user-agent",
        USER_AGENT,
    ]);
    args.extend_from_slice(extra);
    args.push(url);
    let out = exec::run_timeout(&curl, &args, search, Duration::from_secs(90))?;
    if !out.success {
        bail!("GET {url} failed: {}", out.error_text());
    }
    Ok(out.stdout)
}

/// What a conditional GET brought.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// A new body, and its ETag when the server sent one.
    Modified { body: String, etag: Option<String> },
    /// 304: the copy whose ETag was sent is current.
    NotModified,
}

/// GET `url` unless it still matches `etag` (as an earlier [`Fetched`] gave
/// it). Any HTTP error status is an error, so a 404 or 503 is never mistaken
/// for "not modified". Scratch files go under `dir`.
pub fn get_conditional(
    url: &str,
    etag: Option<&str>,
    dir: &Path,
    search: &OsStr,
) -> Result<Fetched> {
    if !safe_url(url) {
        bail!("not an http(s) address: {url:?}");
    }
    let curl = curl(search)?;
    let scratch = Scratch::new(dir, "download")?;
    let (output, old_etag, new_etag) = (
        scratch.0.join("body"),
        scratch.0.join("etag"),
        scratch.0.join("new-etag"),
    );
    if let Some(etag) = etag {
        fs::write(&old_etag, etag)
            .with_context(|| format!("cannot write {}", old_etag.display()))?;
    }
    let output_arg = output.to_string_lossy();
    let etag_arg = old_etag.to_string_lossy();
    let new_etag_arg = new_etag.to_string_lossy();
    let mut args = SAFE.to_vec();
    args.extend([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--compressed",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "300",
        "--user-agent",
        USER_AGENT,
        "--write-out",
        "%{http_code}",
        "--output",
        &output_arg,
        "--etag-save",
        &new_etag_arg,
    ]);
    if etag.is_some() {
        args.extend(["--etag-compare", &etag_arg]);
    }
    args.push(url);
    let out = exec::run_timeout(&curl, &args, search, BATCH_TIMEOUT)?;
    if !out.success {
        bail!("GET {url} failed: {}", out.error_text());
    }
    if out.stdout.trim() == "304" {
        return Ok(Fetched::NotModified);
    }
    Ok(Fetched::Modified {
        body: fs::read_to_string(&output).with_context(|| format!("{url} returned nothing"))?,
        etag: fs::read_to_string(&new_etag).ok(),
    })
}

/// A scratch directory for one request or batch, removed when dropped.
/// Unique per call: lenses fetching at the same time never share one.
struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path, name: &str) -> Result<Self> {
        let dir = parent.join(format!("{name}-{}", files::unique_suffix()));
        fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name from a lockfile can't add a curl option, a path segment or a query.
    #[test]
    fn a_name_is_one_path_segment() {
        assert_eq!(segment("left-pad"), "left-pad");
        assert_eq!(segment("@scope/name"), "@scope%2Fname");
        assert_eq!(
            segment("x\noutput = /tmp/owned"),
            "x%0Aoutput%20%3D%20%2Ftmp%2Fowned"
        );
        assert_eq!(segment("a?b#c"), "a%3Fb%23c");
    }

    #[test]
    fn only_plain_http_addresses_reach_curl() {
        assert!(safe_url("https://registry.npmjs.org/left-pad"));
        assert!(safe_url("http://localhost:4873/x"));
        for bad in [
            "https://x/a\noutput = ~/.zshrc",
            "https://x/a\rb",
            "file:///etc/passwd",
            "-o /tmp/x",
            "ftp://x",
        ] {
            assert!(!safe_url(bad), "{bad:?}");
        }
    }

    /// `-q` only works as curl's first argument.
    #[test]
    fn the_users_curlrc_is_ignored() {
        assert_eq!(SAFE[0], "-q");
    }

    proptest::proptest! {
        /// Whatever the name, its segment is plain URL characters: nothing that
        /// ends a line, splits a path or starts a query.
        #[test]
        fn a_segment_is_always_plain(name in ".*") {
            let s = segment(&name);
            proptest::prop_assert!(s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~@%".contains(&b)), "{:?}", s);
            let url = format!("https://registry.npmjs.org/{s}");
            proptest::prop_assert!(safe_url(&url));
        }
    }
}
