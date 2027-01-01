//! Operations on the selected text.

use std::fmt::Write;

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
    let mut url = "https://www.google.com/search?q=".to_owned();
    // Form encoding: only these bytes pass as they are, so the text cannot add to the URL.
    for byte in query.bytes() {
        match byte {
            b'*' | b'-' | b'.' | b'_' => url.push(byte.into()),
            b' ' => url.push('+'),
            b if b.is_ascii_alphanumeric() => url.push(b.into()),
            b => {
                let _ = write!(url, "%{b:02X}");
            }
        }
    }
    url
}

/// The one check every website address goes through, wherever it comes from: http or https with
/// a host, without control characters, spaces or a name and password. Trimmed, or nothing.
pub fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > 2048 || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let (scheme, rest) = text.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    // A browser reads a backslash as a slash, so it ends the host too.
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let host = match authority.strip_prefix('[') {
        Some(six) => six.split_once(']')?.0,
        None => authority.split(':').next()?,
    };
    (!authority.contains('@') && !host.is_empty()).then(|| text.to_owned())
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
    fn search_encodes_every_other_byte() {
        assert_eq!(
            search_url("*-._~!\r\n\0'\"<>/?:@"),
            "https://www.google.com/search?q=*-._%7E%21%0D%0A%00%27%22%3C%3E%2F%3F%3A%40"
        );
    }

    #[test]
    fn search_is_cut_at_2000_characters() {
        let url = search_url(&"é".repeat(2001));
        assert_eq!(url.matches("%C3%A9").count(), 2000);
    }

    #[test]
    fn only_a_plain_web_address_is_one() {
        for good in [
            "http://example.com",
            " https://example.com/a?b=c@d#e ",
            "HTTPS://Example.com:8080/x",
            "http://[::1]:80/",
        ] {
            assert_eq!(web_address(good).as_deref(), Some(good.trim()), "{good}");
        }
        for bad in [
            "file:///C:/x.exe",
            r"\\server\share",
            r"C:\x.exe",
            "calc.exe",
            "javascript:alert(1)",
            "ms-settings:display",
            "ftp://example.com",
            "https://",
            "https:///path",
            "https://:80/",
            "https://user:password@example.com/",
            "https://user@example.com",
            "https://exa mple.com",
            "https://example.com/\r\nx",
            "",
        ] {
            assert_eq!(web_address(bad), None, "{bad:?}");
        }
    }
}
