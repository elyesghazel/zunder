//! What you launch, remembered so the things you use now float to the top.
//!
//! Two files in the data dir, neither of them synced:
//! - `history.json`: per item a launch count (the old format, still written so an older zunder
//!   can read the file) plus `heat`, a launch count that decays by half every 30 days.
//! - `picks.json`: which item you launched for which typed query (`f` -> Firefox).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A launch loses half its weight after this long.
const HALF_LIFE: f64 = 30.0 * 86_400.0;
/// Heat counts up to this much towards a boost: a daily habit gets there, an old one decays below.
const HEAT_CAP: f64 = 25.0;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn decayed(heat: f64, since: i64, now: i64) -> f64 {
    heat * 0.5_f64.powf((now - since).max(0) as f64 / HALF_LIFE)
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    /// Plain launch counts: what zunder up to 0.6 wrote. Kept up to date for downgrades and
    /// read once to seed `heat` for ids that have none.
    counts: HashMap<String, u32>,
    /// id -> (launch weight at the time, unix seconds of that time).
    #[serde(default)]
    heat: HashMap<String, (f64, i64)>,
    #[serde(skip)]
    path: PathBuf,
}

impl History {
    pub fn load() -> Self {
        let path = dirs::data_dir().unwrap_or_default().join("zunder/history.json");
        let mut h: History = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // old files only have counts: date them at the file's last write, when the newest launch was
        let stamp = fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        h.seed_missing(stamp.map_or_else(now, |d| d.as_secs() as i64));
        h.path = path;
        h
    }

    /// Give ids that only have a count a heat equal to it, dated `at`.
    fn seed_missing(&mut self, at: i64) {
        for (id, n) in &self.counts {
            self.heat.entry(id.clone()).or_insert((f64::from(*n), at));
        }
    }

    /// Launch weight of `id` as of `now`: recent launches count fully, old ones fade.
    pub fn heat_at(&self, id: &str, now: i64) -> f64 {
        self.heat.get(id).map_or(0.0, |&(h, t)| decayed(h, t, now))
    }

    pub fn heat(&self, id: &str) -> f64 {
        self.heat_at(id, now())
    }

    pub fn boost_at(&self, id: &str, now: i64) -> i64 {
        (self.heat_at(id, now).min(HEAT_CAP) * 6.0).round() as i64
    }

    pub fn boost(&self, id: &str) -> i64 {
        self.boost_at(id, now())
    }

    pub fn bump(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.bump_at(id, now());
        self.save();
    }

    /// Count a launch at `now` without writing the file.
    pub fn bump_at(&mut self, id: &str, now: i64) {
        let h = self.heat_at(id, now) + 1.0;
        self.heat.insert(id.to_owned(), (h, now));
        let n = self.counts.entry(id.to_owned()).or_default();
        *n = n.saturating_add(1);
    }

    /// Count a launch without writing the file (tests and benchmarks).
    pub fn bump_in_memory(&mut self, id: &str) {
        self.bump_at(id, now());
    }

    /// At least `n` launches, for imports (running it twice doesn't double anything).
    pub fn raise_to(&mut self, id: &str, n: u32) {
        let count = self.counts.entry(id.to_owned()).or_default();
        *count = (*count).max(n);
        let at = now();
        let h = self.heat_at(id, at).max(f64::from(n));
        self.heat.insert(id.to_owned(), (h, at));
    }

    pub fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(self) {
            let _ = fs::write(&self.path, json);
        }
    }
}

// ── picks ───────────────────────────────────────────────

/// Most remembered (query, item) pairs; the weakest are dropped past this.
const MAX_PICKS: usize = 200;
/// Longest query worth remembering: a short query is a habit, a long one is a one-off.
const MAX_PICK_QUERY: usize = 24;
/// Picks fade faster than launches: a habit that stops should stop steering.
const PICK_HALF_LIFE: f64 = 45.0 * 86_400.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pick {
    /// The query, trimmed and lowercase.
    q: String,
    id: String,
    weight: f64,
    at: i64,
}

/// "I typed `f` and launched Firefox", remembered in `picks.json` in the data dir (it is not one
/// of the files `zunder sync` uploads, since queries can be anything).
#[derive(Default)]
pub struct Picks {
    list: Vec<Pick>,
    path: PathBuf,
}

impl Picks {
    pub fn load() -> Self {
        let path = dirs::data_dir().unwrap_or_default().join("zunder/picks.json");
        let list = fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Picks { list, path }
    }

    /// Remember that `id` was launched after typing `query`.
    pub fn record(&mut self, query: &str, id: &str) {
        self.record_at(query, id, now());
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&self.list) {
            let _ = fs::write(&self.path, json);
        }
    }

    pub fn record_at(&mut self, query: &str, id: &str, now: i64) {
        let q = query.trim().to_lowercase();
        if q.is_empty() || q.chars().count() > MAX_PICK_QUERY || id.is_empty() {
            return;
        }
        match self.list.iter_mut().find(|p| p.q == q && p.id == id) {
            Some(p) => {
                p.weight = decayed_by(p.weight, p.at, now, PICK_HALF_LIFE) + 1.0;
                p.at = now;
            }
            None => self.list.push(Pick { q, id: id.to_owned(), weight: 1.0, at: now }),
        }
        if self.list.len() > MAX_PICKS {
            let mut keyed: Vec<(f64, usize)> = self.list.iter().enumerate().map(|(i, p)| (decayed_by(p.weight, p.at, now, PICK_HALF_LIFE), i)).collect();
            keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
            let keep: std::collections::HashSet<usize> = keyed.into_iter().take(MAX_PICKS).map(|(_, i)| i).collect();
            let mut i = 0;
            self.list.retain(|_| {
                i += 1;
                keep.contains(&(i - 1))
            });
        }
    }

    /// id -> boost for the typed `query`: full strength when it is what you typed before, half
    /// when it is the start of a longer query you used (`fi` after picking Firefox for `fir`).
    pub fn boosts_at(&self, query: &str, now: i64) -> HashMap<&str, i64> {
        let q = query.trim().to_lowercase();
        let mut out: HashMap<&str, f64> = HashMap::new();
        if q.is_empty() {
            return HashMap::new();
        }
        for p in &self.list {
            let share = if p.q == q {
                1.0
            } else if p.q.starts_with(&q) {
                0.5
            } else {
                continue;
            };
            *out.entry(p.id.as_str()).or_default() += share * decayed_by(p.weight, p.at, now, PICK_HALF_LIFE);
        }
        out.into_iter().map(|(id, w)| (id, (w.min(3.0) * 40.0).round() as i64)).filter(|(_, b)| *b > 0).collect()
    }
}

fn decayed_by(weight: f64, since: i64, now: i64, half_life: f64) -> f64 {
    weight * 0.5_f64.powf((now - since).max(0) as f64 / half_life)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    #[test]
    fn old_count_only_files_load() {
        let mut h: History = serde_json::from_str(r#"{"counts":{"app:a":12,"app:b":3}}"#).unwrap();
        assert!(h.heat.is_empty());
        h.seed_missing(1_000_000);
        assert_eq!(h.heat_at("app:a", 1_000_000).round() as i64, 12);
        assert_eq!(h.heat_at("app:zzz", 1_000_000), 0.0);
        // and the new format round-trips with the old key still there
        let json = serde_json::to_string(&h).unwrap();
        let again: History = serde_json::from_str(&json).unwrap();
        assert_eq!(again.counts["app:a"], 12);
        assert_eq!(again.heat["app:a"].1, 1_000_000);
    }

    #[test]
    fn old_heavy_use_fades_below_daily_use() {
        let mut h = History::default();
        let t0 = 10_000 * DAY;
        for _ in 0..25 {
            h.bump_at("app:old", t0);
        }
        // 90 days later: used once a day for the last 20 days
        let now = t0 + 90 * DAY;
        for d in 0..20 {
            h.bump_at("app:daily", now - (20 - d) * DAY);
        }
        assert!(h.boost_at("app:daily", now) > h.boost_at("app:old", now), "{} vs {}", h.boost_at("app:daily", now), h.boost_at("app:old", now));
        // right after the burst the heavy one still wins, so a habit takes time to fade
        assert!(h.boost_at("app:old", t0) > 0);
    }

    #[test]
    fn heat_halves_every_30_days() {
        let mut h = History::default();
        h.bump_at("a", 0);
        assert!((h.heat_at("a", 30 * DAY) - 0.5).abs() < 1e-9);
        assert!((h.heat_at("a", 60 * DAY) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn picks_boost_exact_and_prefix_and_decay() {
        let mut p = Picks::default();
        let t = 5_000 * DAY;
        for _ in 0..3 {
            p.record_at("fir", "app:firefox", t);
        }
        p.record_at("f", "app:files", t);
        let exact = p.boosts_at("fir", t);
        assert_eq!(exact["app:firefox"], 120);
        assert!(!exact.contains_key("app:files"));
        // typing a start of the picked query still helps, half as much
        assert_eq!(p.boosts_at("fi", t)["app:firefox"], 60);
        // "f" is also the start of "fir"
        assert!(p.boosts_at("f", t)["app:files"] > p.boosts_at("f", t)["app:firefox"] / 2);
        // a year later it is gone
        assert!(p.boosts_at("fir", t + 365 * DAY).values().all(|b| *b < 5));
    }

    #[test]
    fn picks_are_capped_and_skip_long_queries() {
        let mut p = Picks::default();
        for i in 0..500 {
            p.record_at(&format!("q{i}"), &format!("id{i}"), i as i64);
        }
        assert_eq!(p.list.len(), MAX_PICKS);
        p.record_at(&"x".repeat(40), "id", 1);
        p.record_at("  ", "id", 1);
        assert_eq!(p.list.len(), MAX_PICKS);
    }
}
