//! Fallback for whatever was typed: search the web, or ask the `ai` plugin.

use std::collections::BTreeMap;

use crate::engine::{Ctx, Provider};
use crate::item::{Action, Item, url_encode};

/// Built-in search keywords: key, site name, URL with `{q}` for the query.
const KEYWORDS: &[(&str, &str, &str)] = &[
    ("g", "Google", "https://www.google.com/search?q={q}"),
    ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={q}"),
    ("yt", "YouTube", "https://www.youtube.com/results?search_query={q}"),
    ("ghs", "GitHub", "https://github.com/search?q={q}"),
    ("w", "Wikipedia", "https://en.wikipedia.org/wiki/Special:Search?search={q}"),
    ("maps", "OpenStreetMap", "https://www.openstreetmap.org/search?query={q}"),
];

/// A query that starts with a search keyword, split up.
#[derive(Debug, PartialEq)]
struct Keyword {
    key: String,
    /// Site name for the row title.
    name: String,
    url: String,
    /// What was typed after the keyword, trimmed; empty while the user is still typing it.
    text: String,
}

/// `<keyword><whitespace><text>` with a built-in or user keyword. The space is required, so
/// `gimp` or `ytdl` are never read as `g` or `yt`; a bare `g` is no keyword either. A user entry
/// overrides a built-in with the same key, and an empty URL switches the key off.
fn resolve(query: &str, user: &BTreeMap<String, String>) -> Option<Keyword> {
    let (word, rest) = query.split_once(char::is_whitespace)?;
    let key = word.to_lowercase();
    let url = match user.iter().find(|(k, _)| k.trim().to_lowercase() == key) {
        Some((_, url)) => url.trim().to_owned(),
        None => KEYWORDS.iter().find(|k| k.0 == key)?.2.to_owned(),
    };
    if url.is_empty() || key.is_empty() {
        return None;
    }
    let name = KEYWORDS.iter().find(|k| k.2 == url).map_or_else(|| site_name(&url), |k| k.1.to_owned());
    Some(Keyword { key, name, url, text: rest.trim().to_owned() })
}

/// `https://www.example.com/x` -> `example.com`.
fn site_name(url: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// `yt lofi`, `ghs zunder`: opens that site's search. Leads the results, the normal search stays below.
pub struct Keywords;

impl Provider for Keywords {
    fn title(&self) -> &str {
        "Search"
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        let Some(kw) = resolve(cx.query, &crate::config::get().search_keywords) else { return Vec::new() };
        if kw.text.is_empty() {
            return vec![Item {
                title: format!("Search {}", kw.name),
                id: format!("kw:{}", kw.key),
                subtitle: format!("type what to look for after `{} `", kw.key),
                hint: kw.key.clone(),
                glyph: "\u{f002}".into(),
                action: Action::Fill(format!("{} ", kw.key)),
                score: KEYWORD_SCORE,
                ..Default::default()
            }];
        }
        vec![Item {
            title: format!("Search {} for “{}”", kw.name, kw.text),
            id: format!("kw:{}:{}", kw.key, kw.text),
            subtitle: "web search".into(),
            hint: kw.key.clone(),
            glyph: "\u{f002}".into(),
            action: Action::Open(kw.url.replace("{q}", &url_encode(&kw.text))),
            score: KEYWORD_SCORE,
            ..Default::default()
        }]
    }
}

/// Above anything the other providers score, so the row is always on top.
const KEYWORD_SCORE: i64 = 1_000_000;

pub struct Web;

impl Provider for Web {
    fn title(&self) -> &str {
        "Other"
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        let q = cx.query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let mut items = vec![Item {
            title: format!("Search “{q}”"),
            id: format!("web:{q}"),
            subtitle: "web search".into(),
            hint: "web".into(),
            glyph: "\u{f0ac}".into(),
            action: Action::Open(crate::config::get().search_url.replace("{q}", &url_encode(q))),
            score: -1,
            ..Default::default()
        }];
        // Only offered when an `ai` plugin is installed; a trailing `?` makes it answer.
        if super::plugins::dir().join("ai").exists() {
            let ask = q.trim_end_matches('?');
            items.push(Item {
                title: format!("Ask AI “{ask}”"),
                id: format!("ai:{q}"),
                subtitle: "answer here in zunder".into(),
                hint: "ai".into(),
                glyph: "\u{f0335}".into(),
                action: Action::Fill(format!("ai {ask}?")),
                score: -2,
                ..Default::default()
            });
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    #[test]
    fn keyword_with_text() {
        let k = resolve("yt lofi beats", &none()).unwrap();
        assert_eq!((k.key.as_str(), k.name.as_str(), k.text.as_str()), ("yt", "YouTube", "lofi beats"));
        assert_eq!(resolve("GHS  zunder ", &none()).unwrap().text, "zunder");
        assert_eq!(resolve("maps bahnhof st gallen", &none()).unwrap().text, "bahnhof st gallen");
    }

    #[test]
    fn keyword_without_text_is_a_hint() {
        assert_eq!(resolve("g ", &none()).unwrap().text, "");
        assert_eq!(resolve("w    ", &none()).unwrap().text, "");
    }

    #[test]
    fn no_hijacking() {
        // a keyword is only a keyword when followed by a space
        for q in ["gimp", "g", "ytdl", "wine", "ghostty", "maps", "gh", "ddgs foo", "gimp editor", ""] {
            assert!(resolve(q, &none()).is_none(), "{q:?}");
        }
    }

    #[test]
    fn user_keywords() {
        let mut user = none();
        user.insert("aur".into(), "https://aur.archlinux.org/packages?K={q}".into());
        user.insert("yt".into(), "https://invidious.example/search?q={q}".into());
        user.insert("g".into(), "".into());
        let aur = resolve("aur zunder", &user).unwrap();
        assert_eq!((aur.name.as_str(), aur.url.as_str()), ("aur.archlinux.org", "https://aur.archlinux.org/packages?K={q}"));
        // overrides a built-in
        assert_eq!(resolve("yt x", &user).unwrap().name, "invidious.example");
        // empty URL turns a built-in off
        assert!(resolve("g rust", &user).is_none());
        // the others stay
        assert!(resolve("ghs rust", &user).is_some());
    }

    #[test]
    fn builtins_are_unique_and_valid() {
        for (i, (key, _, url)) in KEYWORDS.iter().enumerate() {
            assert!(!key.contains(char::is_whitespace) && url.contains("{q}"));
            assert!(KEYWORDS[i + 1..].iter().all(|k| k.0 != *key), "{key} twice");
        }
    }

    #[test]
    fn config_roundtrip() {
        let mut cfg = crate::config::Config::default();
        cfg.search_keywords.insert("aur".into(), "https://x/?K={q}".into());
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: crate::config::Config = toml::from_str(&text).unwrap();
        assert_eq!(back.search_keywords["aur"], "https://x/?K={q}");
        let user: crate::config::Config = toml::from_str("[search_keywords]\naur = \"https://a/{q}\"").unwrap();
        assert_eq!(user.search_keywords.len(), 1);
    }
}
