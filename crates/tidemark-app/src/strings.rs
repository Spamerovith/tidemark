//! UI strings loaded from `res/strings_ru.ron`.

use std::collections::HashMap;
use std::sync::OnceLock;

static STRINGS: OnceLock<HashMap<String, String>> = OnceLock::new();

fn table() -> &'static HashMap<String, String> {
    STRINGS.get_or_init(|| {
        ron::from_str(include_str!("../res/strings_ru.ron")).expect("strings_ru.ron is valid RON")
    })
}

/// Translated string; a missing key returns the key itself (and is caught by tests).
pub fn tr(key: &str) -> &str {
    table().get(key).map(|s| s.as_str()).unwrap_or(key)
}

/// Translated string with `{0}`, `{1}`… substituted.
pub fn trf(key: &str, args: &[&str]) -> String {
    let mut s = tr(key).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

/// Thousands separated with a thin space: 12 345.
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202F}');
        }
        out.push(ch);
    }
    out
}

/// Russian plural form for "провинция".
pub fn provinces_word(n: usize) -> &'static str {
    let (m10, m100) = (n % 10, n % 100);
    if m10 == 1 && m100 != 11 {
        "провинция"
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        "провинции"
    } else {
        "провинций"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_keys_used_in_code_exist() {
        let src = [
            include_str!("screens.rs"),
            include_str!("app.rs"),
            include_str!("labels.rs"),
            include_str!("game.rs"),
        ]
        .concat();
        let mut missing = Vec::new();
        for (i, _) in src
            .match_indices("tr(\"")
            .chain(src.match_indices("trf(\""))
        {
            let start = src[i..].find('"').unwrap() + i + 1;
            let end = src[start..].find('"').unwrap() + start;
            let key = &src[start..end];
            if !table().contains_key(key) {
                missing.push(key.to_string());
            }
        }
        assert!(missing.is_empty(), "missing strings: {missing:?}");
    }

    #[test]
    fn formatting() {
        assert_eq!(trf("card.area", &["12"]), "12 км²");
        assert_eq!(group_digits(1234567), "1\u{202F}234\u{202F}567");
        assert_eq!(group_digits(999), "999");
        assert_eq!(provinces_word(1), "провинция");
        assert_eq!(provinces_word(3), "провинции");
        assert_eq!(provinces_word(11), "провинций");
        assert_eq!(provinces_word(22), "провинции");
        assert_eq!(provinces_word(25), "провинций");
    }
}
