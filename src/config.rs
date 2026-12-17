//! ~/.config/zunder/config.toml, editable by hand or from the settings page (`settings`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock, RwLockReadGuard};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Terminal for `>` commands and Terminal=true apps. Empty = $TERMINAL, then kitty.
    pub terminal: String,
    /// Web search fallback, `{q}` is replaced by the query.
    pub search_url: String,
    /// Your currency for conversions, e.g. `CHF`. Empty = guessed from time zone and locale.
    pub currency: String,
    pub font: String,
    pub font_size: f64,
    /// Panel size in px; ALT+TAB adds the preview width on top.
    pub width: i32,
    pub height: i32,
    /// Backdrop darkness, 0 to 1.
    pub dim: f64,
    /// Color scheme: a built-in name or a file in ~/.config/zunder/themes/.
    pub theme: String,
    /// Accent color like `#b4befe`. Empty = theme default.
    pub accent: String,
    /// Colored app icons instead of glyphs.
    pub icons: bool,
    /// The launcher's left rail: result types with counts (click to filter) and the modes.
    pub rail: bool,
    /// Window screenshots in the ALT+TAB grid (app icons otherwise).
    pub previews: bool,
    /// Releasing Alt switches to the selected window.
    pub alt_release: bool,
    /// The start screen as Home: pinned tiles, plugin items like fresh login codes, recent
    /// launches. Off shows the plain list (windows and apps, see the next two).
    pub home: bool,
    /// Open windows on the start screen.
    pub start_windows: bool,
    /// How many apps the start screen shows.
    pub start_apps: usize,
    /// Section titles of providers that are turned off, e.g. ["Other"].
    pub disabled: Vec<String>,
    /// Window classes zunder never lists, e.g. ["teams-for-linux"].
    pub hide_windows: Vec<String>,
    /// Look for new zunder releases once a day (GitHub API) and say so on the start screen.
    pub update_check: bool,
    /// A tray icon while the server runs (menu bar on macOS).
    pub tray: bool,
    /// Windows and macOS: keep a history of what you copy for `clip` (Linux uses cliphist).
    pub clipboard_history: bool,
    /// Windows: Win+V opens zunder's clipboard history instead of the Windows one.
    pub win_v: bool,
    /// Pasting from `clip` (Linux): "shift-enter", "enter" (plain Enter pastes) or "off" (copy only).
    pub clip_paste: String,
    /// Sync config, favorites, themes, plugins and keybinds through a private GitHub gist.
    pub sync: bool,
    /// Your own search keywords: `[search_keywords] aur = "https://aur.archlinux.org/packages?K={q}"`
    /// makes `aur zunder` open that search. Adds to the built-in ones (`g`, `yt`, `ghs`, `w`, `maps`,
    /// `ddg`); an empty URL turns a built-in off.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub search_keywords: BTreeMap<String, String>,
    /// Values for plugin `@zunder.setting`s, by plugin file stem: `[plugins.github] token = "…"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plugins: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            terminal: String::new(),
            search_url: "https://duckduckgo.com/?q={q}".into(),
            currency: String::new(),
            font: "JetBrainsMono Nerd Font".into(),
            font_size: 11.0,
            width: 820,
            height: 460,
            dim: 0.35,
            theme: crate::theme::DEFAULT.into(),
            accent: String::new(),
            icons: true,
            rail: true,
            previews: true,
            alt_release: true,
            home: true,
            start_windows: true,
            start_apps: 24,
            disabled: Vec::new(),
            hide_windows: Vec::new(),
            update_check: true,
            tray: true,
            clip_paste: "shift-enter".into(),
            clipboard_history: true,
            win_v: true,
            sync: true,
            search_keywords: BTreeMap::new(),
            plugins: BTreeMap::new(),
        }
    }
}

static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(load()));

pub fn path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("zunder/config.toml")
}

fn load() -> Config {
    match fs::read_to_string(path()) {
        Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
            eprintln!("zunder: config.toml: {e}");
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

pub fn get() -> RwLockReadGuard<'static, Config> {
    CONFIG.read().unwrap_or_else(|e| e.into_inner())
}

pub fn reload() {
    *CONFIG.write().unwrap_or_else(|e| e.into_inner()) = load();
}

/// Change the config and write it to disk.
pub fn update(f: impl FnOnce(&mut Config)) {
    let mut cfg = CONFIG.write().unwrap_or_else(|e| e.into_inner());
    f(&mut cfg);
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match toml::to_string_pretty(&*cfg) {
        Ok(text) => {
            let _ = fs::write(&path, text);
        }
        Err(e) => eprintln!("zunder: can't save config: {e}"),
    }
}

pub fn terminal() -> String {
    let t = get().terminal.clone();
    if !t.is_empty() {
        return t;
    }
    std::env::var("TERMINAL").unwrap_or_else(|_| "kitty".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Float,
    Text,
}

/// One editable setting, as shown on the settings page.
pub struct Setting {
    pub key: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub help: &'static str,
}

pub const SETTINGS: &[Setting] = &[
    Setting { key: "alt_release", group: "Switcher", title: "Release Alt to switch", help: "ALT+TAB switches when you let go of Alt" },
    Setting { key: "previews", group: "Switcher", title: "Window previews", help: "window screenshots in the ALT+TAB grid" },
    Setting { key: "home", group: "Start screen", title: "Home", help: "pinned tiles, fresh codes and recent launches; off shows the plain list below" },
    Setting { key: "start_windows", group: "Start screen", title: "Show open windows", help: "plain list: open windows when the query is empty" },
    Setting { key: "start_apps", group: "Start screen", title: "Apps shown", help: "apps on the start screen, most used first, then suggested ones" },
    Setting { key: "icons", group: "Appearance", title: "App icons", help: "colored icons instead of glyphs" },
    Setting { key: "rail", group: "Appearance", title: "Side rail", help: "result types with counts and the modes on the left of the launcher" },
    Setting { key: "font", group: "Appearance", title: "Font", help: "any installed font, Nerd Fonts show the glyphs" },
    Setting { key: "font_size", group: "Appearance", title: "Font size", help: "in pt" },
    Setting { key: "theme", group: "Appearance", title: "Theme", help: "color scheme, built-in or ~/.config/zunder/themes/*.css" },
    Setting { key: "accent", group: "Appearance", title: "Accent color", help: "hex like #f9e2af, empty for the theme default" },
    Setting { key: "dim", group: "Appearance", title: "Backdrop dim", help: "0 = clear, 1 = black" },
    Setting { key: "width", group: "Appearance", title: "Width", help: "panel width in px" },
    Setting { key: "height", group: "Appearance", title: "Height", help: "result list height in px" },
    Setting { key: "terminal", group: "General", title: "Terminal", help: "for > commands, empty = $TERMINAL or kitty" },
    Setting { key: "search_url", group: "General", title: "Search engine", help: "URL with {q} for the query" },
    Setting { key: "update_check", group: "General", title: "Check for updates", help: "once a day, shows a note on the start screen" },
    Setting { key: "sync", group: "Account", title: "Sync", help: "config, favorites, themes and plugins through a private gist, needs GitHub login" },
    Setting { key: "tray", group: "General", title: "Tray icon", help: "shows zunder runs; menu with open, settings, reload, quit" },
    #[cfg(target_os = "linux")]
    Setting { key: "clip_paste", group: "General", title: "Paste from clipboard", help: "shift-enter, enter or off: paste into the previous window instead of only copying" },
    #[cfg(not(target_os = "linux"))]
    Setting { key: "clipboard_history", group: "General", title: "Clipboard history", help: "remembers what you copy for `clip`, skips passwords" },
    #[cfg(windows)]
    Setting { key: "win_v", group: "General", title: "Win+V opens zunder", help: "clipboard history in zunder instead of the Windows panel" },
    Setting { key: "currency", group: "General", title: "Currency", help: "for `100 usd`, e.g. CHF; empty = from your time zone" },
];

/// Allowed values for a setting that is a pick from a list, `None` for free-form ones.
pub fn choices(key: &str) -> Option<Vec<String>> {
    match key {
        "theme" => Some(crate::theme::names()),
        "clip_paste" => Some(["shift-enter", "enter", "off"].map(String::from).to_vec()),
        _ => None,
    }
}

impl Config {
    /// Current value of a setting as text, `None` for unknown keys.
    pub fn value(&self, key: &str) -> Option<String> {
        let v = toml::Value::try_from(self).ok()?;
        Some(match v.get(key)? {
            toml::Value::String(s) => s.clone(),
            toml::Value::Boolean(b) => if *b { "on" } else { "off" }.into(),
            other => other.to_string(),
        })
    }

    pub fn is_bool(&self, key: &str) -> bool {
        self.kind(key) == Kind::Bool
    }

    pub fn kind(&self, key: &str) -> Kind {
        match toml::Value::try_from(self).ok().and_then(|v| v.get(key).cloned()) {
            Some(toml::Value::Boolean(_)) => Kind::Bool,
            Some(toml::Value::Integer(_)) => Kind::Int,
            Some(toml::Value::Float(_)) => Kind::Float,
            _ => Kind::Text,
        }
    }

    /// Set a key from text. `None` toggles a boolean.
    pub fn set(&mut self, key: &str, value: Option<&str>) -> Result<(), String> {
        let mut table = toml::Value::try_from(&*self).map_err(|e| e.to_string())?;
        let slot = table.get_mut(key).ok_or_else(|| format!("unknown setting {key}"))?;
        *slot = match (&*slot, value) {
            (toml::Value::Boolean(b), None) => toml::Value::Boolean(!b),
            (toml::Value::Boolean(_), Some(v)) => toml::Value::Boolean(matches!(v, "on" | "true" | "yes" | "1")),
            (toml::Value::Integer(_), Some(v)) => toml::Value::Integer(v.trim().parse().map_err(|_| "needs a whole number")?),
            (toml::Value::Float(_), Some(v)) => toml::Value::Float(v.trim().parse().map_err(|_| "needs a number")?),
            (toml::Value::String(_), Some(v)) => toml::Value::String(v.trim().to_owned()),
            _ => return Err("needs a value".into()),
        };
        *self = table.try_into().map_err(|e: toml::de::Error| e.to_string())?;
        Ok(())
    }

    /// The values stored for a plugin (by file stem); empty if none.
    pub fn plugin_values(&self, plugin: &str) -> BTreeMap<String, String> {
        self.plugins.get(plugin).cloned().unwrap_or_default()
    }

    /// Store a plugin setting; an empty value removes it.
    pub fn set_plugin(&mut self, plugin: &str, key: &str, value: &str) {
        let value = value.trim();
        if value.is_empty() {
            if let Some(table) = self.plugins.get_mut(plugin) {
                table.remove(key);
                if table.is_empty() {
                    self.plugins.remove(plugin);
                }
            }
        } else {
            self.plugins.entry(plugin.to_owned()).or_default().insert(key.to_owned(), value.to_owned());
        }
    }

    pub fn enabled(&self, provider: &str) -> bool {
        // "Web" is the old title of the "Other" section; keep existing configs working.
        let legacy = provider.eq_ignore_ascii_case("other").then_some("web");
        !self.disabled.iter().any(|d| d.eq_ignore_ascii_case(provider) || Some(d.to_ascii_lowercase().as_str()) == legacy)
    }

    pub fn toggle_provider(&mut self, provider: &str) {
        if self.enabled(provider) {
            self.disabled.push(provider.to_owned());
        } else {
            let legacy = provider.eq_ignore_ascii_case("other");
            self.disabled.retain(|d| !d.eq_ignore_ascii_case(provider) && !(legacy && d.eq_ignore_ascii_case("web")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn sets_values() {
        let mut c = Config::default();
        c.set("icons", None).unwrap();
        assert!(!c.icons);
        c.set("font_size", Some("13.5")).unwrap();
        assert_eq!(c.font_size, 13.5);
        c.set("width", Some("900")).unwrap();
        assert_eq!(c.width, 900);
        assert!(c.set("width", Some("wide")).is_err());
        assert_eq!(c.value("previews").as_deref(), Some("on"));
        assert_eq!(c.value("rail").as_deref(), Some("on"));
        c.set("rail", None).unwrap();
        assert!(!c.rail);
        c.toggle_provider("Other");
        assert!(!c.enabled("other"));
        c.disabled = vec!["Web".into()];
        assert!(!c.enabled("Other"));
        c.toggle_provider("Other");
        assert!(c.enabled("Other"));
    }

    #[test]
    fn plugin_values() {
        let mut c: Config = toml::from_str("font_size = 12.0\n[plugins.github]\ntoken = \"abc\"\n").unwrap();
        assert_eq!(c.plugin_values("github").get("token").map(String::as_str), Some("abc"));
        c.set_plugin("hello", "greeting", " hi ");
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.plugin_values("hello").get("greeting").map(String::as_str), Some("hi"));
        assert_eq!(back.font_size, 12.0);
        c.set_plugin("github", "token", "");
        assert!(!c.plugins.contains_key("github"));
        assert!(c.plugin_values("missing").is_empty());
        c.set("width", Some("900")).unwrap();
        assert!(c.plugins.contains_key("hello"));
    }

    #[test]
    fn theme_setting() {
        let mut c = Config::default();
        assert_eq!(c.theme, "graphite");
        assert_eq!(c.value("theme").as_deref(), Some("graphite"));
        c.set("theme", Some("nord")).unwrap();
        assert_eq!(c.theme, "nord");
        let old: Config = toml::from_str("font_size = 12.0").unwrap();
        assert_eq!(old.theme, "graphite");
        assert!(super::choices("theme").unwrap().contains(&"catppuccin-latte".to_owned()));
        assert!(super::choices("font").is_none());
    }
}
