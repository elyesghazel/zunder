# Configuration

## Settings window

`zunder settings`, or select "Zunder Settings" in the launcher. `zunder settings appearance` opens
straight on a page. Changes are saved right away and most apply immediately.

| Page | What's on it |
|------|--------------|
| General | terminal, web search engine, update check, tray icon, currency |
| Switcher | release Alt to switch, window previews |
| Start screen | Home on or off; for the plain list: show windows, number of apps |
| Appearance | icons, side rail, font, font size, theme, accent, backdrop dim, width, height |
| Providers | turn sections like Other, System or Clipboard on and off |
| Favorites | everything you pinned, with remove buttons |
| Shortcuts | every global shortcut, with remove buttons |
| Plugins | installed plugins, how to call them, their settings, open the folder |
| About | version, open config.toml and style.css |

There is also a quick version inside the launcher: type `settings`. Enter toggles on/off
settings; for values, Enter types `settings <key> ` and you add the value, e.g.
`settings width 900`.

## config.toml

`~/.config/zunder/config.toml`. Everything is optional; missing keys use the default. After
editing by hand, run `zunder reload`.

```toml
theme = "graphite"                           # see `theme` in the launcher for the list
terminal = ""                                # empty = $TERMINAL, then kitty
search_url = "https://duckduckgo.com/?q={q}"
currency = ""                                # e.g. "CHF", empty = guessed from your time zone
font = "JetBrainsMono Nerd Font"
font_size = 11.0
width = 820                                  # panel width, ALT+TAB adds 420 for the preview
height = 460                                 # result list height
dim = 0.35                                   # backdrop, 0 = clear, 1 = black
accent = ""                                  # e.g. "#f9e2af", empty = theme accent
icons = true
rail = true                                  # left rail with result types and modes
previews = true
alt_release = true
home = true                                  # start screen: tiles, fresh codes, apps
start_windows = true
start_apps = 24
clip_paste = "shift-enter"                   # "enter", "shift-enter" or "off" (Linux)
disabled = []                                # e.g. ["Other", "System"]
hide_windows = []                            # window classes to leave out, e.g. ["teams-for-linux"]
```

| Key | Type | What it does |
|-----|------|--------------|
| `theme` | text | color scheme: a built-in or a file in `~/.config/zunder/themes/` |
| `terminal` | text | terminal for `>` commands and `Terminal=true` apps, called as `<terminal> -e sh -c …` |
| `search_url` | text | web search fallback, `{q}` is replaced by the URL-encoded query |
| `currency` | text | your currency for conversions, e.g. `CHF` |
| `font` | text | panel font, any installed family |
| `font_size` | number | in pt |
| `width` | number | panel width in px |
| `height` | number | height of the result list in px |
| `dim` | number | darkness of the backdrop (not on Windows: there is no full-screen backdrop) |
| `accent` | text | overrides the theme's accent color |
| `icons` | on/off | app icons from your icon theme instead of glyphs |
| `rail` | on/off | the launcher's left rail: the result types with counts (click one, or Alt+Up/Down, to show only it) and the modes (`clip`, `f`, `:` …); off gives a single list |
| `previews` | on/off | window screenshots in ALT+TAB |
| `alt_release` | on/off | releasing Alt switches windows |
| `tray` | on/off | tray icon while the server runs (menu bar on macOS), menu with open, settings, reload, quit |
| `clip_paste` | text | Linux: how `clip` pastes into the previous window: `shift-enter` (default), `enter` or `off` (copy only) |
| `home` | on/off | the start screen as Home: pinned tiles, items from `@zunder.home` plugins, your apps (see [usage](usage.md#start-screen)); off gives the plain list |
| `start_windows` | on/off | plain list: windows on the start screen |
| `start_apps` | number | apps on the start screen, most used first |
| `hide_windows` | list | window classes the switcher and search never show (`hyprctl clients` shows the class) |
| `disabled` | list | section titles to hide: `Calculator`, `Time`, `Convert`, `Windows`, `Apps`, `System`, `Shell`, `Clipboard`, `History`, `Themes`, `Emoji`, `Files`, `Search`, `Other`, `Plugins` |

Search keywords (`yt lofi`, `gh zunder`) are a table: `[search_keywords]` with `key = "url with {q}"`,
see [usage.md](usage.md#search-keywords). It has no entry on the settings page, edit config.toml.

Search engines for `search_url`:

```
https://duckduckgo.com/?q={q}
https://www.google.com/search?q={q}
https://search.brave.com/search?q={q}
https://www.startpage.com/do/search?q={q}
https://kagi.com/search?q={q}
```

## Files

| Path | What |
|------|------|
| `~/.config/zunder/config.toml` | settings |
| `~/.config/zunder/style.css` | your CSS on top of the theme |
| `~/.config/zunder/themes/` | your own color themes |
| `~/.config/zunder/plugins/` | plugins |
| `~/.config/zunder/favorites.json` | favorites |
| `~/.config/zunder/binds.json` | global shortcuts, source of the Hyprland file |
| `~/.config/hypr/zunder.lua` / `zunder.conf` | generated, don't edit |
| `~/.local/share/zunder/history.json` | launch counts for ranking |
| `~/.local/share/zunder/launches.jsonl` | full launch history (never clipboard entries or copied text) |
| `$XDG_RUNTIME_DIR/zunder.sock` | control socket |
| `$XDG_RUNTIME_DIR/zunder-previews/` | window screenshots, cleared on reboot |
| `~/.cache/zunder/rates.json` | exchange rates, refreshed every 12 hours |

The config folder is safe to keep in your dotfiles. Leave `~/.local/share/zunder` out, it's
machine-specific.

## Sync

After `zunder login` (or Settings → Account), `zunder sync` keeps these in a private gist called
`zunder-sync` on your GitHub account. The server syncs on start, every hour and a few seconds
after one of the files changed; `sync = false` turns it off.

| Gist file | What |
|-----------|------|
| `config.toml` | config.toml without `[plugins.*]` (plugin tokens stay on the machine) |
| `favorites.json` | favorites that work everywhere: zunder commands, plugin results, web searches, emoji |
| `favorites-<os>.json` | favorites tied to a system (apps, files, system commands), one file per system |
| `theme--<name>.css` | your themes |
| `plugins.json` | registry plugins and their commits; a pull installs the missing ones |
| `binds-<os>.json` | global shortcuts, one file per system |

Never synced, favorites and keybinds on: pinned clipboard entries, plugin results that hold content (a `copy` or `copy_image` action, or one in their Ctrl+K menu, or preview text), and every result of a plugin with the `@zunder.private` header. They stay on this machine and a pull never removes them. Locally there's still one `favorites.json`.

Favorites merge per entry: a favorite added on one machine shows up on the others at the end
of the list, and one removed on one machine goes on the others too. Your own order stays. The
other files sync whole: the side that changed since the last sync wins, and if both changed,
the newer one does. What gets overwritten here is kept as `<file>.bak`. Deleting a whole file
doesn't sync.

`zunder sync --pull` takes the gist's version of everything, `--push` this machine's.

Older versions kept all favorites in one `favorites.json`. This one takes only this system's
apps from it and writes the new layout on its next push, so update every machine: an older one
would replace its favorites with the portable ones (its old list stays in `favorites.json.bak`).

## CSS

The built-in look is [`src/style.css`](../src/style.css) for the launcher and
[`src/settings.css`](../src/settings.css) for the settings window. `~/.config/zunder/style.css`
loads on top of both, so you only write what you want to change. Restart the daemon after
editing it.

Colors are GTK named colors:

| Name | Used for |
|------|----------|
| `bg` | backgrounds |
| `fg` | titles, the query |
| `muted` | key hints, selected hints |
| `faint` | subtitles, placeholders, glyphs |
| `ghost` | borders, separators, row markers |
| `accent` | prompt, section titles, selection |
| `green` | start-screen items from plugins (login codes) |
| `sel` / `hover` | selected / hovered rows |

Useful selectors:

| Selector | Element |
|----------|---------|
| `window.zunder` | the dimmed full-screen backdrop |
| `.panel` | the launcher box |
| `.prompt`, `.caret`, `entry.query`, `.status` | the top line |
| `.heading`, `.heading-title` | section titles |
| `list.results > row`, `.item`, `.marker`, `.glyph`, `.icon`, `.title`, `.sub`, `.hint` | result rows |
| `.preview`, `.preview-title`, `.preview-meta` | the ALT+TAB preview |
| `.home`, `.home-label`, `.home-tile`, `.home-code`, `.home-row`, `.foot` | the start screen: tiles, plugin items, rows (`.home-app` for the apps), the modes strip (`.selected` marks the selection) |
| `.footer`, `.key`, `.desc` | the key hints at the bottom |
| `window.zunder-settings`, `.side`, `.page`, `.setting` | the settings window |

Example: rounder panel (the default is 3 px), no footer, bigger rows.

```css
.panel  { border-radius: 16px; }
.footer { opacity: 0; min-height: 0; padding: 0; }
.item   { padding-top: 6px; padding-bottom: 6px; }
```
