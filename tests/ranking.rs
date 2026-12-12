//! Result order for the open-type-Enter loop, through the public engine API.

use zunder::engine::Engine;
use zunder::item::{Action, Item};
use zunder::providers::apps::{App, Apps};
use zunder::providers::windows::{Client, Windows, Workspace};

fn app(name: &str) -> App {
    let id = format!("{}.desktop", name.to_lowercase().replace(' ', "-"));
    App { id, name: name.into(), exec: name.to_lowercase().replace(' ', "-"), ..Default::default() }
}

fn engine(names: &[&str]) -> Engine {
    Engine::with_providers(vec![Box::new(Windows::bare()), Box::new(Apps::with_apps(names.iter().map(|n| app(n)).collect()))])
}

fn id(name: &str) -> String {
    format!("app:{}.desktop", name.to_lowercase().replace(' ', "-"))
}

/// Section order, then item order: `Section/Title` of every row.
fn order(e: &Engine, q: &str, wins: &[Client]) -> Vec<String> {
    let (sections, _) = e.search(q, wins, false);
    sections.iter().flat_map(|s| s.items.iter().map(move |i| format!("{}/{}", s.title, i.title))).collect()
}

fn first(e: &Engine, q: &str) -> String {
    order(e, q, &[]).into_iter().next().unwrap_or_default()
}

fn fav(e: &mut Engine, name: &str) {
    e.favorites.items.push(Item { id: id(name), title: name.into(), action: Action::None, ..Default::default() });
}

fn window(class: &str, title: &str) -> Client {
    Client {
        address: "0x1".into(),
        class: class.into(),
        title: title.into(),
        workspace: Workspace { id: 1, name: "1".into() },
        mapped: true,
        ..Default::default()
    }
}

const NAMES: &[&str] = &[
    "Google Chrome", "Chromium", "Visual Studio Code", "Vim", "Firefox", "Files", "Terminal", "Determinant Calculator",
    "Gnome Character Map", "Config Interface Tool", "Wolf Mirror Tool", "Fireworks Designer", "Calendar",
];

#[test]
fn acronym_ranks_word_starts_first() {
    let e = engine(NAMES);
    let got = order(&e, "gc", &[]);
    assert_eq!(got[0], "Apps/Google Chrome", "{got:?}");
    let got = order(&e, "vsc", &[]);
    assert_eq!(got[0], "Apps/Visual Studio Code", "{got:?}");
}

#[test]
fn name_prefix_beats_match_in_the_middle() {
    let e = engine(NAMES);
    let got = order(&e, "term", &[]);
    assert_eq!(got[0], "Apps/Terminal", "{got:?}");
    let got = order(&e, "cal", &[]);
    assert_eq!(got[0], "Apps/Calendar", "{got:?}");
}

#[test]
fn favorite_beats_similar_match() {
    let mut e = engine(NAMES);
    assert_eq!(first(&e, "fir"), "Apps/Firefox");
    fav(&mut e, "Fireworks Designer");
    let got = order(&e, "fir", &[]);
    assert_eq!(got[0], "Apps/Fireworks Designer", "{got:?}");
    // equally weak matches: the favorite leads
    let mut e = engine(NAMES);
    fav(&mut e, "Wolf Mirror Tool");
    let got = order(&e, "fir", &[]);
    let wolf = got.iter().position(|t| t.ends_with("Wolf Mirror Tool"));
    let config = got.iter().position(|t| t.ends_with("Config Interface Tool")).unwrap_or(usize::MAX);
    assert!(wolf.is_some_and(|w| w < config), "{got:?}");
}

#[test]
fn favorite_does_not_override_a_strong_match() {
    let mut e = engine(NAMES);
    fav(&mut e, "Config Interface Tool"); // scattered f-i-r
    let got = order(&e, "fir", &[]);
    assert_eq!(got[0], "Apps/Firefox", "{got:?}");
}

#[test]
fn open_window_ranks_above_launching_the_app() {
    let e = engine(NAMES);
    let wins = [window("firefox", "Inbox - Mozilla Firefox")];
    let got = order(&e, "fir", &wins);
    assert_eq!(got[0], "Windows/Inbox - Mozilla Firefox", "{got:?}");
    // even when the app has the launch history
    let mut e = engine(NAMES);
    for _ in 0..30 {
        e.history.bump_in_memory(&id("Firefox"));
    }
    let got = order(&e, "fir", &wins);
    assert_eq!(got[0], "Windows/Inbox - Mozilla Firefox", "{got:?}");
}

#[test]
fn remembered_pick_leads_for_the_same_query() {
    let mut e = engine(NAMES);
    assert_eq!(first(&e, "f"), "Apps/Firefox");
    let before = order(&e, "fi", &[]);
    assert_eq!(before[0], "Apps/Firefox");
    for _ in 0..3 {
        e.picks.record_at("f", &id("Files"), zunder::history::now());
    }
    let got = order(&e, "f", &[]);
    assert_eq!(got[0], "Apps/Files", "{got:?}");
    // a different query is not steered by it
    assert_eq!(first(&e, "fir"), "Apps/Firefox");
}

#[test]
fn pick_for_a_longer_query_helps_its_prefix() {
    let mut e = engine(&["Files", "Fireworks Designer", "Firefox Developer Tools"]);
    let got = order(&e, "fi", &[]);
    let other = got.iter().find(|t| !t.ends_with("Fireworks Designer")).cloned().unwrap();
    for _ in 0..3 {
        e.picks.record_at("firew", &id("Fireworks Designer"), zunder::history::now());
    }
    let got2 = order(&e, "fi", &[]);
    assert_eq!(got2[0], "Apps/Fireworks Designer", "{got:?} -> {got2:?} ({other})");
}

#[test]
fn pick_does_not_hide_better_matches_of_other_queries() {
    let mut e = engine(NAMES);
    e.picks.record_at("gc", &id("Config Interface Tool"), zunder::history::now());
    let got = order(&e, "gc", &[]);
    // one pick is a nudge, the acronym match still leads
    assert_eq!(got[0], "Apps/Google Chrome", "{got:?}");
}
