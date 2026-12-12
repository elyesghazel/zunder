//! Recently used files from GTK's `~/.local/share/recently-used.xbel`, for `recent` and for
//! ranking in file search. The file is parsed once and again only when its mtime changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// How many of the newest entries are kept; plenty for a boost and for the list.
const KEEP: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: String,
}

/// Local files from an xbel document, newest first. A small scan instead of an XML crate: it only
/// needs the `href` and the timestamps of each `<bookmark …>` tag.
pub fn parse(xml: &str) -> Vec<Recent> {
    let mut found: Vec<(String, String)> = xml
        .split("<bookmark")
        .skip(1)
        .filter_map(|chunk| {
            let tag = &chunk[..chunk.find('>')?];
            let href = attr(tag, "href")?;
            let path = percent_decode(&unescape(href.strip_prefix("file://")?));
            let when = ["modified", "visited", "added"].iter().find_map(|k| attr(tag, k)).unwrap_or_default();
            Some((when.to_owned(), path))
        })
        .collect();
    // ISO 8601 timestamps sort as text
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().take(KEEP).map(|(_, path)| Recent { path }).collect()
}

/// The value of `name="…"` in a tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(h), Some(l)) = (bytes.get(i + 1).and_then(|b| hex(*b)), bytes.get(i + 2).and_then(|b| hex(*b)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parsed list keyed by the file it came from and its mtime.
type Cached = Option<(PathBuf, SystemTime, Arc<Vec<Recent>>)>;
static CACHE: Mutex<Cached> = Mutex::new(None);

fn xbel_path() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("recently-used.xbel")
}

/// Everything in `file`, newest first; re-read only when its mtime changed.
fn load(file: &Path) -> Arc<Vec<Recent>> {
    let Some(mtime) = std::fs::metadata(file).and_then(|m| m.modified()).ok() else { return Arc::default() };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((path, at, list)) = cache.as_ref()
        && path == file
        && *at == mtime
    {
        return Arc::clone(list);
    }
    let list = Arc::new(std::fs::read_to_string(file).map(|x| parse(&x)).unwrap_or_default());
    *cache = Some((file.to_owned(), mtime, Arc::clone(&list)));
    list
}

/// The newest `n` recent files that still exist.
pub fn newest(n: usize) -> Vec<String> {
    newest_in(&xbel_path(), n)
}

fn newest_in(file: &Path, n: usize) -> Vec<String> {
    load(file).iter().map(|r| r.path.as_str()).filter(|p| Path::new(p).exists()).map(str::to_owned).take(n).collect()
}

/// Search bonus per recent path: the newest gets the most.
pub fn boosts() -> HashMap<String, i64> {
    boosts_in(&xbel_path())
}

fn boosts_in(file: &Path) -> HashMap<String, i64> {
    const TOP: usize = 50;
    load(file).iter().take(TOP).enumerate().map(|(i, r)| (r.path.clone(), 150 - i as i64)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../tests/fixtures/recently-used.xbel");

    #[test]
    fn parses_local_files_newest_first() {
        let paths: Vec<String> = parse(FIXTURE).into_iter().map(|r| r.path).collect();
        assert_eq!(
            paths,
            ["/home/test/new.rs", "/home/test/café.md", "/home/test/My Report & Notes.pdf", "/home/test/old.txt"]
        );
    }

    #[test]
    fn skips_web_links_and_garbage() {
        assert!(parse("").is_empty());
        assert!(parse("<bookmark href=\"https://x.org\" modified=\"1\">").is_empty());
        assert!(parse("<bookmark nothing>").is_empty());
    }

    #[test]
    fn newest_skips_missing_files_and_caches_by_mtime() {
        let dir = std::env::temp_dir().join(format!("zunder-recent-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.txt"), dir.join("gone.txt"));
        std::fs::write(&a, "x").unwrap();
        let xbel = dir.join("recently-used.xbel");
        let doc = |files: &[(&Path, &str)]| {
            let marks: String =
                files.iter().map(|(p, t)| format!("<bookmark href=\"file://{}\" modified=\"{t}\"/>", p.display())).collect();
            format!("<xbel>{marks}</xbel>")
        };
        std::fs::write(&xbel, doc(&[(&a, "2024-01-01T00:00:00Z"), (&b, "2024-02-01T00:00:00Z")])).unwrap();
        assert_eq!(newest_in(&xbel, 5), [a.to_string_lossy().into_owned()]);
        let boosts = boosts_in(&xbel);
        assert_eq!(boosts[&*b.to_string_lossy()], 150);
        assert_eq!(boosts[&*a.to_string_lossy()], 149);
        assert!(!boosts.contains_key("/elsewhere"));

        // an unchanged mtime serves the cached list, even if the content differs
        let mtime = std::fs::metadata(&xbel).unwrap().modified().unwrap();
        std::fs::write(&xbel, doc(&[])).unwrap();
        std::fs::File::options().write(true).open(&xbel).unwrap().set_modified(mtime).unwrap();
        assert_eq!(newest_in(&xbel, 5).len(), 1);
        // a new mtime reloads
        std::fs::File::options().write(true).open(&xbel).unwrap().set_modified(mtime + std::time::Duration::from_secs(5)).unwrap();
        assert!(newest_in(&xbel, 5).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
