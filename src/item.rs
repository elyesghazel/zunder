use serde::{Deserialize, Serialize};

use crate::platform;

/// One selectable result row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// Stable key for frecency, e.g. `app:firefox.desktop`.
    pub id: String,
    pub title: String,
    /// Dim text after the title.
    pub subtitle: String,
    /// Right-aligned text.
    pub hint: String,
    /// A Nerd Font glyph shown before the title.
    pub glyph: String,
    /// `#rrggbb` for the glyph, e.g. a plugin's colour; empty keeps the theme's.
    #[serde(skip)]
    pub tint: String,
    /// Icon theme name or absolute path; replaces the glyph when it resolves.
    pub icon: String,
    /// The app a window belongs to, e.g. `Firefox`: the switcher tiles' headline.
    #[serde(skip)]
    pub app: String,
    /// Hyprland `stableId` of a window to show a live preview of.
    #[serde(skip)]
    pub preview: Option<String>,
    /// An image file to show in the preview pane (image files, clipboard images).
    #[serde(skip)]
    pub image: Option<String>,
    /// Shell command that writes `image` when it doesn't exist yet, run on selection.
    #[serde(skip)]
    pub image_cmd: Option<String>,
    /// Full text for the preview pane, e.g. a clipboard entry longer than its one-line title.
    #[serde(skip)]
    pub text: Option<Text>,
    /// A clipboard history entry (cliphist list line, or a `clips` id on Windows and macOS):
    /// Ctrl+F pins its content instead of this entry, which the history may drop later.
    #[serde(skip)]
    pub pin: Option<String>,
    /// Splits a provider's results into several sections (the settings page uses it).
    #[serde(skip)]
    pub group: String,
    pub action: Action,
    /// What Tab puts in the query instead of moving down, e.g. a folder entry's full path.
    #[serde(skip)]
    pub complete: Option<String>,
    /// Extra entries for the Ctrl+K menu, e.g. from a plugin's `"actions": [...]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<MenuAction>,
    #[serde(skip)]
    pub score: i64,
}

/// Preview-pane text: given as is, or the output of a command run when the item is selected.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Literal(String),
    /// Only cliphist entries need one so far.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Command(String),
}

/// One extra entry in an item's Ctrl+K menu. Plugins write `{"title": "Copy id", "copy": "…"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuAction {
    pub title: String,
    #[serde(default)]
    pub glyph: String,
    #[serde(flatten)]
    pub action: Action,
}

/// Something done to a window without focusing it first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowOp {
    Close,
    Fullscreen,
    /// To the `special:minimized` workspace.
    Minimize,
    /// To the workspace you're on, focused.
    Pull,
    /// To this workspace, without following it.
    Move(String),
}

impl WindowOp {
    /// Whether zunder stays open afterwards (to keep working on the other windows).
    pub fn keeps_open(&self) -> bool {
        !matches!(self, WindowOp::Pull | WindowOp::Fullscreen)
    }
}

/// What Enter does. Plugins emit the same shape as JSON, e.g. `{"open": "https://…"}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Run a shell command in the background.
    Run(String),
    /// Run a shell command in a terminal that stays open.
    Term(String),
    /// Focus a Hyprland window by address.
    Focus(String),
    /// Close, move, fullscreen… a window by address.
    Window { address: String, op: WindowOp },
    /// Put text on the clipboard.
    Copy(String),
    /// Put a PNG file on the clipboard as an image.
    #[serde(rename = "copy_image")]
    CopyImage(String),
    /// Open a URL or file with xdg-open.
    Open(String),
    /// Replace the query and keep the launcher open.
    Fill(String),
    /// Change a setting (`None` toggles); `provider:<title>` turns a section on or off.
    Set { key: String, value: Option<String> },
    #[default]
    None,
}

impl Action {
    pub fn keeps_open(&self) -> bool {
        matches!(self, Action::Fill(_) | Action::Set { .. } | Action::None)
    }

    pub fn execute(&self) {
        match self {
            // command-mode plugins get their settings as env vars
            Action::Run(cmd) => platform::run_shell_env(&crate::providers::plugins::command_line(cmd), crate::providers::plugins::command_env(cmd)),
            Action::Term(cmd) => platform::run_in_terminal(cmd),
            Action::Focus(id) => platform::focus_window(id),
            Action::Window { address, op } => platform::window_op(address, op),
            Action::Copy(text) => platform::copy(text),
            Action::CopyImage(path) => platform::copy_image(path),
            Action::Open(target) => platform::open(target),
            Action::Fill(_) | Action::Set { .. } | Action::None => {}
        }
    }
}

/// Create `path` (an empty file, or a folder) if it's missing, then open it.
pub fn ensure_and_open(path: &std::path::Path, folder: bool) {
    if folder {
        let _ = std::fs::create_dir_all(path);
    } else if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, "");
    }
    platform::open(&path.to_string_lossy());
}

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
