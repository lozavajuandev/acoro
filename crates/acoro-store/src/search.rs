// SPDX-License-Identifier: GPL-3.0-or-later

//! Full-text search over the messages, with or without accents.

use rusqlite::params;

use crate::Result;
use crate::ops::Reader;
use crate::records::SearchRow;

/// Most results one search returns.
pub const MAX_RESULTS: u32 = 200;

/// Matches ranked by relevance, newest first. A query that matches more,
/// such as a very common word or a short prefix while the person types, is
/// ranked among its newest matches only, so its cost stays bounded.
pub const CANDIDATES: u32 = 2_000;

/// Turns what the person typed into an FTS5 query.
///
/// Words are split the way the index splits them, quoted so no character
/// acts as an operator, and all of them must match. The last word matches as
/// a prefix while the person is still typing it, that is, when the text does
/// not end in a space and the word has two letters or more. Accents do not
/// matter: the index and the query drop them. Returns none when there is no
/// word to look for.
pub fn fts_query(input: &str) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for character in input.chars() {
        // Combining accents (U+0300 to U+036F) stay with their letter, as in
        // text typed in decomposed form.
        if character.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&character) {
            current.push(character);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    let still_typing = !current.is_empty();
    if still_typing {
        words.push(current);
    }
    let last = words.len().checked_sub(1)?;
    let terms: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let prefix = index == last && still_typing && word.chars().count() >= 2;
            format!("\"{word}\"{}", if prefix { "*" } else { "" })
        })
        .collect();
    Some(terms.join(" "))
}

impl Reader<'_> {
    /// Messages matching `input`, best match first among the newest
    /// [`CANDIDATES`] matches, with a snippet where each match is wrapped in
    /// U+0002 and U+0003.
    pub fn search(&self, input: &str, limit: u32) -> Result<Vec<SearchRow>> {
        let Some(query) = fts_query(input) else {
            return Ok(Vec::new());
        };
        let limit = limit.clamp(1, MAX_RESULTS);

        // Rank first and build snippets only for the rows that are shown.
        let ids: Vec<i64> = {
            let mut statement = self.conn.prepare_cached(
                "SELECT rowid FROM (SELECT rowid, rank FROM messages_fts \
                 WHERE messages_fts MATCH ?1 ORDER BY rowid DESC LIMIT ?3) \
                 ORDER BY rank LIMIT ?2",
            )?;
            let rows = statement.query_map(params![query, limit, CANDIDATES], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut statement = self.conn.prepare_cached(
            "SELECT snippet(messages_fts, -1, char(2), char(3), '…', 12), m.id, \
             m.conversation_id, c.title, a.source, a.id, m.sent_at \
             FROM messages_fts \
             JOIN messages m ON m.id = messages_fts.rowid \
             JOIN conversations c ON c.id = m.conversation_id \
             JOIN accounts a ON a.key = m.account_key \
             WHERE messages_fts MATCH ?1 AND messages_fts.rowid = ?2",
        )?;
        let mut results = Vec::with_capacity(ids.len());
        for id in ids {
            let mut rows = statement.query_map(params![query, id], |row| {
                Ok(SearchRow {
                    snippet: row.get(0)?,
                    message_id: row.get(1)?,
                    conversation_id: row.get(2)?,
                    title: row.get(3)?,
                    source: row.get(4)?,
                    account_id: row.get(5)?,
                    sent_at: row.get(6)?,
                })
            })?;
            if let Some(row) = rows.next() {
                results.push(row?);
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn words_are_quoted_and_the_last_one_is_a_prefix() {
        assert_eq!(fts_query("revision").as_deref(), Some("\"revision\"*"));
        assert_eq!(
            fts_query("propuesta cli").as_deref(),
            Some("\"propuesta\" \"cli\"*")
        );
        assert_eq!(fts_query("contrato ").as_deref(), Some("\"contrato\""));
        assert_eq!(fts_query("a").as_deref(), Some("\"a\""));
    }

    #[test]
    fn operators_and_punctuation_are_not_syntax() {
        assert_eq!(
            fts_query("\"NEAR(a b)\" OR -x*").as_deref(),
            Some("\"NEAR\" \"a\" \"b\" \"OR\" \"x\"")
        );
        assert_eq!(fts_query("¿?¡! ...").as_deref(), None);
        assert_eq!(fts_query("").as_deref(), None);
    }

    #[test]
    fn accents_stay_inside_words() {
        assert_eq!(fts_query("revisión").as_deref(), Some("\"revisión\"*"));
        assert_eq!(
            fts_query("revisio\u{301}n").as_deref(),
            Some("\"revisio\u{301}n\"*")
        );
    }
}
