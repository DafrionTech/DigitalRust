//! Client-side validation (Dionysus 2.4): one pure function per rule, each answering the message
//! a field shows, or none. The client checks a form with them before sending and refuses to send
//! while one answers; the server still checks everything and may refuse (2.7). No rendering here.

use crate::civil::Date;
use crate::components::{DateTime, Time};
use crate::description::{Editor, Pattern};
use digitalrust_core::entity::Restriction;
use regex::Regex;

/// A whole number, as an integer value takes it.
pub fn whole_number(text: &str) -> Option<String> {
    text.trim().parse::<i64>().is_err().then(|| "A whole number".to_owned())
}

/// The model's `MaxChars(max)`: characters, not bytes.
pub fn max_chars(text: &str, max: usize) -> Option<String> {
    let n = text.chars().count();
    (n > max).then(|| format!("At most {max} characters ({n})"))
}

/// The model's `Digits(n)` on a whole number: not negative, exactly `n` digits.
pub fn digits(number: i64, n: usize) -> Option<String> {
    (number < 0 || number.to_string().len() != n).then(|| format!("A {n}-digit whole number"))
}

/// A real calendar date written `YYYY-MM-DD`.
pub fn date(text: &str) -> Option<String> {
    Date::parse(text).is_none().then(|| "A date as YYYY-MM-DD".to_owned())
}

/// One of a fixed choice's values.
pub fn choice(text: &str, values: &[&str]) -> Option<String> {
    (!values.contains(&text)).then(|| format!("One of {}", values.join(", ")))
}

/// The whole value matches the pattern (compiled anchored by [`compile`]); the pattern's message.
/// What a switch's stored value says; none when it is neither.
pub fn yes(text: &str) -> Option<bool> {
    match text.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// A plain number: digits, and a point with digits after it, if any.
pub fn decimal(text: &str) -> Option<String> {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let t = text.trim();
    let t = t.strip_prefix('-').unwrap_or(t);
    let fits = t.split_once('.').map_or_else(|| digits(t), |(whole, rest)| digits(whole) && digits(rest));
    (!fits).then(|| format!("A number, as 12.5 (now {text})"))
}

/// A date and a time, or what is missing of one that is half chosen (`2027-01-14T`, `T09:30`).
pub fn date_time(text: &str) -> Option<(&'static str, String)> {
    if DateTime::parse(text).is_some() {
        return None;
    }
    let half = |t: &str| ("unfinished", t.to_owned());
    Some(match text.split_once('T') {
        Some((day, "")) if Date::parse(day).is_some() => half("Choose a time too"),
        Some(("", time)) if Time::read(time).is_some() => half("Choose a date too"),
        _ => ("format", format!("A date and a time without a zone, as 2027-01-14T09:30 (now {text})")),
    })
}

pub fn pattern(text: &str, regex: &Regex, message: &str) -> Option<String> {
    (!regex.is_match(text)).then(|| message.to_owned())
}

/// A description's pattern, anchored so the whole value has to match.
pub fn compile(p: &Pattern) -> Result<Regex, regex::Error> {
    Regex::new(&format!("^(?:{})$", p.regex))
}

/// What the client knows about one editable value.
pub struct Rules<'a> {
    pub integer: bool,
    pub restrictions: &'a [Restriction],
    pub editor: Option<&'a Editor>,
    /// The hint's pattern compiled, with its message.
    pub pattern: Option<(&'a Regex, &'a str)>,
}

/// The first rule `text` breaks, as (the check's name, the message). An empty value breaks none:
/// an emptied whole number is left out, and emptiness is the server's to judge.
pub fn check(rules: &Rules, text: &str) -> Option<(&'static str, String)> {
    if text.is_empty() {
        return None;
    }
    if rules.integer
        && let Some(m) = whole_number(text)
    {
        return Some(("wrong_type", m));
    }
    for r in rules.restrictions {
        let broken = match (*r, text.trim().parse::<i64>()) {
            (Restriction::MaxChars(max), _) if !rules.integer => max_chars(text, max),
            (Restriction::Digits(n), Ok(i)) if rules.integer => digits(i, n),
            _ => None,
        };
        if let Some(m) = broken {
            return Some(("restriction", m));
        }
    }
    let format = match rules.editor {
        Some(Editor::Date) => date(text).map(|m| ("format", m)),
        Some(Editor::Choice(values)) => choice(text, values).map(|m| ("choice", m)),
        Some(Editor::Switch) => yes(text).is_none().then(|| ("format", format!("Yes or no (now {text})"))),
        Some(Editor::Decimal(_)) => decimal(text).map(|m| ("format", m)),
        Some(Editor::DateTime) => date_time(text),
        _ => None,
    };
    format.or_else(|| rules.pattern.and_then(|(re, message)| pattern(text, re, message)).map(|m| ("pattern", m)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers() {
        assert_eq!(whole_number("112"), None);
        assert_eq!(whole_number(" -3 "), None);
        assert_eq!(whole_number("112.5").as_deref(), Some("A whole number"));
        assert!(whole_number("twelve").is_some());
    }

    #[test]
    fn characters_are_counted_not_bytes() {
        assert_eq!(max_chars("äöü", 3), None);
        assert_eq!(max_chars("The Very First Film Ever", 20).as_deref(), Some("At most 20 characters (24)"));
    }

    #[test]
    fn digits_as_the_server_counts_them() {
        assert_eq!(digits(1927, 4), None);
        assert_eq!(digits(927, 4).as_deref(), Some("A 4-digit whole number"));
        assert!(digits(19271, 4).is_some() && digits(-192, 4).is_some());
    }

    #[test]
    fn dates_are_real_and_iso() {
        assert_eq!(date("2024-02-29"), None);
        assert_eq!(date("2026-02-30").as_deref(), Some("A date as YYYY-MM-DD"));
        assert!(date("12 Mar 1927").is_some());
    }

    #[test]
    fn a_choice_is_one_of_its_values() {
        assert_eq!(choice("BW", &["Color", "BW"]), None);
        assert_eq!(choice("bw", &["Color", "BW"]).as_deref(), Some("One of Color, BW"));
    }

    #[test]
    fn a_pattern_matches_the_whole_value() {
        let p = Pattern { regex: "[A-Z]{2}", message: "Two capital letters, as US" };
        let re = compile(&p).unwrap();
        assert_eq!(pattern("US", &re, p.message), None);
        assert_eq!(pattern("USA", &re, p.message).as_deref(), Some("Two capital letters, as US"), "anchored at the end");
        assert!(pattern("xUS", &re, p.message).is_some(), "anchored at the start");
        // An alternation is anchored as a whole, not only its first and last branch.
        let either = compile(&Pattern { regex: "a|b", message: "a or b" }).unwrap();
        assert!(pattern("ab", &either, "a or b").is_some());
        assert!(compile(&Pattern { regex: "([a-z]", message: "" }).is_err());
    }

    #[test]
    fn check_applies_every_rule_and_skips_empty_values() {
        let re = compile(&Pattern { regex: "[a-z]+", message: "Lower-case letters only" }).unwrap();
        let text = Rules { integer: false, restrictions: &[Restriction::MaxChars(5)], editor: None, pattern: Some((&re, "Lower-case letters only")) };
        assert_eq!(check(&text, ""), None, "empty: not checked against the pattern");
        assert_eq!(check(&text, "abc"), None);
        assert_eq!(check(&text, "abcdefg"), Some(("restriction", "At most 5 characters (7)".to_owned())));
        assert_eq!(check(&text, "ABC"), Some(("pattern", "Lower-case letters only".to_owned())));
        let year = Rules { integer: true, restrictions: &[Restriction::Digits(4)], editor: None, pattern: None };
        assert_eq!(check(&year, "1927"), None);
        assert_eq!(check(&year, "927").map(|c| c.0), Some("restriction"));
        assert_eq!(check(&year, "19.5").map(|c| c.0), Some("wrong_type"));
        let due = Rules { integer: false, restrictions: &[], editor: Some(&Editor::Date), pattern: None };
        assert_eq!(check(&due, "2026-02-30").map(|c| c.0), Some("format"));
        for (editor, good, bad) in [(Editor::Switch, &["true", "0"][..], &["maybe", "TRUE"][..]), (Editor::Decimal(2), &["12.5", "-3", "0.125"], &["12,5", "1e3", ".5", "5.", "NaN", "-"]), (Editor::DateTime, &["2027-01-14T09:30", "2027-01-14 09:30:10"], &["2027-01-14", "2027-01-14T09:30Z", "soon"])] {
            let rules = Rules { integer: false, restrictions: &[], editor: Some(&editor), pattern: None };
            assert!(good.iter().all(|t| check(&rules, t).is_none()), "{editor:?}");
            for t in bad {
                assert_eq!(check(&rules, t).map(|c| c.0), Some("format"), "{editor:?} {t}");
            }
        }
        for (half, want) in [("2027-01-14T", "Choose a time too"), ("T09:30", "Choose a date too")] {
            assert_eq!(date_time(half), Some(("unfinished", want.to_owned())));
        }
        let colour = Editor::Choice(vec!["Color", "BW"]);
        let pick = Rules { integer: false, restrictions: &[], editor: Some(&colour), pattern: None };
        assert_eq!(check(&pick, "Sepia").map(|c| c.0), Some("choice"));
    }
}
