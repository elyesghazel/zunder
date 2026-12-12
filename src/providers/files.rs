//! Files in your home folder, via `fd`. A few show up in every search from 3 letters on;
//! `f <name>` or `file <name>` searches only files and shows more. `recent` (or `f ` with nothing
//! after it) lists the newest files from GTK's recent-files list, which also rank higher in search.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::engine::{Ctx, Job, Provider, Sink};
use crate::item::{Action, Item};

pub struct Files;

const PREFIXES: &[&str] = &["file ", "f "];
/// Results in the normal search / with the prefix.
const INLINE: usize = 5;
const FULL: usize = 60;
/// Rows for `recent`.
const RECENT: usize = 5;
/// Folders full of files nobody searches for by name.
const SKIP: &[&str] = &[
    "node_modules", "target", "go/pkg", "__pycache__", ".venv", "venv", "site-packages",
    "vendor", "dist", "build", ".git", "Steam", "snap",
];

/// Most entries a folder listing shows, and most it looks at: `/usr/lib` or a mail spool must not
/// stall the list.
const BROWSE_SHOWN: usize = 100;
const BROWSE_SCANNED: usize = 20_000;

fn is_recent(query: &str) -> bool {
    query.trim() == "recent"
}

fn prefixed(query: &str) -> Option<&str> {
    PREFIXES.iter().find_map(|p| query.strip_prefix(p)).map(str::trim)
}

impl Provider for Files {
    fn title(&self) -> &str {
        "Files"
    }

    fn exclusive(&self, query: &str) -> bool {
        prefixed(query).is_some() || is_recent(query) || split_path(query).is_some()
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        if is_recent(cx.query) {
            return recent_items();
        }
        if let Some(path) = split_path(cx.query) {
            return browse(&path, |pattern, text| cx.matcher_score(pattern, text));
        }
        match prefixed(cx.query) {
            Some("") if !super::recent::newest(1).is_empty() => recent_items(),
            Some("") => vec![Item {
                title: "type a file or folder name".into(),
                subtitle: "searches your home folder with fd".into(),
                glyph: "\u{f15b}".into(),
                ..Default::default()
            }],
            _ => Vec::new(), // results come from `deferred`
        }
    }

    fn deferred(&self, cx: &Ctx) -> Option<(String, Job)> {
        let (term, limit) = match prefixed(cx.query) {
            Some(term) if !term.is_empty() => (term.to_owned(), FULL),
            Some(_) => return None,
            // inline only for word-like queries: `30c` or `2+2` shouldn't dig through files
            None if cx.query.chars().count() >= 3 && !cx.switch && cx.query.starts_with(char::is_alphabetic) => {
                (cx.query.trim().to_owned(), INLINE)
            }
            None => return None,
        };
        Some(("Files".into(), Box::new(move |_: &Sink| find(&term, limit))))
    }
}

/// A typed path split at its last `/`.
#[derive(Debug, PartialEq)]
struct TypedPath {
    /// The text up to and including the last `/`, as typed (`~/Do`: `~/`). Tab keeps it.
    typed: String,
    /// The folder it names, `~` expanded.
    dir: PathBuf,
    /// What follows the last `/`: the fuzzy filter, hidden entries show when it starts with `.`.
    filter: String,
}

/// `~/…`, `/…` and `./…` (also `../…`) are paths. Anything else, `2/3` or `a/b`, is not.
fn split_path(query: &str) -> Option<TypedPath> {
    split_path_in(query, &dirs::home_dir().unwrap_or_default())
}

fn split_path_in(query: &str, home: &Path) -> Option<TypedPath> {
    let query = query.trim_start();
    let is_path = query.starts_with("~/") || query.starts_with('/') || query.starts_with("./") || query.starts_with("../");
    if !is_path || query.contains('\n') {
        return None;
    }
    let cut = query.rfind('/')? + 1;
    let (typed, filter) = query.split_at(cut);
    let dir = match typed.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(typed),
    };
    Some(TypedPath { typed: typed.to_owned(), dir, filter: filter.to_owned() })
}

/// The entries of `path.dir` that match its filter: folders first, then by match quality, then
/// by name. `scorer(pattern, text)` is the fuzzy matcher. One `read_dir`, nothing recursive; a
/// folder that is missing or not readable gives a single note instead of an error.
fn browse(path: &TypedPath, scorer: impl Fn(&str, &str) -> Option<i64>) -> Vec<Item> {
    let Ok(read) = std::fs::read_dir(&path.dir) else {
        let what = if path.dir.exists() { "can't read this folder" } else { "no such folder" };
        return vec![Item { title: what.into(), subtitle: path.typed.clone(), glyph: "\u{f071}".into(), ..Default::default() }];
    };
    let show_hidden = path.filter.starts_with('.');
    let mut entries: Vec<(bool, i64, String)> = Vec::new();
    for entry in read.flatten().take(BROWSE_SCANNED) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && !show_hidden {
            continue;
        }
        let score = if path.filter.is_empty() { 0 } else { match scorer(&path.filter, &name) { Some(s) => s, None => continue } };
        // file_type() doesn't hit the disk on Linux; a symlink to a folder counts as a folder
        let is_dir = entry.file_type().map(|t| t.is_dir() || (t.is_symlink() && entry.path().is_dir())).unwrap_or(false);
        entries.push((is_dir, score, name));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase())));
    let total = entries.len();
    entries.truncate(BROWSE_SHOWN);
    let shown = entries.len();
    let mut items: Vec<Item> = entries
        .into_iter()
        .enumerate()
        .map(|(i, (is_dir, _, name))| {
            let full = path.dir.join(&name);
            let full_str = full.to_string_lossy().into_owned();
            let content_type = if is_dir { String::new() } else { gtk4::gio::content_type_guess(Some(&full_str), None).0.to_string() };
            Item {
                id: format!("file:{full_str}"),
                title: if is_dir { format!("{name}/") } else { name.clone() },
                subtitle: if is_dir { String::new() } else { size_text(&full) },
                hint: if is_dir { "folder".into() } else { "file".into() },
                glyph: if is_dir { "\u{f07b}".into() } else { "\u{f15b}".into() },
                icon: icon_name(&content_type, is_dir),
                image: content_type.starts_with("image/").then(|| full_str.clone()),
                action: Action::Open(full_str),
                complete: Some(format!("{}{}{}", path.typed, name, if is_dir { "/" } else { "" })),
                // the engine sorts by score and keeps the order of ties: ours
                score: (shown - i) as i64,
                ..Default::default()
            }
        })
        .collect();
    if items.is_empty() {
        items.push(Item {
            title: if path.filter.is_empty() { "empty folder".into() } else { format!("nothing called “{}”", path.filter) },
            subtitle: path.typed.clone(),
            glyph: "\u{f07b}".into(),
            ..Default::default()
        });
    } else if total > shown {
        // the cap is not silent: say how to narrow it down
        if let Some(last) = items.last_mut() {
            last.subtitle = format!("{shown} of {total}, type more to narrow down");
        }
    }
    items
}

fn size_text(path: &Path) -> String {
    let Ok(meta) = std::fs::metadata(path) else { return String::new() };
    let b = meta.len() as f64;
    match b {
        b if b < 1024.0 => format!("{b} B"),
        b if b < 1024.0 * 1024.0 => format!("{:.0} KB", b / 1024.0),
        b if b < 1024.0 * 1024.0 * 1024.0 => format!("{:.1} MB", b / 1048576.0),
        b => format!("{:.1} GB", b / 1073741824.0),
    }
}

/// The newest recent files, or a note when there are none.
fn recent_items() -> Vec<Item> {
    let home = dirs::home_dir().unwrap_or_default().to_string_lossy().into_owned();
    let items: Vec<Item> = super::recent::newest(RECENT)
        .into_iter()
        .enumerate()
        .map(|(i, path)| file_item(path, 1000 - i as i64, &home, "recent"))
        .collect();
    if !items.is_empty() {
        return items;
    }
    vec![Item {
        title: "no recent files".into(),
        subtitle: "files you open in other apps show up here".into(),
        glyph: "\u{f15b}".into(),
        ..Default::default()
    }]
}

/// `fd` over $HOME (hidden and git-ignored files skipped), ranked by how well the name matches.
fn find(term: &str, limit: usize) -> Vec<Item> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut words = term.split_whitespace().map(str::to_lowercase);
    let Some(first) = words.next() else { return Vec::new() };
    let rest: Vec<String> = words.collect();
    // the Windows bundle ships fd.exe next to zunder.exe
    let bundled = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("fd.exe"))).filter(|p| p.exists());
    let mut fd = Command::new(bundled.unwrap_or_else(|| "fd".into()));
    crate::platform::no_window(&mut fd);
    fd.args(["--ignore-case", "--absolute-path", "--max-results", "300"]);
    for dir in SKIP {
        fd.args(["--exclude", dir]);
    }
    fd.args(["--", &regex::escape(&first)]).arg(&home);
    let out = fd.output().or_else(|_| {
        // Debian and Ubuntu ship fd as `fdfind`
        let mut alt = Command::new("fdfind");
        alt.args(fd.get_args()).output()
    });
    let Ok(out) = out else {
        // only `f …` says so; inline results just stay empty
        return if limit == INLINE { Vec::new() } else { vec![super::missing_tool("fd", "finds the files", "")] };
    };
    let home_str = home.to_string_lossy().into_owned();
    let recent = super::recent::boosts();
    let mut found: Vec<(i64, String)> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|p| p.trim_end_matches('/').to_owned())
        .filter(|p| {
            let lower = p.to_lowercase();
            rest.iter().all(|w| lower.contains(w.as_str()))
        })
        .map(|p| {
            let name = Path::new(&p).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let stem = Path::new(&p).file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let depth = p.matches('/').count() as i64;
            let score = if name == first || stem == first {
                300
            } else if name.starts_with(&first) {
                200
            } else {
                100
            } - depth * 10
                - name.len() as i64 / 4
                + recent.get(&p).copied().unwrap_or(0);
            (score, p)
        })
        .collect();
    found.sort_by_key(|x| std::cmp::Reverse(x.0));
    found
        .into_iter()
        .take(limit)
        .map(|(score, path)| file_item(path, score, &home_str, ""))
        .collect()
}

/// A result row for a file or folder; `hint` defaults to its kind.
fn file_item(path: String, score: i64, home: &str, hint: &str) -> Item {
    let p = Path::new(&path);
    let is_dir = p.is_dir();
    let content_type = if is_dir { String::new() } else { gtk4::gio::content_type_guess(Some(&path), None).0.to_string() };
    let parent = p.parent().map(|d| d.to_string_lossy().replacen(home, "~", 1)).unwrap_or_default();
    Item {
        id: format!("file:{path}"),
        title: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone()),
        subtitle: parent,
        hint: if !hint.is_empty() { hint } else if is_dir { "folder" } else { "file" }.into(),
        glyph: if is_dir { "\u{f07b}".into() } else { "\u{f15b}".into() },
        icon: icon_name(&content_type, is_dir),
        image: content_type.starts_with("image/").then(|| path.clone()),
        action: Action::Open(path.clone()),
        score,
        ..Default::default()
    }
}

fn icon_name(content_type: &str, is_dir: bool) -> String {
    if is_dir {
        return "folder".into();
    }
    gtk4::gio::content_type_get_generic_icon_name(content_type).map(|s| s.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sp(q: &str) -> Option<TypedPath> {
        split_path_in(q, Path::new("/home/me"))
    }

    fn contains(pattern: &str, text: &str) -> Option<i64> {
        text.to_lowercase().contains(&pattern.to_lowercase()).then_some(1)
    }

    /// A scratch folder with `Docs/`, `bin/`, `a.txt`, `B.md`, `.hidden`, `.config/`.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zunder-files-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for d in ["Docs", "bin", ".config"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        for f in ["a.txt", "B.md", ".hidden"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        dir
    }

    /// A listing of `dir` with a typed prefix of `T/`, whatever the system's paths look like.
    fn tp(dir: &Path, filter: &str) -> TypedPath {
        TypedPath { typed: "T/".into(), dir: dir.to_owned(), filter: filter.into() }
    }

    fn titles(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.title.as_str()).collect()
    }

    #[test]
    fn parses_paths() {
        let p = sp("~/Do").unwrap();
        assert_eq!((p.typed.as_str(), p.dir.as_path(), p.filter.as_str()), ("~/", Path::new("/home/me/"), "Do"));
        let p = sp("~/src/zun").unwrap();
        assert_eq!((p.typed.as_str(), p.dir.as_path(), p.filter.as_str()), ("~/src/", Path::new("/home/me/src/"), "zun"));
        let p = sp("/etc/").unwrap();
        assert_eq!((p.dir.as_path(), p.filter.as_str()), (Path::new("/etc/"), ""));
        assert_eq!(sp("/").unwrap().dir, Path::new("/"));
        assert_eq!(sp("./x").unwrap().dir, Path::new("./"));
        assert_eq!(sp("../").unwrap().dir, Path::new("../"));
    }

    #[test]
    fn leaves_other_queries_alone() {
        for q in ["", "~", "firefox", "2/3", "a/b", "30c to f", "f /etc", ".hidden", "~foo/bar", "1/2/3"] {
            assert!(sp(q).is_none(), "{q:?}");
        }
    }

    #[test]
    fn dirs_first_hidden_off() {
        let dir = scratch("list");
        let items = browse(&tp(&dir, ""), contains);
        assert_eq!(titles(&items), ["bin/", "Docs/", "a.txt", "B.md"]);
        assert_eq!(items[0].complete.as_deref(), Some("T/bin/"));
        assert_eq!(items[2].complete.as_deref(), Some("T/a.txt"));
        assert_eq!(items[0].action, Action::Open(dir.join("bin").to_string_lossy().into_owned()));
        // the engine keeps this order: scores strictly fall
        assert!(items.windows(2).all(|w| w[0].score > w[1].score));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn filter_and_dot() {
        let dir = scratch("filter");
        assert_eq!(titles(&browse(&tp(&dir, "do"), contains)), ["Docs/"]);
        assert_eq!(titles(&browse(&tp(&dir, ".c"), contains)), [".config/"]);
        assert_eq!(titles(&browse(&tp(&dir, "zzz"), contains)), ["nothing called “zzz”"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_folder_is_a_note() {
        let items = browse(&tp(Path::new("/definitely/not/here"), "x"), contains);
        assert_eq!(titles(&items), ["no such folder"]);
        assert_eq!(items[0].action, Action::None);
    }

    #[test]
    fn caps_the_list() {
        let dir = scratch("cap");
        for i in 0..BROWSE_SHOWN + 20 {
            fs::write(dir.join(format!("f{i:03}")), "").unwrap();
        }
        let items = browse(&tp(&dir, "f"), contains);
        assert_eq!(items.len(), BROWSE_SHOWN);
        assert!(items.last().unwrap().subtitle.contains("of 120"));
        fs::remove_dir_all(dir).unwrap();
    }
}
