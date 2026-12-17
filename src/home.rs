//! The start screen ("Home"): pinned tiles, what `@zunder.home` plugins just found, and the
//! newest launches. Only the data side lives here; `ui.rs` draws it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};

use crate::engine::Section;
use crate::item::{Action, Item};
use crate::providers::plugins::Plugin;
use crate::store::Entry;

/// Ids of plugin items on the start screen. They are passing things like login codes: never
/// written to the history, the launch log or favorites (which sync), and no keybinds.
pub const ID_PREFIX: &str = "home:";
pub const MAX_PINNED: usize = 5;
const MAX_RECENT: usize = 8;
/// How long a home plugin may take. It isn't stopped when zunder closes, so a slow fetch (mail
/// over IMAP) still lands, and the next open shows it at once.
const RUN_LIMIT: Duration = Duration::from_secs(20);
/// What the last run found is shown right away on the next open for this long; the fresh run
/// replaces it a moment later.
const SHOW_CACHED: Duration = Duration::from_secs(60);
/// No new run this soon after the last one finished (Backspace back to an empty query).
const RERUN_AFTER: Duration = Duration::from_secs(5);

/// Whether an item came from a home plugin and must leave no trace.
pub fn is_passing(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

/// What the start screen shows, top to bottom (the plugin items come separately).
#[derive(Debug, Default, PartialEq)]
pub struct Home {
    pub pinned: Vec<Item>,
    /// Sections that aren't apps, windows or favorites, e.g. "zunder 0.9 is out".
    pub notices: Vec<Section>,
    pub recent: Vec<Item>,
}

/// The start screen from the empty query's `sections` and the launch log (newest first).
/// Pinned are the favorites, or the most used apps when there are none; recent are the newest
/// launches not pinned already, or more apps on a fresh install.
pub fn build(sections: &[Section], launches: Vec<Entry>, now: i64) -> Home {
    let section = |title: &str| sections.iter().find(|s| s.title == title).map(|s| s.items.as_slice()).unwrap_or_default();
    let favorites: Vec<Item> = section("Favorites").iter().filter(|i| !is_clip(i)).take(MAX_PINNED).cloned().collect();
    let apps = section("Apps");
    let pinned = if favorites.is_empty() { apps.iter().take(MAX_PINNED).cloned().collect() } else { favorites };
    let notices = sections
        .iter()
        .filter(|s| !matches!(s.title.as_str(), "Favorites" | "Apps" | "Windows") && !s.items.is_empty())
        .cloned()
        .collect();

    let mut seen: Vec<String> = pinned.iter().map(key).collect();
    let mut recent = Vec::new();
    for Entry { at, item } in launches {
        if recent.len() >= MAX_RECENT {
            break;
        }
        // a window may be gone by now, and clips are private
        if is_clip(&item) || matches!(item.action, Action::Focus(_) | Action::Window { .. } | Action::None) {
            continue;
        }
        let k = key(&item);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        recent.push(Item { hint: ago(at, now), ..item });
    }
    if recent.is_empty() {
        recent = apps.iter().filter(|a| !seen.contains(&key(a))).take(MAX_RECENT).cloned().collect();
    }
    Home { pinned, notices, recent }
}

fn key(item: &Item) -> String {
    if item.id.is_empty() { format!("title:{}", item.title) } else { item.id.clone() }
}

fn is_clip(item: &Item) -> bool {
    crate::providers::clipboard::is_clip(item) || item.id.starts_with("clip")
}

/// `now`, `5m ago`, `3h ago`, `yesterday`, `4d ago`, then the date.
pub fn ago(at: i64, now: i64) -> String {
    let s = (now - at).max(0);
    let Some(then) = Local.timestamp_opt(at, 0).single() else { return String::new() };
    let Some(today) = Local.timestamp_opt(now, 0).single() else { return String::new() };
    let days = (today.date_naive() - then.date_naive()).num_days();
    match s {
        0..60 => "now".into(),
        60..3600 => format!("{}m ago", s / 60),
        _ if days == 0 => format!("{}h ago", s / 3600),
        _ if days == 1 => "yesterday".into(),
        _ if days < 7 => format!("{days}d ago"),
        _ => then.format("%-d %b").to_string(),
    }
}

/// `482913` → `482 913`, so a code reads at a glance. Display only: Enter copies the original.
pub fn grouped(value: &str) -> String {
    let digits = value.chars().all(|c| c.is_ascii_digit());
    let size = match value.len() {
        6 | 9 => 3,
        8 => 4,
        _ => return value.to_owned(),
    };
    if !digits {
        return value.to_owned();
    }
    value.as_bytes().chunks(size).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

struct Runs {
    items: Vec<Item>,
    finished: Option<Instant>,
    running: bool,
}

static RUNS: Mutex<Runs> = Mutex::new(Runs { items: Vec::new(), finished: None, running: false });

/// What the home plugins found on their last run, if that was recent.
pub fn cached() -> Vec<Item> {
    let runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    match runs.finished {
        Some(at) if at.elapsed() < SHOW_CACHED => runs.items.clone(),
        _ => Vec::new(),
    }
}

/// Ask every home plugin for its item on a worker thread; `done` gets the result there. Does
/// nothing while a run is still going or one just finished, and nothing without home plugins.
/// Never blocks: the start screen is drawn without waiting for it.
pub fn refresh(plugins: Vec<Plugin>, done: impl FnOnce(Vec<Item>) + Send + 'static) {
    {
        let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
        if plugins.is_empty() {
            runs.items.clear();
            return;
        }
        if runs.running || runs.finished.is_some_and(|t| t.elapsed() < RERUN_AFTER) {
            return;
        }
        runs.running = true;
    }
    std::thread::spawn(move || {
        let t = Instant::now();
        // side by side: one slow plugin doesn't hold up the others
        let handles: Vec<_> = plugins
            .into_iter()
            .map(|p| std::thread::spawn(move || crate::providers::plugins::home_item(&p, RUN_LIMIT)))
            .collect();
        let items: Vec<Item> = handles.into_iter().filter_map(|h| h.join().ok().flatten()).collect();
        crate::ui::timing("home plugins", t);
        {
            let mut runs = RUNS.lock().unwrap_or_else(|e| e.into_inner());
            runs.items = items.clone();
            runs.finished = Some(Instant::now());
            runs.running = false;
        }
        done(items);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> Item {
        Item { id: id.into(), title: id.into(), action: Action::Run("x".into()), ..Default::default() }
    }

    fn section(title: &str, ids: &[&str]) -> Section {
        Section { title: title.into(), items: ids.iter().map(|i| item(i)).collect(), busy: false }
    }

    fn launch(at: i64, id: &str) -> Entry {
        Entry { at, item: item(id) }
    }

    #[test]
    fn pins_favorites_or_else_the_top_apps() {
        let apps = section("Apps", &["app:a", "app:b", "app:c", "app:d", "app:e", "app:f"]);
        let favs = section("Favorites", &["clip:00ff", "app:z", "cmd:theme"]);
        let home = build(&[favs, apps.clone()], Vec::new(), 0);
        // pinned clips are clipboard content, not a tile
        assert_eq!(home.pinned.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["app:z", "cmd:theme"]);
        let home = build(&[apps], Vec::new(), 0);
        assert_eq!(home.pinned.len(), MAX_PINNED);
        assert_eq!(home.pinned[0].id, "app:a");
        // nothing launched yet: the rest of the apps fill "recent"
        assert_eq!(home.recent[0].id, "app:f");
    }

    #[test]
    fn recent_is_the_newest_launches_once_each() {
        let now = 1_000_000;
        let favs = section("Favorites", &["app:pinned"]);
        let mut window = launch(now - 5, "win");
        window.item.action = Action::Focus("0x1".into());
        let launches = vec![
            launch(now - 30, "app:new"),
            launch(now - 120, "app:pinned"),
            window,
            launch(now - 200, "clip:1234"),
            launch(now - 4000, "app:new"),
            launch(now - 7200, "app:old"),
        ];
        let home = build(&[favs], launches, now);
        let got: Vec<(&str, &str)> = home.recent.iter().map(|i| (i.id.as_str(), i.hint.as_str())).collect();
        assert_eq!(got, [("app:new", "now"), ("app:old", "2h ago")]);
    }

    #[test]
    fn notices_keep_their_section() {
        let update = section("Update", &["cmd:update"]);
        let home = build(&[section("Windows", &["w"]), update.clone(), section("Apps", &["app:a"])], Vec::new(), 0);
        assert_eq!(home.notices, [update]);
    }

    #[test]
    fn says_how_long_ago() {
        let now = Local::now().timestamp();
        assert_eq!(ago(now - 10, now), "now");
        assert_eq!(ago(now - 125, now), "2m ago");
        assert_eq!(ago(now + 50, now), "now");
    }

    #[test]
    fn groups_codes() {
        assert_eq!(grouped("482913"), "482 913");
        assert_eq!(grouped("12345678"), "1234 5678");
        assert_eq!(grouped("4829"), "4829");
        assert_eq!(grouped("AB12CD"), "AB12CD");
        assert_eq!(grouped("Login link"), "Login link");
    }

    #[test]
    fn passing_items_are_marked() {
        assert!(is_passing("home:Mail Codes"));
        assert!(!is_passing("app:home.desktop"));
    }
}
