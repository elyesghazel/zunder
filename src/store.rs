//! Things zunder remembers: favorites, keybinds and the launch log.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::item::Item;

fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("zunder")
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("zunder")
}

/// The file's value, or the default when it's missing. One that doesn't parse (a bad hand edit,
/// a newer format) is moved to `<file>.corrupt` first, so the next save can't overwrite it.
pub(crate) fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &PathBuf) -> T {
    let Ok(text) = fs::read_to_string(path) else { return T::default() };
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) if text.trim().is_empty() => T::default(),
        Err(e) => {
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(".corrupt");
            let kept = path.with_file_name(name);
            match fs::rename(path, &kept) {
                Ok(()) => eprintln!("zunder: {} isn't valid ({e}), moved it to {}", path.display(), kept.display()),
                Err(re) => eprintln!("zunder: {} isn't valid ({e}) and can't be moved aside: {re}", path.display()),
            }
            T::default()
        }
    }
}

/// Write `path` as a whole or not at all: the bytes go to a temp file next to it, which then
/// replaces it. A crash or a full disk mid-write leaves the old file, never half a new one.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // unique per writer, so two processes (or threads) writing the same file don't share it
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let tmp = path.with_file_name(name);
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    write_atomic(path, json.as_bytes()).map_err(|e| {
        let e = format!("can't write {}: {e}", path.display());
        eprintln!("zunder: {e}");
        e
    })
}

/// A saved copy of an item, stripped of per-search state.
fn snapshot(item: &Item) -> Item {
    Item { score: 0, preview: None, group: String::new(), ..item.clone() }
}

// ── favorites ───────────────────────────────────────────

/// Pinned to the start screen with Ctrl+F. ~/.config/zunder/favorites.json
pub struct Favorites {
    pub items: Vec<Item>,
}

impl Favorites {
    fn path() -> PathBuf {
        config_dir().join("favorites.json")
    }

    pub fn load() -> Self {
        Favorites { items: read_json(&Self::path()) }
    }

    pub fn contains(&self, id: &str) -> bool {
        !id.is_empty() && self.items.iter().any(|i| i.id == id)
    }

    /// Add or remove; returns whether it is a favorite now.
    pub fn toggle(&mut self, item: &Item) -> bool {
        let added = if self.contains(&item.id) {
            self.items.retain(|i| i.id != item.id);
            false
        } else {
            self.items.push(snapshot(item));
            true
        };
        let _ = write_json(&Self::path(), &self.items);
        added
    }
}

// ── keybinds ────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub struct Bind {
    /// Hyprland syntax, e.g. `SUPER + SHIFT + F`.
    pub combo: String,
    pub item: Item,
}

/// Global shortcuts set with Ctrl+B. Kept in ~/.config/zunder/binds.json; `platform::install_binds`
/// turns them into real shortcuts that run `zunder run <key>`.
pub struct Binds {
    pub list: Vec<Bind>,
}

/// Stable short key for an item id, safe to put on a command line.
pub fn bind_key(id: &str) -> String {
    format!("{:016x}", fnv1a(id.as_bytes()))
}

/// FNV-1a: stable across builds, unlike `DefaultHasher`, so saved keys stay valid.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

impl Binds {
    fn path() -> PathBuf {
        config_dir().join("binds.json")
    }

    pub fn load() -> Self {
        Binds { list: read_json(&Self::path()) }
    }

    pub fn combo_for(&self, id: &str) -> Option<&str> {
        self.list.iter().find(|b| !id.is_empty() && b.item.id == id).map(|b| b.combo.as_str())
    }

    pub fn find(&self, key: &str) -> Option<&Item> {
        self.list.iter().find(|b| bind_key(&b.item.id) == key).map(|b| &b.item)
    }

    /// Bind `combo` to `item`, replacing whatever either of them had before.
    pub fn set(&mut self, combo: &str, item: &Item) -> Result<String, String> {
        self.list.retain(|b| b.combo != combo && b.item.id != item.id);
        self.list.push(Bind { combo: combo.to_owned(), item: snapshot(item) });
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<String, String> {
        self.list.retain(|b| b.item.id != id);
        self.save()
    }

    fn save(&self) -> Result<String, String> {
        write_json(&Self::path(), &self.list)?;
        crate::platform::install_binds(&self.list)
    }
}

// ── launch log ──────────────────────────────────────────

#[derive(Serialize, Deserialize)]
pub struct Entry {
    /// Unix seconds.
    pub at: i64,
    pub item: Item,
}

/// Whether a launch may leave a trace in the launch log. Not clipboard entries, nor anything that
/// copies text or has no id: their title or action holds what was copied, a password as often as
/// not (0.8.0 logged Windows clips, which have no id, in plain text). Not a home plugin's code.
pub fn loggable(item: &Item) -> bool {
    use crate::item::Action;
    !item.id.is_empty()
        && !item.id.starts_with("clip")
        && !crate::home::is_passing(&item.id)
        && !crate::providers::clipboard::is_clip(item)
        && !matches!(item.action, Action::Copy(_) | Action::CopyImage(_))
}

/// Every launch, appended to ~/.local/share/zunder/launches.jsonl. Never trimmed.
pub fn log_launch(item: &Item) {
    if !loggable(item) {
        return;
    }
    let path = data_dir().join("launches.jsonl");
    let _ = fs::create_dir_all(data_dir());
    let entry = Entry { at: chrono::Local::now().timestamp(), item: snapshot(item) };
    let Ok(line) = serde_json::to_string(&entry) else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// The whole launch log, newest first.
pub fn launches() -> Vec<Entry> {
    let text = fs::read_to_string(data_dir().join("launches.jsonl")).unwrap_or_default();
    let mut entries: Vec<Entry> = parse_launches(&text).collect();
    entries.reverse();
    entries
}

/// The log's entries that may be shown: older versions logged clipboard entries too.
fn parse_launches(text: &str) -> impl Iterator<Item = Entry> + '_ {
    text.lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).filter(|e| loggable(&e.item))
}

/// Drops what [`loggable`] refuses from the launch log, once at startup: 0.8.0 wrote clipboard
/// entries there in plain text. Lines that don't parse are kept as they are.
pub fn scrub_launches() {
    scrub_launches_in(&data_dir().join("launches.jsonl"));
}

fn scrub_launches_in(path: &Path) -> usize {
    let Ok(text) = fs::read_to_string(path) else { return 0 };
    let mut dropped = 0;
    let mut kept = String::with_capacity(text.len());
    for line in text.lines() {
        if serde_json::from_str::<Entry>(line).is_ok_and(|e| !loggable(&e.item)) {
            dropped += 1;
        } else {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    if dropped > 0 && let Err(e) = write_atomic(path, kept.as_bytes()) {
        eprintln!("zunder: can't clean {}: {e}", path.display());
    }
    dropped
}

/// The newest launches, newest first, from the end of the log only: it's never trimmed, and the
/// start screen reads it on every open.
pub fn recent_launches() -> Vec<Entry> {
    tail(&data_dir().join("launches.jsonl"), 32 * 1024)
}

fn tail(path: &Path, bytes: u64) -> Vec<Entry> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return Vec::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(bytes);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(from)).is_err() || f.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf);
    // started mid-file: the first line is cut
    let body = if from > 0 { text.split_once('\n').map_or("", |(_, rest)| rest) } else { &text };
    let mut entries: Vec<Entry> = parse_launches(body).collect();
    entries.reverse();
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clipboard entry as Windows and macOS show it: no id, Copy, an age as hint.
    fn windows_clip() -> Item {
        Item {
            title: "hunter2-secret".into(),
            hint: "2m".into(),
            pin: Some("17".into()),
            action: crate::item::Action::Copy("hunter2-secret".into()),
            ..Default::default()
        }
    }

    /// A cliphist entry: no id either, and the text sits in the command.
    fn linux_clip() -> Item {
        Item {
            title: "hunter2-secret".into(),
            pin: Some("12\thunter2-secret".into()),
            action: crate::item::Action::Run("printf '%s' '12\thunter2-secret' | cliphist decode | wl-copy".into()),
            ..Default::default()
        }
    }

    fn app() -> Item {
        Item { id: "app:kitty.desktop".into(), title: "kitty".into(), action: crate::item::Action::Run("kitty".into()), ..Default::default() }
    }

    #[test]
    fn clips_and_copies_never_reach_the_launch_log() {
        assert!(loggable(&app()));
        assert!(!loggable(&windows_clip()));
        assert!(!loggable(&linux_clip()));
        // as the log reads it back: `pin` isn't saved, so it can't be what gives a clip away
        let saved: Item = serde_json::from_str(&serde_json::to_string(&windows_clip()).unwrap()).unwrap();
        assert!(saved.pin.is_none() && !loggable(&saved));
        let pinned = Item { id: "clip:00ff".into(), action: crate::item::Action::Copy("x".into()), ..Default::default() };
        assert!(!loggable(&pinned));
        let code = Item { id: "home:mailcode".into(), action: crate::item::Action::Run("x".into()), ..Default::default() };
        assert!(!loggable(&code));
        let copy_with_id = Item { id: "calc:1+1".into(), action: crate::item::Action::Copy("2".into()), ..Default::default() };
        assert!(!loggable(&copy_with_id));
    }

    /// 0.8.0 logged Windows clips in plain text: they're dropped from the file, everything else
    /// stays, even lines this version can't read.
    #[test]
    fn scrubs_logged_clips_from_the_launch_log() {
        let dir = tmp("scrub");
        let path = dir.join("launches.jsonl");
        let line = |at: i64, item: Item| serde_json::to_string(&Entry { at, item }).unwrap();
        let text = [
            line(1, app()),
            line(2, windows_clip()),
            "{not json".to_owned(),
            line(3, linux_clip()),
            line(4, app()),
        ]
        .join("\n")
            + "\n";
        fs::write(&path, &text).unwrap();
        assert_eq!(parse_launches(&text).count(), 2);
        assert_eq!(scrub_launches_in(&path), 2);
        let left = fs::read_to_string(&path).unwrap();
        assert!(!left.contains("hunter2"));
        assert_eq!(left.lines().count(), 3);
        assert_eq!(parse_launches(&left).map(|e| e.at).collect::<Vec<_>>(), [1, 4]);
        // clean already: the file isn't touched
        assert_eq!(scrub_launches_in(&path), 0);
        assert_eq!(scrub_launches_in(&dir.join("missing")), 0);
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zunder-store-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A file that doesn't parse used to read as empty and be overwritten by the next save:
    /// one typo in favorites.json and every favorite was gone with the next Ctrl+F.
    #[test]
    fn unreadable_json_is_kept_aside() {
        let dir = tmp("corrupt");
        let path = dir.join("favorites.json");
        let bad = r#"[{"id":"cmd:theme"},]"#;
        fs::write(&path, bad).unwrap();
        assert!(read_json::<Vec<Item>>(&path).is_empty());
        write_json(&path, &vec!["new"]).unwrap();
        assert_eq!(fs::read_to_string(dir.join("favorites.json.corrupt")).unwrap(), bad);
        // a missing or empty file is just empty
        fs::write(dir.join("empty.json"), "\n").unwrap();
        assert!(read_json::<Vec<Item>>(&dir.join("empty.json")).is_empty());
        assert!(read_json::<Vec<Item>>(&dir.join("missing.json")).is_empty());
        assert!(!dir.join("empty.json.corrupt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// The new contents replace the file instead of being written into it: a second name for
    /// the old file (a hard link) still has the old bytes, so a reader or a crash never sees a
    /// half-written one. `fs::write` truncated the file in place.
    #[cfg(unix)]
    #[test]
    fn json_files_are_replaced_whole() {
        let dir = tmp("atomic");
        let path = dir.join("favorites.json");
        write_json(&path, &vec!["old"]).unwrap();
        fs::hard_link(&path, dir.join("seen-by-a-reader")).unwrap();
        write_json(&path, &vec!["new"]).unwrap();
        assert_eq!(read_json::<Vec<String>>(&path), ["new"]);
        assert_eq!(read_json::<Vec<String>>(&dir.join("seen-by-a-reader")), ["old"]);
        // no temp files left behind
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bind_keys_are_stable() {
        assert_eq!(bind_key("app:firefox.desktop"), bind_key("app:firefox.desktop"));
        assert_ne!(bind_key("app:a"), bind_key("app:b"));
        assert_eq!(bind_key("").len(), 16);
    }
}
