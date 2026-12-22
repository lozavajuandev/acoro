// SPDX-License-Identifier: GPL-3.0-or-later

//! What other people write, made safe to store, search and show.
//!
//! Every connector goes through here, so a new one starts protected. Senders
//! can hide or reorder text with invisible characters, take the place of
//! other rows with a date in the future, and slow the search down with an
//! enormous message.

/// Longest text of a message, in characters. The search highlights matches in
/// a time that grows with the square of their number.
const BODY: usize = 12_000;

/// Longest name of a person or a conversation, in characters.
const NAME: usize = 200;

/// How far ahead the clock of a source may be.
const SKEW_MS: i64 = 2 * 60_000;

/// Control characters and the ones that reorder text, such as U+202E, which
/// shows `gpj.exe` as `exe.jpg`.
fn hidden(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        || (c.is_control() && !matches!(c, '\n' | '\t'))
}

fn cut(mut text: String, limit: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(limit) {
        text.truncate(end);
        text.push('…');
    }
    text
}

/// The text of a message.
pub(crate) fn body(text: &str) -> String {
    cut(
        text.chars()
            .filter(|c| !hidden(*c))
            .take(BODY + 1)
            .collect(),
        BODY,
    )
}

/// A name or a title, on one line.
pub(crate) fn name(text: &str) -> String {
    let visible: String = text
        .chars()
        .filter(|c| !hidden(*c))
        .take(NAME * 4)
        .collect();
    cut(
        visible.split_whitespace().collect::<Vec<_>>().join(" "),
        NAME,
    )
}

/// A time given by a source, never in the future. A message from next year
/// would stay on top and hide that newer ones arrived.
pub(crate) fn time(at: i64, now: i64) -> i64 {
    if at > now.saturating_add(SKEW_MS) {
        now
    } else {
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_go_and_the_rest_stays() {
        assert_eq!(
            body("a\u{202e}gpj\u{0}\r\n\tñ 👩‍👧 עברית"),
            "agpj\n\tñ 👩‍👧 עברית"
        );
        assert_eq!(name("  Eve\n\u{2066}Admin\t "), "Eve Admin");
        assert_eq!(body(&"ñ".repeat(BODY)).chars().count(), BODY);
        assert_eq!(body(&"ñ".repeat(BODY + 9)).chars().count(), BODY + 1);
        assert!(name(&"x ".repeat(9000)).chars().count() <= NAME + 1);
    }

    #[test]
    fn only_times_in_the_future_move() {
        assert_eq!(time(5, 100), 5);
        assert_eq!(time(100 + SKEW_MS, 100), 100 + SKEW_MS);
        assert_eq!(time(i64::MAX, 100), 100);
        assert_eq!(time(i64::MAX, i64::MAX), i64::MAX);
    }
}
