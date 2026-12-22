// SPDX-License-Identifier: GPL-3.0-or-later

//! What the inbox needs to know about each conversation to place it.

use rusqlite::params;

use crate::ops::{APPROVAL_COLUMNS, MESSAGE_COLUMNS, Reader, approval_row, message_row};
use crate::records::{ConversationFacts, OutboxStatus};
use crate::{Result, StoreError};

impl Reader<'_> {
    /// Facts of every open or snoozed conversation.
    pub fn inbox_facts(&self) -> Result<Vec<ConversationFacts>> {
        let ids: Vec<i64> = {
            let mut statement = self.conn.prepare_cached(
                "SELECT conversation_id FROM triage WHERE state IN ('open', 'snoozed') \
                 ORDER BY conversation_id",
            )?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut facts = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(found) = self.conversation_facts(id)? {
                facts.push(found);
            }
        }
        Ok(facts)
    }

    /// Facts of one conversation, whatever its state.
    pub fn conversation_facts(&self, id: i64) -> Result<Option<ConversationFacts>> {
        let Some(conversation) = self.conversation(id)? else {
            return Ok(None);
        };
        let account = self
            .account_by_key(conversation.account_key)?
            .ok_or_else(|| StoreError::Corrupt(format!("conversation {id} has no account")))?;
        let triage = self.triage(id)?;

        let newest = |only_incoming: bool| -> Result<_> {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE conversation_id = ?1 AND deleted = 0 \
                 {} ORDER BY sent_at DESC, id DESC LIMIT 1",
                if only_incoming { "AND from_me = 0" } else { "" }
            );
            let mut statement = self.conn.prepare_cached(&sql)?;
            let mut rows = statement.query_map([id], message_row)?;
            Ok(rows.next().transpose()?)
        };
        let last = newest(false)?;
        let last_incoming = newest(true)?;
        let last_incoming_author = match last_incoming.as_ref().and_then(|m| m.author_id) {
            Some(author) => self.identity(author)?,
            None => None,
        };
        let counterpart = match conversation.counterpart_id {
            Some(counterpart) => self.identity(counterpart)?,
            None => None,
        };

        // An answer that did not leave answered nobody.
        let my_last_at: Option<i64> = self
            .conn
            .prepare_cached(
                "SELECT max(sent_at) FROM messages WHERE conversation_id = ?1 AND from_me = 1 \
                 AND deleted = 0 AND NOT (remote_id IS NULL AND EXISTS (SELECT 1 FROM outbox \
                 WHERE outbox.message_id = messages.id AND outbox.state = 'failed'))",
            )?
            .query_row([id], |row| row.get(0))?;
        let unread: u32 = self
            .conn
            .prepare_cached(
                "SELECT count(*) FROM messages WHERE conversation_id = ?1 AND from_me = 0 \
                 AND deleted = 0 AND sent_at > ?2",
            )?
            .query_row(
                params![id, conversation.read_up_to.unwrap_or(i64::MIN)],
                |row| row.get(0),
            )?;
        let mention_pending: bool = self
            .conn
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE conversation_id = ?1 AND from_me = 0 \
                 AND deleted = 0 AND mentions_me = 1 AND sent_at > ?2)",
            )?
            .query_row(params![id, my_last_at.unwrap_or(i64::MIN)], |row| {
                row.get(0)
            })?;

        let approval = |sql: &str| -> Result<_> {
            let mut statement = self.conn.prepare_cached(sql)?;
            let mut rows = statement.query_map([id], approval_row)?;
            Ok(rows.next().transpose()?)
        };
        let pending_approval = approval(&format!(
            "SELECT {APPROVAL_COLUMNS} FROM approvals WHERE conversation_id = ?1 \
             AND status = 'pending' ORDER BY requested_at, id LIMIT 1"
        ))?;
        let latest_approval = approval(&format!(
            "SELECT {APPROVAL_COLUMNS} FROM approvals WHERE conversation_id = ?1 \
             ORDER BY requested_at DESC, id DESC LIMIT 1"
        ))?;

        let outbox: Option<OutboxStatus> = {
            let mut statement = self.conn.prepare_cached(
                "SELECT state FROM outbox WHERE conversation_id = ?1 AND kind = 'message' \
                 AND state != 'sent' ORDER BY created_at DESC, rowid DESC LIMIT 1",
            )?;
            let mut rows = statement.query_map([id], |row| row.get(0))?;
            rows.next().transpose()?
        };

        Ok(Some(ConversationFacts {
            conversation,
            account_id: account.id,
            source: account.source,
            triage,
            last,
            last_incoming,
            last_incoming_author,
            counterpart,
            my_last_at,
            unread,
            mention_pending,
            pending_approval,
            latest_approval,
            outbox,
        }))
    }
}
