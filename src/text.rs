//! Text written by other people, made safe to print, and checks on our own.

/// Characters that change how text looks without being seen: terminal control
/// codes, direction overrides, blank letters, variation selectors, Unicode tags.
fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0d}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// Invisible as well, but emoji and some scripts cannot do without them.
fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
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
    let mut before = None;
    text.chars().find(|&c| {
        let previous = before.replace(c);
        if is_joiner(c) {
            // One after a sign that uses joiners, or the pair in the middle of an emoji.
            // More of them, or any between ordinary letters, could carry a hidden message.
            return !previous.is_some_and(|p| {
                (p, c) == ('\u{fe0f}', '\u{200d}')
                    || !is_joiner(p) && !p.is_whitespace() && !(p.is_alphabetic() && p < '\u{0530}')
            });
        }
        is_deceptive(c) && !matches!(c, '\n' | '\t')
    })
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
        for text in ["Привет, мир!", "👩‍💻 ok", "❤️‍🔥", "1️⃣", "می‌خواهم", "日本語"]
        {
            assert_eq!(visible(text), text);
            assert_eq!(hidden_character(text), None);
        }
    }

    #[test]
    fn text_cannot_carry_anything_invisible() {
        for text in [
            "ok\u{e0141}",
            "ok\u{fe01}",
            "o\u{200d}k",
            "😀\u{fe0f}\u{fe0f}",
            "\u{200d}ok",
            "ok\u{00ad}",
            "ok \u{3164}",
            "\u{2800}",
            "😀\u{200d}\u{fe0f}",
            "и\u{fe0e}",
        ] {
            assert!(hidden_character(text).is_some(), "{}", text.escape_unicode());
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
