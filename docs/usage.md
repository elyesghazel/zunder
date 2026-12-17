# Usage

## At a glance

| | |
|---|---|
| **Window switcher** | ALT+TAB as a grid of live window thumbnails, any workspace |
| **Overview** | SUPER+TAB: every window grouped by workspace; close, move and minimize from the keyboard |
| **Actions** | `Ctrl+K` on any result: everything besides Enter, like open folder, copy path, close window |
| **App launcher** | every `.desktop` app (flatpak too), fuzzy matched on name, keywords and binary |
| **Start screen** | Home: your favorites as tiles (`Alt+1…5`), a login code that just came in, what you launched last, and the modes |
| **Favorites** | `Ctrl+F` pins any result to the start screen |
| **Global shortcuts** | `Ctrl+B` gives any result a system-wide shortcut |
| **Launch history** | `history`: everything you ever ran, searchable, never cleared |
| **World clock** | `time in ny`, `time in 2h in tokyo`, `3pm ny in zurich` |
| **Calculator** | `2^10/3`, `sqrt(2)*pi`, Enter copies |
| **Quick answers** | `15% of 80`, `255 in hex`, `days until dec 24`, `today + 3 weeks`; Enter copies |
| **Conversion** | `5 km in mi`, `30c`, `2 gb in mib`, `100 usd in chf`: units and 160 currencies |
| **Files** | files from your home folder show up as you type; `f name` for only files, `recent` for the files you opened last, images get a preview |
| **Browse folders** | `~/Do`, `/etc/`, `./src/` list that folder; `Tab` completes, `Enter` opens |
| **Search keywords** | `yt lofi`, `ghs zunder`, `g rust lifetimes` open that site's search; add your own in config.toml |
| **Emoji** | `fire` already shows 🔥; `:heart` for the whole picker |
| **Clipboard** | `clip`: clipboard history with fuzzy search; full text or image on the right; `Ctrl+F` pins a clip |
| **Shell** | `> cmd` runs in your terminal or in the background |
| **System** | lock, suspend, reboot, shut down, log out |
| **Other** | fallback for anything: web search (engine of your choice), or Ask AI when an `ai` plugin is installed |
| **Plugins** | any script that prints lines, e.g. `kill zen` |
| **Themes** | 12 built in (catppuccin, rose-pine, gruvbox, tokyo-night, nord…), or your own |
| **Settings** | a settings window with a sidebar, plus `settings` inside the launcher |

## Keys

| Key | What it does |
|-----|--------------|
| `ALT+TAB` | open the switcher on the previous window |
| `Tab` while holding Alt | next window (`ALT+SHIFT+TAB` goes back) |
| release Alt | switch to the selected window |
| `↑` `↓`, `Tab` `Shift+Tab`, `Ctrl+J` `Ctrl+P`, `Ctrl+N` | move |
| `Enter` or click | run the selected result |
| `Ctrl+K` | the actions of the selected result; `Esc` goes back |
| `Ctrl+W` `Ctrl+M` `Ctrl+1…9` | on a window: close, minimize, move to that workspace |
| `Ctrl+Enter` | on a window: bring it to the workspace you're on |
| `Ctrl+F` | add to or remove from favorites |
| `Ctrl+B` | give the selected result a global shortcut |
| `Ctrl+,` | open the settings window (`Ctrl+.` works too) |
| `Alt+1…5` | on the start screen: open that pinned tile |
| `←` `→` | on the start screen: move between the pinned tiles (`↓` leaves the row, `↑` comes back to the same tile) |
| `Alt+↓` `Alt+↑` | show only the next or previous result type in the side rail (Windows, Apps, Files…), back to All at the end |
| `Esc` or click outside | close |

Once you type something after ALT+TAB, releasing Alt no longer switches, so you can search
instead. You can turn release-to-switch off in the settings.

## Commands

```sh
zunder                  # toggle; starts the daemon first if it isn't running
zunder setup            # keybinds, autostart and theme in the terminal (--dry-run, --yes)
zunder show setup       # the same as a page in the launcher
zunder server           # run the daemon (autostart)
zunder toggle           # show / hide
zunder show [query]     # show, optionally with the query typed, e.g. zunder show 'time in '
zunder hide
zunder switch           # window switcher, or the next window if it's open
zunder switch-prev      # same, backwards
zunder overview         # every window by workspace, stays open until you pick one (SUPER+TAB)
zunder settings [page]  # settings window, e.g. zunder settings appearance
zunder reload           # reread config.toml, rescan apps and plugins
zunder import vicinae   # take over vicinae's favorites and launch counts
zunder run <key>        # run a saved shortcut (the generated binds call this)
zunder quit             # stop the daemon
zunder --version
```

## What you can type

| Type | You get |
|------|---------|
| nothing | Home: pinned tiles, codes that just came in, your apps |
| `firefox` | fuzzy search over windows, apps, commands and plugins |
| `2^10/3`, `sqrt(2)*pi` | calculator |
| `5 km in mi`, `30c`, `100 usd in chf` | unit and currency conversion |
| `15% of 80`, `80 + 15%`, `20 is what % of 80` | percentages |
| `0xff`, `0b1010`, `255 in hex`, `0xff in dec` | number bases |
| `days until dec 24`, `today + 3 weeks`, `2027-01-15 - today` | date math |
| `readme`, `f readme` | files |
| `~/Do`, `/etc/`, `./src/` | the entries of that folder, `Tab` completes the selected one |
| `yt lofi`, `ghs zunder`, `w zurich` | a web search on that site |
| `fire`, `:heart` | emoji |
| `time in ny`, `tokyo time` | world clock |
| `time in 2h in london`, `in 90 min in la` | the time there, later |
| `3pm in ny`, `9am tokyo`, `3pm ny in zurich` | time conversion |
| `recent` | your 5 most recently opened files |
| `clip`, `clip ssh` | clipboard history, by day (today, yesterday, last week…) |
| `history`, `history firefox` | everything you ran from zunder |
| `> htop` | run a command |
| `theme`, `theme nord` | color schemes, Enter applies live and keeps the list open |
| `settings` | quick settings in the launcher |
| `setup` | keys, autostart and switching over from another launcher, then Apply |
| `update` | check for a new zunder now (the start screen also says so once a day) |
| `changelog` | the changelog window: every release, what changed, Update when one is out (`zunder changelog` too; the start screen points to it for a day after an update) |
| `<plugin prefix> query` | a plugin, e.g. `kill zen` |
| anything | web search as the last result |

## Quick answers

These sit next to the calculator and show up as the first result. `Enter` copies the answer.

| Type | You get |
|------|---------|
| `15% of 80` | `12` |
| `80 + 15%`, `80 - 15%` | `92`, `68` |
| `20 is what % of 80` | `25%` |
| `0xff`, `0b1010`, `0o17` | the decimal value: `255`, `10`, `15` |
| `255 in hex`, `255 in bin`, `255 in oct` | `0xff`, `0b11111111`, `0o377` |
| `0xff in dec` | `255` |
| `days until dec 24`, `days since 2026-01-01` | a number of days |
| `today + 3 weeks`, `dec 24 - 10 days`, `2027-01-31 + 1 month` | a date, like `Sat 2 Jan 2027` (the subtitle has it as `2027-01-02`) |
| `2027-01-15 - today`, `today - dec 1` | the days between two dates |

Dates use your local day. A date without a year (`dec 24`, `24 dec`) means the next one, counting
today. You can also write `tomorrow`, `yesterday`, `2027-01-15` or `december 24 2027`. Units for
adding and subtracting are `d`, `w`, `m`, `y` or the full words.

Data sizes are in the conversion units and say which system they use. `KB`, `MB`, `GB`, `TB` are
SI (1000 bytes per KB), `KiB`, `MiB`, `GiB`, `TiB` are IEC (1024 bytes per KiB). So
`1.5 gb in mb` gives `1500 MB`, and `4096 mib in gb` mixes the two and says so in the subtitle.

## Switcher

ALT+TAB shows a grid of thumbnails, one per window, most recently focused first, with the app
icon and title underneath. The previous window is preselected, so a quick ALT+TAB tap goes back
and forth between two windows like on any other desktop. `Tab` and the arrow keys move, a click
switches, and typing anything turns the grid into the normal searchable list.

## Overview

`zunder overview` (SUPER+TAB after `setup`) shows every window like Mission Control: one column
per workspace, side by side, with thumbnails. It stays open until you pick a window, so you can
tidy up first:

| Key | What it does |
|-----|--------------|
| arrows | move to the nearest window in that direction |
| `Enter` or click | focus it |
| `Ctrl+Enter` | bring it to the workspace you're on |
| `Ctrl+W` or the `✕` on the thumbnail | close it |
| `Ctrl+M` | minimize it (to the `special:minimized` workspace) |
| `Ctrl+1…9` | move it to that workspace, without following it |
| `Ctrl+K` | every other action |
| typing | search instead, like the launcher |

Closing and moving keep the overview open and redraw it. The same keys work in the ALT+TAB grid
and on windows in the search results.

## Actions

`Ctrl+K` on a result lists what else you can do with it. Type to filter, `Enter` runs one, `Esc`
goes back to your results.

| Result | Actions |
|--------|---------|
| window | focus, bring here, fullscreen, minimize, close, move to workspace 1–9, copy title or class |
| file or folder | open, open containing folder, open a terminal there, copy path, copy name |
| app | launch, launch in a terminal, open or copy its desktop file, copy the command |
| command | run, run in a terminal, copy it |
| link | open, copy link |
| anything with an id | add to favorites, set a global shortcut |

Plugins add their own with an `actions` list, see [plugins](plugins.md).

zunder takes the screenshots with `grim -T` every time the switcher opens, in the background,
one thread per window. Windows on other workspaces work too. Until the fresh screenshot is
ready, you see the one from last time, or the app icon if there is none yet.

## Start screen

With an empty query you get Home, top to bottom:

1. **pinned**: up to five tiles, your first five favorites in the order you added them. With no
   favorites, your most used apps. `Alt+1…5` opens one straight away; a bare number would start a
   calculation, so it needs Alt.
2. **just arrived**: what a plugin with the `@zunder.home` header has for you right now, e.g. a
   login code that came in by mail a minute ago. Enter copies it. The row is only there when a
   plugin has something; it fills in a moment after zunder opens, opening never waits for it.
   Items here leave no trace: no launch history, no favorites, no shortcuts. See
   [plugins](plugins.md#start-screen).
3. **apps**: your apps, most used first, then suggested ones (browsers, terminals, file managers,
   editors, chat apps), as many as `start_apps` says (24). Apps that are tiles already aren't
   listed again. The rows are tight so most fit without scrolling; Down goes on into the list.
4. Notices like "zunder 0.9 is out" get their own row above the apps.

The prompt shows the date and time, and the bottom strip names the modes (`clip`, `f`, the
home plugins' prefixes, `:`, `>`); click one to type it. As soon as you type, the results take
over with the side rail and the action bar.

Settings → Start screen → Home off gives the plain list instead: favorites, open windows
(`start_windows`) and apps. The first-run screen is always the plain list.

## Favorites

Select anything with an id (apps, system commands, plugin results, shell commands, settings
entries) and press Ctrl+F. It shows up at the top of the start screen with a ★. Ctrl+F again
removes it. Calculator results can't be favorites, they change too often. Clipboard entries
can: see [Clipboard](#clipboard).

## Global shortcuts

Select a result, press Ctrl+B, then press the shortcut you want, e.g. SUPER+F2. zunder:

1. saves it in `~/.config/zunder/binds.json`
2. writes `~/.config/hypr/zunder.lua` with an `hl.bind(...)` line that runs `zunder run <id>`
3. runs `hyprctl reload`

The shortcut works anywhere, zunder doesn't need to be open. The result now shows the shortcut on
its right. Ctrl+B then Backspace removes it, and the Shortcuts page in the settings lists all of
them.

A shortcut needs Super, Ctrl or Alt, or has to be an F-key. Pick one Hyprland doesn't use yet:
keys Hyprland already binds never reach zunder.

A shortcut on a plugin or `settings` entry opens zunder with that prefix typed.

On Windows and macOS there is no config file: zunder registers the shortcuts with the system
itself while it runs. A key another program already has can't be taken; zunder says so at the
bottom. On macOS, SUPER is ⌘ and ALT is Option.

## Launch history

Every launch is appended to `~/.local/share/zunder/launches.jsonl`. Nothing trims it. `history`
lists it newest first with the time, `history <text>` searches it, and Enter runs an entry again.
Clipboard entries and anything that copies text are never written to it, they can hold
passwords; zunder 0.8.0 did log Windows clipboard entries, and the server takes them out of the
file when it starts.

## World clock

Places are every IANA city (`tokyo`, `zurich`, `sao paulo`, `ho chi minh`), plus countries and
short names: `ny`, `nyc`, `la`, `sf`, `dc`, `uk`, `uae`, `nz`, `hk`, `tunisia`, `switzerland`,
`est`, `pst`, `cet`, `utc` and more. Typing the first three letters of a city works too.

Durations: `2h`, `90 min`, `1h30m`, `2 hours and 15 minutes`, `3 days`.

Times: `3pm`, `3:30 pm`, `15:00`, `noon`, `midnight`. A bare number like `5` isn't a time.

- `time in ny` → current time in New York, its UTC offset, how far ahead/behind you it is
- `time in 2h in ny` → the time there in 2 hours
- `3pm in ny` → when it's 3pm here, what time is it in New York
- `3pm ny` → 3pm in New York, in your time
- `3pm ny in tokyo` → 3pm in New York, in Tokyo time

Enter copies the time.

## Calculator

`+ - * / ^ %`, parentheses, `sqrt sin cos tan ln exp abs floor ceil`, `pi`, `e`. A leading `=`
is fine. Enter copies the result.

## Conversion

`<number> <unit> [in|to|as <unit>]`. Without a target, metric goes to imperial and back (`10 km`
→ miles, `30c` → °F, `5 lb` → kg). Enter copies the number.

| Kind | Units |
|------|-------|
| length | mm cm m km in ft yd mi nmi |
| mass | mg g kg t oz lb st |
| volume | ml cl dl l m3 tsp tbsp floz cup pt qt gal |
| area | cm2 m2 km2 ha in2 ft2 acre mi2 |
| speed | m/s km/h mph kn |
| time | ms s min h day week year |
| data | bit B KB MB GB TB KiB MiB GiB TiB |
| energy | J kJ cal kcal Wh kWh MJ |
| temperature | c f k (also °C, celsius…) |

Full names and plurals work too (`5 miles in kilometers`), and so does `1,5` for `1.5`.

**Currency**: ISO codes (`usd`, `chf`, `tnd`…), symbols (`$ € £ ¥`) and a few words (`dollars`,
`euros`, `francs`). `100 usd` without a target shows your currency and dollars (euros for
dollars). Your currency is the `currency` setting, or guessed from your time zone. Rates come
from open.er-api.com, are cached in `~/.cache/zunder/rates.json` and refreshed in the
background every 12 hours. The very first conversion needs internet. "pound" is a weight; use
`£` or `gbp` for money.

## Files

From 3 letters on, the best 5 files and folders from your home folder show up under every search
(only for queries starting with a letter). `f <name>` or `file <name>` shows only files, up to 60.
More words narrow it down by path: `f readme zunder`.

It uses `fd`, so hidden files and anything in a `.gitignore` are skipped, plus `node_modules`,
`target`, `go/pkg`, `venv`, `vendor`, `dist` and `build`. Exact name matches and shallow paths
rank first. Enter opens the file with its default app. Files can be favorites and get shortcuts.

Image results (`f png`, `f wallpaper`, or images among the inline results) open a preview pane
with the picture, its size and format.

### Recent files

`recent`, or `f ` with nothing after it, lists the 5 newest files from your desktop's recent-files
list (`~/.local/share/recently-used.xbel`, the one GTK apps like Files, Evince or gedit fill),
skipping files that are gone. Enter opens one. The same files also rank higher when you search for
files by name, the newest most. zunder reads the list again only when it changes. This is Linux
only; on Windows and macOS there is no such list, so `recent` stays empty.

When `fd` isn't installed, `f <name>` shows an **Install fd** result instead: Enter opens a
terminal with the right command for your system (`pacman`, `apt`, `dnf`, `zypper`, `winget` or
`brew`). `clip` does the same for cliphist.

### Browsing folders

A query that starts with `~/`, `/`, `./` or `../` lists that folder instead of searching. What
you typed after the last `/` filters the entries (fuzzy), so `~/Do` shows `Documents/` and
`Downloads/`. Folders come first, then files. Hidden entries only show when the filter starts
with a dot: `~/.con` finds `.config/`.

- `Tab` types the selected entry into the query. A folder gets a trailing `/`, so you can keep
  going: `~/Do` `Tab` -> `~/Documents/`, then `Tab` again to go one level deeper.
- `Enter` opens the file or folder with its default app.
- `Ctrl+K` has the same actions as for any file: open the containing folder, open a terminal
  there, copy the path.

It reads one folder, never recurses, and shows up to 100 entries (the last row says when there
are more, type more letters to narrow it down). A folder that doesn't exist or can't be read
shows a single note. Only one folder is read per keystroke, so it stays fast in `/usr/lib` too.
`fd` is not needed for this.

## Search keywords

A short word, a space, then what to look for: the first row opens that search in your browser.

| Type | Opens |
|------|-------|
| `g rust lifetimes` | Google |
| `ddg privacy` | DuckDuckGo |
| `yt lofi` | YouTube |
| `ghs zunder` | GitHub |
| `w zurich` | Wikipedia |
| `maps bahnhof st gallen` | OpenStreetMap |

The space is required, so `gimp` or `ytdl` are searched as usual and never turn into `g` or
`yt`. Typing just `yt ` shows a hint row. The normal results and the default web search stay
below the keyword row.

Add your own, or change a built-in one, in `config.toml` (`{q}` is replaced by the URL-encoded
text). An empty URL turns a built-in off:

```toml
[search_keywords]
aur = "https://aur.archlinux.org/packages?K={q}"
yt = "https://invidious.example/search?q={q}"   # replaces the built-in
g = ""                                          # no `g` keyword
```

A plugin with the same prefix wins over the keyword, which is why GitHub search is `ghs`: the github plugin owns `gh`.
The `q` plugin (quicklinks) still works; keywords are the same idea without typing `q` first.

## Emoji

From 3 letters on, the 3 best emoji show up in every search (`fire` → 🔥). `:name` or
`emoji name` opens the whole picker; `:` alone lists them all. Words match the start of the name
or the GitHub shortcode: `:red hea` → ❤️. Enter copies.

## Clipboard

`clip` shows your clipboard history, newest first, images included. Text after `clip ` fuzzy
searches it. Enter copies the entry again; **Shift+Enter pastes it** (Linux, see below). The pane on the right shows the selected entry in full:
the whole text, scrollable and wrapped, or the image.

Entries are grouped by when you copied them: Today, Yesterday, 3 days ago, Last week… Pinned
clips stay on top under their own header. cliphist keeps no dates, so on Linux the server notes
when each entry shows up (in `clipboard-times.json`); entries from before it ran go under Older.

Where the history comes from:

- **Linux:** cliphist. zunder doesn't keep a history of its own there, so cliphist's own
  `-max-items` decides how far back it goes. Entries are decoded the first time you select them,
  so the list itself opens instantly.
- **Windows and macOS:** zunder keeps its own while the server runs: text and images (as PNG),
  the last 300 entries, in `clipboard` under zunder's data folder (`%APPDATA%\zunder` on Windows,
  `~/Library/Application Support/zunder` on macOS). Copying something again moves it to the top.
  Turn it off with `clipboard_history = false` or in Settings → General.

On Windows, **Win+V** opens it in place of the Windows clipboard panel. To get the Windows one
back, turn off "Win+V opens zunder" in Settings → General (`win_v = false`).

What password managers mark as private is never recorded: on Windows content flagged for
clipboard history tools (`ExcludeClipboardContentFromMonitorProcessing`,
`CanIncludeInClipboardHistory` = 0, `Clipboard Viewer Ignore`), on macOS the
`org.nspasteboard.ConcealedType` and `TransientType` markers. On Linux that's up to cliphist.

Ctrl+F pins an entry. zunder saves its content (text in `favorites.json`, images in
`~/.local/share/zunder/clips`), so it stays even after the history drops it. Pinned clips sit at the
top of `clip` and on the start screen with your other favorites; Enter copies them again, Ctrl+F
unpins.

### Pasting (Linux)

Shift+Enter puts the entry on the clipboard, closes zunder, goes back to the window that was active
before zunder opened and presses Ctrl+V there. In terminals (kitty, foot, alacritty, wezterm,
ghostty, konsole, gnome-terminal) it presses Ctrl+Shift+V instead. This uses `hyprctl dispatch
sendshortcut`, which works with the classic and the Lua Hyprland config; if that fails and `wtype` is
installed, zunder falls back to it. The action bar at the bottom shows which key does what.

The `clip_paste` setting picks the key: `shift-enter` (default), `enter` (plain Enter pastes,
Shift+Enter only copies) or `off` (copy only). It also works on pinned clips. On Windows and macOS
clips are only copied for now: paste with Ctrl+V or Cmd+V.

## Shell

`> cmd` gives two results: run in your terminal (stays open after the command exits, shows the
exit code) or run silently in the background.

## System

Lock Screen, Suspend, Reboot, Shut Down, Log Out, Reload zunder, Quit zunder, Zunder Settings,
Launch History, Clipboard History. Type part of the name.
