//! Operations on the selected text.

use url::Url;

const SEARCH_LIMIT: usize = 2000;

pub fn upper(s: &str) -> String {
    s.to_uppercase()
}

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Capitalises the letter that starts the text or follows a space or an opening mark.
pub fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.to_lowercase().chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = c.is_whitespace() || matches!(c, '-' | '(' | '[' | '{' | '"' | '/');
    }
    out
}

pub fn kebab(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn count(s: &str) -> String {
    let words = s.split_whitespace().count();
    let characters = s.chars().count();
    let plural = |n| if n == 1 { "" } else { "s" };
    format!(
        "{words} word{}, {characters} character{}",
        plural(words),
        plural(characters)
    )
}

/// A web search for the first 2000 characters.
pub fn search_url(s: &str) -> String {
    let query: String = s.chars().take(SEARCH_LIMIT).collect();
    Url::parse_with_params("https://www.google.com/search", [("q", query)])
        .expect("the base URL is valid")
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_changes() {
        assert_eq!(upper("straße é"), "STRASSE É");
        assert_eq!(lower("ÀB c"), "àb c");
        assert_eq!(upper(""), "");
        assert_eq!(lower(""), "");
    }

    #[test]
    fn titles() {
        assert_eq!(title("don't STOP"), "Don't Stop");
        assert_eq!(
            title("a-b (c) [d] {e} \"f\" g/h\ni"),
            "A-B (C) [D] {E} \"F\" G/H\nI"
        );
        assert_eq!(title("éCOLE ñu"), "École Ñu");
        assert_eq!(title(""), "");
    }

    #[test]
    fn kebabs() {
        assert_eq!(kebab("  Hello,  World! 2 "), "hello-world-2");
        assert_eq!(kebab("Été Ñandú"), "été-ñandú");
        assert_eq!(kebab("--"), "");
        assert_eq!(kebab(""), "");
    }

    #[test]
    fn counts() {
        assert_eq!(count("two words"), "2 words, 9 characters");
        assert_eq!(count("é"), "1 word, 1 character");
        assert_eq!(count(""), "0 words, 0 characters");
    }

    #[test]
    fn search_is_encoded() {
        assert_eq!(
            search_url("a b&q=c#d%é"),
            "https://www.google.com/search?q=a+b%26q%3Dc%23d%25%C3%A9"
        );
        assert_eq!(search_url(""), "https://www.google.com/search?q=");
    }

    #[test]
    fn search_is_cut_at_2000_characters() {
        let url = search_url(&"é".repeat(2001));
        assert_eq!(url.matches("%C3%A9").count(), 2000);
    }
}
