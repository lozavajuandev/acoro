-- SPDX-License-Identifier: GPL-3.0-or-later
--
-- Version 1 of the Acoro database. Times are Unix milliseconds (UTC).
-- Tables follow section 8 of docs/plan.md, plus `defer_undo` for undoing a
-- day close.

-- Account, connector, connection state and AI permission.
CREATE TABLE accounts (
    key           INTEGER PRIMARY KEY,
    id            TEXT NOT NULL UNIQUE,
    connector     TEXT NOT NULL,
    source        TEXT NOT NULL,
    name          TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'offline',
    ai_permission TEXT NOT NULL DEFAULT 'no' CHECK (ai_permission IN ('no', 'localOnly', 'any')),
    capabilities  TEXT,
    created_at    INTEGER NOT NULL
) STRICT;

-- A person. Joining two identities into one person is manual.
CREATE TABLE people (
    id           INTEGER PRIMARY KEY,
    display_name TEXT NOT NULL,
    created_at   INTEGER NOT NULL
) STRICT;

-- An address or user at a source.
CREATE TABLE identities (
    id            INTEGER PRIMARY KEY,
    account_key   INTEGER NOT NULL REFERENCES accounts(key) ON DELETE CASCADE,
    remote_id     TEXT NOT NULL,
    display_name  TEXT NOT NULL,
    address       TEXT,
    person_id     INTEGER REFERENCES people(id) ON DELETE SET NULL,
    is_me         INTEGER NOT NULL DEFAULT 0,
    contact       INTEGER NOT NULL DEFAULT 0,
    written_to_at INTEGER,
    first_seen_at INTEGER NOT NULL,
    UNIQUE (account_key, remote_id)
) STRICT;

-- Mail thread, chat, group, channel, channel thread or agent session.
CREATE TABLE conversations (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    account_key    INTEGER NOT NULL REFERENCES accounts(key) ON DELETE CASCADE,
    remote_id      TEXT NOT NULL,
    kind           TEXT NOT NULL,
    title          TEXT NOT NULL,
    folder         TEXT,
    counterpart_id INTEGER REFERENCES identities(id) ON DELETE SET NULL,
    muted          INTEGER NOT NULL DEFAULT 0,
    following      INTEGER NOT NULL DEFAULT 0,
    agent_state    TEXT,
    archived       INTEGER,
    placeholder    INTEGER NOT NULL DEFAULT 0,
    read_up_to     INTEGER,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    UNIQUE (account_key, remote_id)
) STRICT;

-- Open, snoozed until a time, or done. Local to this computer.
CREATE TABLE triage (
    conversation_id INTEGER PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
    state           TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'snoozed', 'done')),
    snoozed_until   INTEGER,
    changed_at      INTEGER NOT NULL,
    -- 1 when the source made the last change, such as a conversation
    -- archived there; 0 when the person did, or the app for them. What the
    -- person closed is listed as done; what the source closed is not.
    by_source       INTEGER NOT NULL DEFAULT 0 CHECK (by_source IN (0, 1))
) STRICT;
CREATE INDEX triage_by_state ON triage (state, snoozed_until);

-- Content, author, time and remote id. A remote message exists once per
-- account (rule 2); messages sent from the app have no remote id until the
-- source accepts them.
CREATE TABLE messages (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    account_key     INTEGER NOT NULL REFERENCES accounts(key) ON DELETE CASCADE,
    conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    remote_id       TEXT,
    client_id       TEXT,
    author_id       INTEGER REFERENCES identities(id) ON DELETE SET NULL,
    author_name     TEXT NOT NULL,
    from_me         INTEGER NOT NULL DEFAULT 0,
    sent_at         INTEGER NOT NULL,
    body_format     TEXT NOT NULL DEFAULT 'plain',
    body            TEXT NOT NULL,
    mentions_me     INTEGER NOT NULL DEFAULT 0,
    to_me           INTEGER NOT NULL DEFAULT 0,
    recipient_count INTEGER,
    bulk            INTEGER NOT NULL DEFAULT 0,
    reply_to        TEXT,
    edited_at       INTEGER,
    deleted         INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX messages_by_remote ON messages (account_key, remote_id) WHERE remote_id IS NOT NULL;
CREATE UNIQUE INDEX messages_by_client ON messages (account_key, client_id) WHERE client_id IS NOT NULL;
CREATE INDEX messages_by_conversation ON messages (conversation_id, sent_at);

-- Full-text index over the messages. `remove_diacritics 2` makes "revision"
-- find "revisión". The prefix indexes of 2 and 3 letters keep searching
-- while typing fast: without them, "co" took up to a second over 500,000
-- messages (docs/fase-0/s5-base-cifrada.md).
CREATE VIRTUAL TABLE messages_fts USING fts5 (
    body,
    author_name,
    content = 'messages',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages WHEN new.deleted = 0 BEGIN
    INSERT INTO messages_fts (rowid, body, author_name) VALUES (new.id, new.body, new.author_name);
END;

CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages WHEN old.deleted = 0 BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, body, author_name)
        VALUES ('delete', old.id, old.body, old.author_name);
END;

CREATE TRIGGER messages_fts_update AFTER UPDATE OF body, author_name, deleted ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, body, author_name)
        SELECT 'delete', old.id, old.body, old.author_name WHERE old.deleted = 0;
    INSERT INTO messages_fts (rowid, body, author_name)
        SELECT new.id, new.body, new.author_name WHERE new.deleted = 0;
END;

-- Metadata of attachments and their encrypted cache, if fetched.
CREATE TABLE attachments (
    id         INTEGER PRIMARY KEY,
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    remote_id  TEXT NOT NULL,
    name       TEXT NOT NULL,
    mime_type  TEXT,
    size       INTEGER,
    cache_path TEXT,
    cached_at  INTEGER,
    UNIQUE (message_id, remote_id)
) STRICT;

-- What an agent asks, whether it expired and what was answered.
CREATE TABLE approvals (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    account_key     INTEGER NOT NULL REFERENCES accounts(key) ON DELETE CASCADE,
    conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    remote_id       TEXT NOT NULL,
    agent           TEXT NOT NULL,
    command         TEXT NOT NULL,
    cwd             TEXT NOT NULL,
    description     TEXT,
    requested_at    INTEGER NOT NULL,
    expires_at      INTEGER,
    status          TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'rejected', 'expired', 'answeredElsewhere')),
    decided_at      INTEGER,
    UNIQUE (account_key, remote_id)
) STRICT;
CREATE INDEX approvals_by_conversation ON approvals (conversation_id, requested_at);

-- Everything that goes out: messages, read marks, archives and answers to
-- approvals. Nothing reaches the network before it is here (rule 3).
CREATE TABLE outbox (
    id              TEXT PRIMARY KEY,
    account_key     INTEGER NOT NULL REFERENCES accounts(key) ON DELETE CASCADE,
    conversation_id INTEGER REFERENCES conversations(id) ON DELETE CASCADE,
    kind            TEXT NOT NULL CHECK (kind IN ('message', 'markRead', 'archive', 'approval')),
    state           TEXT NOT NULL CHECK (state IN ('queued', 'sending', 'sent', 'unconfirmed', 'failed')),
    message_id      INTEGER REFERENCES messages(id) ON DELETE CASCADE,
    approval_id     INTEGER REFERENCES approvals(id) ON DELETE CASCADE,
    payload         TEXT NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
) STRICT;
CREATE INDEX outbox_by_state ON outbox (account_key, state, created_at);
CREATE INDEX outbox_by_message ON outbox (message_id);
CREATE INDEX outbox_by_conversation ON outbox (conversation_id, created_at);

-- How far each source was read. Saved in the same transaction as the events
-- it covers (rule 1).
CREATE TABLE sync_cursors (
    account_key INTEGER PRIMARY KEY REFERENCES accounts(key) ON DELETE CASCADE,
    cursor      TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

-- Corrections of the person, by person, channel or domain.
CREATE TABLE rules (
    id          INTEGER PRIMARY KEY,
    account_key INTEGER REFERENCES accounts(key) ON DELETE CASCADE,
    match_kind  TEXT NOT NULL CHECK (match_kind IN ('person', 'channel', 'domain')),
    match_value TEXT NOT NULL,
    target      TEXT NOT NULL CHECK (target IN ('needsYou', 'agents', 'rest')),
    created_at  INTEGER NOT NULL
) STRICT;

-- Record of sends, approvals and other effects at the sources (rule 8). It
-- keeps no message text, and it outlives the account it mentions.
CREATE TABLE audit_log (
    id              INTEGER PRIMARY KEY,
    at              INTEGER NOT NULL,
    action          TEXT NOT NULL,
    account_id      TEXT,
    conversation_id INTEGER,
    outbox_id       TEXT,
    detail          TEXT
) STRICT;

-- What a day close moved, so it can be undone.
CREATE TABLE defer_undo (
    token              TEXT NOT NULL,
    conversation_id    INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    prev_state         TEXT NOT NULL,
    prev_snoozed_until INTEGER,
    set_until          INTEGER NOT NULL,
    created_at         INTEGER NOT NULL,
    PRIMARY KEY (token, conversation_id)
) STRICT;
