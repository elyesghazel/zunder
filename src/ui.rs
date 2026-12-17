//! The overlay: a full-screen dimmed layer surface with a terminal-styled panel in the middle.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use gtk::{gdk, glib, graphene, prelude::*};
use gtk4 as gtk;

use crate::actions;
use crate::config;
use crate::settings_window;
use crate::store;
use crate::theme;
use crate::engine::{Engine, Job, Section, Sink};
use crate::home;
use crate::item::Item;
use crate::providers::windows::{self, Client};
use crate::ipc;

const SWITCH_HINT: &str = "↵ focus   ^↵ bring here   ^W close   ^M minimize   ^1-9 move   ^K more   type to search";
const PLACEHOLDER: &str = "search apps, windows, commands…";
const PREVIEW_WIDTH: i32 = 420;
/// The switcher's window screenshots get a wider column than launcher image previews.
const SWITCH_PREVIEW_WIDTH: i32 = 760;
const ICON_SIZE: i32 = 20;
/// The launcher's left rail; it comes out of the configured width.
const RAIL_WIDTH: i32 = 168;
/// The rail's mode shortcuts: name, what it shows as its key, what a click types, provider title.
const MODES: [(&str, &str, &str, &str); 7] = [
    ("Clipboard", "clip", "clip ", "Clipboard"),
    ("Files", "f", "f ", "Files"),
    ("Emoji", ":", ":", "Emoji"),
    ("History", "history", "history ", "History"),
    ("Shell", ">", ">", "Shell"),
    ("Themes", "theme", "theme ", "Themes"),
    ("Settings", "settings", "settings ", "Settings"),
];
/// The start screen's bottom strip: key, name, what a click types, provider title. Home plugins'
/// prefixes go after Files.
const HOME_MODES: [(&str, &str, &str, &str); 4] = [
    ("clip", "clipboard", "clip ", "Clipboard"),
    ("f", "files", "f ", "Files"),
    (":", "emoji", ":", "Emoji"),
    (">", "shell", ">", "Shell"),
];
/// ALT+TAB thumbnail size; the screenshot is fitted inside.
const TILE_WIDTH: i32 = 280;
const TILE_HEIGHT: i32 = 175;
const TILE_COLUMNS: usize = 5;
/// The app icon next to a tile's name; the overview's is a bit smaller.
const TILE_ICON_SIZE: i32 = 32;
/// The overview's thumbnails are smaller: every workspace has to fit next to each other.
const OVERVIEW_TILE: (i32, i32) = (220, 138);
const OVERVIEW_GROUPS_PER_LINE: u32 = 6;

struct State {
    engine: Engine,
    windows: Vec<Client>,
    items: Vec<Item>,
    /// One per item: the row and its `▏` marker.
    rows: Vec<(gtk::ListBoxRow, gtk::Label)>,
    selected: usize,
    switch: bool,
    /// Opened with `overview`: the switcher stays open until a window is picked (no Alt to release).
    hold: bool,
    /// What's on screen, so late results from background jobs can be merged in.
    sections: Vec<Section>,
    /// Bumped on every query so stale background results are dropped.
    seq: u64,
    /// The window got focus since it was shown (closing on focus loss waits for this).
    had_focus: bool,
    /// The preview column is open (ALT+TAB with previews, or images in the results).
    preview_column: bool,
    /// Ctrl+B was pressed: the next key combo becomes a global keybind for this item.
    recording: Option<Item>,
    /// When Hyprland last said Alt went up while the switcher wasn't open yet: on a quick tap
    /// the release can arrive before `switch` does.
    alt_up: Option<std::time::Instant>,
    /// ALT+TAB shows the thumbnail grid instead of the panel (until you type).
    strip: bool,
    /// One per item while `strip` is on.
    tiles: Vec<Tile>,
    /// Ctrl+K: the action menu of an item is showing instead of the results.
    menu: Option<Menu>,
    /// The window that was active when zunder opened: where `clip` pastes to (address, class).
    prev_window: Option<(String, String)>,
    /// The section the rail narrows the results to; `None` shows all of them.
    filter: Option<String>,
    /// The filter the rows on screen were built with.
    shown_filter: Option<String>,
    /// What the rail's type rows are, in order: `None` is "All", then section titles.
    rail_entries: Vec<Option<String>>,
    /// What the rail last showed, so an unchanged rail isn't rebuilt on every keystroke.
    rail_key: String,
    /// One per item: the title of the section it came from, for the action bar.
    kinds: Vec<String>,
    /// What the action bar last showed.
    bar_key: String,
    /// The start screen is showing (Home): `items` are its tiles, plugin items and rows.
    home: bool,
    /// One per item while `home` is on, for the selection.
    cells: Vec<gtk::Widget>,
    /// How many of the first items are pinned tiles.
    home_tiles: usize,
    /// The tile Up goes back to.
    home_tile: usize,
    /// The empty query's results Home was drawn from.
    home_sections: Vec<Section>,
    /// What the `@zunder.home` plugins found.
    home_codes: Vec<Item>,
    /// What Home last drew, so reopening doesn't rebuild it.
    home_key: String,
}

/// What Ctrl+K opened, and what to go back to.
struct Menu {
    item: Item,
    query: String,
    from_strip: bool,
}

/// One window in the ALT+TAB grid: its screenshot, or the app icon until there is one.
struct Tile {
    child: gtk::FlowBoxChild,
    picture: gtk::Picture,
    placeholder: gtk::Widget,
    preview: Option<String>,
    /// Thumbnail size: the ALT+TAB grid's or the overview's.
    size: (i32, i32),
}

/// Turns the ALT+TAB grid into the overview's workspace groups.
struct Group {
    title: String,
    items: Vec<Item>,
}

struct Ui {
    window: gtk::ApplicationWindow,
    panel: gtk::Box,
    entry: gtk::Entry,
    list: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    status: gtk::Label,
    /// Which provider took over the prompt: `calc`, `time`, `clip` …; hidden otherwise.
    chip: gtk::Label,
    /// Result types with counts and the mode shortcuts, left of the list (`rail` setting).
    rail: gtk::ScrolledWindow,
    rail_types: gtk::Box,
    rail_modes: gtk::Box,
    bar: ActionBar,
    /// The results (with rail and preview), or Home on an empty query.
    stack: gtk::Stack,
    home_scroll: gtk::ScrolledWindow,
    home_box: gtk::Box,
    /// The action bar, or Home's strip of modes.
    bars: gtk::Stack,
    foot: gtk::Box,
    preview: Preview,
    switcher: gtk::Box,
    /// The grid, or one titled grid per workspace in the overview.
    groups: gtk::Box,
    groups_scroll: gtk::ScrolledWindow,
    /// Window keys under the overview.
    switch_hint: gtk::Label,
    state: RefCell<State>,
    plugin_tx: async_channel::Sender<Batch>,
    /// `seq` for background jobs: they stop (and kill their scripts) once it moves on.
    live: Arc<AtomicU64>,
    capture_tx: async_channel::Sender<String>,
    home_tx: async_channel::Sender<Vec<Item>>,
}

/// Results from a background job for query `seq`. `first` is its first message (it makes the
/// section, later ones append); `done` means the job ended.
struct Batch {
    seq: u64,
    title: String,
    items: Vec<Item>,
    first: bool,
    done: bool,
}

/// Run `job` on this thread, streaming what it finds to the UI until it ends or `live` moves past `seq`.
fn run_job(seq: u64, title: String, job: Job, tx: async_channel::Sender<Batch>, live: Arc<AtomicU64>) {
    let sent = Arc::new(AtomicBool::new(false));
    let sink = {
        let (tx, title, sent) = (tx.clone(), title.clone(), sent.clone());
        Sink::new(
            move |items| {
                let first = !sent.swap(true, Ordering::Relaxed);
                let _ = tx.send_blocking(Batch { seq, title: title.clone(), items, first, done: false });
            },
            move || live.load(Ordering::Relaxed) != seq,
        )
    };
    let items = job(&sink);
    let first = !sent.load(Ordering::Relaxed);
    let _ = tx.send_blocking(Batch { seq, title, items, first, done: true });
}

/// The bottom line: the selected result, what Enter does with it and the other keys.
struct ActionBar {
    name: gtk::Label,
    kind: gtk::Label,
    actions: gtk::Box,
}

/// Right-hand pane in ALT+TAB mode: a screenshot of the selected window.
struct Preview {
    pane: gtk::Box,
    picture: gtk::Picture,
    text: gtk::TextView,
    text_scroll: gtk::ScrolledWindow,
    /// command → output, so moving through the list doesn't rerun it
    text_cache: RefCell<std::collections::HashMap<String, String>>,
    title: gtk::Label,
    meta: gtk::Label,
}

pub fn run(initial: Option<&'static str>) -> ExitCode {
    crate::platform::init();
    let (tx, rx) = async_channel::unbounded::<String>();
    if let Err(e) = ipc::listen(tx.clone()) {
        eprintln!("zunder: {e}");
        return ExitCode::FAILURE;
    }
    crate::sync::spawn();
    crate::providers::clipboard::watch();
    // 0.8.0 logged clipboard entries in plain text: take them out of the launch log
    std::thread::spawn(store::scrub_launches);
    let app = gtk::Application::builder()
        .application_id("dev.zunder.Zunder")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        std::mem::forget(app.hold());
        load_css();
        // after GTK is up: the macOS menu bar item needs the running NSApplication
        crate::platform::init_tray(tx.clone());
        let ui = Ui::build(app);
        let t = std::time::Instant::now();
        crate::platform::warm_up(&ui.window);
        // Windows: build the start screen now too. Its first icons load the image decoder and
        // fonts (half a second on a company laptop); the first open then reuses the rows.
        if cfg!(windows) {
            ui.refresh();
        }
        timing("warm up", t);
        if let Some(cmd) = initial {
            ui.command(cmd);
        }
        let rx = rx.clone();
        glib::spawn_future_local(async move {
            while let Ok(cmd) = rx.recv().await {
                if let Some(t) = ipc::sent_at() {
                    timing("hotkey → main loop", t);
                }
                if let Some(t) = ipc::received_at() {
                    timing("socket → main loop", t);
                }
                ui.command(&cmd);
            }
        });
    });
    let code = app.run_with_args::<&str>(&[]);
    crate::platform::stop_tray();
    let _ = std::fs::remove_file(ipc::socket_path());
    if code == glib::ExitCode::SUCCESS { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

thread_local! {
    static CONFIG_CSS: gtk::CssProvider = gtk::CssProvider::new();
    static THEME_CSS: gtk::CssProvider = gtk::CssProvider::new();
}

/// Font, size, dim, theme and accent from config.toml, between the built-in CSS and style.css.
fn apply_config_css() {
    let cfg = config::get();
    let css = format!(
        ".panel, .switcher {{ font-family: \"{}\", \"JetBrainsMono NF\", monospace; font-size: {}pt; }}\nwindow.zunder {{ background: alpha(black, {}); }}\n",
        cfg.font.replace('"', ""),
        cfg.font_size,
        // no full-screen backdrop on Windows: the window only wraps the panel and stays clear
        if cfg!(windows) { 0.0 } else { cfg.dim.clamp(0.0, 1.0) }
    );
    CONFIG_CSS.with(|p| p.load_from_string(&css));

    // @define-color in a higher-priority provider recolors the rules in style.css
    let mut colors = theme::css(&cfg.theme);
    if !cfg.accent.is_empty() {
        colors += &format!("\n@define-color accent {};\n", cfg.accent.replace([';', '}', '{'], ""));
    }
    THEME_CSS.with(|p| p.load_from_string(&colors));
}

/// Fonts shipped next to the binary (`<prefix>/share/fonts`, the Windows bundle) go straight into
/// GTK's font map, so they work without being installed and without the OS looking them up.
fn add_bundled_fonts() {
    use gtk::pango::prelude::FontMapExt;
    // Windows: <prefix>\share\fonts; macOS app: Contents/Resources/share/fonts
    let Some(base) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.to_path_buf())) else {
        return;
    };
    let Some(dir) = [base.join("share").join("fonts"), base.join("Resources").join("share").join("fonts")]
        .into_iter()
        .find(|d| d.is_dir())
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let font_map = gtk::Label::new(None).pango_context().font_map();
    let Some(font_map) = font_map else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
            && let Err(e) = font_map.add_font_file(&path)
        {
            eprintln!("zunder: couldn't load {}: {e}", path.display());
        }
    }
}

fn load_css() {
    add_bundled_fonts();
    let display = gdk::Display::default().expect("no display");
    CONFIG_CSS.with(|p| {
        gtk::style_context_add_provider_for_display(&display, p, gtk::STYLE_PROVIDER_PRIORITY_USER);
    });
    THEME_CSS.with(|p| {
        gtk::style_context_add_provider_for_display(&display, p, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
    });
    apply_config_css();
    let base = gtk::CssProvider::new();
    base.load_from_string(include_str!("style.css"));
    // USER priority so ~/.config/gtk-4.0/gtk.css themes do not leak in
    gtk::style_context_add_provider_for_display(&display, &base, gtk::STYLE_PROVIDER_PRIORITY_USER);
    // ~/.config/zunder/style.css overrides anything above
    let user = dirs::config_dir().unwrap_or_default().join("zunder/style.css");
    if user.exists() {
        let custom = gtk::CssProvider::new();
        custom.load_from_path(&user);
        gtk::style_context_add_provider_for_display(&display, &custom, gtk::STYLE_PROVIDER_PRIORITY_USER + 2);
    }
}

/// The action bar's keys for `item`: what Enter does first, then the other keys worth knowing.
/// `paste` is the `clip_paste` setting where pasting works, `None` where clips are only copied.
fn bar_actions(item: &Item, paste: Option<&str>, menu: bool) -> Vec<(&'static str, &'static str)> {
    use crate::item::{Action, WindowOp};
    let mut keys = Vec::new();
    let clip = crate::providers::clipboard::is_clip(item) && !menu;
    if clip {
        keys.extend(match paste {
            Some("enter") => [("Paste", "↵"), ("Copy", "⇧↵")].as_slice(),
            Some("shift-enter") => &[("Copy", "↵"), ("Paste", "⇧↵")],
            _ => &[("Copy", "↵")],
        });
    } else {
        let verb = match &item.action {
            Action::Focus(_) => "Switch to window",
            Action::Window { op, .. } => match op {
                WindowOp::Close => "Close window",
                WindowOp::Fullscreen => "Fullscreen",
                WindowOp::Minimize => "Minimize",
                WindowOp::Pull => "Bring here",
                WindowOp::Move(_) => "Move window",
            },
            Action::Run(_) if item.id.starts_with("app:") => "Open",
            Action::Run(_) => "Run",
            Action::Term(_) => "Run in terminal",
            Action::Copy(_) | Action::CopyImage(_) => "Copy",
            Action::Open(_) | Action::Fill(_) => "Open",
            Action::Set { value: None, .. } => "Toggle",
            Action::Set { .. } => "Set",
            Action::None => "",
        };
        if !verb.is_empty() {
            keys.push((verb, "↵"));
        }
        if matches!(item.action, Action::Focus(_)) && !menu {
            keys.push(("Bring here", "^↵"));
        }
    }
    if item.complete.is_some() && !menu {
        keys.push(("Complete", "⇥"));
    }
    if clip {
        keys.push(("Pin", "^F"));
    }
    keys.push(if menu { ("Back", "esc") } else { ("Actions", "^K") });
    keys
}

/// Whether Enter (with or without Shift) pastes a clip under the `clip_paste` setting.
fn clip_pastes(mode: &str, shift: bool) -> bool {
    match mode {
        "enter" => !shift,
        "off" => false,
        _ => shift,
    }
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.0);
    l
}

impl Ui {
    fn build(app: &gtk::Application) -> Rc<Self> {
        let window = gtk::ApplicationWindow::builder().application(app).title("zunder").build();
        crate::platform::init_overlay(&window);
        window.add_css_class("zunder");

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("panel");
        panel.set_halign(gtk::Align::Center);
        panel.set_valign(gtk::Align::Center);

        let prompt = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        prompt.add_css_class("prompt");
        let entry = gtk::Entry::new();
        entry.add_css_class("query");
        entry.set_hexpand(true);
        entry.set_placeholder_text(Some(PLACEHOLDER));
        let status = label("", "status");
        let chip = label("", "chip");
        chip.set_valign(gtk::Align::Center);
        chip.set_visible(false);
        prompt.append(&label("❯", "caret"));
        prompt.append(&entry);
        prompt.append(&chip);
        prompt.append(&status);
        let esc = label("esc", "keycap");
        esc.set_valign(gtk::Align::Center);
        prompt.append(&esc);

        let list = gtk::ListBox::new();
        list.add_css_class("results");
        list.set_selection_mode(gtk::SelectionMode::Single);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build();

        let bar = ActionBar::new();

        let rail_types = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let rail_modes = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (name, key, _, _) in MODES {
            rail_modes.append(&rail_row(name, key, "rail-key", false));
        }
        let rail_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rail_box.add_css_class("rail");
        rail_box.append(&rail_types);
        rail_box.append(&label("modes", "rail-label"));
        rail_box.append(&rail_modes);
        let rail = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&rail_box)
            .build();
        rail.add_css_class("rail-scroll");
        rail.set_size_request(RAIL_WIDTH, -1);
        rail.set_hexpand(false);
        rail.set_visible(false);
        // clicks filter, but focus stays in the prompt
        rail.set_can_focus(false);
        rail.set_focusable(false);

        let preview = Preview::new();
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        scroll.set_hexpand(true);
        body.append(&rail);
        body.append(&scroll);
        body.append(&preview.pane);

        let home_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        home_box.add_css_class("home");
        let home_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&home_box)
            .build();
        home_scroll.set_hexpand(true);
        // same height either way, so the panel doesn't jump on the first key
        let stack = gtk::Stack::new();
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(true);
        stack.add_named(&body, Some("list"));
        stack.add_named(&home_scroll, Some("home"));
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("foot");
        let bars = gtk::Stack::new();
        bars.set_hhomogeneous(false);
        bars.set_vhomogeneous(true);
        bars.add_named(&bar.root(), Some("bar"));
        bars.add_named(&foot, Some("foot"));

        panel.append(&prompt);
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        panel.append(&stack);
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        panel.append(&bars);
        let groups = gtk::Box::new(gtk::Orientation::Vertical, 0);
        groups.add_css_class("groups");
        let groups_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .child(&groups)
            .build();
        let switch_hint = label(SWITCH_HINT, "switch-hint");
        switch_hint.set_xalign(0.5);
        let switcher = gtk::Box::new(gtk::Orientation::Vertical, 0);
        switcher.add_css_class("switcher");
        switcher.set_halign(gtk::Align::Center);
        switcher.set_valign(gtk::Align::Center);
        switcher.set_visible(false);
        switcher.append(&groups_scroll);
        switcher.append(&switch_hint);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for w in [&panel, &switcher] {
            w.set_hexpand(true);
            w.set_vexpand(true);
            root.append(w);
        }
        window.set_child(Some(&root));

        let (plugin_tx, plugin_rx) = async_channel::unbounded();
        let (capture_tx, capture_rx) = async_channel::unbounded::<String>();
        let (home_tx, home_rx) = async_channel::unbounded::<Vec<Item>>();
        let ui = Rc::new(Ui {
            window,
            panel,
            entry,
            list,
            scroll,
            status,
            chip,
            rail,
            rail_types,
            rail_modes,
            bar,
            stack,
            home_scroll,
            home_box,
            bars,
            foot,
            preview,
            switcher,
            groups,
            groups_scroll,
            switch_hint,
            state: RefCell::new(State {
                engine: Engine::new(),
                windows: Vec::new(),
                items: Vec::new(),
                rows: Vec::new(),
                selected: 0,
                switch: false,
                hold: false,
                seq: 0,
                sections: Vec::new(),
                recording: None,
                alt_up: None,
                preview_column: false,
                had_focus: false,
                strip: false,
                tiles: Vec::new(),
                menu: None,
                prev_window: None,
                filter: None,
                shown_filter: None,
                rail_entries: Vec::new(),
                rail_key: String::new(),
                kinds: Vec::new(),
                bar_key: String::new(),
                home: false,
                cells: Vec::new(),
                home_tiles: 0,
                home_tile: 0,
                home_sections: Vec::new(),
                home_codes: Vec::new(),
                home_key: String::new(),
            }),
            plugin_tx,
            live: Arc::new(AtomicU64::new(0)),
            capture_tx,
            home_tx,
        });
        ui.connect();

        // a home plugin answered (a login code arrived): fill it in, wherever the selection is
        let ui2 = ui.clone();
        glib::spawn_future_local(async move {
            while let Ok(items) = home_rx.recv().await {
                if ui2.state.borrow().home_codes == items {
                    continue;
                }
                ui2.state.borrow_mut().home_codes = items;
                if ui2.state.borrow().home {
                    ui2.draw_home(false);
                }
            }
        });

        // a fresh screenshot landed: redraw if it belongs to the selected window
        let ui2 = ui.clone();
        glib::spawn_future_local(async move {
            while let Ok(id) = capture_rx.recv().await {
                if ui2.state.borrow().strip {
                    ui2.update_tile(&id);
                    continue;
                }
                let selected = {
                    let s = ui2.state.borrow();
                    s.items.get(s.selected).and_then(|i| i.preview.clone())
                };
                if selected.as_deref() == Some(id.as_str()) {
                    ui2.show_preview();
                }
            }
        });

        let ui2 = ui.clone();
        glib::spawn_future_local(async move {
            while let Ok(Batch { seq, title, items, first, done }) = plugin_rx.recv().await {
                if ui2.state.borrow().seq != seq {
                    continue;
                }
                let mut sections = ui2.state.borrow().sections.clone();
                // later batches of a streaming job grow the section its first batch made
                if let Some(section) = sections.iter_mut().find(|s| !first && s.busy && s.title == title) {
                    section.items.extend(items);
                    section.busy = !done;
                    ui2.render(sections, true);
                    continue;
                }
                if items.is_empty() {
                    continue;
                }
                // a "pending:" placeholder (e.g. "checking GitHub…") makes room for the real answer
                let placeholder = sections
                    .iter()
                    .position(|s| s.title == title && s.items.iter().all(|i| i.id.starts_with("pending:")));
                let at = match placeholder {
                    Some(i) => {
                        sections.remove(i);
                        i
                    }
                    None => sections.iter().position(|s| s.title == "Other").unwrap_or(sections.len()),
                };
                sections.insert(at, Section { title, items, busy: !done });
                ui2.render(sections, true);
            }
        });
        ui
    }

    fn connect(self: &Rc<Self>) {
        let ui = self.clone();
        self.entry.connect_changed(move |_| ui.refresh());

        let ui = self.clone();
        self.list.connect_row_activated(move |_, row| {
            let i = ui.state.borrow().rows.iter().position(|(r, _)| r == row);
            if let Some(i) = i {
                ui.activate(i);
            }
        });

        // the rail: a click on a type shows only it, a click on a mode types its prefix. Nothing in
        // it takes focus, typing keeps going to the prompt
        let click = gtk::GestureClick::new();
        let ui = self.clone();
        click.connect_released(move |_, _, x, y| {
            if let Some(i) = child_at(&ui.rail_types, x, y) {
                let filter = ui.state.borrow().rail_entries.get(i).cloned();
                if let Some(filter) = filter {
                    ui.set_filter(filter);
                }
            }
            ui.entry.grab_focus_without_selecting();
        });
        self.rail_types.add_controller(click);
        let click = gtk::GestureClick::new();
        let ui = self.clone();
        click.connect_released(move |_, _, x, y| {
            if let Some((_, _, fill, _)) = child_at(&ui.rail_modes, x, y).and_then(|i| MODES.get(i)) {
                ui.close_menu();
                ui.entry.set_text(fill);
                ui.entry.set_position(-1);
            }
            ui.entry.grab_focus_without_selecting();
        });
        self.rail_modes.add_controller(click);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ui = self.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if ui.state.borrow().recording.is_some() {
                ui.record(key, mods);
                return glib::Propagation::Stop;
            }
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            if ui.state.borrow().menu.is_some() && (key == gdk::Key::Escape || (ctrl && key == gdk::Key::k)) {
                ui.close_menu();
                return glib::Propagation::Stop;
            }
            if ctrl && key == gdk::Key::k {
                ui.open_menu();
                return glib::Propagation::Stop;
            }
            if ctrl && ui.window_key(key) {
                return glib::Propagation::Stop;
            }
            if ui.state.borrow().strip {
                let hold = ui.state.borrow().hold;
                match key {
                    // ALT+TAB walks the grid in order; the overview moves by position
                    gdk::Key::Right if !hold => return ui.step_stop(1),
                    gdk::Key::Left if !hold => return ui.step_stop(-1),
                    gdk::Key::Right => return ui.step_toward(1.0, 0.0),
                    gdk::Key::Left => return ui.step_toward(-1.0, 0.0),
                    gdk::Key::Down => return ui.step_toward(0.0, 1.0),
                    gdk::Key::Up => return ui.step_toward(0.0, -1.0),
                    _ => {}
                }
                // typing turns the grid into the searchable list
                if let Some(c) = key.to_unicode().filter(|c| !c.is_control() && !ctrl) {
                    ui.leave_strip(&c.to_string());
                    return glib::Propagation::Stop;
                }
            }
            // Home: Alt+1…5 opens a tile, Left/Right walk the tiles
            if ui.state.borrow().home {
                let (tiles, selected) = {
                    let s = ui.state.borrow();
                    (s.home_tiles, s.selected)
                };
                if mods.contains(gdk::ModifierType::ALT_MASK)
                    && let Some(n) = key.to_unicode().and_then(|c| c.to_digit(10)).filter(|n| (1..=home::MAX_PINNED as u32).contains(n))
                {
                    if (n as usize) <= tiles {
                        ui.activate(n as usize - 1);
                    }
                    return glib::Propagation::Stop;
                }
                if selected < tiles && matches!(key, gdk::Key::Left | gdk::Key::Right) {
                    let next = if key == gdk::Key::Right { (selected + 1).min(tiles - 1) } else { selected.saturating_sub(1) };
                    ui.select(next);
                    return glib::Propagation::Stop;
                }
            }
            // Alt+Down / Alt+Up: the next or previous type in the rail
            if mods.contains(gdk::ModifierType::ALT_MASK)
                && matches!(key, gdk::Key::Down | gdk::Key::Up)
                && ui.rail.is_visible()
                && ui.state.borrow().menu.is_none()
            {
                ui.step_filter(if key == gdk::Key::Down { 1 } else { -1 });
                return glib::Propagation::Stop;
            }
            // the clipboard's numbered rows: Alt+1…9 pastes one straight away
            if mods.contains(gdk::ModifierType::ALT_MASK)
                && ui.list.has_css_class("clip")
                && let Some(n) = key.to_unicode().and_then(|c| c.to_digit(10)).filter(|n| (1..=9).contains(n))
            {
                if (n as usize) <= ui.state.borrow().items.len() {
                    ui.activate(n as usize - 1);
                }
                return glib::Propagation::Stop;
            }
            match key {
                gdk::Key::Escape => ui.hide(),
                gdk::Key::f if ctrl => ui.toggle_favorite(),
                gdk::Key::b if ctrl => ui.start_recording(),
                gdk::Key::comma | gdk::Key::period if ctrl => ui.open_settings(None),
                gdk::Key::Tab if ui.complete_selected() => {}
                gdk::Key::Down | gdk::Key::Tab => ui.step(1),
                gdk::Key::Up | gdk::Key::ISO_Left_Tab => ui.step(-1),
                gdk::Key::j | gdk::Key::n if ctrl => ui.step(1),
                gdk::Key::p if ctrl => ui.step(-1),
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    let i = ui.state.borrow().selected;
                    ui.activate_with(i, mods.contains(gdk::ModifierType::SHIFT_MASK));
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        // ALT+TAB: letting go of Alt switches to the selected window
        let ui = self.clone();
        keys.connect_key_released(move |_, key, _, _| {
            if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R) && ui.alt_release_switches() {
                let i = ui.state.borrow().selected;
                ui.activate(i);
            }
        });
        self.window.add_controller(keys);

        // Alt may already be up by the time we get focus (a quick tap): switch right away
        let ui = self.clone();
        self.window.connect_is_active_notify(move |w| {
            if !w.is_active() || !ui.alt_release_switches() {
                return;
            }
            let ui = ui.clone();
            glib::timeout_add_local_once(Duration::from_millis(40), move || {
                if ui.window.is_visible() && ui.alt_release_switches() && !alt_held(&ui.window) {
                    let i = ui.state.borrow().selected;
                    ui.activate(i);
                }
            });
        });

        // without a full-screen overlay there's no backdrop to click: close when focus leaves
        // only once it really had focus: a console or file manager taking focus back right after
        // the launch shouldn't close it before you've seen it
        if !crate::platform::FULL_SCREEN_OVERLAY {
            let ui = self.clone();
            self.window.connect_is_active_notify(move |w| {
                if w.is_active() {
                    ui.state.borrow_mut().had_focus = true;
                } else if w.is_visible() && ui.state.borrow().had_focus && ui.state.borrow().recording.is_none() {
                    ui.hide();
                }
            });
        }

        // Alt+F4 or "Close" in the taskbar (Windows, macOS) would destroy the one window zunder
        // has, and showing it again afterwards crashes GTK: closing only hides it
        let ui = self.clone();
        self.window.connect_close_request(move |_| {
            ui.hide();
            glib::Propagation::Stop
        });

        // click on the dimmed backdrop closes
        let click = gtk::GestureClick::new();
        let ui = self.clone();
        click.connect_released(move |_, _, x, y| {
            let target = if ui.state.borrow().strip { ui.switcher.clone() } else { ui.panel.clone() };
            let p = ui.window.compute_point(&target, &graphene::Point::new(x as f32, y as f32));
            if p.is_some_and(|p| !target.contains(f64::from(p.x()), f64::from(p.y()))) {
                ui.hide();
            }
        });
        self.window.add_controller(click);
    }

    /// A quick tap: Alt was already up (by Hyprland's release bind) when `switch` arrived, so
    /// nothing is left to release. Switch right away.
    fn released_early(self: &Rc<Self>) {
        let at = self.state.borrow_mut().alt_up.take();
        if at.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) && self.alt_release_switches() {
            let i = self.state.borrow().selected;
            self.activate(i);
        }
    }

    fn alt_release_switches(&self) -> bool {
        let s = self.state.borrow();
        config::get().alt_release && s.switch && !s.hold && s.menu.is_none() && self.entry.text().is_empty()
    }

    fn command(self: &Rc<Self>, cmd: &str) {
        let visible = self.window.is_visible();
        if let Some(query) = cmd.strip_prefix("show ") {
            self.show_with(false, query);
            self.entry.set_position(-1);
            return;
        }
        if let Some(key) = cmd.strip_prefix("run ") {
            self.run_bind(key);
            return;
        }
        match cmd {
            "toggle" if visible => self.hide(),
            "toggle" | "show" => self.show(false),
            "hide" => self.hide(),
            "switch" | "switch-prev" if visible => self.step(if cmd == "switch" { 1 } else { -1 }),
            "switch" => {
                self.show(true);
                self.released_early();
            }
            "alt-up" if visible => {
                if self.alt_release_switches() {
                    let i = self.state.borrow().selected;
                    self.activate(i);
                }
            }
            "alt-up" => self.state.borrow_mut().alt_up = Some(std::time::Instant::now()),
            "overview" if visible => self.hide(),
            "overview" => {
                self.state.borrow_mut().hold = true;
                self.show(true);
            }
            "switch-prev" => {
                self.show(true);
                let n = self.state.borrow().items.len();
                self.select(n.saturating_sub(1));
                self.released_early();
            }
            "open-settings" => self.open_settings(None),
            "open-changelog" => self.open_changelog(),
            cmd if cmd.starts_with("open-settings ") => self.open_settings(cmd.strip_prefix("open-settings ")),
            "reload" => {
                config::reload();
                apply_config_css();
                crate::platform::sync_tray();
                self.state.borrow_mut().engine.reload();
                if visible {
                    self.refresh();
                }
            }
            // `zunder sync` pulled binds.json; the shortcuts are registered on this thread
            "reload-binds" => {
                if let Err(e) = crate::platform::install_binds(&store::Binds::load().list) {
                    eprintln!("zunder: can't install the synced keybinds: {e}");
                }
            }
            "quit" => {
                if let Some(app) = self.window.application() {
                    app.quit();
                }
            }
            other => eprintln!("zunder: unknown command `{other}`"),
        }
    }

    fn show(self: &Rc<Self>, switch: bool) {
        self.show_with(switch, "");
    }

    /// Show the launcher with `query` typed in (empty: the start screen).
    fn show_with(self: &Rc<Self>, switch: bool, query: &str) {
        let started = std::time::Instant::now();
        {
            let mut s = self.state.borrow_mut();
            s.switch = switch;
            s.strip = switch;
            s.had_focus = false;
            s.menu = None;
            s.filter = None;
            s.windows = windows::list();
            // the window that was active before: the one `clip` pastes into
            s.prev_window = (!switch)
                .then(|| s.windows.iter().filter(|w| w.mapped && w.focus >= 0).min_by_key(|w| w.focus))
                .flatten()
                .map(|w| (w.address.clone(), w.class.clone()));
            timing("windows", started);
            crate::providers::setup::reset();
            if !switch {
                let t = std::time::Instant::now();
                s.engine.reload();
                timing("reload", t);
            }
        }
        let (width, height, previews) = {
            let cfg = config::get();
            (cfg.width, cfg.height, cfg.previews)
        };
        if switch && previews {
            capture_all(&self.state.borrow().windows, &self.capture_tx);
        }
        let _ = width;
        self.panel.set_visible(!switch);
        self.switcher.set_visible(switch);
        self.switch_hint.set_visible(self.state.borrow().hold);
        self.entry.set_placeholder_text(Some(PLACEHOLDER));
        self.fit_panel(switch && previews);
        self.scroll.set_min_content_height(height);
        self.scroll.set_max_content_height(height);
        self.preview.text_cache.borrow_mut().clear();
        // a new text searches by itself (the entry's changed signal): search only once
        if self.entry.text() == query {
            self.refresh();
        } else {
            self.entry.set_text(query);
        }
        let t = std::time::Instant::now();
        let realized = self.window.is_realized();
        self.window.present();
        if timing_on() {
            time_first_paint(&self.window, started);
        }
        timing(if realized { "present" } else { "present (realize)" }, t);
        let t = std::time::Instant::now();
        crate::platform::after_show(&self.window);
        timing("after_show", t);
        if !switch {
            self.entry.grab_focus();
        }
        timing("show", started);
    }

    /// From the ALT+TAB grid to the full panel, searching for `text`.
    fn leave_strip(self: &Rc<Self>, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            s.strip = false;
            s.tiles.clear();
        }
        clear(&self.groups);
        self.switcher.set_visible(false);
        self.panel.set_visible(true);
        self.entry.set_text(text);
        self.entry.grab_focus();
        self.entry.set_position(-1);
    }

    fn hide(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.hold = false;
            s.menu = None;
            s.seq += 1; // late results are dropped and running plugins stop
            self.live.store(s.seq, Ordering::Relaxed);
        }
        self.window.set_visible(false);
    }

    fn refresh(self: &Rc<Self>) {
        let query = self.entry.text().to_string();
        if self.state.borrow().menu.is_some() {
            self.render_menu(&query);
            return;
        }
        let (sections, jobs, seq) = {
            let mut s = self.state.borrow_mut();
            s.seq += 1;
            self.live.store(s.seq, Ordering::Relaxed);
            let t = std::time::Instant::now();
            let (sections, jobs) = s.engine.search(&query, &s.windows, s.switch);
            timing(&format!("search {query:?}"), t);
            (sections, jobs, s.seq)
        };
        if self.state.borrow().strip {
            let t = std::time::Instant::now();
            self.render_strip(sections);
            timing("render tiles", t);
            return;
        }
        if query.is_empty() && !self.state.borrow().switch && config::get().home && !sections.iter().any(|s| s.title == "Welcome") {
            let t = std::time::Instant::now();
            self.render_home(sections);
            timing("render home", t);
            return;
        }
        for (title, job) in jobs {
            let (tx, live) = (self.plugin_tx.clone(), self.live.clone());
            std::thread::spawn(move || run_job(seq, title, job, tx, live));
        }
        let t = std::time::Instant::now();
        self.render(sections, false);
        timing("render", t);
    }

    /// Show `sections`. `keep` holds the selection and scroll (late results merging in).
    fn render(&self, sections: Vec<Section>, keep: bool) {
        self.leave_home();
        // the rail's filter, while its section is there; the Ctrl+K menu is never filtered
        let filter = {
            let mut s = self.state.borrow_mut();
            if s.menu.is_none() && s.filter.as_ref().is_some_and(|f| !sections.iter().any(|x| &x.title == f)) {
                s.filter = None;
            }
            s.filter.clone().filter(|_| s.menu.is_none())
        };
        // same results as on screen (reopening the start screen): keep the rows, just reset
        if !keep && !sections.is_empty() && self.state.borrow().sections == sections && self.state.borrow().shown_filter == filter {
            let first = {
                let s = self.state.borrow();
                usize::from(s.switch && s.menu.is_none() && s.items.len() > 1 && self.entry.text().is_empty())
            };
            let column = {
                let s = self.state.borrow();
                s.items.iter().any(|i| i.image.is_some() || i.text.is_some())
                    || (s.switch && config::get().previews && s.items.iter().any(|i| i.preview.is_some()))
            };
            self.fit_panel(column);
            self.scroll.vadjustment().set_value(0.0);
            self.select(first);
            return;
        }
        let (previous, scroll) = (self.state.borrow().selected, self.scroll.vadjustment().value());
        self.state.borrow_mut().sections = sections.clone();
        self.update_rail(&sections, filter.as_deref());
        let sections: Vec<Section> = match &filter {
            Some(f) => sections.into_iter().filter(|s| &s.title == f).collect(),
            None => sections,
        };
        self.state.borrow_mut().shown_filter = filter;
        let t = std::time::Instant::now();
        self.list.remove_all();
        timing("  clear rows", t);
        let t = std::time::Instant::now();
        let mut items = Vec::new();
        let mut rows = Vec::new();
        let mut kinds = Vec::new();
        // the clipboard history gets its own row style: numbers, pin dots, matched letters
        let query = self.entry.text();
        let clip = self.state.borrow().menu.is_none() && (query == "clip" || query.starts_with("clip "));
        let query_rest = if clip { query["clip".len()..].trim().to_owned() } else { String::new() };
        if clip {
            self.list.add_css_class("clip");
        } else {
            self.list.remove_css_class("clip");
        }
        let chip = if clip { "clip" } else { sections.first().map(|s| mode(&s.title)).unwrap_or_default() };
        self.chip.set_text(chip);
        self.chip.set_visible(!chip.is_empty());
        for (n, section) in sections.into_iter().enumerate() {
            // a quick answer (math, a conversion, a time) on top leads as a card, the rest stay rows
            let answer = n == 0 && is_answer(&section);
            let count = section.items.len();
            let mut rest = section.items.into_iter().peekable();
            if answer && let Some(item) = rest.next() {
                let (row, marker) = answer_row(&item);
                self.list.append(&row);
                rows.push((row, marker));
                items.push(item);
                kinds.push(section.title.clone());
                if rest.peek().is_some() {
                    self.list.append(&heading("also", count - 1, section.busy));
                }
            } else {
                self.list.append(&heading(&section.title.to_lowercase(), count, section.busy));
            }
            for item in rest {
                let t = std::time::Instant::now();
                let (row, marker) = if clip { clip_row(&item, items.len(), &query_rest) } else { item_row(&item) };
                self.list.append(&row);
                if timing_on() && t.elapsed() > Duration::from_millis(5) {
                    timing(&format!("    row {:?}", item.title.chars().take(24).collect::<String>()), t);
                }
                rows.push((row, marker));
                items.push(item);
                kinds.push(section.title.clone());
            }
        }
        if items.is_empty() {
            let row = gtk::ListBoxRow::builder().selectable(false).activatable(false).build();
            row.set_child(Some(&label("  nothing here", "empty")));
            self.list.append(&row);
        }
        timing("  build rows", t);
        let count = items.len();
        let column = items.iter().any(|i| i.image.is_some() || i.text.is_some())
            || (self.state.borrow().switch && config::get().previews && items.iter().any(|i| i.preview.is_some()));
        let t = std::time::Instant::now();
        self.fit_panel(column);
        timing("  fit panel", t);
        self.status.set_text(&if count == 1 { "1 result".into() } else { format!("{count} results") });
        let first = {
            let mut s = self.state.borrow_mut();
            s.items = items;
            s.rows = rows;
            s.kinds = kinds;
            // ALT+TAB lands on the previous window, like every other switcher
            usize::from(s.switch && s.menu.is_none() && count > 1 && self.entry.text().is_empty())
        };
        let t = std::time::Instant::now();
        if keep {
            self.select(previous.min(count.saturating_sub(1)));
            self.scroll.vadjustment().set_value(scroll);
        } else {
            self.scroll.vadjustment().set_value(0.0);
            self.select(first);
        }
        timing("  select", t);
    }

    /// The ALT+TAB grid: one thumbnail per window, the previous one selected. The overview
    /// (`hold`) splits it into one titled grid per workspace.
    fn render_strip(self: &Rc<Self>, sections: Vec<Section>) {
        self.leave_home();
        let items: Vec<Item> = sections
            .into_iter()
            .flat_map(|s| s.items)
            .filter(|i| matches!(i.action, crate::item::Action::Focus(_)))
            .collect();
        let (overview, windows) = {
            let s = self.state.borrow();
            (s.hold, s.windows.clone())
        };
        let groups = if overview { by_workspace(items, &windows) } else { vec![Group { title: String::new(), items }] };
        clear(&self.groups);
        let previews = config::get().previews;
        let size = if overview { OVERVIEW_TILE } else { (TILE_WIDTH, TILE_HEIGHT) };
        let (mut items, mut tiles) = (Vec::new(), Vec::new());
        // the overview: one column per workspace, side by side, wrapping after a few
        let columns = gtk::FlowBox::new();
        columns.add_css_class("workspaces");
        columns.set_selection_mode(gtk::SelectionMode::None);
        columns.set_homogeneous(false);
        columns.set_halign(gtk::Align::Center);
        columns.set_valign(gtk::Align::Start);
        columns.set_column_spacing(18);
        columns.set_row_spacing(18);
        columns.set_max_children_per_line(OVERVIEW_GROUPS_PER_LINE.min(groups.len().max(1) as u32));
        columns.set_min_children_per_line(OVERVIEW_GROUPS_PER_LINE.min(groups.len().max(1) as u32));
        for group in groups {
            let grid = gtk::FlowBox::new();
            grid.add_css_class("tiles");
            grid.set_selection_mode(gtk::SelectionMode::None);
            grid.set_homogeneous(true);
            grid.set_activate_on_single_click(true);
            grid.set_column_spacing(10);
            grid.set_row_spacing(10);
            grid.set_halign(gtk::Align::Center);
            grid.set_valign(gtk::Align::Start);
            let per_line = if overview { if group.items.len() > 3 { 2 } else { 1 } } else { TILE_COLUMNS };
            let n = group.items.len().clamp(1, per_line) as u32;
            grid.set_min_children_per_line(n);
            grid.set_max_children_per_line(n);
            let ui = self.clone();
            grid.connect_child_activated(move |_, child| {
                let i = ui.state.borrow().tiles.iter().position(|t| &t.child == child);
                if let Some(i) = i {
                    ui.activate(i);
                }
            });
            for item in group.items {
                let t = tile(self, &item, size);
                grid.append(&t.child);
                if previews && let Some(id) = &t.preview {
                    t.load(&preview_path(id));
                }
                tiles.push(t);
                items.push(item);
            }
            if overview {
                let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
                column.add_css_class("workspace");
                column.set_valign(gtk::Align::Start);
                column.append(&label(&group.title, "group-title"));
                column.append(&grid);
                let child = gtk::FlowBoxChild::new();
                child.set_focusable(false);
                child.set_valign(gtk::Align::Start);
                child.set_child(Some(&column));
                columns.append(&child);
            } else {
                self.groups.append(&grid);
            }
        }
        if overview {
            self.groups.append(&columns);
        }
        // as tall as the screen allows, then it scrolls
        let max = self.window.surface().and_then(|surface| WidgetExt::display(&self.window).monitor_at_surface(&surface));
        let max = max.map_or(860, |m| m.geometry().height() * 85 / 100);
        self.groups_scroll.set_max_content_height(max);
        let count = items.len();
        // the previous window, like every other switcher
        let first = match windows.iter().find(|c| c.focus == 1) {
            Some(prev) if overview => {
                items.iter().position(|i| i.action == crate::item::Action::Focus(prev.address.clone())).unwrap_or(0)
            }
            _ => usize::from(count > 1),
        };
        {
            let mut s = self.state.borrow_mut();
            s.items = items;
            s.tiles = tiles;
            s.kinds.clear();
            // the list's rows no longer match `items`: the next render must rebuild them
            s.rows.clear();
            s.sections.clear();
        }
        if count == 0 {
            self.groups.append(&label("no open windows", "empty"));
            return;
        }
        self.select(first);
    }

    /// A fresh screenshot of `id` landed.
    fn update_tile(&self, id: &str) {
        let s = self.state.borrow();
        for t in s.tiles.iter().filter(|t| t.preview.as_deref() == Some(id)) {
            t.load(&preview_path(id));
        }
    }

    fn step_stop(&self, delta: isize) -> glib::Propagation {
        self.step(delta);
        glib::Propagation::Stop
    }

    fn step(&self, delta: isize) {
        if self.state.borrow().home {
            self.home_step(delta);
            return;
        }
        let (selected, n) = {
            let s = self.state.borrow();
            (s.selected as isize, s.items.len() as isize)
        };
        if n > 0 {
            self.select((selected + delta).rem_euclid(n) as usize);
        }
    }

    fn select(&self, i: usize) {
        let mut s = self.state.borrow_mut();
        if s.home && !s.strip {
            if let Some(c) = s.cells.get(s.selected) {
                c.remove_css_class("selected");
            }
            s.selected = i;
            if i < s.home_tiles {
                s.home_tile = i;
            }
            if let Some(c) = s.cells.get(i) {
                c.add_css_class("selected");
                let adj = self.home_scroll.vadjustment();
                if i < s.home_tiles {
                    adj.set_value(0.0);
                } else if let Some(b) = c.compute_bounds(&self.home_box) {
                    let (y, h) = (f64::from(b.y()), f64::from(b.height()));
                    if y < adj.value() {
                        // the row's label above it comes along
                        adj.set_value(y - 2.0 * h);
                    } else if y + h > adj.value() + adj.page_size() {
                        adj.set_value(y + h - adj.page_size());
                    }
                }
            }
            return;
        }
        if s.strip {
            if let Some(t) = s.tiles.get(s.selected) {
                t.child.remove_css_class("selected");
            }
            s.selected = i;
            if let Some(t) = s.tiles.get(i) {
                t.child.add_css_class("selected");
                let adj = self.groups_scroll.vadjustment();
                if let Some(b) = t.child.compute_bounds(&self.groups) {
                    let (y, h) = (f64::from(b.y()), f64::from(b.height()));
                    if y < adj.value() {
                        adj.set_value(y - 40.0);
                    } else if y + h > adj.value() + adj.page_size() {
                        adj.set_value(y + h - adj.page_size());
                    }
                }
            }
            return;
        }
        if let Some((_, old)) = s.rows.get(s.selected) {
            old.set_text("▏");
        }
        s.selected = i;
        let Some((row, marker)) = s.rows.get(i) else {
            drop(s);
            self.show_preview();
            self.update_bar();
            return;
        };
        marker.set_text("▌");
        let t = std::time::Instant::now();
        self.list.select_row(Some(row));
        timing("    select_row", t);
        // keep the selection in view (the first item also reveals its heading)
        let adj = self.scroll.vadjustment();
        if i == 0 {
            adj.set_value(0.0);
        } else if let Some(b) = row.compute_bounds(&self.list) {
            let (y, h) = (f64::from(b.y()), f64::from(b.height()));
            if y < adj.value() {
                adj.set_value(y - h);
            } else if y + h > adj.value() + adj.page_size() {
                adj.set_value(y + h - adj.page_size());
            }
        }
        drop(s);
        self.show_preview();
        self.update_bar();
    }

    /// The list keeps the configured width; the preview column gets exactly the extra space.
    fn fit_panel(&self, column: bool) {
        let width = config::get().width;
        // the rail takes its room from the list, so the panel stays as wide as configured
        let rail = self.rail_shown();
        self.rail.set_visible(rail);
        // on the list itself: with no horizontal scrollbar GTK ignores min-content-width
        self.list.set_size_request(if rail { width - RAIL_WIDTH } else { width }, -1);
        let preview = self.preview_width();
        self.preview.pane.set_size_request(preview, -1);
        self.panel.set_size_request(if column { width + preview } else { width }, -1);
        self.state.borrow_mut().preview_column = column;
        if !column {
            self.preview.pane.set_visible(false);
            // a hidden text view still lays out what it holds (a long clip took 450 ms to select
            // the next row on Windows): let go of it
            self.preview.text.buffer().set_text("");
        }
    }

    /// The rail is on in the settings and this is the launcher, not ALT+TAB.
    fn rail_shown(&self) -> bool {
        config::get().rail && !self.state.borrow().switch
    }

    /// One row per section (with "All" first) and their sizes; the modes light up when typed.
    fn update_rail(&self, sections: &[Section], filter: Option<&str>) {
        if !self.rail_shown() {
            return;
        }
        let total: usize = sections.iter().map(|s| s.items.len()).sum();
        let key = format!(
            "{filter:?}|{total}|{}",
            sections.iter().map(|s| format!("{}:{}", s.title, s.items.len())).collect::<Vec<_>>().join("|")
        );
        if self.state.borrow().rail_key != key {
            clear(&self.rail_types);
            self.rail_types.append(&rail_row("All", &total.to_string(), "rail-count", filter.is_none()));
            let mut entries = vec![None];
            for s in sections.iter().filter(|s| !s.items.is_empty()) {
                let on = filter == Some(s.title.as_str());
                self.rail_types.append(&rail_row(&s.title, &s.items.len().to_string(), "rail-count", on));
                entries.push(Some(s.title.clone()));
            }
            let mut st = self.state.borrow_mut();
            st.rail_entries = entries;
            st.rail_key = key;
        }
        let query = self.entry.text();
        let cfg = config::get();
        let mut row = self.rail_modes.first_child();
        for (_, key, fill, provider) in MODES {
            let Some(w) = row else { break };
            w.set_visible(cfg.enabled(provider));
            if query == key || query.starts_with(fill) {
                w.add_css_class("on");
            } else {
                w.remove_css_class("on");
            }
            row = w.next_sibling();
        }
    }

    /// Show only the results of section `filter` (`None`: all of them).
    fn set_filter(&self, filter: Option<String>) {
        let sections = {
            let mut s = self.state.borrow_mut();
            if s.menu.is_some() {
                return;
            }
            s.filter = filter;
            s.sections.clone()
        };
        self.render(sections, false);
    }

    /// Alt+Down / Alt+Up: the next or previous type in the rail, round to "All".
    fn step_filter(&self, delta: isize) {
        let next = {
            let s = self.state.borrow();
            let n = s.rail_entries.len() as isize;
            if n < 2 {
                return;
            }
            let at = s.rail_entries.iter().position(|e| e == &s.filter).unwrap_or(0) as isize;
            s.rail_entries[(at + delta).rem_euclid(n) as usize].clone()
        };
        self.set_filter(next);
    }

    /// The selected result and what the keys do with it.
    fn update_bar(&self) {
        let (name, kind, keys) = {
            let s = self.state.borrow();
            let menu = s.menu.as_ref().map(|m| m.item.title.clone());
            match s.items.get(s.selected) {
                Some(item) => {
                    let cfg = config::get();
                    let paste = crate::platform::CAN_PASTE.then_some(cfg.clip_paste.as_str());
                    let keys = bar_actions(item, paste, menu.is_some());
                    let (name, kind) = match menu {
                        Some(title) => (title, "actions".to_owned()),
                        None => (item.title.clone(), s.kinds.get(s.selected).map(|k| k.to_lowercase()).unwrap_or_default()),
                    };
                    (name, kind, keys)
                }
                None => (String::new(), String::new(), vec![("Close", "esc")]),
            }
        };
        let name = name.lines().next().unwrap_or_default().to_owned();
        let key = format!("{name}|{kind}|{keys:?}");
        if self.state.borrow().bar_key == key {
            return;
        }
        self.state.borrow_mut().bar_key = key;
        self.bar.name.set_text(&name);
        self.bar.kind.set_text(&kind);
        clear(&self.bar.actions);
        for (i, (verb, key)) in keys.iter().enumerate() {
            let act = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            act.add_css_class("act");
            if i == 0 && keys.len() > 1 {
                act.add_css_class("primary");
            }
            act.append(&label(verb, "act-verb"));
            let cap = label(key, "keycap");
            cap.set_valign(gtk::Align::Center);
            act.append(&cap);
            self.bar.actions.append(&act);
            if i == 0 && keys.len() > 1 {
                let sep = gtk::Separator::new(gtk::Orientation::Vertical);
                sep.add_css_class("bar-sep");
                self.bar.actions.append(&sep);
            }
        }
    }

    fn preview_width(&self) -> i32 {
        if self.state.borrow().switch { SWITCH_PREVIEW_WIDTH } else { PREVIEW_WIDTH }
    }

    fn show_preview(&self) {
        let t = std::time::Instant::now();
        self.show_preview_now();
        timing("    show_preview", t);
    }

    fn show_preview_now(&self) {
        let s = self.state.borrow();
        if !s.preview_column {
            self.preview.pane.set_visible(false);
            return;
        }
        let Some(item) = s.items.get(s.selected) else { return };
        if let Some(text) = &item.text {
            let body = match text {
                crate::item::Text::Literal(body) => body.clone(),
                crate::item::Text::Command(cmd) => self.preview_text(cmd),
            };
            let lines = body.lines().count();
            self.preview.text.buffer().set_text(&body);
            self.preview.text_scroll.vadjustment().set_value(0.0);
            self.preview.picture.set_visible(false);
            self.preview.text_scroll.set_visible(true);
            if let Some(when) = copied(item) {
                self.preview.title.set_text(&when);
                let s = if lines == 1 { "line" } else { "lines" };
                self.preview.meta.set_text(&format!("{} characters · {lines} {s}", body.chars().count()));
            } else {
                self.preview.title.set_text(&format!("{} {}", lines, if lines == 1 { "line" } else { "lines" }));
                self.preview.meta.set_text(&format!("{} characters", body.chars().count()));
            }
            self.preview.pane.set_visible(true);
            return;
        }
        self.preview.text_scroll.set_visible(false);
        self.preview.picture.set_visible(true);
        // an image result, or the window screenshot in ALT+TAB
        if let (Some(img), Some(cmd)) = (&item.image, &item.image_cmd)
            && !Path::new(img).exists()
        {
            let _ = crate::platform::shell(cmd).status();
        }
        let (path, meta) = match (&item.image, &item.preview) {
            (Some(img), _) => (Some(PathBuf::from(img)), image_meta(Path::new(img))),
            (None, Some(id)) if s.switch => (Some(preview_path(id)), format!("{}  ·  {}", item.subtitle, item.hint)),
            _ => (None, "no preview".to_owned()),
        };
        let texture = path.filter(|p| p.exists()).and_then(|p| {
            scaled_texture(&p, self.preview_width() - 36, config::get().height, self.preview.picture.scale_factor())
        });
        self.preview.picture.set_paintable(texture.as_ref());
        self.preview.title.set_text(&item.title);
        self.preview.meta.set_text(&meta);
        self.preview.pane.set_visible(true);
    }

    /// Output of a text-preview command, cut at 50k characters.
    fn preview_text(&self, cmd: &str) -> String {
        if let Some(cached) = self.preview.text_cache.borrow().get(cmd) {
            return cached.clone();
        }
        let out = crate::platform::shell(cmd).output();
        let text: String = out.map(|o| String::from_utf8_lossy(&o.stdout).chars().take(50_000).collect()).unwrap_or_default();
        self.preview.text_cache.borrow_mut().insert(cmd.to_owned(), text.clone());
        text
    }

    fn activate(self: &Rc<Self>, i: usize) {
        self.activate_with(i, false);
    }

    /// `shift`: Shift was held with Enter, which pastes a clip when `clip_paste` says so.
    fn activate_with(self: &Rc<Self>, i: usize, shift: bool) {
        let Some(item) = self.state.borrow().items.get(i).cloned() else { return };
        if let crate::item::Action::Set { key, .. } = &item.action
            && let Some(target) = self.state.borrow().menu.as_ref().map(|m| m.item.clone())
            && (key == actions::FAVORITE || key == actions::KEYBIND)
        {
            self.close_menu();
            if key == actions::FAVORITE {
                self.toggle_favorite_item(Some(target));
            } else {
                self.start_recording_item(Some(target));
            }
            return;
        }
        if let crate::item::Action::Window { address, op } = &item.action {
            self.window_action(address, op);
            return;
        }
        let item = match self.state.borrow().menu.as_ref() {
            // history and the launch log keep the menu's item, not "Copy path"
            Some(menu) => Item { action: item.action, ..menu.item.clone() },
            None => item,
        };
        if matches!(item.action, crate::item::Action::Fill(_)) {
            self.state.borrow_mut().menu = None;
            self.entry.set_placeholder_text(Some(PLACEHOLDER));
        }
        if let crate::item::Action::Fill(text) = &item.action {
            self.entry.set_text(text);
            self.entry.set_position(-1);
            return;
        }
        if let crate::item::Action::Set { key, value } = &item.action {
            self.set_setting(key, value.as_deref());
            return;
        }
        if item.action.keeps_open() {
            return;
        }
        let query = self.entry.text();
        let paste = {
            let s = self.state.borrow();
            let mode = config::get().clip_paste.clone();
            let wanted = crate::providers::clipboard::is_clip(&item) && clip_pastes(&mode, shift);
            wanted.then(|| s.prev_window.clone()).flatten().filter(|_| crate::platform::CAN_PASTE && s.menu.is_none())
        };
        self.hide();
        // a login code from a home plugin leaves no trace: no history, no launch log
        if !home::is_passing(&item.id) {
            {
                let mut st = self.state.borrow_mut();
                st.engine.history.bump(&item.id);
                // clipboard entries can hold anything: their queries are not worth keeping
                if !item.id.starts_with("clip") && !crate::providers::clipboard::is_clip(&item) {
                    st.engine.picks.record(&query, &item.id);
                }
            }
            // refuses clips, copies and id-less items itself (see `store::loggable`)
            store::log_launch(&item);
        }
        // run after the surface is gone so focus lands where the action puts it
        glib::idle_add_local_once(move || {
            item.action.execute();
            if let Some((address, class)) = paste {
                crate::platform::paste(&address, &class);
            }
        });
    }
}

impl ActionBar {
    fn new() -> Self {
        let name = label("", "bar-name");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(40);
        let kind = label("", "bar-kind");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        actions.add_css_class("bar-actions");
        ActionBar { name, kind, actions }
    }

    fn root(&self) -> gtk::Box {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("bar");
        let context = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        context.set_hexpand(true);
        self.kind.set_valign(gtk::Align::Baseline);
        self.name.set_valign(gtk::Align::Baseline);
        context.append(&self.name);
        context.append(&self.kind);
        bar.append(&context);
        bar.append(&self.actions);
        bar
    }
}

impl Preview {
    fn new() -> Self {
        let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pane.add_css_class("preview");
        pane.set_size_request(PREVIEW_WIDTH, -1);
        pane.set_hexpand(false);
        pane.set_visible(false);
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_can_shrink(true);
        picture.set_vexpand(true);
        // ellipsized labels still ask for their full width; cap it so long titles can't grow the pane
        let title = label("", "preview-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(36);
        let meta = label("", "preview-meta");
        meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
        meta.set_max_width_chars(36);
        let text = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .monospace(true)
            .build();
        text.add_css_class("preview-text");
        let text_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&text)
            .build();
        text_scroll.add_css_class("preview-text-box");
        pane.append(&picture);
        pane.append(&text_scroll);
        pane.append(&title);
        pane.append(&meta);
        Preview { pane, picture, text, text_scroll, text_cache: RefCell::default(), title, meta }
    }
}

/// The image shrunk to the preview pane (in device pixels, so it stays sharp on HiDPI),
/// so big photos don't stall the list.
fn scaled_texture(path: &Path, width: i32, height: i32, scale: i32) -> Option<gdk::Texture> {
    let scale = scale.max(1);
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, width * scale, height * scale, true).ok()?;
    #[allow(deprecated)]
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

/// `1920×1080 · png · 2.4 MB`
fn image_meta(path: &Path) -> String {
    let mut parts = Vec::new();
    if let Some((format, w, h)) = gtk::gdk_pixbuf::Pixbuf::file_info(path) {
        parts.push(format!("{w}×{h}"));
        if let Some(name) = format.name() {
            parts.push(name.to_string());
        }
    }
    if let Ok(meta) = std::fs::metadata(path) {
        let kb = meta.len() as f64 / 1024.0;
        parts.push(if kb < 1024.0 { format!("{kb:.0} KB") } else { format!("{:.1} MB", kb / 1024.0) });
    }
    parts.join("  ·  ")
}

fn preview_path(id: &str) -> PathBuf {
    dirs::runtime_dir().unwrap_or_else(std::env::temp_dir).join("zunder-previews").join(format!("{id}.jpg"))
}

/// Screenshot every window in the background (`grim -T`, works across workspaces).
/// The previous capture stays on screen until the new one is written.
fn capture_all(windows: &[Client], tx: &async_channel::Sender<String>) {
    let ids: Vec<String> = windows.iter().map(|c| c.stable_id.clone()).filter(|id| !id.is_empty()).collect();
    if let Some(dir) = preview_path("x").parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    for id in ids {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let path = preview_path(&id);
            let tmp = path.with_extension("tmp");
            let ok = crate::platform::capture_window(&id, &tmp);
            if ok && std::fs::rename(&tmp, &path).is_ok() {
                let _ = tx.send_blocking(id);
            }
        });
    }
}

impl Tile {
    /// Show the screenshot at `path`, decoded at the tile's size so a big window stays cheap.
    /// Not times the scale factor: a texture's pixel size is also the picture's natural size.
    fn load(&self, path: &Path) {
        let Some(texture) = scaled_texture(path, self.size.0, self.size.1, 1) else { return };
        self.picture.set_paintable(Some(&texture));
        self.placeholder.set_visible(false);
    }
}

fn tile(ui: &Rc<Ui>, item: &Item, size: (i32, i32)) -> Tile {
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_can_shrink(true);
    picture.set_size_request(size.0, size.1);
    let placeholder: gtk::Widget = match icon(item) {
        Some(image) => {
            image.set_pixel_size(64);
            image.upcast()
        }
        None => label(&item.glyph, "tile-glyph").upcast(),
    };
    placeholder.set_halign(gtk::Align::Center);
    placeholder.set_valign(gtk::Align::Center);
    let thumb = gtk::Overlay::new();
    thumb.add_css_class("thumb");
    thumb.set_child(Some(&picture));
    thumb.add_overlay(&placeholder);
    // × on hover closes the window, like Mission Control
    if let crate::item::Action::Focus(address) = &item.action {
        let close = gtk::Button::with_label("✕");
        close.add_css_class("tile-close");
        close.set_halign(gtk::Align::End);
        close.set_valign(gtk::Align::Start);
        close.set_focusable(false);
        close.set_tooltip_text(Some("close  ^W"));
        let (ui, address) = (ui.clone(), address.clone());
        close.connect_clicked(move |_| ui.window_action(&address, &crate::item::WindowOp::Close));
        thumb.add_overlay(&close);
    }
    // the grid mixes workspaces: a small badge says where each window lives (the overview
    // groups by workspace already)
    if size.0 >= TILE_WIDTH
        && let Some(ws) = item.hint.strip_prefix("ws ")
    {
        let badge = label(ws, "tile-ws");
        badge.set_halign(gtk::Align::Start);
        badge.set_valign(gtk::Align::Start);
        thumb.add_overlay(&badge);
    }

    // the app first, big, so a tile reads at a glance; the window title below it, dimmer
    let small = size.0 < TILE_WIDTH;
    let caption = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    caption.add_css_class("caption");
    match icon(item) {
        Some(image) => {
            image.set_pixel_size(if small { TILE_ICON_SIZE - 6 } else { TILE_ICON_SIZE });
            image.set_valign(gtk::Align::Center);
            caption.append(&image);
        }
        None => {
            let glyph = label(&item.glyph, "tile-app-glyph");
            glyph.set_valign(gtk::Align::Center);
            caption.append(&glyph);
        }
    }
    let app = if item.app.is_empty() { &item.title } else { &item.app };
    // app and window title on one line: "ghostty  ~/src/zunder"
    let text = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    let chars = if small { 16 } else { 22 };
    let name = label(app, "tile-app");
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.set_max_width_chars(chars);
    text.append(&name);
    if &item.title != app {
        let title = label(&item.title, "tile-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(chars + 4);
        title.set_tooltip_text(Some(&item.title));
        text.append(&title);
    }
    caption.append(&text);

    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&thumb);
    b.append(&caption);
    let child = gtk::FlowBoxChild::new();
    child.add_css_class("tile");
    child.set_child(Some(&b));
    Tile { child, picture, placeholder, preview: item.preview.clone(), size }
}

/// Windows per workspace in workspace order, special ones (minimized, scratchpads) last.
fn by_workspace(items: Vec<Item>, windows: &[Client]) -> Vec<Group> {
    let current = windows.iter().find(|c| c.focus == 0).map(|c| c.workspace.id);
    let mut groups: Vec<(i64, Group)> = Vec::new();
    for item in items {
        let client = match &item.action {
            crate::item::Action::Focus(address) => windows.iter().find(|c| &c.address == address),
            _ => None,
        };
        let (id, name) = client.map_or((i64::MAX, String::new()), |c| (c.workspace.id, c.workspace.name.clone()));
        let order = if id < 0 { i64::MAX / 2 - id } else { id };
        match groups.iter_mut().find(|(o, _)| *o == order) {
            Some((_, g)) => g.items.push(item),
            None => {
                let title = match name.strip_prefix("special:") {
                    Some(special) => special.to_owned(),
                    None if Some(id) == current => format!("workspace {name}  ·  here"),
                    None => format!("workspace {name}"),
                };
                groups.push((order, Group { title, items: vec![item] }));
            }
        }
    }
    groups.sort_by_key(|(order, _)| *order);
    groups.into_iter().map(|(_, g)| g).collect()
}

fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn icon(item: &Item) -> Option<gtk::Image> {
    let icon = item.icon.as_str();
    if icon.is_empty() {
        return None;
    }
    let image = if Path::new(icon).is_absolute() {
        if cfg!(windows) {
            gtk::Image::from_paintable(Some(&cached_texture(icon)?))
        } else {
            Path::new(icon).exists().then(|| gtk::Image::from_file(icon))?
        }
    } else {
        let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
        theme.has_icon(icon).then(|| gtk::Image::from_icon_name(icon))?
    };
    image.set_pixel_size(ICON_SIZE);
    image.add_css_class("icon");
    Some(image)
}

/// Icon files decoded once. Windows only: its app icons are PNGs whose name changes with the
/// shortcut, so a path always means the same picture, and decoding a dozen of them on every
/// render costs 100 ms there.
fn cached_texture(path: &str) -> Option<gdk::Texture> {
    thread_local! {
        static TEXTURES: RefCell<std::collections::HashMap<String, gdk::Texture>> = RefCell::default();
    }
    if let Some(t) = TEXTURES.with(|c| c.borrow().get(path).cloned()) {
        return Some(t);
    }
    let texture = gdk::Texture::from_filename(path).ok()?;
    TEXTURES.with(|c| c.borrow_mut().insert(path.to_owned(), texture.clone()));
    Some(texture)
}

impl Ui {
    fn open_settings(self: &Rc<Self>, page: Option<&str>) {
        let Some(app) = self.window.application() else { return };
        let info = {
            let s = self.state.borrow();
            let ui = self.clone();
            settings_window::Info {
                providers: s.engine.provider_titles(),
                plugins: s.engine.plugins.list().to_vec(),
                reload_plugins: Rc::new(move || {
                    ui.command("reload");
                    ui.state.borrow().engine.plugins.list().to_vec()
                }),
            }
        };
        let ui = self.clone();
        let changed: Rc<dyn Fn()> = Rc::new(move || {
            apply_config_css();
            crate::platform::sync_tray();
            let mut s = ui.state.borrow_mut();
            s.engine.favorites = store::Favorites::load();
            s.engine.binds = store::Binds::load();
        });
        self.hide();
        settings_window::open(&app, info, changed, page);
    }

    fn open_changelog(self: &Rc<Self>) {
        let Some(app) = self.window.application() else { return };
        let ui = self.clone();
        self.hide();
        crate::changelog_window::open(&app, Rc::new(move |query: &str| ui.command(&format!("show {query}"))));
    }

    /// Tab on a folder entry or file path: type it into the query. False when the row has nothing
    /// to complete (or the Ctrl+K menu is open), so Tab moves down as usual.
    fn complete_selected(&self) -> bool {
        if self.state.borrow().menu.is_some() {
            return false;
        }
        let Some(text) = self.selected_item().and_then(|i| i.complete) else { return false };
        self.entry.set_text(&text);
        self.entry.set_position(-1);
        true
    }

    fn selected_item(&self) -> Option<Item> {
        let s = self.state.borrow();
        s.items.get(s.selected).cloned()
    }

    fn toggle_favorite(self: &Rc<Self>) {
        self.toggle_favorite_item(self.selected_item());
    }

    fn toggle_favorite_item(self: &Rc<Self>, item: Option<Item>) {
        // a clipboard entry is pinned by its content, decoded now
        let item = item.and_then(|i| match &i.pin {
            Some(line) => crate::providers::clipboard::pinned(line, &i),
            None => Some(i),
        });
        let Some(item) = item.filter(|i| !i.id.is_empty() && !home::is_passing(&i.id)) else {
            self.status.set_text("can't favorite this one");
            return;
        };
        let added = self.state.borrow_mut().engine.favorites.toggle(&item);
        let selected = self.state.borrow().selected;
        self.refresh();
        self.select(selected);
        self.status.set_text(if added { "★ added to favorites" } else { "removed from favorites" });
    }

    fn start_recording(&self) {
        self.start_recording_item(self.selected_item());
    }

    fn start_recording_item(&self, item: Option<Item>) {
        let Some(item) = item.filter(|i| !i.id.is_empty() && !home::is_passing(&i.id)) else {
            self.status.set_text("can't bind this one");
            return;
        };
        self.status.set_text("press a shortcut · ⌫ remove · esc cancel");
        self.state.borrow_mut().recording = Some(item);
    }

    /// A key arrived while recording a keybind.
    fn record(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) {
        let item = match key {
            gdk::Key::Escape => {
                self.state.borrow_mut().recording = None;
                self.status.set_text("cancelled");
                return;
            }
            gdk::Key::BackSpace => {
                let Some(item) = self.state.borrow_mut().recording.take() else { return };
                let result = self.state.borrow_mut().engine.binds.remove(&item.id);
                self.finish_bind(result.map(|_| format!("removed shortcut of {}", item.title)));
                return;
            }
            _ => match combo(key, mods) {
                Some(combo) => (combo, self.state.borrow_mut().recording.take()),
                None => return, // a lone modifier, or no modifier at all: keep waiting
            },
        };
        let (combo, Some(item)) = item else { return };
        let result = self.state.borrow_mut().engine.binds.set(&combo, &item);
        self.finish_bind(result.map(|_| format!("{combo} → {}", item.title)));
    }

    fn finish_bind(self: &Rc<Self>, result: Result<String, String>) {
        let selected = self.state.borrow().selected;
        self.refresh();
        self.select(selected);
        match result {
            Ok(msg) => self.status.set_text(&msg),
            Err(e) if cfg!(target_os = "linux") => self.status.set_text(&format!("hyprland: {e}")),
            Err(e) => self.status.set_text(&e),
        }
    }

    /// `zunder run <key>`, called by the generated Hyprland binds (on Windows, by the hotkey thread).
    fn run_bind(self: &Rc<Self>, key: &str) {
        let Some(item) = self.state.borrow().engine.binds.find(key).cloned() else {
            eprintln!("zunder: no keybind {key}");
            return;
        };
        match &item.action {
            crate::item::Action::Fill(text) => self.command(&format!("show {text}")),
            action => {
                self.state.borrow_mut().engine.history.bump(&item.id);
                store::log_launch(&item);
                action.execute();
            }
        }
    }

    /// Ctrl+K: the selected item's actions replace the results; typing filters them.
    fn open_menu(self: &Rc<Self>) {
        let Some(item) = self.selected_item() else { return };
        let from_strip = self.state.borrow().strip;
        if from_strip {
            {
                let mut s = self.state.borrow_mut();
                s.strip = false;
                s.tiles.clear();
            }
            clear(&self.groups);
            self.switcher.set_visible(false);
            self.panel.set_visible(true);
        }
        let query = self.entry.text().to_string();
        self.entry.set_placeholder_text(Some(&format!("actions for {}", item.title.replace('\n', " "))));
        self.state.borrow_mut().menu = Some(Menu { item, query, from_strip });
        // set_text("") doesn't fire `changed` when it's already empty
        self.entry.set_text("");
        self.refresh();
        self.entry.grab_focus();
    }

    /// Back from the menu to the results (or the grid) it was opened on.
    fn close_menu(self: &Rc<Self>) {
        let Some(menu) = self.state.borrow_mut().menu.take() else { return };
        self.entry.set_placeholder_text(Some(PLACEHOLDER));
        if menu.from_strip {
            self.state.borrow_mut().strip = true;
            self.panel.set_visible(false);
            self.switcher.set_visible(true);
        }
        self.entry.set_text(&menu.query);
        self.entry.set_position(-1);
        self.refresh();
        let address = match &menu.item.action {
            crate::item::Action::Focus(a) => Some(a.clone()),
            _ => None,
        };
        let back = self.state.borrow().items.iter().position(|i| i == &menu.item || address.as_ref().is_some_and(|a| i.action == crate::item::Action::Focus(a.clone())));
        if let Some(i) = back {
            self.select(i);
        }
    }

    fn render_menu(&self, query: &str) {
        let (item, windows) = {
            let s = self.state.borrow();
            let Some(menu) = &s.menu else { return };
            (menu.item.clone(), s.windows.clone())
        };
        let favorite = self.state.borrow().engine.favorites.contains(&item.id);
        let entries = actions::menu(&item, &windows, favorite, query);
        let title = item.title.lines().next().unwrap_or_default().chars().take(60).collect::<String>();
        self.render(vec![Section { title, items: entries, busy: false }], false);
        self.status.set_text("esc back");
    }

    /// Ctrl+W / Ctrl+M / Ctrl+1…9 / Ctrl+Enter on a selected window. False if it isn't one.
    fn window_key(self: &Rc<Self>, key: gdk::Key) -> bool {
        use crate::item::WindowOp;
        if self.state.borrow().menu.is_some() {
            return false;
        }
        let Some(crate::item::Action::Focus(address)) = self.selected_item().map(|i| i.action) else { return false };
        let op = match key {
            gdk::Key::w => WindowOp::Close,
            gdk::Key::m => WindowOp::Minimize,
            gdk::Key::Return | gdk::Key::KP_Enter => WindowOp::Pull,
            k => match k.to_unicode().and_then(|c| c.to_digit(10)).filter(|d| *d > 0) {
                Some(n) => WindowOp::Move(n.to_string()),
                None => return false,
            },
        };
        self.window_action(&address, &op);
        true
    }

    /// Close, move or minimize stay in zunder so you can tidy up more windows; the rest
    /// leave it like Enter does.
    fn window_action(self: &Rc<Self>, address: &str, op: &crate::item::WindowOp) {
        use crate::item::WindowOp;
        let action = crate::item::Action::Window { address: address.to_owned(), op: op.clone() };
        if !op.keeps_open() {
            self.hide();
            glib::idle_add_local_once(move || action.execute());
            return;
        }
        let title = {
            let s = self.state.borrow();
            s.windows.iter().find(|c| c.address == address).map(|c| if c.title.is_empty() { c.class.clone() } else { c.title.clone() })
        };
        action.execute();
        let selected = self.state.borrow().selected;
        self.close_menu();
        let what = match op {
            WindowOp::Close => "closed".to_owned(),
            WindowOp::Minimize => "minimized".to_owned(),
            WindowOp::Move(ws) => format!("moved to workspace {ws}"),
            WindowOp::Pull | WindowOp::Fullscreen => String::new(),
        };
        let note = format!("{} {what}", title.unwrap_or_default().chars().take(40).collect::<String>());
        // Hyprland's event reaches the window list cache a moment later
        let ui = self.clone();
        let address = address.to_owned();
        glib::timeout_add_local_once(Duration::from_millis(200), move || {
            if !ui.window.is_visible() {
                return;
            }
            ui.state.borrow_mut().windows = windows::list();
            ui.refresh();
            // a moved window is still there: stay on it; a closed one hands over to its neighbour
            let (n, same) = {
                let s = ui.state.borrow();
                let focus = crate::item::Action::Focus(address.clone());
                (s.items.len(), s.items.iter().position(|i| i.action == focus))
            };
            if n > 0 {
                ui.select(same.unwrap_or(selected.min(n - 1)));
            }
            ui.status.set_text(&note);
            if ui.state.borrow().strip {
                ui.flash_hint(&note);
            }
        });
    }

    /// A short note under the grid (there's no status line there), then the key hints again.
    fn flash_hint(self: &Rc<Self>, note: &str) {
        self.switch_hint.set_text(note);
        self.switch_hint.set_visible(true);
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(2500), move || {
            ui.switch_hint.set_text(SWITCH_HINT);
            ui.switch_hint.set_visible(ui.state.borrow().hold);
        });
    }

    /// Arrow keys in the overview: the nearest tile in that direction, by where tiles are on
    /// screen (workspaces have different numbers of windows, so there are no rows to count).
    fn step_toward(&self, dx: f32, dy: f32) -> glib::Propagation {
        let center = |t: &Tile| {
            t.child.compute_bounds(&self.groups).map(|b| (b.x() + b.width() / 2.0, b.y() + b.height() / 2.0))
        };
        let best = {
            let s = self.state.borrow();
            let Some(from) = s.tiles.get(s.selected).and_then(center) else { return glib::Propagation::Stop };
            s.tiles
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != s.selected)
                .filter_map(|(i, t)| {
                    let (x, y) = center(t)?;
                    let (ox, oy) = (x - from.0, y - from.1);
                    // along the arrow, and the sideways drift counts double
                    let ahead = ox * dx + oy * dy;
                    let side = (ox * dy).abs() + (oy * dx).abs();
                    (ahead > 1.0).then_some((ahead + 2.0 * side, i))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, i)| i)
        };
        if let Some(i) = best {
            self.select(i);
        }
        glib::Propagation::Stop
    }

    fn set_setting(self: &Rc<Self>, key: &str, value: Option<&str>) {
        if let Some(name) = key.strip_prefix("setup:") {
            let note = crate::providers::setup::set(name);
            if name == "apply" {
                // setup may have changed the config (first run ends) and added plugins
                config::reload();
                apply_config_css();
                crate::platform::sync_tray();
                self.state.borrow_mut().engine.reload();
            }
            let selected = self.state.borrow().selected;
            self.refresh();
            let n = self.state.borrow().items.len();
            self.select(if name == "apply" || name == "again" { 0 } else { selected.min(n.saturating_sub(1)) });
            if !note.is_empty() {
                self.status.set_text(&note);
            }
            return;
        }
        let mut result = Ok(());
        config::update(|c| match key.strip_prefix("provider:") {
            Some(provider) => c.toggle_provider(provider),
            None => result = c.set(key, value),
        });
        apply_config_css();
        crate::platform::sync_tray();
        let height = config::get().height;
        // read first: the borrow in the argument would still be alive inside fit_panel's borrow_mut
        let column = self.state.borrow().preview_column;
        self.fit_panel(column);
        self.scroll.set_min_content_height(height);
        self.scroll.set_max_content_height(height);
        // back to the list, keeping the selection on the changed row
        let selected = self.state.borrow().selected;
        if value.is_some() && self.entry.text().starts_with("settings") {
            self.entry.set_text("settings ");
            self.entry.set_position(-1);
        } else {
            self.refresh();
            self.select(selected);
        }
        if let Err(e) = result {
            self.status.set_text(&e);
        }
    }
}

/// Home, the start screen: pinned tiles, what home plugins just found, the newest launches,
/// and a strip of modes at the bottom. Typing switches to the results.
impl Ui {
    /// The home plugins zunder asks on every open: search mode only, a command would run.
    fn home_plugins(&self) -> Vec<crate::providers::plugins::Plugin> {
        if !config::get().enabled("Plugins") {
            return Vec::new();
        }
        self.state.borrow().engine.plugins.list().iter().filter(|p| p.home && !p.command).cloned().collect()
    }

    /// Draw Home from the empty query's results, with what the plugins found last time, and ask
    /// them again in the background.
    fn render_home(self: &Rc<Self>, sections: Vec<Section>) {
        let plugins = self.home_plugins();
        {
            let mut s = self.state.borrow_mut();
            s.home_sections = sections;
            s.home_codes = if plugins.is_empty() { Vec::new() } else { home::cached() };
        }
        let tx = self.home_tx.clone();
        home::refresh(plugins, move |items| {
            let _ = tx.send_blocking(items);
        });
        self.draw_home(true);
    }

    /// Build Home's widgets, or only reset the selection when nothing changed since the last
    /// open. `reset` selects the first tile; otherwise the selected item stays selected.
    fn draw_home(self: &Rc<Self>, reset: bool) {
        let now = chrono::Local::now();
        self.status.set_text(&now.format("%a %-d %b · %H:%M").to_string());
        self.chip.set_visible(false);
        self.stack.set_visible_child_name("home");
        self.bars.set_visible_child_name("foot");
        let (model, codes, previous) = {
            let s = self.state.borrow();
            let t = std::time::Instant::now();
            let launches = store::recent_launches();
            timing("  launch log", t);
            let previous = s.items.get(s.selected).filter(|_| s.home).map(|i| i.id.clone());
            (home::build(&s.home_sections, launches, now.timestamp()), s.home_codes.clone(), previous)
        };
        let modes = self.home_modes();
        let key = format!("{model:?}|{codes:?}|{modes:?}");
        if self.state.borrow().home && self.state.borrow().home_key == key {
            if reset {
                self.home_scroll.vadjustment().set_value(0.0);
                self.select(0);
            }
            return;
        }

        clear(&self.home_box);
        let mut items = Vec::new();
        let mut cells: Vec<gtk::Widget> = Vec::new();
        let mut kinds = Vec::new();
        let mut add = |item: Item, cell: gtk::Widget, kind: &str, items: &mut Vec<Item>| {
            let click = gtk::GestureClick::new();
            let (ui, i) = (self.clone(), items.len());
            click.connect_released(move |_, _, _, _| ui.activate(i));
            cell.add_controller(click);
            cells.push(cell);
            items.push(item);
            kinds.push(kind.to_owned());
        };
        let tiles = model.pinned.len();
        if tiles > 0 {
            self.home_box.append(&label("pinned", "home-label"));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.add_css_class("home-tiles");
            row.set_homogeneous(true);
            for (n, item) in model.pinned.into_iter().enumerate() {
                let tile = home_tile(&item, n + 1);
                row.append(&tile);
                add(item, tile.upcast(), "Pinned", &mut items);
            }
            // fewer tiles keep their size
            for _ in tiles..home::MAX_PINNED {
                row.append(&gtk::Box::new(gtk::Orientation::Vertical, 0));
            }
            self.home_box.append(&row);
        }
        if !codes.is_empty() {
            self.home_box.append(&label("just arrived", "home-label"));
            for item in codes {
                let card = home_code(&item);
                self.home_box.append(&card);
                add(item, card.upcast(), "Just arrived", &mut items);
            }
        }
        for section in model.notices {
            self.home_box.append(&label(&section.title.to_lowercase(), "home-label"));
            for item in section.items {
                let (row, _) = item_box(&item);
                row.add_css_class("home-row");
                self.home_box.append(&row);
                add(item, row.upcast(), &section.title, &mut items);
            }
        }
        if !model.recent.is_empty() {
            self.home_box.append(&label("recent", "home-label"));
            for item in model.recent {
                let (row, _) = item_box(&item);
                row.add_css_class("home-row");
                self.home_box.append(&row);
                add(item, row.upcast(), "Recent", &mut items);
            }
        }
        clear(&self.foot);
        for (key, name, fill) in &modes {
            let mode = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            mode.add_css_class("foot-mode");
            mode.append(&label(key, "foot-key"));
            mode.append(&label(name, "foot-name"));
            let click = gtk::GestureClick::new();
            let (ui, fill) = (self.clone(), fill.clone());
            click.connect_released(move |_, _, _, _| {
                ui.entry.set_text(&fill);
                ui.entry.set_position(-1);
                ui.entry.grab_focus_without_selecting();
            });
            mode.add_controller(click);
            self.foot.append(&mode);
        }

        let n = items.len();
        let selected = match (reset, previous) {
            (false, Some(id)) => items.iter().position(|i| i.id == id).unwrap_or(0),
            _ => 0,
        };
        {
            let mut s = self.state.borrow_mut();
            s.home = true;
            s.items = items;
            s.cells = cells;
            s.kinds = kinds;
            s.home_tiles = tiles;
            s.home_tile = 0;
            s.home_key = key;
            // the list's rows no longer match `items`: the next render must rebuild them
            s.rows.clear();
            s.sections.clear();
            s.selected = 0;
        }
        self.fit_panel(false);
        if n == 0 {
            self.home_box.append(&label("  nothing here yet", "empty"));
            return;
        }
        if reset {
            self.home_scroll.vadjustment().set_value(0.0);
        }
        self.select(selected);
    }

    /// Key, name and what a click types for each mode in Home's bottom strip.
    fn home_modes(&self) -> Vec<(String, String, String)> {
        let cfg = config::get();
        let plugins: Vec<(String, String, String)> = self
            .home_plugins()
            .into_iter()
            .map(|p| (p.prefix.clone(), p.name.to_lowercase(), format!("{} ", p.prefix)))
            .collect();
        let builtin = |(key, name, fill, provider): (&str, &str, &str, &str)| {
            cfg.enabled(provider).then(|| (key.to_owned(), name.to_owned(), fill.to_owned()))
        };
        let (first, rest) = HOME_MODES.split_at(2);
        first.iter().copied().filter_map(builtin).chain(plugins).chain(rest.iter().copied().filter_map(builtin)).collect()
    }

    /// Typing (or a menu) leaves Home for the results.
    fn leave_home(&self) {
        let mut s = self.state.borrow_mut();
        if !s.home {
            return;
        }
        s.home = false;
        s.cells.clear();
        s.home_key.clear();
        drop(s);
        self.stack.set_visible_child_name("list");
        self.bars.set_visible_child_name("bar");
    }

    /// Down and Up on Home: the tiles are one stop (Up comes back to the tile you left), the
    /// rows below one each, round at the ends.
    fn home_step(&self, delta: isize) {
        let (selected, n, tiles, tile) = {
            let s = self.state.borrow();
            (s.selected, s.items.len(), s.home_tiles, s.home_tile)
        };
        if n == 0 {
            return;
        }
        let row = usize::from(tiles > 0);
        let stops = row + n - tiles;
        let at = if selected < tiles { 0 } else { selected - tiles + row };
        let next = (at as isize + delta).rem_euclid(stops as isize) as usize;
        self.select(if next < row { tile.min(tiles - 1) } else { tiles + next - row });
    }
}

/// A pinned tile: icon, name, and its Alt+number in the corner.
fn home_tile(item: &Item, n: usize) -> gtk::Overlay {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("home-tile-body");
    let glyph: gtk::Widget = match icon(item).filter(|_| config::get().icons) {
        Some(image) => {
            image.set_pixel_size(28);
            image.upcast()
        }
        None => {
            let glyph = label(&item.glyph, "home-tile-glyph");
            if let Some(tint) = crate::theme::parse_hex(&item.tint) {
                let text = glib::markup_escape_text(&item.glyph);
                glyph.set_markup(&format!("<span foreground=\"{tint}\">{text}</span>"));
            }
            glyph.upcast()
        }
    };
    glyph.set_halign(gtk::Align::Center);
    let name = label(&item.title, "home-tile-name");
    name.add_css_class("name");
    name.set_xalign(0.5);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.set_max_width_chars(14);
    b.append(&glyph);
    b.append(&name);
    let tile = gtk::Overlay::new();
    tile.add_css_class("home-tile");
    tile.set_child(Some(&b));
    let num = label(&n.to_string(), "home-num");
    num.set_halign(gtk::Align::End);
    num.set_valign(gtk::Align::Start);
    tile.add_overlay(&num);
    tile.set_tooltip_text(Some(&format!("Alt+{n}")));
    tile
}

/// A plugin's item on Home, e.g. a login code: the value big, where it's from, what Enter does.
fn home_code(item: &Item) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("home-code");
    let glyph = label(&item.glyph, "home-code-glyph");
    glyph.set_valign(gtk::Align::Center);
    // not ellipsized: letter-spacing makes GTK measure it short and cut a 6-digit code;
    // a long value is cut here instead
    let mut text = home::grouped(&item.title);
    if text.chars().count() > 24 {
        text = text.chars().take(23).chain(['…']).collect();
    }
    let value = label(&text, "home-code-value");
    value.set_valign(gtk::Align::Center);
    let meta = [item.subtitle.as_str(), item.hint.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let meta = label(&meta, "home-code-meta");
    meta.set_valign(gtk::Align::Center);
    meta.set_hexpand(true);
    meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let verb = bar_actions(item, None, true).first().map(|(verb, _)| verb.to_lowercase()).unwrap_or_default();
    let enter = label(&format!("↵ {verb}"), "home-code-key");
    enter.set_valign(gtk::Align::Center);
    for w in [&glyph, &value, &meta, &enter] {
        b.append(w);
    }
    b
}

/// Hyprland combo for a key event, e.g. `SUPER + SHIFT + F`. Needs a modifier (F-keys don't).
fn combo(key: gdk::Key, mods: gdk::ModifierType) -> Option<String> {
    let name = key.to_lower().name()?.to_string();
    let modifier_keys = ["Shift", "Control", "Alt", "Super", "Meta", "Hyper", "ISO_Level3", "Caps_Lock"];
    if modifier_keys.iter().any(|m| name.starts_with(m)) {
        return None;
    }
    let mut parts = Vec::new();
    if mods.intersects(gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK) {
        parts.push("SUPER".to_owned());
    }
    if mods.contains(gdk::ModifierType::CONTROL_MASK) {
        parts.push("CTRL".to_owned());
    }
    if mods.contains(gdk::ModifierType::ALT_MASK) {
        parts.push("ALT".to_owned());
    }
    let real_modifier = !parts.is_empty();
    if mods.contains(gdk::ModifierType::SHIFT_MASK) {
        parts.push("SHIFT".to_owned());
    }
    let fkey = name.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    if !real_modifier && !fkey {
        return None;
    }
    parts.push(if name.chars().count() == 1 { name.to_uppercase() } else { name });
    Some(parts.join(" + "))
}

/// `ZUNDER_TIMING=1 zunder server` prints how long each step takes, for keeping zunder fast.
pub fn timing(what: &str, since: std::time::Instant) {
    if timing_on() {
        eprintln!("zunder: {what:<24} {:>7.2} ms", since.elapsed().as_secs_f64() * 1000.0);
    }
}

pub fn timing_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("ZUNDER_TIMING").is_some());
    *ON
}

/// With timing on: how long from `since` until the window has really been drawn, once.
fn time_first_paint(window: &gtk::ApplicationWindow, since: std::time::Instant) {
    let Some(clock) = window.frame_clock() else { return };
    let id: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
    let handler = id.clone();
    *id.borrow_mut() = Some(clock.connect_after_paint(move |clock| {
        timing("painted", since);
        if let Some(id) = handler.borrow_mut().take() {
            clock.disconnect(id);
        }
    }));
}

fn alt_held(window: &gtk::ApplicationWindow) -> bool {
    WidgetExt::display(window)
        .default_seat()
        .and_then(|seat| seat.keyboard())
        .is_some_and(|kb| kb.modifier_state().contains(gdk::ModifierType::ALT_MASK))
}

/// When a clipboard entry was copied, for the preview pane: "copied today 08:12", "pinned".
fn copied(item: &Item) -> Option<String> {
    if item.id.starts_with(crate::providers::clipboard::PINNED) {
        return Some("pinned".into());
    }
    item.pin.as_ref()?;
    Some(match (item.group.as_str(), item.hint.as_str()) {
        (_, "") => "copied".into(),
        ("Today", at) => format!("copied today {at}"),
        (_, at) => format!("copied {at}"),
    })
}

/// `text` as Pango markup with the letters `pattern` matched in the accent colour, bold.
fn highlight(text: &str, pattern: &str) -> String {
    use fuzzy_matcher::FuzzyMatcher;
    let hits = if pattern.is_empty() {
        Vec::new()
    } else {
        fuzzy_matcher::skim::SkimMatcherV2::default().fuzzy_indices(text, pattern).map(|(_, i)| i).unwrap_or_default()
    };
    let accent = crate::theme::color(&config::get().theme, "accent").unwrap_or_else(|| "#b4befe".into());
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        let esc = glib::markup_escape_text(&c.to_string());
        if hits.contains(&i) {
            out.push_str(&format!("<span foreground=\"{accent}\" weight=\"bold\">{esc}</span>"));
        } else {
            out.push_str(&esc);
        }
    }
    out
}

/// A quiet section label with its size: `apps 3`.
fn heading(title: &str, count: usize, busy: bool) -> gtk::ListBoxRow {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("heading");
    b.append(&label(title, "heading-title"));
    b.append(&label(&count.to_string(), "heading-count"));
    if busy {
        b.append(&label("…", "heading-busy"));
    }
    gtk::ListBoxRow::builder().selectable(false).activatable(false).child(&b).build()
}

/// A clipboard entry: its Alt+number, a pin dot, the text with the matched letters lit.
fn clip_row(item: &Item, index: usize, pattern: &str) -> (gtk::ListBoxRow, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("item");
    let marker = label("▏", "marker");
    let num = label(&if index < 9 { (index + 1).to_string() } else { String::new() }, "num");
    num.set_xalign(1.0);
    let pinned = item.id.starts_with(crate::providers::clipboard::PINNED);
    let dot = label(if pinned { "●" } else { "○" }, "pin");
    if pinned {
        dot.add_css_class("on");
    }
    let title = label("", "title");
    title.set_markup(&highlight(&item.title, pattern));
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_hexpand(true);
    // pinned clips are favorites: the engine prefixes their hint with ★
    let hint = item.hint.trim_start_matches("★ ");
    let hint = label(if hint == "pinned" { "" } else { hint }, "hint");
    for w in [&marker, &num, &dot, &title, &hint] {
        b.append(w);
    }
    (gtk::ListBoxRow::builder().child(&b).build(), marker)
}

/// Short name of the provider behind a section, for the prompt's mode chip.
fn mode(section: &str) -> &'static str {
    match section {
        "Calculator" => "calc",
        "Convert" => "convert",
        "Time" => "time",
        "Clipboard" => "clip",
        _ => "",
    }
}

/// A section whose first result is a ready answer to copy.
fn is_answer(section: &Section) -> bool {
    matches!(section.title.as_str(), "Calculator" | "Convert" | "Time")
        && section.items.first().is_some_and(|i| matches!(i.action, crate::item::Action::Copy(_)))
}

/// A quick answer as a card: the value big, what it was computed from below.
fn answer_row(item: &Item) -> (gtk::ListBoxRow, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("answer");
    let value = label(item.title.trim_start_matches("= "), "answer-value");
    value.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.append(&value);
    if !item.subtitle.is_empty() {
        let meta = label(&item.subtitle, "answer-meta");
        meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
        b.append(&meta);
    }
    b.append(&label("↵ copy", "answer-hint"));
    // not shown: the card marks its selection with CSS, `select` still sets this
    (gtk::ListBoxRow::builder().child(&b).build(), gtk::Label::new(None))
}

/// One line of the rail: a name and, dimmer on the right, a count or a mode's prefix.
fn rail_row(name: &str, aside: &str, aside_class: &str, on: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("rail-item");
    if on {
        b.add_css_class("on");
    }
    let n = label(name, "rail-name");
    n.set_hexpand(true);
    n.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.append(&n);
    b.append(&label(aside, aside_class));
    b
}

/// Which direct child of `container` is at (`x`, `y`), counted from 0 (hidden ones count too).
fn child_at(container: &gtk::Box, x: f64, y: f64) -> Option<usize> {
    let mut hit = container.pick(x, y, gtk::PickFlags::DEFAULT)?;
    while hit.parent().as_ref() != Some(container.upcast_ref()) {
        hit = hit.parent()?;
    }
    let mut i = 0;
    let mut child = container.first_child();
    while let Some(c) = child {
        if c == hit {
            return Some(i);
        }
        i += 1;
        child = c.next_sibling();
    }
    None
}

fn item_row(item: &Item) -> (gtk::ListBoxRow, gtk::Label) {
    let (b, marker) = item_box(item);
    (gtk::ListBoxRow::builder().child(&b).build(), marker)
}

/// A result's line: marker, icon or glyph, title, subtitle, hint.
fn item_box(item: &Item) -> (gtk::Box, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("item");
    let marker = label("▏", "marker");
    let glyph: gtk::Widget = match icon(item).filter(|_| config::get().icons) {
        Some(image) => image.upcast(),
        None => {
            let glyph = label(&item.glyph, "glyph");
            glyph.set_xalign(0.5);
            if let Some(tint) = crate::theme::parse_hex(&item.tint) {
                let text = glib::markup_escape_text(&item.glyph);
                glyph.set_markup(&format!("<span foreground=\"{tint}\">{text}</span>"));
            }
            glyph.upcast()
        }
    };
    glyph.set_size_request(ICON_SIZE, -1);
    let title = label(&item.title, "title");
    title.add_css_class("name");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(52);
    let sub = label(&item.subtitle, "sub");
    sub.set_hexpand(true);
    sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let hint = label(&item.hint, "hint");
    b.append(&marker);
    b.append(&glyph);
    for w in [&title, &sub, &hint] {
        b.append(w);
    }
    (b, marker)
}

#[cfg(test)]
mod tests {
    use super::{combo, gdk};
    use gdk::ModifierType as M;

    #[test]
    fn clip_paste_modes() {
        use super::clip_pastes;
        assert!(clip_pastes("shift-enter", true) && !clip_pastes("shift-enter", false));
        assert!(clip_pastes("enter", false) && !clip_pastes("enter", true));
        assert!(!clip_pastes("off", true) && !clip_pastes("off", false));
    }

    #[test]
    fn says_when_a_clip_was_copied() {
        use super::{Item, copied};
        let clip = |group: &str, hint: &str| Item { pin: Some("1\tx".into()), group: group.into(), hint: hint.into(), ..Default::default() };
        assert_eq!(copied(&clip("Today", "08:12")).as_deref(), Some("copied today 08:12"));
        assert_eq!(copied(&clip("Yesterday", "Mon 22:04")).as_deref(), Some("copied Mon 22:04"));
        assert_eq!(copied(&Item { id: "clip:00ff".into(), ..Default::default() }).as_deref(), Some("pinned"));
        assert_eq!(copied(&Item::default()), None);
    }

    #[test]
    fn action_bar_names_what_enter_does() {
        use super::{Item, bar_actions};
        use crate::item::Action;
        let window = Item { action: Action::Focus("0x1".into()), ..Default::default() };
        assert_eq!(bar_actions(&window, None, false), [("Switch to window", "↵"), ("Bring here", "^↵"), ("Actions", "^K")]);
        let app = Item { id: "app:kitty.desktop".into(), action: Action::Run("kitty".into()), ..Default::default() };
        assert_eq!(bar_actions(&app, None, false)[0], ("Open", "↵"));
        assert_eq!(bar_actions(&app, None, true), [("Open", "↵"), ("Back", "esc")]);
        let clip = Item { pin: Some("1\tx".into()), action: Action::Copy("x".into()), ..Default::default() };
        assert_eq!(bar_actions(&clip, Some("shift-enter"), false)[..2], [("Copy", "↵"), ("Paste", "⇧↵")]);
        assert_eq!(bar_actions(&clip, Some("enter"), false)[..2], [("Paste", "↵"), ("Copy", "⇧↵")]);
        assert_eq!(bar_actions(&clip, None, false), [("Copy", "↵"), ("Pin", "^F"), ("Actions", "^K")]);
        let folder = Item { action: Action::Open("/tmp".into()), complete: Some("/tmp/".into()), ..Default::default() };
        assert_eq!(bar_actions(&folder, None, false), [("Open", "↵"), ("Complete", "⇥"), ("Actions", "^K")]);
    }

    #[test]
    fn builds_hyprland_combos() {
        assert_eq!(combo(gdk::Key::f, M::SUPER_MASK).as_deref(), Some("SUPER + F"));
        assert_eq!(combo(gdk::Key::F, M::SUPER_MASK | M::SHIFT_MASK).as_deref(), Some("SUPER + SHIFT + F"));
        assert_eq!(combo(gdk::Key::F5, M::empty()).as_deref(), Some("F5"));
        assert_eq!(combo(gdk::Key::Return, M::CONTROL_MASK | M::ALT_MASK).as_deref(), Some("CTRL + ALT + Return"));
        assert_eq!(combo(gdk::Key::a, M::empty()), None);
        assert_eq!(combo(gdk::Key::A, M::SHIFT_MASK), None);
        assert_eq!(combo(gdk::Key::Super_L, M::SUPER_MASK), None);
    }
}
