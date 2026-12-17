//! The start screen ("Home"): pinned tiles, what `@zunder.home` plugins just found, and the
//! apps. Only the data side lives here; `ui.rs` draws it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::engine::Section;
use crate::item::Item;
use crate::providers::plugins::Plugin;

/// Ids of plugin items on the start screen. They are passing things like login codes: never
/// written to the history, the launch log or favorites (which sync), and no keybinds.
pub const ID_PREFIX: &str = "home:";
pub const MAX_PINNED: usize = 5;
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
    /// The empty query's apps, most used first (`start_apps` of them), minus the tiles.
    pub apps: Vec<Item>,
}

/// The start screen from the empty query's `sections`. Pinned are the favorites, or the most
/// used apps when there are none; the apps list holds the rest of the apps.
pub fn build(sections: &[Section]) -> Home {
    let section = |title: &str| sections.iter().find(|s| s.title == title).map(|s| s.items.as_slice()).unwrap_or_default();
    let favorites: Vec<Item> = section("Favorites").iter().filter(|i| !is_clip(i)).take(MAX_PINNED).cloned().collect();
    let all_apps = section("Apps");
    let pinned: Vec<Item> = if favorites.is_empty() { all_apps.iter().take(MAX_PINNED).cloned().collect() } else { favorites };
    let notices = sections
        .iter()
        .filter(|s| !matches!(s.title.as_str(), "Favorites" | "Apps" | "Windows") && !s.items.is_empty())
        .cloned()
        .collect();
    let tiles: Vec<String> = pinned.iter().map(key).collect();
    let apps = all_apps.iter().filter(|a| !tiles.contains(&key(a))).cloned().collect();
    Home { pinned, notices, apps }
}

fn key(item: &Item) -> String {
    if item.id.is_empty() { format!("title:{}", item.title) } else { item.id.clone() }
}

fn is_clip(item: &Item) -> bool {
    crate::providers::clipboard::is_clip(item) || item.id.starts_with("clip")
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
    use crate::item::Action;

    fn item(id: &str) -> Item {
        Item { id: id.into(), title: id.into(), action: Action::Run("x".into()), ..Default::default() }
    }

    fn section(title: &str, ids: &[&str]) -> Section {
        Section { title: title.into(), items: ids.iter().map(|i| item(i)).collect(), busy: false }
    }

    fn ids(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn pins_favorites_or_else_the_top_apps() {
        let apps = section("Apps", &["app:a", "app:b", "app:c", "app:d", "app:e", "app:f"]);
        let favs = section("Favorites", &["clip:00ff", "app:z", "cmd:theme"]);
        let home = build(&[favs, apps.clone()]);
        // pinned clips are clipboard content, not a tile
        assert_eq!(ids(&home.pinned), ["app:z", "cmd:theme"]);
        let home = build(&[apps]);
        assert_eq!(ids(&home.pinned), ["app:a", "app:b", "app:c", "app:d", "app:e"]);
        // the top apps are tiles already: the list goes on from there
        assert_eq!(ids(&home.apps), ["app:f"]);
    }

    #[test]
    fn lists_every_app_in_order_but_the_tiles() {
        let apps = section("Apps", &["app:b", "app:z", "app:a", "app:c"]);
        let favs = section("Favorites", &["app:z", "cmd:theme"]);
        let home = build(&[section("Windows", &["w"]), favs, apps]);
        assert_eq!(ids(&home.apps), ["app:b", "app:a", "app:c"]);
        assert!(build(&[]).apps.is_empty());
    }

    #[test]
    fn notices_keep_their_section() {
        let update = section("Update", &["cmd:update"]);
        let home = build(&[section("Windows", &["w"]), update.clone(), section("Apps", &["app:a"])]);
        assert_eq!(home.notices, [update]);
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
