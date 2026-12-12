//! Extra weight for matches a person means: skim scores scattered letters and word starts about
//! alike, so `gc` finds "Gnome Character Map" as readily as "Google Chrome".

/// Text equals the query.
const EXACT: i64 = 300;
/// Text starts with the query.
const PREFIX: i64 = 150;
/// Query letters are the initials of the first words: `gc` -> Google Chrome, `vsc` -> Visual Studio Code.
const ACRONYM: i64 = 130;
/// Query is the start of a later word: `chrome` -> Google Chrome.
const WORD_START: i64 = 60;

/// Where words begin in `text`: after a separator, on a lowercase-to-uppercase step (`GitHub`)
/// and at the start.
fn word_starts(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut prev: Option<char> = None;
    text.char_indices().filter_map(move |(i, c)| {
        let start = c.is_alphanumeric() && prev.is_none_or(|p| !p.is_alphanumeric() || (p.is_lowercase() && c.is_uppercase()));
        prev = Some(c);
        start.then_some((i, c))
    })
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Bonus on top of the fuzzy score of `text` for `query`. `query` is lowercase and trimmed.
/// Only the best kind of match counts: they are not added together.
pub fn bonus(query: &str, text: &str) -> i64 {
    if query.is_empty() {
        return 0;
    }
    let mut t = text.chars().map(lower);
    let mut q = query.chars();
    // prefix / exact: walk both
    let mut prefix = true;
    for qc in q.by_ref() {
        if t.next() != Some(qc) {
            prefix = false;
            break;
        }
    }
    if prefix {
        return if t.next().is_none() { EXACT } else { PREFIX };
    }
    let compact: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= 2 {
        // initials of the leading words, in order: every query letter is the next word's first letter
        let mut words = 0;
        let mut matched = 0;
        for (_, c) in word_starts(text) {
            if compact.get(words).is_some_and(|q| *q == lower(c)) {
                matched += 1;
            }
            words += 1;
            if matched < words.min(compact.len()) {
                break;
            }
        }
        if matched == compact.len() {
            // initials that use up every word beat ones that leave words over: `gc` is
            // Google Chrome before Gnome Character Map
            return ACRONYM - 10 * (words - compact.len()).min(5) as i64;
        }
    }
    // the query begins a later word, and covers it for as long as the query goes
    let lq: Vec<char> = query.chars().collect();
    for (i, _) in word_starts(text) {
        if text[i..].chars().map(lower).zip(&lq).take_while(|(a, b)| a == *b).count() == lq.len() {
            return WORD_START;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_of_match() {
        assert_eq!(bonus("firefox", "Firefox"), EXACT);
        assert_eq!(bonus("fir", "Firefox"), PREFIX);
        assert_eq!(bonus("gc", "Google Chrome"), ACRONYM);
        assert_eq!(bonus("vsc", "Visual Studio Code"), ACRONYM);
        assert_eq!(bonus("chr", "Google Chrome"), WORD_START);
        assert_eq!(bonus("gh", "GitHub"), ACRONYM);
        assert_eq!(bonus("gc", "Gnome Character Map"), ACRONYM - 10);
        assert_eq!(bonus("gcm", "Gnome Character Map"), ACRONYM);
    }

    #[test]
    fn scattered_letters_get_nothing() {
        assert_eq!(bonus("fir", "Config Interface Tool"), 0);
        assert_eq!(bonus("", "Anything"), 0);
        assert_eq!(bonus("vsc", "Vim"), 0);
    }

    #[test]
    fn multi_word_queries() {
        assert_eq!(bonus("google ch", "Google Chrome"), PREFIX);
        assert_eq!(bonus("v s c", "Visual Studio Code"), ACRONYM);
    }
}
