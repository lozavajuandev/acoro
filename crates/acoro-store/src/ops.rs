// SPDX-License-Identifier: GPL-3.0-or-later

//! Reads and writes of single rows.

use std::ops::Deref;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::records::*;
use crate::{Result, StoreError};

pub(crate) const ACCOUNT_COLUMNS: &str =
    "key, id, connector, source, name, status, capabilities, created_at";
pub(crate) const IDENTITY_COLUMNS: &str = "id, account_key, remote_id, display_name, address, \
     is_me, contact, written_to_at, first_seen_at";
pub(crate) const CONVERSATION_COLUMNS: &str = "id, account_key, remote_id, kind, title, folder, \
     counterpart_id, muted, following, agent_state, archived, placeholder, read_up_to, created_at, \
     updated_at";
pub(crate) const MESSAGE_COLUMNS: &str = "id, account_key, conversation_id, remote_id, client_id, \
     author_id, author_name, from_me, sent_at, body_format, body, mentions_me, to_me, \
     recipient_count, bulk, reply_to, edited_at, deleted";
pub(crate) const APPROVAL_COLUMNS: &str = "id, account_key, conversation_id, remote_id, agent, \
     command, cwd, description, requested_at, expires_at, status, decided_at";
pub(crate) const OUTBOX_COLUMNS: &str = "id, account_key, conversation_id, kind, state, \
     message_id, approval_id, payload, attempts, last_error, created_at, updated_at";

pub(crate) fn account_row(row: &Row<'_>) -> rusqlite::Result<AccountRecord> {
    Ok(AccountRecord {
        key: row.get(0)?,
        id: row.get(1)?,
        connector: row.get(2)?,
        source: row.get(3)?,
        name: row.get(4)?,
        status: row.get(5)?,
        capabilities: row.get(6)?,
        created_at: row.get(7)?,
    })
}

pub(crate) fn identity_row(row: &Row<'_>) -> rusqlite::Result<IdentityRecord> {
    Ok(IdentityRecord {
        id: row.get(0)?,
        account_key: row.get(1)?,
        remote_id: row.get(2)?,
        display_name: row.get(3)?,
        address: row.get(4)?,
        is_me: row.get(5)?,
        contact: row.get(6)?,
        written_to_at: row.get(7)?,
        first_seen_at: row.get(8)?,
    })
}

pub(crate) fn conversation_row(row: &Row<'_>) -> rusqlite::Result<ConversationRecord> {
    Ok(ConversationRecord {
        id: row.get(0)?,
        account_key: row.get(1)?,
        remote_id: row.get(2)?,
        kind: row.get(3)?,
        title: row.get(4)?,
        folder: row.get(5)?,
        counterpart_id: row.get(6)?,
        muted: row.get(7)?,
        following: row.get(8)?,
        agent_state: row.get(9)?,
        archived: row.get(10)?,
        placeholder: row.get(11)?,
        read_up_to: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub(crate) fn message_row(row: &Row<'_>) -> rusqlite::Result<MessageRecord> {
    Ok(MessageRecord {
        id: row.get(0)?,
        account_key: row.get(1)?,
        conversation_id: row.get(2)?,
        remote_id: row.get(3)?,
        client_id: row.get(4)?,
        author_id: row.get(5)?,
        author_name: row.get(6)?,
        from_me: row.get(7)?,
        sent_at: row.get(8)?,
        body_format: row.get(9)?,
        body: row.get(10)?,
        mentions_me: row.get(11)?,
        to_me: row.get(12)?,
        recipient_count: row.get(13)?,
        bulk: row.get(14)?,
        reply_to: row.get(15)?,
        edited_at: row.get(16)?,
        deleted: row.get(17)?,
    })
}

pub(crate) fn approval_row(row: &Row<'_>) -> rusqlite::Result<ApprovalRecord> {
    Ok(ApprovalRecord {
        id: row.get(0)?,
        account_key: row.get(1)?,
        conversation_id: row.get(2)?,
        remote_id: row.get(3)?,
        agent: row.get(4)?,
        command: row.get(5)?,
        cwd: row.get(6)?,
        description: row.get(7)?,
        requested_at: row.get(8)?,
        expires_at: row.get(9)?,
        status: row.get(10)?,
        decided_at: row.get(11)?,
    })
}

pub(crate) fn outbox_row(row: &Row<'_>) -> rusqlite::Result<OutboxRecord> {
    Ok(OutboxRecord {
        id: row.get(0)?,
        account_key: row.get(1)?,
        conversation_id: row.get(2)?,
        kind: row.get(3)?,
        state: row.get(4)?,
        message_id: row.get(5)?,
        approval_id: row.get(6)?,
        payload: row.get(7)?,
        attempts: row.get(8)?,
        last_error: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

/// Read access to the database.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub(crate) conn: &'a Connection,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(conn: &'a Connection) -> Reader<'a> {
        Reader { conn }
    }

    fn one<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>> {
        Ok(self
            .conn
            .prepare_cached(sql)?
            .query_row(params, map)
            .optional()?)
    }

    fn many<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.conn.prepare_cached(sql)?;
        let rows = statement.query_map(params, map)?;
        Ok(rows.collect::<rusqlite::Result<Vec<T>>>()?)
    }

    /// The account with public id `id`.
    pub fn account(&self, id: &str) -> Result<Option<AccountRecord>> {
        self.one(
            &format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE id = ?1"),
            [id],
            account_row,
        )
    }

    /// The account with internal key `key`.
    pub fn account_by_key(&self, key: i64) -> Result<Option<AccountRecord>> {
        self.one(
            &format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE key = ?1"),
            [key],
            account_row,
        )
    }

    /// Every account, in the order they were added.
    pub fn accounts(&self) -> Result<Vec<AccountRecord>> {
        self.many(
            &format!("SELECT {ACCOUNT_COLUMNS} FROM accounts ORDER BY key"),
            [],
            account_row,
        )
    }

    /// The saved cursor of an account.
    pub fn cursor(&self, account_key: i64) -> Result<Option<String>> {
        self.one(
            "SELECT cursor FROM sync_cursors WHERE account_key = ?1",
            [account_key],
            |row| row.get(0),
        )
    }

    /// An identity by internal id.
    pub fn identity(&self, id: i64) -> Result<Option<IdentityRecord>> {
        self.one(
            &format!("SELECT {IDENTITY_COLUMNS} FROM identities WHERE id = ?1"),
            [id],
            identity_row,
        )
    }

    /// An identity by its id at the source.
    pub fn identity_by_remote(
        &self,
        account_key: i64,
        remote_id: &str,
    ) -> Result<Option<IdentityRecord>> {
        self.one(
            &format!(
                "SELECT {IDENTITY_COLUMNS} FROM identities WHERE account_key = ?1 AND remote_id = ?2"
            ),
            params![account_key, remote_id],
            identity_row,
        )
    }

    /// The identity of the person who owns the account, if the source told.
    pub fn me(&self, account_key: i64) -> Result<Option<IdentityRecord>> {
        self.one(
            &format!(
                "SELECT {IDENTITY_COLUMNS} FROM identities WHERE account_key = ?1 AND is_me = 1 \
                 ORDER BY id LIMIT 1"
            ),
            [account_key],
            identity_row,
        )
    }

    /// A conversation by internal id.
    pub fn conversation(&self, id: i64) -> Result<Option<ConversationRecord>> {
        self.one(
            &format!("SELECT {CONVERSATION_COLUMNS} FROM conversations WHERE id = ?1"),
            [id],
            conversation_row,
        )
    }

    /// A conversation by its id at the source.
    pub fn conversation_by_remote(
        &self,
        account_key: i64,
        remote_id: &str,
    ) -> Result<Option<ConversationRecord>> {
        self.one(
            &format!(
                "SELECT {CONVERSATION_COLUMNS} FROM conversations \
                 WHERE account_key = ?1 AND remote_id = ?2"
            ),
            params![account_key, remote_id],
            conversation_row,
        )
    }

    /// The triage state of a conversation.
    pub fn triage(&self, conversation_id: i64) -> Result<TriageRecord> {
        self.one(
            "SELECT conversation_id, state, snoozed_until, changed_at FROM triage \
             WHERE conversation_id = ?1",
            [conversation_id],
            |row| {
                Ok(TriageRecord {
                    conversation_id: row.get(0)?,
                    state: row.get(1)?,
                    snoozed_until: row.get(2)?,
                    changed_at: row.get(3)?,
                })
            },
        )?
        .ok_or_else(|| StoreError::NotFound(format!("triage of conversation {conversation_id}")))
    }

    /// Conversations in `state`, oldest change first.
    pub fn conversations_in(&self, state: TriageStatus) -> Result<Vec<i64>> {
        self.many(
            "SELECT conversation_id FROM triage WHERE state = ?1 ORDER BY changed_at, conversation_id",
            [state],
            |row| row.get(0),
        )
    }

    /// Conversations marked done at or after `since`, most recent first.
    ///
    /// Only what the person closed, or the app for them: a conversation the
    /// source archived is left out (see [`Writer::set_triage_from_source`]).
    pub fn done_since(&self, since: i64, limit: u32) -> Result<Vec<i64>> {
        self.many(
            "SELECT conversation_id FROM triage \
             WHERE state = 'done' AND changed_at >= ?1 AND by_source = 0 \
             ORDER BY changed_at DESC, conversation_id DESC LIMIT ?2",
            params![since, limit],
            |row| row.get(0),
        )
    }

    /// A message by internal id.
    pub fn message(&self, id: i64) -> Result<Option<MessageRecord>> {
        self.one(
            &format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE id = ?1"),
            [id],
            message_row,
        )
    }

    /// A message by its id at the source.
    pub fn message_by_remote(
        &self,
        account_key: i64,
        remote_id: &str,
    ) -> Result<Option<MessageRecord>> {
        self.one(
            &format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE account_key = ?1 AND remote_id = ?2"
            ),
            params![account_key, remote_id],
            message_row,
        )
    }

    /// A message sent from the app, by the id the app chose.
    pub fn message_by_client(
        &self,
        account_key: i64,
        client_id: &str,
    ) -> Result<Option<MessageRecord>> {
        self.one(
            &format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE account_key = ?1 AND client_id = ?2"
            ),
            params![account_key, client_id],
            message_row,
        )
    }

    /// The newest `limit` messages of a conversation that were not deleted,
    /// oldest first.
    pub fn messages(&self, conversation_id: i64, limit: u32) -> Result<Vec<MessageRecord>> {
        let mut messages = self.many(
            &format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages \
                 WHERE conversation_id = ?1 AND deleted = 0 \
                 ORDER BY sent_at DESC, id DESC LIMIT ?2"
            ),
            params![conversation_id, limit],
            message_row,
        )?;
        messages.reverse();
        Ok(messages)
    }

    /// When the newest message from others in a conversation was sent.
    pub fn newest_incoming_at(&self, conversation_id: i64) -> Result<Option<i64>> {
        Ok(self
            .one(
                "SELECT max(sent_at) FROM messages \
                 WHERE conversation_id = ?1 AND from_me = 0 AND deleted = 0",
                [conversation_id],
                |row| row.get::<_, Option<i64>>(0),
            )?
            .flatten())
    }

    /// Number of messages stored, deleted ones included.
    pub fn message_count(&self) -> Result<u64> {
        let count: i64 = self
            .one("SELECT count(*) FROM messages", [], |row| row.get(0))?
            .unwrap_or(0);
        Ok(u64::try_from(count).unwrap_or(0))
    }

    /// Attachments of a message.
    pub fn attachments(&self, message_id: i64) -> Result<Vec<AttachmentRecord>> {
        self.many(
            "SELECT id, message_id, remote_id, name, mime_type, size FROM attachments \
             WHERE message_id = ?1 ORDER BY id",
            [message_id],
            |row| {
                Ok(AttachmentRecord {
                    id: row.get(0)?,
                    message_id: row.get(1)?,
                    remote_id: row.get(2)?,
                    name: row.get(3)?,
                    mime_type: row.get(4)?,
                    size: row
                        .get::<_, Option<i64>>(5)?
                        .and_then(|size| u64::try_from(size).ok()),
                })
            },
        )
    }

    /// An approval by internal id.
    pub fn approval(&self, id: i64) -> Result<Option<ApprovalRecord>> {
        self.one(
            &format!("SELECT {APPROVAL_COLUMNS} FROM approvals WHERE id = ?1"),
            [id],
            approval_row,
        )
    }

    /// An approval by its id at the source.
    pub fn approval_by_remote(
        &self,
        account_key: i64,
        remote_id: &str,
    ) -> Result<Option<ApprovalRecord>> {
        self.one(
            &format!(
                "SELECT {APPROVAL_COLUMNS} FROM approvals WHERE account_key = ?1 AND remote_id = ?2"
            ),
            params![account_key, remote_id],
            approval_row,
        )
    }

    /// An outbox item.
    pub fn outbox_item(&self, id: &str) -> Result<Option<OutboxRecord>> {
        self.one(
            &format!("SELECT {OUTBOX_COLUMNS} FROM outbox WHERE id = ?1"),
            [id],
            outbox_row,
        )
    }

    /// The newest outbox item that sends message `message_id`.
    pub fn outbox_for_message(&self, message_id: i64) -> Result<Option<OutboxRecord>> {
        self.one(
            &format!(
                "SELECT {OUTBOX_COLUMNS} FROM outbox WHERE message_id = ?1 AND kind = 'message' \
                 ORDER BY created_at DESC, rowid DESC LIMIT 1"
            ),
            [message_id],
            outbox_row,
        )
    }

    /// Items of an account waiting to go out or to be checked, oldest first.
    pub fn outbox_work(&self, account_key: i64) -> Result<Vec<OutboxRecord>> {
        self.many(
            &format!(
                "SELECT {OUTBOX_COLUMNS} FROM outbox \
                 WHERE account_key = ?1 AND state IN ('queued', 'unconfirmed') \
                 ORDER BY created_at, rowid"
            ),
            [account_key],
            outbox_row,
        )
    }

    /// Outbox items about one conversation, oldest first.
    pub fn outbox_for_conversation(&self, conversation_id: i64) -> Result<Vec<OutboxRecord>> {
        self.many(
            &format!(
                "SELECT {OUTBOX_COLUMNS} FROM outbox WHERE conversation_id = ?1 \
                 ORDER BY created_at, rowid"
            ),
            [conversation_id],
            outbox_row,
        )
    }

    /// Every outbox item, oldest first.
    pub fn outbox_all(&self) -> Result<Vec<OutboxRecord>> {
        self.many(
            &format!("SELECT {OUTBOX_COLUMNS} FROM outbox ORDER BY created_at, rowid"),
            [],
            outbox_row,
        )
    }

    /// The whole audit log, oldest first.
    pub fn audit_log(&self) -> Result<Vec<AuditRecord>> {
        self.many(
            "SELECT id, at, action, account_id, conversation_id, outbox_id, detail \
             FROM audit_log ORDER BY id",
            [],
            |row| {
                Ok(AuditRecord {
                    id: row.get(0)?,
                    at: row.get(1)?,
                    action: row.get(2)?,
                    account_id: row.get(3)?,
                    conversation_id: row.get(4)?,
                    outbox_id: row.get(5)?,
                    detail: row.get(6)?,
                })
            },
        )
    }

    /// Every rule, oldest first.
    pub fn rules(&self) -> Result<Vec<RuleRecord>> {
        self.many(
            "SELECT id, account_key, match_kind, match_value, target FROM rules ORDER BY id",
            [],
            |row| {
                Ok(RuleRecord {
                    id: row.get(0)?,
                    account_key: row.get(1)?,
                    match_kind: row.get(2)?,
                    match_value: row.get(3)?,
                    target: row.get(4)?,
                })
            },
        )
    }
}

/// Write access inside a transaction. It also reads, through [`Reader`].
pub struct Writer<'a> {
    reader: Reader<'a>,
}

impl<'a> Deref for Writer<'a> {
    type Target = Reader<'a>;

    fn deref(&self) -> &Reader<'a> {
        &self.reader
    }
}

impl<'a> Writer<'a> {
    pub(crate) fn new(conn: &'a Connection) -> Writer<'a> {
        Writer {
            reader: Reader::new(conn),
        }
    }

    fn run(&self, sql: &str, params: impl rusqlite::Params) -> Result<usize> {
        Ok(self.conn.prepare_cached(sql)?.execute(params)?)
    }

    /// Creates an account, or updates its connector, source and name.
    pub fn upsert_account(&self, account: &NewAccount<'_>) -> Result<AccountRecord> {
        self.run(
            "INSERT INTO accounts (id, connector, source, name, created_at) \
             VALUES (?1, ?2, ?3, ?4, CAST(unixepoch('subsec') * 1000 AS INTEGER)) \
             ON CONFLICT (id) DO UPDATE SET connector = excluded.connector, \
             source = excluded.source, name = excluded.name",
            params![account.id, account.connector, account.source, account.name],
        )?;
        self.account(account.id)?
            .ok_or_else(|| StoreError::NotFound(format!("account {}", account.id)))
    }

    /// Saves the connection state of an account.
    pub fn set_account_status(&self, key: i64, status: &str) -> Result<()> {
        self.run(
            "UPDATE accounts SET status = ?2 WHERE key = ?1",
            params![key, status],
        )?;
        Ok(())
    }

    /// Saves the capabilities the connector declared, as JSON.
    pub fn set_account_capabilities(&self, key: i64, capabilities: &str) -> Result<()> {
        self.run(
            "UPDATE accounts SET capabilities = ?2 WHERE key = ?1",
            params![key, capabilities],
        )?;
        Ok(())
    }

    /// Deletes an account with its conversations, messages, attachments,
    /// approvals, outbox and cursor. The audit log stays.
    pub fn delete_account(&self, key: i64) -> Result<()> {
        self.run("DELETE FROM accounts WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Saves the cursor of an account.
    pub fn set_cursor(&self, account_key: i64, cursor: &str, now: i64) -> Result<()> {
        self.run(
            "INSERT INTO sync_cursors (account_key, cursor, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (account_key) DO UPDATE SET cursor = excluded.cursor, \
             updated_at = excluded.updated_at",
            params![account_key, cursor, now],
        )?;
        Ok(())
    }

    /// Creates an identity or updates what the source says about it.
    pub fn upsert_identity(
        &self,
        account_key: i64,
        update: &IdentityUpdate<'_>,
        now: i64,
    ) -> Result<IdentityRecord> {
        match self.identity_by_remote(account_key, update.remote_id)? {
            Some(existing) => {
                let name = update.display_name.unwrap_or(&existing.display_name);
                let address = update.address.or(existing.address.as_deref());
                let contact = update.contact.unwrap_or(existing.contact);
                let is_me = update.is_me.unwrap_or(existing.is_me);
                self.run(
                    "UPDATE identities SET display_name = ?2, address = ?3, contact = ?4, \
                     is_me = ?5 WHERE id = ?1",
                    params![existing.id, name, address, contact, is_me],
                )?;
            }
            None => {
                self.run(
                    "INSERT INTO identities (account_key, remote_id, display_name, address, \
                     contact, is_me, first_seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        account_key,
                        update.remote_id,
                        update.display_name.unwrap_or(update.remote_id),
                        update.address,
                        update.contact.unwrap_or(false),
                        update.is_me.unwrap_or(false),
                        now
                    ],
                )?;
            }
        }
        self.identity_by_remote(account_key, update.remote_id)?
            .ok_or_else(|| StoreError::NotFound(format!("identity {}", update.remote_id)))
    }

    /// Records that the person wrote to `identity_id` at `at`.
    pub fn mark_written_to(&self, identity_id: i64, at: i64) -> Result<()> {
        self.run(
            "UPDATE identities SET written_to_at = max(coalesce(written_to_at, ?2), ?2) \
             WHERE id = ?1",
            params![identity_id, at],
        )?;
        Ok(())
    }

    /// Creates a conversation and its triage row.
    pub fn insert_conversation(
        &self,
        conversation: &NewConversation<'_>,
        now: i64,
    ) -> Result<ConversationRecord> {
        self.run(
            "INSERT INTO conversations (account_key, remote_id, kind, title, folder, \
             counterpart_id, muted, following, agent_state, archived, placeholder, read_up_to, \
             created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                conversation.account_key,
                conversation.remote_id,
                conversation.kind,
                conversation.title,
                conversation.folder,
                conversation.counterpart_id,
                conversation.muted,
                conversation.following,
                conversation.agent_state,
                conversation.archived,
                conversation.placeholder,
                conversation.read_up_to,
                now
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.run(
            "INSERT INTO triage (conversation_id, state, changed_at, by_source) \
             VALUES (?1, ?2, ?3, 1)",
            params![id, conversation.state, now],
        )?;
        self.conversation(id)?
            .ok_or_else(|| StoreError::NotFound(format!("conversation {id}")))
    }

    /// Saves every changeable field of a conversation.
    pub fn update_conversation(&self, conversation: &ConversationRecord, now: i64) -> Result<()> {
        self.run(
            "UPDATE conversations SET kind = ?2, title = ?3, folder = ?4, counterpart_id = ?5, \
             muted = ?6, following = ?7, agent_state = ?8, archived = ?9, placeholder = ?10, \
             read_up_to = ?11, updated_at = ?12 WHERE id = ?1",
            params![
                conversation.id,
                conversation.kind,
                conversation.title,
                conversation.folder,
                conversation.counterpart_id,
                conversation.muted,
                conversation.following,
                conversation.agent_state,
                conversation.archived,
                conversation.placeholder,
                conversation.read_up_to,
                now
            ],
        )?;
        Ok(())
    }

    /// Moves the read mark of a conversation forward to `up_to`.
    pub fn mark_read_up_to(&self, conversation_id: i64, up_to: i64) -> Result<()> {
        self.run(
            "UPDATE conversations SET read_up_to = max(coalesce(read_up_to, ?2), ?2) \
             WHERE id = ?1",
            params![conversation_id, up_to],
        )?;
        Ok(())
    }

    /// Changes the triage state of a conversation, as the person did or the
    /// app did for them.
    pub fn set_triage(
        &self,
        conversation_id: i64,
        state: TriageStatus,
        snoozed_until: Option<i64>,
        now: i64,
    ) -> Result<()> {
        self.write_triage(conversation_id, state, snoozed_until, now, false)
    }

    /// Changes the triage state of a conversation because of its source: it
    /// was archived or unarchived there, or a new message arrived.
    pub fn set_triage_from_source(
        &self,
        conversation_id: i64,
        state: TriageStatus,
        now: i64,
    ) -> Result<()> {
        self.write_triage(conversation_id, state, None, now, true)
    }

    fn write_triage(
        &self,
        conversation_id: i64,
        state: TriageStatus,
        snoozed_until: Option<i64>,
        now: i64,
        by_source: bool,
    ) -> Result<()> {
        let changed = self.run(
            "UPDATE triage SET state = ?2, snoozed_until = ?3, changed_at = ?4, by_source = ?5 \
             WHERE conversation_id = ?1",
            params![conversation_id, state, snoozed_until, now, by_source],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound(format!(
                "conversation {conversation_id}"
            )));
        }
        Ok(())
    }

    /// Opens every snoozed conversation whose time came. Returns their ids.
    pub fn wake_snoozed(&self, now: i64) -> Result<Vec<i64>> {
        self.many(
            "UPDATE triage SET state = 'open', snoozed_until = NULL, changed_at = ?1 \
             WHERE state = 'snoozed' AND snoozed_until <= ?1 RETURNING conversation_id",
            [now],
            |row| row.get(0),
        )
    }

    /// Stores a message once per account (rule 2).
    ///
    /// A message already stored stays as it is, unless `edited_at` is newer
    /// than the stored edit. A message that echoes one sent from the app,
    /// found by its client id, takes the remote id instead of becoming a
    /// second copy.
    pub fn upsert_message(&self, message: &NewMessage<'_>) -> Result<UpsertOutcome> {
        if let Some(remote_id) = message.remote_id
            && let Some(existing) = self.message_by_remote(message.account_key, remote_id)?
        {
            let newer_edit = match (message.edited_at, existing.edited_at) {
                (Some(new), Some(old)) => new > old,
                (Some(_), None) => true,
                _ => false,
            };
            if newer_edit && !existing.deleted {
                self.run(
                    "UPDATE messages SET body = ?2, body_format = ?3, edited_at = ?4 WHERE id = ?1",
                    params![
                        existing.id,
                        message.body,
                        message.body_format,
                        message.edited_at
                    ],
                )?;
                return Ok(UpsertOutcome::Edited(existing.id));
            }
            return Ok(UpsertOutcome::Unchanged(existing.id));
        }
        if let Some(client_id) = message.client_id
            && let Some(existing) = self.message_by_client(message.account_key, client_id)?
        {
            if existing.remote_id.is_none()
                && let Some(remote_id) = message.remote_id
            {
                self.run(
                    "UPDATE messages SET remote_id = ?2, sent_at = ?3 WHERE id = ?1",
                    params![existing.id, remote_id, message.sent_at],
                )?;
            }
            return Ok(UpsertOutcome::Unchanged(existing.id));
        }
        self.run(
            "INSERT INTO messages (account_key, conversation_id, remote_id, client_id, author_id, \
             author_name, from_me, sent_at, body_format, body, mentions_me, to_me, \
             recipient_count, bulk, reply_to, edited_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                message.account_key,
                message.conversation_id,
                message.remote_id,
                message.client_id,
                message.author_id,
                message.author_name,
                message.from_me,
                message.sent_at,
                message.body_format,
                message.body,
                message.mentions_me,
                message.to_me,
                message.recipient_count,
                message.bulk,
                message.reply_to,
                message.edited_at
            ],
        )?;
        Ok(UpsertOutcome::Inserted(self.conn.last_insert_rowid()))
    }

    /// Records the remote id the source gave to a message sent from the app.
    ///
    /// If the source's echo of the message arrived first without the client
    /// id, it was stored as a second row; that row is removed so the message
    /// exists once.
    pub fn confirm_sent(&self, message_id: i64, remote_id: &str, sent_at: i64) -> Result<()> {
        let message = self
            .message(message_id)?
            .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
        if let Some(echo) = self.message_by_remote(message.account_key, remote_id)?
            && echo.id != message_id
        {
            self.run("DELETE FROM messages WHERE id = ?1", [echo.id])?;
        }
        self.run(
            "UPDATE messages SET remote_id = ?2, sent_at = ?3 WHERE id = ?1",
            params![message_id, remote_id, sent_at],
        )?;
        Ok(())
    }

    /// Marks a message deleted at the source and drops its text.
    ///
    /// When the message is unknown, a tombstone keeps its remote id, so the
    /// message does not appear if its upsert arrives later. Returns whether a
    /// visible message changed.
    pub fn delete_message(
        &self,
        account_key: i64,
        conversation_id: i64,
        remote_id: &str,
    ) -> Result<bool> {
        if let Some(existing) = self.message_by_remote(account_key, remote_id)? {
            if existing.deleted {
                return Ok(false);
            }
            self.run(
                "UPDATE messages SET deleted = 1, body = '' WHERE id = ?1",
                [existing.id],
            )?;
            self.run(
                "DELETE FROM attachments WHERE message_id = ?1",
                [existing.id],
            )?;
            return Ok(true);
        }
        self.run(
            "INSERT INTO messages (account_key, conversation_id, remote_id, author_name, sent_at, \
             body, deleted) VALUES (?1, ?2, ?3, '', 0, '', 1)",
            params![account_key, conversation_id, remote_id],
        )?;
        Ok(false)
    }

    /// Stores the description of an attachment, once.
    pub fn add_attachment(
        &self,
        message_id: i64,
        remote_id: &str,
        name: &str,
        mime_type: Option<&str>,
        size: Option<u64>,
    ) -> Result<()> {
        self.run(
            "INSERT INTO attachments (message_id, remote_id, name, mime_type, size) \
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (message_id, remote_id) DO NOTHING",
            params![
                message_id,
                remote_id,
                name,
                mime_type,
                size.and_then(|size| i64::try_from(size).ok())
            ],
        )?;
        Ok(())
    }

    /// Stores an approval once. Returns it and whether it was new.
    pub fn insert_approval(&self, approval: &NewApproval<'_>) -> Result<(ApprovalRecord, bool)> {
        let inserted = self.run(
            "INSERT INTO approvals (account_key, conversation_id, remote_id, agent, command, cwd, \
             description, requested_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
             ON CONFLICT (account_key, remote_id) DO NOTHING",
            params![
                approval.account_key,
                approval.conversation_id,
                approval.remote_id,
                approval.agent,
                approval.command,
                approval.cwd,
                approval.description,
                approval.requested_at,
                approval.expires_at
            ],
        )? > 0;
        let record = self
            .approval_by_remote(approval.account_key, approval.remote_id)?
            .ok_or_else(|| StoreError::NotFound(format!("approval {}", approval.remote_id)))?;
        Ok((record, inserted))
    }

    /// Sets the state of an approval.
    pub fn set_approval_status(&self, id: i64, status: ApprovalStatus, at: i64) -> Result<()> {
        self.run(
            "UPDATE approvals SET status = ?2, decided_at = ?3 WHERE id = ?1",
            params![id, status, at],
        )?;
        Ok(())
    }

    /// Marks expired every pending approval whose time passed. Returns the
    /// conversations they belong to.
    pub fn expire_approvals(&self, now: i64) -> Result<Vec<i64>> {
        self.many(
            "UPDATE approvals SET status = 'expired', decided_at = ?1 \
             WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at <= ?1 \
             RETURNING conversation_id",
            [now],
            |row| row.get(0),
        )
    }

    /// Puts an item in the outbox, queued.
    pub fn enqueue(&self, item: &NewOutboxItem<'_>, now: i64) -> Result<OutboxRecord> {
        self.run(
            "INSERT INTO outbox (id, account_key, conversation_id, kind, state, message_id, \
             approval_id, payload, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?6, ?7, ?8, ?8)",
            params![
                item.id,
                item.account_key,
                item.conversation_id,
                item.kind,
                item.message_id,
                item.approval_id,
                item.payload,
                now
            ],
        )?;
        self.outbox_item(item.id)?
            .ok_or_else(|| StoreError::NotFound(format!("outbox item {}", item.id)))
    }

    /// Moves an outbox item to `state`. Moving to `sending` counts an attempt.
    pub fn set_outbox_state(
        &self,
        id: &str,
        state: OutboxStatus,
        error: Option<&str>,
        now: i64,
    ) -> Result<()> {
        let changed = self.run(
            "UPDATE outbox SET state = ?2, last_error = ?3, updated_at = ?4, \
             attempts = attempts + (CASE WHEN ?2 = 'sending' THEN 1 ELSE 0 END) WHERE id = ?1",
            params![id, state, error, now],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound(format!("outbox item {id}")));
        }
        Ok(())
    }

    /// Removes an item that was never handed to the connector. Returns whether
    /// it did; an item already sent, or on its way, stays.
    pub fn cancel_queued(&self, id: &str) -> Result<bool> {
        Ok(self.run(
            "DELETE FROM outbox WHERE id = ?1 AND state = 'queued'",
            [id],
        )? > 0)
    }

    /// After a restart, items left in `sending` may or may not have arrived:
    /// they become `unconfirmed`. Returns how many.
    pub fn sending_to_unconfirmed(&self, account_key: i64, now: i64) -> Result<usize> {
        self.run(
            "UPDATE outbox SET state = 'unconfirmed', updated_at = ?2 \
             WHERE account_key = ?1 AND state = 'sending'",
            params![account_key, now],
        )
    }

    /// Adds an entry to the audit log.
    pub fn audit(&self, entry: &NewAuditEntry<'_>, now: i64) -> Result<i64> {
        self.run(
            "INSERT INTO audit_log (at, action, account_id, conversation_id, outbox_id, detail) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                now,
                entry.action,
                entry.account_id,
                entry.conversation_id,
                entry.outbox_id,
                entry.detail
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Saves a rule.
    pub fn add_rule(
        &self,
        account_key: Option<i64>,
        match_kind: RuleMatch,
        match_value: &str,
        target: RuleTarget,
        now: i64,
    ) -> Result<RuleRecord> {
        self.run(
            "INSERT INTO rules (account_key, match_kind, match_value, target, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![account_key, match_kind, match_value, target, now],
        )?;
        Ok(RuleRecord {
            id: self.conn.last_insert_rowid(),
            account_key,
            match_kind,
            match_value: match_value.to_owned(),
            target,
        })
    }

    /// Remembers what a day close moved, under `token`.
    pub fn save_deferred(&self, token: &str, items: &[DeferredRecord], now: i64) -> Result<()> {
        for item in items {
            self.run(
                "INSERT INTO defer_undo (token, conversation_id, prev_state, prev_snoozed_until, \
                 set_until, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    token,
                    item.conversation_id,
                    item.prev_state,
                    item.prev_snoozed_until,
                    item.set_until,
                    now
                ],
            )?;
        }
        Ok(())
    }

    /// Takes what a day close moved and forgets the token.
    pub fn take_deferred(&self, token: &str) -> Result<Vec<DeferredRecord>> {
        let items = self.many(
            "SELECT conversation_id, prev_state, prev_snoozed_until, set_until FROM defer_undo \
             WHERE token = ?1 ORDER BY conversation_id",
            [token],
            |row| {
                Ok(DeferredRecord {
                    conversation_id: row.get(0)?,
                    prev_state: row.get(1)?,
                    prev_snoozed_until: row.get(2)?,
                    set_until: row.get(3)?,
                })
            },
        )?;
        self.run("DELETE FROM defer_undo WHERE token = ?1", [token])?;
        Ok(items)
    }
}
