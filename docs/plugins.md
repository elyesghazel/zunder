# Plugins

A plugin is any executable file in `~/.config/zunder/plugins/`: a shell script, Python, a
compiled binary, anything. zunder finds it when it opens, so there's nothing to register.

## Install from the registry

Ready-made plugins live in [elyesghazel/zunder-plugins](https://github.com/elyesghazel/zunder-plugins).

```sh
zunder plugin search [query]     # name, description, and whether it's installed or has an update
zunder plugin install <name>...
zunder plugin update [name]...   # every installed one when no name is given
zunder plugin remove <name>...
zunder plugin list               # installed from the registry, with the commit
```

- `install` downloads the plugin at the commit the registry names, checks its sha256 and writes
  it to `~/.config/zunder/plugins/<name>`. It warns when a program the plugin needs isn't on your
  PATH and refuses plugins made for another system.
- What came from the registry is recorded in `~/.config/zunder/plugins/.installed.json`. Your own
  files in the folder are never touched by `update` or `remove`.
- `update` skips a plugin you edited by hand and says so. To get the registry version back,
  `remove` it and `install` it again.
- The index is cached in `~/.cache/zunder/plugins-index.json` for an hour.
- A running zunder reloads its plugins afterwards.

`ZUNDER_PLUGIN_INDEX=<url or path>` uses another index, e.g. a local checkout of the registry
(`ZUNDER_PLUGIN_INDEX=~/src/zunder-plugins/index.json`); with a path, plugin files are read next
to it instead of downloaded, and nothing is cached.

## Header

A few comments near the top (first 30 lines) configure it. All of them are optional.

```sh
#!/bin/sh
# @zunder.name   Kill Process
# @zunder.prefix kill
# @zunder.glyph  
# @zunder.mode   search
```

| Key | Default | What it does |
|-----|---------|--------------|
| `name` | file name | shown in search and as the section title |
| `prefix` | file name | typing `<prefix> ` (with the space) hands the query to the plugin |
| `glyph` | puzzle piece | Nerd Font icon, the character itself or `\uXXXX` ([cheat sheet](https://www.nerdfonts.com/cheat-sheet)) |
| `mode` | `search` | `search` or `command` |
| `private` | off | no value: favorites and keybinds on this plugin's results never sync (see Sync in [configuration](configuration.md)) |
| `home` | off | no value: the plugin may put one item on the start screen, see [Start screen](#start-screen) |
| `setting` | none | a value you fill in under Settings → Plugins, see below. Repeat it for more |

## Settings

A plugin that needs a token, a URL or a limit declares it in the header instead of asking you
to edit the script:

```sh
# @zunder.setting token "GitHub token with repo scope"
# @zunder.setting limit "How many repos to list (default 100)"
```

Each one is `@zunder.setting <key> "<help>"`. Settings → Plugins shows a text row per setting
under its plugin, with the help text below it. A key named `token` or `password`, or ending in
`_key`, gets a password entry.

Values are saved in `config.toml` under the plugin's file name (without extension):

```toml
[plugins.github]
token = "ghp_…"
limit = "50"
```

Every stored value reaches the script as an env var named `ZUNDER_` plus the key in capitals,
with `-` turned into `_`: `token` is `$ZUNDER_TOKEN`, `api-url` is `$ZUNDER_API_URL`. That works
in both modes, and for command plugins run from a favorite or a shortcut too. An empty value
removes it, so check for unset vars and fall back to a default:

```sh
limit=${ZUNDER_LIMIT:-100}
[ -n "$ZUNDER_TOKEN" ] || { echo "set a token in Settings → Plugins" >&2; exit 1; }
```

## search mode

Typing `<prefix> <query>` runs `script "<query>"` on every keystroke, in a background thread.
Results from an older keystroke that arrive late are thrown away, so a slow plugin never shows
stale results.

Every line on stdout is one result, in order. Lines show up as the script prints them, so a slow
plugin (network, `find`) fills in bit by bit; printing line by line is all it takes, and the
section heading shows `…` until the script exits. When the query changes, the running script and
anything it started are killed.

**Plain text**: Enter copies the line. That makes almost anything a plugin:

```sh
#!/bin/sh
# @zunder.prefix note
# @zunder.glyph  
grep -ri -- "$1" ~/notes | head -50
```

**JSON**: one object per line for full control:

```json
{"title": "zen-bin", "subtitle": "pid 4242", "hint": "6% · 712 MB", "glyph": "", "action": {"run": "kill 4242"}}
```

| Field | Required | What it is |
|-------|----------|------------|
| `title` | yes | main text |
| `subtitle` | no | dim text after the title |
| `hint` | no | right-aligned text |
| `glyph` | no | icon for this line, defaults to the plugin's |
| `icon` | no | icon theme name or absolute path, e.g. `firefox` |
| `image` | no | path to an image, shown in the preview pane when the line is selected |
| `preview` | no | text shown in the preview pane, e.g. a whole note or a command's output |
| `action` | no | what Enter does, see below. Without one, Enter does nothing |
| `actions` | no | more entries for the `Ctrl+K` menu: `[{"title": "Copy id", "copy": "42"}]`, each with an action from the table below and an optional `glyph` |

| Action | Enter does |
|--------|------------|
| `{"run": "cmd"}` | runs `cmd` with `sh -c` in the background |
| `{"term": "cmd"}` | runs `cmd` in your terminal, which stays open after it exits |
| `{"open": "url or path"}` | `xdg-open` |
| `{"copy": "text"}` | copies to the clipboard |
| `{"focus": "0x55a3…"}` | focuses a Hyprland window by address |
| `{"fill": "text"}` | replaces the query and keeps zunder open, for menus and sub-pages |
| `{"window": {"address": "0x55a3…", "op": "close"}}` | `close`, `fullscreen`, `minimize`, `pull` (to your workspace) or `{"move": "3"}` |

Results get an id from the plugin name and title, so they can be favorites (Ctrl+F) and get
global shortcuts (Ctrl+B) like apps.

If the script exits non-zero without printing anything, the last line of its stderr is shown
as the result, so `echo "need an API key" >&2; exit 1` gives a readable error.

## command mode

```sh
#!/bin/sh
# @zunder.name  Toggle VPN
# @zunder.mode  command
# @zunder.glyph 
if nmcli -t connection show --active | grep -q wg0; then nmcli connection down wg0; else nmcli connection up wg0; fi
```

Command plugins show up in normal search under their name. Enter runs the script once, with no
arguments, detached.

## Start screen

A search-mode plugin with `# @zunder.home` in its header can put one item on the start screen,
under "just arrived". Every time zunder opens, it runs the script in the background with an
empty query and `ZUNDER_HOME=1` set. The first line with an action is shown; print nothing when
there's nothing worth showing, and the row stays hidden.

```sh
#!/bin/sh
# @zunder.name   Mail Codes
# @zunder.prefix code
# @zunder.home
if [ "$ZUNDER_HOME" = 1 ]; then
  # only something fresh, or nothing at all
  newest-code --max-age 5m | jq -c '{title: .code, subtitle: .from, hint: .ago, action: {copy: .code}}'
  exit
fi
```

- Opening never waits for it. Until the script answers, the start screen shows what it printed
  last time (if that was under a minute ago), then the fresh answer fills in.
- It isn't killed when zunder closes, only after 20 seconds, so a slow fetch still finishes and
  the next open has it. A new run starts at most every 5 seconds, never two at once.
- Errors and a non-zero exit show nothing. Keep stderr for yourself.
- The item leaves no trace: Enter doesn't add it to the launch history or the launch log, and it
  can't be a favorite or get a shortcut, so nothing of it syncs. It's for things that pass, like
  login codes.
- It shows big: the title as the value (six or eight digits are grouped, `482 913`), then
  subtitle and hint. Its `actions` work in `Ctrl+K` as usual.
- Command-mode plugins can't use it: running one does something.

## Examples

In [`examples/plugins`](../examples/plugins):

- `kill`: search your processes by name, sorted by CPU, Enter kills one
- `ip`: command plugin, copies your local IP
- `slow`: prints a line every 300 ms, to watch results stream in

```sh
mkdir -p ~/.config/zunder/plugins
ln -s "$PWD"/examples/plugins/* ~/.config/zunder/plugins/
zunder reload
```

A few more ideas, each a handful of lines:

**GitHub repos** (needs `gh`):

```sh
#!/bin/sh
# @zunder.name   GitHub
# @zunder.prefix gh
# @zunder.glyph  
# @zunder.setting limit "How many repos to list (default 100)"
gh repo list --limit "${ZUNDER_LIMIT:-100}" --json nameWithOwner,description,url \
  --jq ".[] | select(.nameWithOwner | test(\"$1\"; \"i\")) |
        {title: .nameWithOwner, subtitle: (.description // \"\"), action: {open: .url}}" -c
```

**Quicklinks with a query**:

```python
#!/usr/bin/env python3
# @zunder.name   Quicklinks
# @zunder.prefix q
# @zunder.glyph  
import json, sys, urllib.parse
q = sys.argv[1] if len(sys.argv) > 1 else ""
links = {
    "yt": ("YouTube", "https://www.youtube.com/results?search_query={}"),
    "wiki": ("Wikipedia", "https://en.wikipedia.org/w/index.php?search={}"),
    "aur": ("AUR", "https://aur.archlinux.org/packages?K={}"),
    "crates": ("crates.io", "https://crates.io/search?q={}"),
}
key, _, rest = q.partition(" ")
for k, (name, url) in links.items():
    if k.startswith(key):
        print(json.dumps({"title": f"{name}: {rest}" if rest else name, "hint": k,
                          "action": {"open": url.format(urllib.parse.quote(rest))} if rest
                          else {"fill": f"q {k} "}}))
```

**A menu inside a plugin** with `fill`: the first level prints `{"title": "Wi-Fi", "action":
{"fill": "net wifi "}}`, and the script handles `wifi …` on the next call.

## Give a plugin its own key

```lua
hl.bind("SUPER + X", hl.dsp.exec_cmd("zunder show 'kill '"))
```

Or select the plugin in zunder and press Ctrl+B.

## Tips

- Keep it fast: it runs on every keystroke and is killed on the next one. Cache slow lookups in
  a file under `/tmp`. If your language buffers stdout when it isn't a terminal (Python does),
  flush after each line, e.g. `print(..., flush=True)`, or results only show up at the end.
- Print at most a few hundred lines; zunder doesn't truncate plugin output.
- `zunder reload` picks up new plugins and header changes immediately. Script changes don't need
  it, the file runs fresh every time.
