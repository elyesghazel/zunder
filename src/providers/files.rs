//! Files in your home folder, via `fd`. A few show up in every search from 3 letters on;
//! `f <name>` or `file <name>` searches only files and shows more. `recent` (or `f ` with nothing
//! after it) lists the newest files from GTK's recent-files list, which also rank higher in search.

use std::path::Path;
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
        prefixed(query).is_some() || is_recent(query)
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        if is_recent(cx.query) {
            return recent_items();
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
