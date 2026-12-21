// SPDX-License-Identifier: GPL-3.0-or-later

//! Rows of the database as Rust values. Times are Unix milliseconds (UTC).

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};

macro_rules! text_enum {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $variant:ident = $text:literal,)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vdoc])* $variant,)*
        }

        impl $name {
            /// The text stored in the database.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }

            /// Reads the text stored in the database.
            pub fn parse(text: &str) -> Option<$name> {
                match text {
                    $($text => Some($name::$variant),)*
                    _ => None,
                }
            }
        }

        impl ToSql for $name {
            fn to_sql(&self, assign: Assign) -> rusqlite::Result<()> {
                assign.assign_transient_text(self.as_str())
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                let text = value.as_str()?;
                $name::parse(text).ok_or_else(|| {
                    FromSqlError::Other(format!("unknown {} {text:?}", stringify!($name)).into())
                })
            }
        }
    };
}

text_enum! {
    /// Where a conversation is in the inbox.
    TriageStatus {
        /// In the inbox.
        Open = "open",
        /// Out of the inbox until a time.
        Snoozed = "snoozed",
        /// Out of the inbox until something new arrives.
        Done = "done",
    }
}

text_enum! {
    /// State of an outbox item.
    OutboxStatus {
        /// Waiting for its turn.
        Queued = "queued",
        /// Handed to the connector.
        Sending = "sending",
        /// The source accepted it.
        Sent = "sent",
        /// It may or may not have arrived.
        Unconfirmed = "unconfirmed",
        /// It did not arrive.
        Failed = "failed",
    }
}

text_enum! {
    /// What an outbox item does at the source.
    OutboxKind {
        /// Send a message.
        Message = "message",
        /// Mark a conversation read.
        MarkRead = "markRead",
        /// Archive or unarchive a conversation.
        Archive = "archive",
        /// Answer an approval.
        Approval = "approval",
    }
}

text_enum! {
    /// State of an approval.
    ApprovalStatus {
        /// Waiting for an answer.
        Pending = "pending",
        /// Allowed once from the app.
        Approved = "approved",
        /// Rejected from the app.
        Rejected = "rejected",
        /// Nobody answered in time.
        Expired = "expired",
        /// Answered somewhere else, such as the terminal.
        AnsweredElsewhere = "answeredElsewhere",
    }
}

text_enum! {
    /// What a rule matches.
    RuleMatch {
        /// An identity, by its remote id.
        Person = "person",
        /// A conversation, by its remote id.
        Channel = "channel",
        /// A mail domain, such as `ejemplo.example`.
        Domain = "domain",
    }
}

text_enum! {
    /// Where a rule sends what it matches.
    RuleTarget {
        /// *Te necesitan*.
        NeedsYou = "needsYou",
        /// *Agentes*.
        Agents = "agents",
        /// *Lo demás*.
        Rest = "rest",
    }
}

/// A row of `accounts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    /// Internal key, used by the other tables.
    pub key: i64,
    /// Public id of the account.
    pub id: String,
    /// Id of the connector that serves it.
    pub connector: String,
    /// Kind of source, such as `mattermost` or `mail`.
    pub source: String,
    /// Name shown to the person.
    pub name: String,
    /// Last known connection state.
    pub status: String,
    /// Capabilities declared by the connector, as JSON.
    pub capabilities: Option<String>,
    /// When it was added.
    pub created_at: i64,
}

/// Values to create or update an account.
#[derive(Debug, Clone, Copy)]
pub struct NewAccount<'a> {
    /// Public id.
    pub id: &'a str,
    /// Connector id.
    pub connector: &'a str,
    /// Kind of source.
    pub source: &'a str,
    /// Name shown to the person.
    pub name: &'a str,
}

/// A row of `identities`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityRecord {
    /// Internal id.
    pub id: i64,
    /// Account it belongs to.
    pub account_key: i64,
    /// Id at the source.
    pub remote_id: String,
    /// Name to show.
    pub display_name: String,
    /// Address, phone or handle.
    pub address: Option<String>,
    /// The person who owns the account.
    pub is_me: bool,
    /// A contact of the person at the source.
    pub contact: bool,
    /// Last time the person wrote to them, if ever.
    pub written_to_at: Option<i64>,
    /// When the app first saw them.
    pub first_seen_at: i64,
}

/// What the source says about an identity. `None` keeps the stored value.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityUpdate<'a> {
    /// Id at the source.
    pub remote_id: &'a str,
    /// Name to show.
    pub display_name: Option<&'a str>,
    /// Address, phone or handle.
    pub address: Option<&'a str>,
    /// A contact of the person.
    pub contact: Option<bool>,
    /// The person who owns the account.
    pub is_me: Option<bool>,
}

/// A row of `conversations`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRecord {
    /// Internal id, also the public id as a string.
    pub id: i64,
    /// Account it belongs to.
    pub account_key: i64,
    /// Id at the source.
    pub remote_id: String,
    /// Kind, as the protocol names it (`direct`, `mail`, `agentSession`...).
    pub kind: String,
    /// Name at the source.
    pub title: String,
    /// Folder of an agent session.
    pub folder: Option<String>,
    /// The other side of a direct chat or agent session.
    pub counterpart_id: Option<i64>,
    /// Muted: new messages do not reopen it.
    pub muted: bool,
    /// The person follows this thread.
    pub following: bool,
    /// State of an agent session (`working`, `waiting`, `ended`).
    pub agent_state: Option<String>,
    /// Last archive state the source reported, if any.
    pub archived: Option<bool>,
    /// Created from a message before the source described the conversation.
    pub placeholder: bool,
    /// Everything sent up to this time is read.
    pub read_up_to: Option<i64>,
    /// When it was created.
    pub created_at: i64,
    /// When it last changed.
    pub updated_at: i64,
}

/// Values to create a conversation.
#[derive(Debug, Clone)]
pub struct NewConversation<'a> {
    /// Account it belongs to.
    pub account_key: i64,
    /// Id at the source.
    pub remote_id: &'a str,
    /// Kind, as the protocol names it.
    pub kind: &'a str,
    /// Name at the source.
    pub title: &'a str,
    /// Folder of an agent session.
    pub folder: Option<&'a str>,
    /// Other side of a direct chat or agent session.
    pub counterpart_id: Option<i64>,
    /// Muted at the source.
    pub muted: bool,
    /// Followed thread.
    pub following: bool,
    /// State of an agent session.
    pub agent_state: Option<&'a str>,
    /// Archive state reported by the source.
    pub archived: Option<bool>,
    /// Created from a message before its description.
    pub placeholder: bool,
    /// Everything up to this time is read.
    pub read_up_to: Option<i64>,
    /// State it starts in, `done` when it is archived at the source.
    pub state: TriageStatus,
}

/// A row of `triage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriageRecord {
    /// The conversation.
    pub conversation_id: i64,
    /// Open, snoozed or done.
    pub state: TriageStatus,
    /// End of the snooze.
    pub snoozed_until: Option<i64>,
    /// When the state last changed.
    pub changed_at: i64,
}

/// A row of `messages`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRecord {
    /// Internal id, also the public id as a string.
    pub id: i64,
    /// Account it belongs to.
    pub account_key: i64,
    /// Conversation it belongs to.
    pub conversation_id: i64,
    /// Id at the source; none until the source accepts a message sent from here.
    pub remote_id: Option<String>,
    /// Id chosen by the app for a message sent from here.
    pub client_id: Option<String>,
    /// Author.
    pub author_id: Option<i64>,
    /// Name of the author when it was received.
    pub author_name: String,
    /// Written by the person who owns the account.
    pub from_me: bool,
    /// When it was sent.
    pub sent_at: i64,
    /// Format of `body` (`plain`, `markdown`, `html`).
    pub body_format: String,
    /// Text.
    pub body: String,
    /// It mentions the person.
    pub mentions_me: bool,
    /// Mail: the person is in `To`.
    pub to_me: bool,
    /// Mail: number of recipients.
    pub recipient_count: Option<u32>,
    /// Mail: newsletter or mailing list.
    pub bulk: bool,
    /// Message it answers.
    pub reply_to: Option<String>,
    /// Last edit at the source.
    pub edited_at: Option<i64>,
    /// Deleted at the source.
    pub deleted: bool,
}

/// Values of a message to store.
#[derive(Debug, Clone)]
pub struct NewMessage<'a> {
    /// Account it belongs to.
    pub account_key: i64,
    /// Conversation it belongs to.
    pub conversation_id: i64,
    /// Id at the source.
    pub remote_id: Option<&'a str>,
    /// Id chosen by the app.
    pub client_id: Option<&'a str>,
    /// Author.
    pub author_id: Option<i64>,
    /// Name of the author.
    pub author_name: &'a str,
    /// Written by the person.
    pub from_me: bool,
    /// When it was sent.
    pub sent_at: i64,
    /// Format of `body`.
    pub body_format: &'a str,
    /// Text.
    pub body: &'a str,
    /// It mentions the person.
    pub mentions_me: bool,
    /// Mail: the person is in `To`.
    pub to_me: bool,
    /// Mail: number of recipients.
    pub recipient_count: Option<u32>,
    /// Mail: newsletter or list.
    pub bulk: bool,
    /// Message it answers.
    pub reply_to: Option<&'a str>,
    /// Last edit at the source.
    pub edited_at: Option<i64>,
}

/// What [`crate::Writer::upsert_message`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpsertOutcome {
    /// It was new.
    Inserted(i64),
    /// It existed and the source edited it since.
    Edited(i64),
    /// It existed; nothing changed.
    Unchanged(i64),
}

impl UpsertOutcome {
    /// Id of the message.
    pub fn id(self) -> i64 {
        match self {
            UpsertOutcome::Inserted(id)
            | UpsertOutcome::Edited(id)
            | UpsertOutcome::Unchanged(id) => id,
        }
    }
}

/// A row of `attachments`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRecord {
    /// Internal id.
    pub id: i64,
    /// Message it belongs to.
    pub message_id: i64,
    /// Id at the source.
    pub remote_id: String,
    /// File name.
    pub name: String,
    /// Media type.
    pub mime_type: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
}

/// A row of `approvals`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRecord {
    /// Internal id, also the public id as a string.
    pub id: i64,
    /// Account it belongs to.
    pub account_key: i64,
    /// Agent session.
    pub conversation_id: i64,
    /// Id at the source.
    pub remote_id: String,
    /// Name of the agent.
    pub agent: String,
    /// The full command.
    pub command: String,
    /// Where it would run.
    pub cwd: String,
    /// What the agent says about it.
    pub description: Option<String>,
    /// When it was asked.
    pub requested_at: i64,
    /// When it stops being valid.
    pub expires_at: Option<i64>,
    /// Pending, answered or expired.
    pub status: ApprovalStatus,
    /// When it was answered or closed.
    pub decided_at: Option<i64>,
}

/// Values of an approval to store.
#[derive(Debug, Clone)]
pub struct NewApproval<'a> {
    /// Account it belongs to.
    pub account_key: i64,
    /// Agent session.
    pub conversation_id: i64,
    /// Id at the source.
    pub remote_id: &'a str,
    /// Name of the agent.
    pub agent: &'a str,
    /// The full command.
    pub command: &'a str,
    /// Where it would run.
    pub cwd: &'a str,
    /// What the agent says about it.
    pub description: Option<&'a str>,
    /// When it was asked.
    pub requested_at: i64,
    /// When it stops being valid.
    pub expires_at: Option<i64>,
}

/// A row of `outbox`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRecord {
    /// Id chosen before touching the network; the `clientId` at the source.
    pub id: String,
    /// Account it goes to.
    pub account_key: i64,
    /// Conversation it concerns.
    pub conversation_id: Option<i64>,
    /// What it does.
    pub kind: OutboxKind,
    /// Where it is.
    pub state: OutboxStatus,
    /// Message it sends.
    pub message_id: Option<i64>,
    /// Approval it answers.
    pub approval_id: Option<i64>,
    /// Parameters for the connector, as JSON.
    pub payload: String,
    /// How many times it was handed to the connector.
    pub attempts: u32,
    /// Last error, for logs.
    pub last_error: Option<String>,
    /// When it was queued.
    pub created_at: i64,
    /// When it last changed.
    pub updated_at: i64,
}

/// Values of an outbox item.
#[derive(Debug, Clone)]
pub struct NewOutboxItem<'a> {
    /// Id chosen by the app.
    pub id: &'a str,
    /// Account it goes to.
    pub account_key: i64,
    /// Conversation it concerns.
    pub conversation_id: Option<i64>,
    /// What it does.
    pub kind: OutboxKind,
    /// Message it sends.
    pub message_id: Option<i64>,
    /// Approval it answers.
    pub approval_id: Option<i64>,
    /// Parameters for the connector, as JSON.
    pub payload: &'a str,
}

/// A row of `audit_log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    /// Internal id, increasing.
    pub id: i64,
    /// When it happened.
    pub at: i64,
    /// What happened, such as `send` or `approve`.
    pub action: String,
    /// Account concerned.
    pub account_id: Option<String>,
    /// Conversation concerned.
    pub conversation_id: Option<i64>,
    /// Outbox item concerned.
    pub outbox_id: Option<String>,
    /// Details as JSON, without message text.
    pub detail: Option<String>,
}

/// Values of an audit entry.
#[derive(Debug, Clone, Default)]
pub struct NewAuditEntry<'a> {
    /// What happened.
    pub action: &'a str,
    /// Account concerned.
    pub account_id: Option<&'a str>,
    /// Conversation concerned.
    pub conversation_id: Option<i64>,
    /// Outbox item concerned.
    pub outbox_id: Option<&'a str>,
    /// Details as JSON, without message text.
    pub detail: Option<&'a str>,
}

/// A row of `rules`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRecord {
    /// Internal id.
    pub id: i64,
    /// Account it applies to; all when none.
    pub account_key: Option<i64>,
    /// What it matches.
    pub match_kind: RuleMatch,
    /// The value it matches.
    pub match_value: String,
    /// Where it sends what it matches.
    pub target: RuleTarget,
}

/// A conversation moved by a day close, with its state before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeferredRecord {
    /// The conversation.
    pub conversation_id: i64,
    /// State before the move.
    pub prev_state: TriageStatus,
    /// Snooze end before the move.
    pub prev_snoozed_until: Option<i64>,
    /// Snooze end the move set.
    pub set_until: i64,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRow {
    /// The message.
    pub message_id: i64,
    /// Its conversation.
    pub conversation_id: i64,
    /// Name of the conversation.
    pub title: String,
    /// Kind of source of the account.
    pub source: String,
    /// Public id of the account.
    pub account_id: String,
    /// Fragment with each match between U+0002 and U+0003.
    pub snippet: String,
    /// When the message was sent.
    pub sent_at: i64,
}

/// Everything the inbox needs to place one conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationFacts {
    /// The conversation.
    pub conversation: ConversationRecord,
    /// Public id of its account.
    pub account_id: String,
    /// Kind of source of its account.
    pub source: String,
    /// Its triage state.
    pub triage: TriageRecord,
    /// Newest message.
    pub last: Option<MessageRecord>,
    /// Newest message not written by the person.
    pub last_incoming: Option<MessageRecord>,
    /// Author of `last_incoming`.
    pub last_incoming_author: Option<IdentityRecord>,
    /// Other side of a direct chat or agent session.
    pub counterpart: Option<IdentityRecord>,
    /// When the person last wrote here.
    pub my_last_at: Option<i64>,
    /// Messages from others after `read_up_to`.
    pub unread: u32,
    /// A message from others mentions the person after their last message.
    pub mention_pending: bool,
    /// Oldest approval still pending.
    pub pending_approval: Option<ApprovalRecord>,
    /// Newest approval of any state.
    pub latest_approval: Option<ApprovalRecord>,
    /// State of the newest message sent from the app, unless it was sent.
    pub outbox: Option<OutboxStatus>,
}
