//! A small colorizer for the code an agent shows: Rust, TypeScript and JavaScript, JSON, Bash and
//! Python, by the rules affectUI's code block uses (Rust is this client's own addition). Any other
//! language stays plain. It is a reading aid, not a parser.

use super::wash;
use crate::render::Skin;
use rune::Span;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Comment,
    String,
    Number,
    /// `true`, `null`, `self`.
    Literal,
    Keyword,
    /// A name that is called, a decorator, a shell command.
    Function,
    /// A name in a JSON object.
    Key,
    /// A shell variable.
    Variable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Script,
    Json,
    Bash,
    Python,
}

impl Language {
    /// By a fence's or file's usual short name, any case.
    pub fn parse(name: &str) -> Option<Language> {
        Some(match name.to_ascii_lowercase().as_str() {
            "rust" | "rs" => Language::Rust,
            "ts" | "tsx" | "typescript" | "js" | "jsx" | "javascript" | "mjs" | "cjs" => Language::Script,
            "json" | "jsonc" => Language::Json,
            "bash" | "sh" | "shell" | "zsh" | "console" => Language::Bash,
            "python" | "py" => Language::Python,
            _ => return None,
        })
    }

    fn keywords(self) -> &'static str {
        match self {
            Language::Rust => " as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return static struct super trait type unsafe use where while ",
            Language::Script => " abstract as async await break case catch class const continue debugger declare default delete do else enum export extends finally for from function if implements import in instanceof interface keyof let new of private protected public readonly return satisfies static super switch this throw try type typeof var void while with yield ",
            Language::Json => "",
            Language::Bash => " if then else elif fi for in do done while until case esac function return export local readonly unset exit ",
            Language::Python => " and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield ",
        }
    }

    fn literals(self) -> &'static str {
        match self {
            Language::Rust => " true false self Self None Some Ok Err ",
            Language::Script => " true false null undefined NaN Infinity ",
            Language::Json => " true false null ",
            Language::Bash => "",
            Language::Python => " True False None self cls ",
        }
    }
}

/// Every coloured piece of `text`, in order, none overlapping.
pub fn tokens(lang: Language, text: &str) -> Vec<(Range<usize>, Token)> {
    use Language::*;
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 || (c == b'$' && lang == Script);
    // The end of a run from `i` while `f` holds, never inside a character.
    let run = |mut i: usize, f: &dyn Fn(u8) -> bool| {
        while i < b.len() && f(b[i]) {
            i += 1;
        }
        i
    };
    let after = |i: usize, pat: &str| text[i..].find(pat).map_or(b.len(), |n| i + n + pat.len());
    let mut out = Vec::new();
    let mut i = 0;
    // Whether a shell command may stand here: at the start of a line or after | ; & (.
    let mut command = true;
    while i < b.len() {
        let (c, rest) = (b[i], &text[i..]);
        let at = i;
        let token = match c {
            b'/' if matches!(lang, Rust | Script | Json) && rest.starts_with("//") => {
                i = run(i, &|c| c != b'\n');
                Some(Token::Comment)
            }
            b'/' if matches!(lang, Rust | Script | Json) && rest.starts_with("/*") => {
                i = after(i + 2, "*/");
                Some(Token::Comment)
            }
            b'#' if lang == Python || (lang == Bash && (i == 0 || b" \t\n;|&(".contains(&b[i - 1]))) => {
                i = run(i, &|c| c != b'\n');
                Some(Token::Comment)
            }
            b'"' | b'\'' if lang == Python && (rest.starts_with("\"\"\"") || rest.starts_with("'''")) => {
                i = after(i + 3, &rest[..3]);
                Some(Token::String)
            }
            // A lifetime, not a character.
            b'\'' if lang == Rust && b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) && b.get(i + 2) != Some(&b'\'') => {
                i = run(i + 1, &word);
                Some(Token::Keyword)
            }
            b'"' | b'\'' | b'`' if c == b'"' || (c == b'\'' && lang != Json) || lang == Script => {
                // A plain quote ends with its line, unless the language lets it run on.
                let runs_on = c == b'`' || lang == Bash || (lang == Rust && c == b'"');
                let escapes = !(lang == Bash && c == b'\'');
                i += 1;
                while i < b.len() && b[i] != c && (runs_on || b[i] != b'\n') {
                    i += if escapes && b[i] == b'\\' { 2 } else { 1 };
                }
                i = i.min(b.len());
                if b.get(i) == Some(&c) {
                    i += 1;
                }
                while !text.is_char_boundary(i) {
                    i += 1;
                }
                let key = lang == Json && text[i..].trim_start().starts_with(':');
                Some(if key { Token::Key } else { Token::String })
            }
            b'$' if lang == Bash && i + 1 < b.len() => {
                i = match b[i + 1] {
                    b'{' => run(i, &|c| c != b'}' && c != b'\n').saturating_add(1).min(b.len()),
                    n if n.is_ascii_alphabetic() || n == b'_' => run(i + 1, &word),
                    n if n.is_ascii_digit() || b"@#?*$!-".contains(&n) => i + 2,
                    _ => i + 1,
                };
                (i > at + 1).then_some(Token::Variable)
            }
            b'@' if lang == Python && b.get(i + 1).is_some_and(|&c| word(c)) => {
                i = run(i + 1, &|c| word(c) || c == b'.');
                Some(Token::Function)
            }
            b'0'..=b'9' if lang != Bash => {
                i = run(i, &|c| c.is_ascii_alphanumeric() || c == b'_');
                if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    i = run(i + 1, &|c| c.is_ascii_alphanumeric() || c == b'_');
                }
                Some(Token::Number)
            }
            c if word(c) || (lang == Bash && command && b"./~".contains(&c)) => {
                i = if lang == Bash && command { run(i, &|c| word(c) || b"./~+-".contains(&c)) } else { run(i, &word) };
                let w = &text[at..i];
                let known = |list: &str| w.is_ascii() && list.contains(&format!(" {w} "));
                let called = b.get(i) == Some(&b'!') && lang == Rust && b.get(i + 1) != Some(&b'=');
                if known(lang.literals()) {
                    Some(Token::Literal)
                } else if known(lang.keywords()) {
                    Some(Token::Keyword)
                } else if match lang {
                    Bash => command && b.get(i) != Some(&b'='),
                    Json => false,
                    _ => called || text[i..].trim_start_matches([' ', '\t']).starts_with('('),
                } {
                    i += usize::from(called);
                    Some(Token::Function)
                } else {
                    None
                }
            }
            _ => {
                i += rest.chars().next().map_or(1, char::len_utf8);
                None
            }
        };
        command = match c {
            b'\n' | b'|' | b';' | b'&' | b'(' => true,
            b' ' | b'\t' => command,
            // `then`, `do` and the like are followed by a command.
            _ => token == Some(Token::Keyword) && !matches!(&text[at..i], "for" | "in" | "case" | "export" | "local" | "readonly" | "unset"),
        };
        if let Some(t) = token {
            out.push((at..i, t));
        }
    }
    out
}

/// `text`'s colours in the look's own palette; none for a language it does not know.
pub fn spans(k: &Skin, lang: Option<Language>, text: &str) -> Vec<Span> {
    let Some(lang) = lang else { return Vec::new() };
    let ink = |t: Token| match t {
        Token::Comment => k.c.text_weak,
        Token::String => k.c.success.fg,
        Token::Number | Token::Literal => k.c.warning.fg,
        Token::Keyword | Token::Variable => k.link,
        Token::Function => k.c.info.fg,
        Token::Key => k.c.text_strong,
    };
    tokens(lang, text).into_iter().map(|(r, t)| Span { italic: t == Token::Comment, ..Span::new(r.start, r.end).color(ink(t)) }).collect()
}

/// The faint ground code stands on.
pub fn ground(k: &Skin) -> rune::Color {
    wash(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lang: Language, text: &str) -> Vec<(&str, Token)> {
        tokens(lang, text).into_iter().map(|(r, t)| (&text[r], t)).collect()
    }

    #[test]
    fn json_tells_names_from_values() {
        use Token::*;
        assert_eq!(read(Language::Json, r#"{"a": "b\"c", "n": -1.5e3, "t": null}"#), [("\"a\"", Key), (r#""b\"c""#, String), ("\"n\"", Key), ("1.5e3", Number), ("\"t\"", Key), ("null", Literal)]);
    }

    #[test]
    fn shell_commands_variables_and_comments() {
        use Token::*;
        assert_eq!(
            read(Language::Bash, "# go\nNAME=x\ncargo test | grep \"$A\" $HOME\nif true; then ls; fi"),
            [("# go", Comment), ("cargo", Function), ("grep", Function), ("\"$A\"", String), ("$HOME", Variable), ("if", Keyword), ("true", Function), ("then", Keyword), ("ls", Function), ("fi", Keyword)]
        );
    }

    #[test]
    fn rust_macros_lifetimes_and_characters() {
        use Token::*;
        assert_eq!(read(Language::Rust, "fn f<'a>(x: &'a str) { println!(\"é\", 'c', 1.5); }"), [("fn", Keyword), ("'a", Keyword), ("'a", Keyword), ("println!", Function), ("\"é\"", String), ("'c'", String), ("1.5", Number)]);
    }

    #[test]
    fn unfinished_and_odd_text_never_panics() {
        for lang in [Language::Rust, Language::Script, Language::Json, Language::Bash, Language::Python] {
            for text in ["\"\\é", "'", "`ünï\n", "/*", "\"\"\"x", "$", "${", "@", "0x", "é(", "\\", "#", "日本語 = \"語"] {
                let mut end = 0;
                for (r, _) in tokens(lang, text) {
                    assert!(r.start >= end && text.get(r.clone()).is_some(), "{lang:?} {text}");
                    end = r.end;
                }
            }
        }
    }
}
