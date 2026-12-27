//! Text written by other people, made safe to print, and checks on our own.

/// Characters that change how text looks without being seen: terminal control
/// codes, direction overrides, zero-width spaces, Unicode tags. The zero-width
/// joiners stay, because emoji and some scripts need them.
fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// Keeps line breaks and tabs, spells out every other deceptive character.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_deceptive(c) && !matches!(c, '\n' | '\t') {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// One line, for titles and names.
pub fn line(text: &str) -> String {
    visible(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The first characters of a text, on one line.
pub fn snippet(text: &str, limit: usize) -> String {
    let text = line(text);
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// The first character that the person could not see when approving `text`.
pub fn hidden_character(text: &str) -> Option<char> {
    text.chars().find(|&c| is_deceptive(c) && !matches!(c, '\n' | '\t'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_codes_and_direction_tricks_become_visible() {
        assert_eq!(visible("a\u{1b}[2Jb"), "a\\u{1b}[2Jb");
        assert_eq!(visible("\u{202e}abc"), "\\u{202e}abc");
        assert_eq!(visible("one\ntwo\tthree"), "one\ntwo\tthree");
    }

    #[test]
    fn ordinary_text_in_any_script_is_left_alone() {
        for text in ["Привет, мир!", "👩‍💻 ok", "می‌خواهم", "日本語"] {
            assert_eq!(visible(text), text);
            assert_eq!(hidden_character(text), None);
        }
    }

    #[test]
    fn titles_cannot_break_out_of_their_line() {
        assert_eq!(line("Мама\n[12:00] Boss"), "Мама [12:00] Boss");
    }

    #[test]
    fn snippets_cut_on_character_boundaries() {
        assert_eq!(snippet("привет", 3), "при…");
        assert_eq!(snippet("привет", 6), "привет");
    }
}
