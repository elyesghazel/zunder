//! Quick answers next to the calculator: percentages, number bases and date math.
//! `15% of 80`, `80 + 15%`, `20 is what % of 80`, `0xff`, `255 in hex`,
//! `days until dec 24`, `today + 3 weeks`, `2027-01-15 - today`. Enter copies the answer.
//!
//! Every parser starts with a cheap check on the raw text and bails before any regex runs.

use std::sync::LazyLock;

use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use regex::Regex;

use super::calc::format_number;
use crate::engine::{Ctx, Provider};
use crate::item::{Action, Item};

pub struct Quick;

/// What a parser found: the answer (also what Enter copies) and a line of context.
#[derive(Debug, PartialEq)]
struct Answer {
    shown: String,
    subtitle: String,
}

fn ans(shown: impl Into<String>, subtitle: impl Into<String>) -> Option<Answer> {
    Some(Answer { shown: shown.into(), subtitle: subtitle.into() })
}

impl Provider for Quick {
    fn title(&self) -> &str {
        "Quick answer"
    }

    fn search(&self, cx: &Ctx) -> Vec<Item> {
        let Some(a) = answer(cx.query, Local::now().date_naive()) else { return Vec::new() };
        vec![Item {
            id: String::new(),
            title: format!("= {}", a.shown),
            subtitle: a.subtitle,
            hint: "copy".into(),
            glyph: "\u{f1ec}".into(),
            action: Action::Copy(a.shown),
            score: 10_000,
            ..Default::default()
        }]
    }
}

fn answer(query: &str, today: NaiveDate) -> Option<Answer> {
    let q = query.trim().trim_start_matches('=').trim();
    // Nothing here is longer than a short sentence, and every form contains a digit or a date word.
    if q.len() < 3 || q.len() > 60 {
        return None;
    }
    let q = q.to_lowercase();
    let q = q.as_str();
    if q.contains('%') || q.contains("percent") {
        return percent(q);
    }
    let may_be_base = q.contains("0x")
        || q.contains("0b")
        || q.contains("0o")
        || q.contains(" in ")
        || q.contains(" to ")
        || q.contains(" as ");
    if may_be_base
        && let Some(a) = base(q)
    {
        return Some(a);
    }
    dates(q, today)
}

// ---- percentages ----

fn num(s: &str) -> Option<f64> {
    s.replace(',', ".").parse().ok()
}

fn percent(q: &str) -> Option<Answer> {
    const N: &str = r"(-?\d+(?:[.,]\d+)?)";
    static OF: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^{N}\s*%\s*of\s*{N}$")).unwrap());
    static PLUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^{N}\s*([+-])\s*{N}\s*%$")).unwrap());
    static WHAT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"^{N}\s+is\s+what\s*(?:%|percent)\s+of\s+{N}$")).unwrap());

    if let Some(c) = OF.captures(q) {
        let (p, v) = (num(&c[1])?, num(&c[2])?);
        let r = p * v / 100.0;
        return ans(format_number(r), format!("{}% of {}", format_number(p), format_number(v)));
    }
    if let Some(c) = PLUS.captures(q) {
        let (a, p) = (num(&c[1])?, num(&c[3])?);
        let sign = if &c[2] == "+" { 1.0 } else { -1.0 };
        let r = a * (1.0 + sign * p / 100.0);
        return ans(format_number(r), format!("{} {} {}%", format_number(a), &c[2], format_number(p)));
    }
    if let Some(c) = WHAT.captures(q) {
        let (a, b) = (num(&c[1])?, num(&c[2])?);
        if b == 0.0 {
            return None;
        }
        let r = a / b * 100.0;
        return ans(format!("{}%", format_number(r)), format!("{} of {}", format_number(a), format_number(b)));
    }
    None
}

// ---- number bases ----

fn parse_int(s: &str) -> Option<i128> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let v = if let Some(h) = s.strip_prefix("0x") {
        i128::from_str_radix(h, 16).ok()?
    } else if let Some(b) = s.strip_prefix("0b") {
        i128::from_str_radix(b, 2).ok()?
    } else if let Some(o) = s.strip_prefix("0o") {
        i128::from_str_radix(o, 8).ok()?
    } else {
        s.parse::<i128>().ok()?
    };
    Some(if neg { -v } else { v })
}

fn base(q: &str) -> Option<Answer> {
    static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-?(?:0x[0-9a-f]+|0b[01]+|0o[0-7]+)$").unwrap());
    static TARGET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(-?(?:0x[0-9a-f]+|0b[01]+|0o[0-7]+|\d+))\s+(?:in|to|as)\s+(hex|hexadecimal|bin|binary|oct|octal|dec|decimal)$")
            .unwrap()
    });
    if BARE.is_match(q) {
        let v = parse_int(q)?;
        return ans(v.to_string(), q.to_owned());
    }
    let c = TARGET.captures(q)?;
    let v = parse_int(&c[1])?;
    let (sign, a) = if v < 0 { ("-", -v) } else { ("", v) };
    let out = match &c[2] {
        "hex" | "hexadecimal" => format!("{sign}0x{a:x}"),
        "bin" | "binary" => format!("{sign}0b{a:b}"),
        "oct" | "octal" => format!("{sign}0o{a:o}"),
        _ => v.to_string(),
    };
    ans(out, q.to_owned())
}

// ---- dates ----

const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
    "december",
];

fn month(s: &str) -> Option<u32> {
    let s = s.trim_end_matches('.');
    if s.len() < 3 {
        return None;
    }
    MONTHS
        .iter()
        .position(|m| *m == s || (s.len() == 3 && m.starts_with(s)) || (s == "sept" && *m == "september"))
        .map(|i| i as u32 + 1)
}

/// `today`, `tomorrow`, `yesterday`, `2027-01-15`, `dec 24`, `24 dec`, `december 24 2027`.
/// Without a year, the next such day counting today.
fn date_expr(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    static ISO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{1,2})-(\d{1,2})$").unwrap());
    static MD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([a-z]{3,9})\.?\s+(\d{1,2})(?:st|nd|rd|th)?(?:,?\s+(\d{4}))?$").unwrap());
    static DM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d{1,2})(?:st|nd|rd|th)?\.?\s+([a-z]{3,9})\.?(?:,?\s+(\d{4}))?$").unwrap());
    let s = s.trim();
    match s {
        "today" | "now" => return Some(today),
        "tomorrow" => return today.succ_opt(),
        "yesterday" => return today.pred_opt(),
        _ => {}
    }
    if !s.as_bytes().first()?.is_ascii_alphanumeric() {
        return None;
    }
    if let Some(c) = ISO.captures(s) {
        return NaiveDate::from_ymd_opt(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?);
    }
    let (m, d, y) = if let Some(c) = MD.captures(s) {
        (month(&c[1])?, c[2].parse::<u32>().ok()?, c.get(3))
    } else {
        let c = DM.captures(s)?;
        (month(&c[2])?, c[1].parse::<u32>().ok()?, c.get(3))
    };
    match y {
        Some(y) => NaiveDate::from_ymd_opt(y.as_str().parse().ok()?, m, d),
        None => {
            let this = NaiveDate::from_ymd_opt(today.year(), m, d)?;
            if this >= today { Some(this) } else { NaiveDate::from_ymd_opt(today.year() + 1, m, d) }
        }
    }
}

fn nice(d: NaiveDate) -> String {
    d.format("%a %-d %b %Y").to_string()
}

fn days_text(n: i64) -> String {
    format!("{n} {}", if n.abs() == 1 { "day" } else { "days" })
}

fn dates(q: &str, today: NaiveDate) -> Option<Answer> {
    static UNTIL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^days?\s+(until|till|to|since|from)\s+(.+)$").unwrap());
    static ADD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(.+?)\s*([+-])\s*(\d+)\s*([a-z]+)$").unwrap());
    // Every form mentions a date word, a month or an ISO date, so this skips the usual text fast.
    let first = q.as_bytes()[0];
    if !(first.is_ascii_digit() || matches!(first, b't' | b'y' | b'n' | b'd') || month(q.split([' ', '.']).next()?).is_some())
    {
        return None;
    }

    // days until dec 24, days since 2026-01-01
    if q.starts_with("day") {
        let c = UNTIL.captures(q)?;
        let d = date_expr(&c[2], today)?;
        let n = if matches!(&c[1], "since" | "from") { (today - d).num_days() } else { (d - today).num_days() };
        return ans(days_text(n), nice(d));
    }

    // 2027-01-15 - today, today - dec 1
    if let Some((l, r)) = q.split_once(" - ")
        && let (Some(a), Some(b)) = (date_expr(l, today), date_expr(r, today))
    {
        let n = (a - b).num_days();
        return ans(days_text(n), format!("{} to {}", nice(b), nice(a)));
    }

    // today + 3 weeks, 2027-01-15 - 10 days, dec 24 + 2 months
    let c = ADD.captures(q)?;
    let d = date_expr(&c[1], today)?;
    let n: i64 = c[3].parse().ok()?;
    let back = &c[2] == "-";
    let out = match &c[4] {
        "d" | "day" | "days" => step(d, n, back, 1),
        "w" | "wk" | "week" | "weeks" => step(d, n, back, 7),
        "m" | "month" | "months" => months(d, n, back),
        "y" | "yr" | "year" | "years" => months(d, n.checked_mul(12)?, back),
        _ => None,
    }?;
    ans(nice(out), out.format("%Y-%m-%d").to_string())
}

fn step(d: NaiveDate, n: i64, back: bool, per: i64) -> Option<NaiveDate> {
    let span = Duration::try_days(n.checked_mul(per)?)?;
    if back { d.checked_sub_signed(span) } else { d.checked_add_signed(span) }
}

fn months(d: NaiveDate, n: i64, back: bool) -> Option<NaiveDate> {
    let m = Months::new(u32::try_from(n).ok()?);
    if back { d.checked_sub_months(m) } else { d.checked_add_months(m) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 12).unwrap()
    }

    fn a(q: &str) -> Option<String> {
        answer(q, today()).map(|a| a.shown)
    }

    #[test]
    fn percentages() {
        assert_eq!(a("15% of 80").as_deref(), Some("12"));
        assert_eq!(a("15 % of 80").as_deref(), Some("12"));
        assert_eq!(a("12,5% of 80").as_deref(), Some("10"));
        assert_eq!(a("80 + 15%").as_deref(), Some("92"));
        assert_eq!(a("80 - 15%").as_deref(), Some("68"));
        assert_eq!(a("20 is what % of 80").as_deref(), Some("25%"));
        assert_eq!(a("1 is what percent of 3").as_deref(), Some("33.3333333333%"));
        assert_eq!(a("5 is what % of 0"), None);
    }

    #[test]
    fn bases() {
        assert_eq!(a("0xff").as_deref(), Some("255"));
        assert_eq!(a("0b1010").as_deref(), Some("10"));
        assert_eq!(a("0o17").as_deref(), Some("15"));
        assert_eq!(a("255 in hex").as_deref(), Some("0xff"));
        assert_eq!(a("255 in bin").as_deref(), Some("0b11111111"));
        assert_eq!(a("255 to octal").as_deref(), Some("0o377"));
        assert_eq!(a("0xff in dec").as_deref(), Some("255"));
        assert_eq!(a("0xFF in decimal").as_deref(), Some("255"));
        assert_eq!(a("-10 in hex").as_deref(), Some("-0xa"));
        assert_eq!(a("0b1111 in hex").as_deref(), Some("0xf"));
        assert_eq!(a("0xzz"), None);
        assert_eq!(a("99999999999999999999999999999999999999999 in hex"), None);
    }

    #[test]
    fn dates_between() {
        assert_eq!(a("days until dec 24").as_deref(), Some("12 days"));
        assert_eq!(a("days until dec 12").as_deref(), Some("0 days"));
        // a day already past this year means next year
        assert_eq!(a("days until dec 1").as_deref(), Some("354 days"));
        assert_eq!(a("days until 24 december 2027").as_deref(), Some("377 days"));
        assert_eq!(a("days since 2026-12-11").as_deref(), Some("1 day"));
        assert_eq!(a("2027-01-15 - today").as_deref(), Some("34 days"));
        assert_eq!(a("today - 2026-12-01").as_deref(), Some("11 days"));
        assert_eq!(a("tomorrow - today").as_deref(), Some("1 day"));
    }

    #[test]
    fn date_math() {
        assert_eq!(a("today + 3 weeks").as_deref(), Some("Sat 2 Jan 2027"));
        assert_eq!(a("today + 10 days").as_deref(), Some("Tue 22 Dec 2026"));
        assert_eq!(a("today - 1 month").as_deref(), Some("Thu 12 Nov 2026"));
        assert_eq!(a("2027-01-31 + 1 month").as_deref(), Some("Sun 28 Feb 2027"));
        assert_eq!(a("dec 24 + 1y").as_deref(), Some("Fri 24 Dec 2027"));
        assert_eq!(a("2027-01-15 - 10 days").as_deref(), Some("Tue 5 Jan 2027"));
        let r = answer("today + 3 weeks", today()).unwrap();
        assert_eq!(r.subtitle, "2027-01-02");
    }

    #[test]
    fn leaves_other_input_alone() {
        for q in [
            "2^10/3", "100 usd in chf", "30c", "3pm ny in zurich", "(4+4)*12%5", "10 % 3", "firefox", "may", "time in ny",
            "5 km in mi", "1.5 gb in mb", "today", "dec 24", "7 in hex2", "days", "2027-01-15", "to do", "0x", "tue",
        ] {
            assert_eq!(a(q), None, "{q}");
        }
    }
}
