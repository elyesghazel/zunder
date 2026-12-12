//! Cost of one keystroke: `Engine::search` over a realistic data set. The per-keystroke budget
//! is 5 ms. Run with `cargo bench --bench search`.

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use zunder::engine::{Ctx, Engine, Provider};
use zunder::item::{Action, Item};
use zunder::providers::apps::{App, Apps};
use zunder::providers::windows::{Client, Windows, Workspace};

const APP_NAMES: &[&str] = &[
    "Firefox", "Google Chrome", "Visual Studio Code", "Files", "Terminal", "Kitty", "Alacritty", "Thunderbird",
    "Spotify", "Discord", "Slack", "Obsidian", "GIMP", "Inkscape", "Blender", "VLC Media Player", "LibreOffice Writer",
    "LibreOffice Calc", "Steam", "OBS Studio", "Gnome Calculator", "System Monitor", "Settings", "Document Viewer",
    "Image Viewer", "Text Editor", "Telegram", "Signal", "Zoom", "Postman", "Android Studio", "IntelliJ IDEA",
    "Qt Creator", "Wireshark", "KeePassXC", "Bitwarden", "Syncthing", "Transmission", "Audacity", "Kdenlive",
];

fn apps() -> Vec<App> {
    // the real names plus generated ones up to ~300, like a desktop with many packages
    let mut names: Vec<String> = APP_NAMES.iter().map(|s| (*s).to_owned()).collect();
    let words = ["Network", "Disk", "Font", "Color", "Print", "Sound", "Display", "Power", "Input", "Backup", "Archive", "Mail"];
    let kinds = ["Manager", "Settings", "Viewer", "Utility", "Monitor", "Editor", "Tools"];
    'outer: for w in words {
        for k in kinds {
            names.push(format!("{w} {k}"));
            if names.len() >= 300 {
                break 'outer;
            }
        }
    }
    names
        .into_iter()
        .map(|name| {
            let id = format!("{}.desktop", name.to_lowercase().replace(' ', "-"));
            App {
                exec: name.to_lowercase().replace(' ', "-"),
                generic: format!("{name} application"),
                keywords: "utility;tool".into(),
                categories: "Utility;".into(),
                id,
                name,
                ..Default::default()
            }
        })
        .collect()
}

fn windows() -> Vec<Client> {
    let classes = ["firefox", "kitty", "code", "Google-chrome", "discord", "Spotify", "obsidian", "thunderbird"];
    (0..50)
        .map(|i| Client {
            address: format!("0x{i:x}"),
            class: classes[i % classes.len()].to_owned(),
            title: format!("{} - document {i}", classes[(i * 3) % classes.len()]),
            workspace: Workspace { id: (i % 5) as i64 + 1, name: format!("{}", i % 5 + 1) },
            focus: i as i64,
            mapped: true,
            stable_id: format!("{i}"),
        })
        .collect()
}

/// Stands in for the file search: the real one shells out to `fd`, its inline scoring is this.
struct FileNames(Vec<String>);

impl Provider for FileNames {
    fn title(&self) -> &str {
        "Files"
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        self.0
            .iter()
            .filter_map(|n| {
                Some(Item { id: format!("file:{n}"), title: n.clone(), action: Action::Open(n.clone()), score: cx.score(n)?, ..Default::default() })
            })
            .collect()
    }
}

fn files() -> Vec<String> {
    let stems = ["report", "invoice", "notes", "photo", "main", "config", "flake", "readme", "budget", "screenshot", "todo", "fonts"];
    let exts = ["pdf", "txt", "rs", "png", "toml", "md", "nix", "csv"];
    (0..4000).map(|i| format!("{}-{}.{}", stems[i % stems.len()], i, exts[(i / 7) % exts.len()])).collect()
}

fn engine() -> Engine {
    let mut e = Engine::with_providers(vec![
        Box::new(Windows::bare()),
        Box::new(Apps::with_apps(apps())),
        Box::new(FileNames(files())),
    ]);
    seed_state(&mut e);
    e
}

fn seed_state(e: &mut Engine) {
    for (id, n) in [("app:firefox.desktop", 30), ("app:kitty.desktop", 20), ("app:files.desktop", 8), ("app:visual-studio-code.desktop", 15)] {
        for _ in 0..n {
            e.history.bump_in_memory(id);
        }
    }
    for (q, id) in [("f", "app:firefox.desktop"), ("fir", "app:firefox.desktop"), ("gc", "app:google-chrome.desktop"), ("set", "app:settings.desktop")] {
        e.picks.record_at(q, id, zunder::history::now());
    }
    e.favorites.items = ["Firefox", "Terminal", "Files"]
        .into_iter()
        .map(|t| Item { id: format!("app:{}.desktop", t.to_lowercase()), title: t.into(), ..Default::default() })
        .collect();
}

fn bench_search(c: &mut Criterion) {
    let engine = engine();
    let wins = windows();
    let mut group = c.benchmark_group("search");
    for q in ["f", "fir", "gc", "vsc", "set", "rep"] {
        group.bench_function(q, |b| b.iter(|| black_box(engine.search(black_box(q), &wins, false))));
    }
    group.finish();
}

criterion_group!(benches, bench_search);
criterion_main!(benches);
