// SPDX-License-Identifier: GPL-3.0-or-later

//! What the views receive from the core.
//!
//! Every type serializes with camelCase field names and camelCase enum
//! values. Times are RFC 3339 strings in UTC.

use acoro_protocol::AgentState;
use serde::{Deserialize, Serialize};

/// Moment of the day, from the working hours in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Moment {
    /// Working hours.
    Work,
    /// After the day close, before rest.
    Close,
    /// Night and weekend: nothing notifies.
    Rest,
}

/// One of the three groups of the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    /// *Te necesitan*: someone waits for the person.
    NeedsYou,
    /// *Agentes*: approvals first, then sessions waiting for an answer.
    Agents,
    /// *Lo demás*: seen, never notified.
    Rest,
}

/// Kind of source of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    /// Mattermost.
    Mattermost,
    /// Mail over IMAP and SMTP.
    Mail,
    /// WhatsApp.
    Whatsapp,
    /// A coding agent.
    Agent,
    /// A chat with a model.
    Model,
    /// Telegram.
    Telegram,
    /// Slack.
    Slack,
    /// Google Chat.
    GoogleChat,
    /// Microsoft Teams.
    Teams,
    /// Any other source.
    Other,
}

impl SourceKind {
    /// The name stored in the database, the same as in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Mattermost => "mattermost",
            SourceKind::Mail => "mail",
            SourceKind::Whatsapp => "whatsapp",
            SourceKind::Agent => "agent",
            SourceKind::Model => "model",
            SourceKind::Telegram => "telegram",
            SourceKind::Slack => "slack",
            SourceKind::GoogleChat => "googleChat",
            SourceKind::Teams => "teams",
            SourceKind::Other => "other",
        }
    }

    /// Reads a stored name; anything unknown is [`SourceKind::Other`].
    pub fn parse(text: &str) -> SourceKind {
        match text {
            "mattermost" => SourceKind::Mattermost,
            "mail" => SourceKind::Mail,
            "whatsapp" => SourceKind::Whatsapp,
            "agent" => SourceKind::Agent,
            "model" => SourceKind::Model,
            "telegram" => SourceKind::Telegram,
            "slack" => SourceKind::Slack,
            "googleChat" => SourceKind::GoogleChat,
            "teams" => SourceKind::Teams,
            _ => SourceKind::Other,
        }
    }
}

/// The lamp of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lamp {
    /// Lit: someone waits.
    On,
    /// Held: the conversation is snoozed.
    Hold,
    /// Off: nobody waits.
    Off,
}

/// Where a conversation is in the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TriageState {
    /// In the inbox.
    Open,
    /// Out of the inbox until a time, or until something new arrives.
    Snoozed,
    /// Out of the inbox until something new arrives.
    Done,
}

/// State of something sent from the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutboxState {
    /// Saved, waiting for its turn.
    Queued,
    /// Handed to the connector.
    Sending,
    /// The source accepted it.
    Sent,
    /// It may or may not have arrived; the app checks before offering a retry.
    Unconfirmed,
    /// It did not arrive; the person can retry.
    Failed,
}

/// State of an agent's request to run a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalStatus {
    /// Waiting for an answer.
    Pending,
    /// Allowed once from the app.
    Approved,
    /// Rejected from the app.
    Rejected,
    /// Nobody answered in time; it can no longer be approved.
    Expired,
    /// Answered somewhere else, such as the terminal.
    AnsweredElsewhere,
}

/// Connection state of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionStatus {
    /// Connected and up to date.
    Connected,
    /// Connecting for the first time.
    Connecting,
    /// Lost the connection and trying again.
    Reconnecting,
    /// Not connected.
    Offline,
    /// The person has to sign in again.
    NeedsReauth,
}

impl ConnectionStatus {
    /// The name stored in the database, the same as in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            ConnectionStatus::Connected => "connected",
            ConnectionStatus::Connecting => "connecting",
            ConnectionStatus::Reconnecting => "reconnecting",
            ConnectionStatus::Offline => "offline",
            ConnectionStatus::NeedsReauth => "needsReauth",
        }
    }

    /// Reads a stored name; anything unknown is [`ConnectionStatus::Offline`].
    pub fn parse(text: &str) -> ConnectionStatus {
        match text {
            "connected" => ConnectionStatus::Connected,
            "connecting" => ConnectionStatus::Connecting,
            "reconnecting" => ConnectionStatus::Reconnecting,
            "needsReauth" => ConnectionStatus::NeedsReauth,
            _ => ConnectionStatus::Offline,
        }
    }
}

/// Why a conversation is where it is. Every row explains itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// A direct message.
    DirectMessage,
    /// Someone mentioned the person.
    Mention,
    /// A thread the person follows or took part in.
    ThreadYouFollow,
    /// A mail to the person.
    MailToYou,
    /// An agent asks for permission.
    ApprovalPending,
    /// An agent finished its turn.
    AgentWaiting,
    /// A newsletter or mailing list.
    Newsletter,
    /// A channel message without a mention.
    ChannelNoMention,
    /// A group, or a mail with the person in copy.
    Group,
    /// Someone new wrote only to the person.
    NewPerson,
    /// A rule of the person placed it.
    Rule,
}

/// The answer to an agent's request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    /// Allow this command once. There is no "allow always".
    Once,
    /// Do not run it.
    Reject,
}

/// Everything the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// When it was made.
    pub generated_at: String,
    /// Moment of the day.
    pub moment: Moment,
    /// Always three groups, in the order needs you, agents, rest.
    pub groups: Vec<Group>,
    /// Snoozed conversations, soonest first.
    pub held: Vec<ConversationRow>,
    /// Conversations marked done in the last day, most recent first.
    pub done: Vec<ConversationRow>,
    /// One line per account.
    pub sources: Vec<SourceLine>,
    /// Number of lit lamps.
    pub waiting: u32,
}

/// One group of the inbox with its open conversations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// Which group.
    pub kind: GroupKind,
    /// Its conversations, in the order to show them.
    pub rows: Vec<ConversationRow>,
}

/// One account, as a line of the reception console.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLine {
    /// Public id of the account.
    pub account_id: String,
    /// Kind of source.
    pub source: SourceKind,
    /// Name shown to the person.
    pub name: String,
    /// The account has explicitly enabled outgoing replies.
    pub can_reply: bool,
    /// Connection state.
    pub status: ConnectionStatus,
    /// Open conversations in *Te necesitan* and *Agentes*.
    pub open: u32,
    /// Someone waits in this account.
    pub lit: bool,
}

/// One conversation as a row of the inbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationRow {
    /// Public id of the conversation.
    pub id: String,
    /// Account it belongs to.
    pub account_id: String,
    /// Kind of source.
    pub source: SourceKind,
    /// Person, group or agent.
    pub title: String,
    /// Channel, mail subject or agent folder.
    pub channel: Option<String>,
    /// Start of the newest message.
    pub preview: String,
    /// The newest message is the person's.
    pub last_from_me: bool,
    /// When the newest message was sent.
    pub last_at: String,
    /// Its lamp.
    pub lamp: Lamp,
    /// Where it is in the inbox.
    pub state: TriageState,
    /// End of the snooze.
    pub snoozed_until: Option<String>,
    /// Why it is in its group.
    pub reason: Reason,
    /// Agent sessions: whether the agent works or waits for the person.
    pub agent_state: Option<AgentState>,
    /// Someone new wrote only to the person.
    pub is_new: bool,
    /// Messages from others not read yet.
    pub unread: u32,
    /// The pending request of an agent, or the last one.
    pub approval: Option<ApprovalView>,
    /// State of the newest message sent from the app, unless it was sent.
    pub outbox: Option<OutboxState>,
}

/// An agent's request to run a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalView {
    /// Public id of the request.
    pub id: String,
    /// Name of the agent.
    pub agent: String,
    /// The full command.
    pub command: String,
    /// Folder where it would run.
    pub cwd: String,
    /// When it was asked.
    pub requested_at: String,
    /// When it stops being valid.
    pub expires_at: Option<String>,
    /// When it was answered, from the app or elsewhere.
    pub answered_at: Option<String>,
    /// Its state.
    pub status: ApprovalStatus,
}

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    /// Public id of the message.
    pub id: String,
    /// Name of the author.
    pub author: String,
    /// Written by the person.
    pub from_me: bool,
    /// When it was sent.
    pub sent_at: String,
    /// Text.
    pub text: String,
    /// For a message sent from the app, where it is in the outbox.
    pub outbox: Option<OutboxState>,
    /// Why it did not leave, or may not have, in the words of the connector.
    /// The views only show the ones they know.
    pub trouble: Option<String>,
    /// Attached files.
    pub attachments: Vec<AttachmentView>,
}

/// A file attached to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    /// Public id of the attachment.
    pub id: String,
    /// File name.
    pub name: String,
    /// Media type.
    pub mime_type: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
}

/// A conversation with its messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDetail {
    /// The conversation as a row.
    pub row: ConversationRow,
    /// Its name at the source: channel, mail subject, chat or agent session.
    pub topic: String,
    /// Its newest messages, oldest first.
    pub messages: Vec<MessageView>,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Conversation of the message.
    pub conversation_id: String,
    /// The message.
    pub message_id: String,
    /// Name of the conversation.
    pub title: String,
    /// Kind of source.
    pub source: SourceKind,
    /// Fragment with each match between U+0002 and U+0003.
    pub snippet: String,
    /// When the message was sent.
    pub sent_at: String,
}

/// What the day close moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeferResult {
    /// How many conversations moved.
    pub count: u32,
    /// Until when they are snoozed.
    pub until: String,
    /// Token for [`crate::Inbox::undo_defer`].
    pub undo: String,
}

/// Something changed in the core; the views fetch what they show again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CoreEvent {
    /// The inbox changed: fetch the snapshot again.
    InboxChanged,
    /// A message sent from the app moved in the outbox.
    OutboxChanged {
        /// Its conversation.
        conversation_id: String,
    },
    /// An account connected, disconnected or needs a new sign-in.
    SourceStatus {
        /// The account.
        account_id: String,
        /// Its new state.
        status: ConnectionStatus,
    },
}
