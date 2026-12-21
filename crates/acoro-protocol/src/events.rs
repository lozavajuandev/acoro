// SPDX-License-Identifier: Apache-2.0

//! What a connector reports with `sync/events`.
//!
//! The connector sends a cursor and a list of events, then waits for the
//! response before sending more. The core answers only after it saved the
//! events and the cursor in one transaction, so a batch that is not
//! acknowledged comes again and changes nothing the second time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::types::{AgentState, ApprovalOutcome, AttachmentInfo, Body, ConversationKind, is_false};

/// Parameters of `sync/events` (connector to core).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SyncEventsParams {
    /// Opaque mark of progress. The core stores it with the events and hands
    /// it back in `sync/start` after a restart.
    pub cursor: String,
    /// The changes, in the order the connector saw them.
    #[serde(default)]
    pub events: Vec<Event>,
}

/// Result of `sync/events`: the cursor the core saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SyncEventsResult {
    /// The cursor that is now stored.
    pub cursor: String,
}

/// One change at the source, tagged by `type`.
///
/// An event with an unknown `type` is skipped, so connectors can send newer
/// events to an older app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Event {
    /// A message arrived or changed.
    #[serde(rename = "message.upsert")]
    MessageUpsert(MessageUpsert),
    /// A message was deleted at the source.
    #[serde(rename = "message.delete")]
    MessageDelete(MessageDelete),
    /// A conversation appeared or changed.
    #[serde(rename = "conversation.upsert")]
    ConversationUpsert(ConversationUpsert),
    /// The connector learned about a person or changed what it knows.
    #[serde(rename = "identity.upsert")]
    IdentityUpsert(IdentityUpsert),
    /// An agent asks for permission to run a command.
    #[serde(rename = "approval.request")]
    ApprovalRequest(ApprovalRequest),
    /// An approval ended: answered, expired or withdrawn.
    #[serde(rename = "approval.resolved")]
    ApprovalResolved(ApprovalResolved),
    /// An event this version does not know. It is skipped.
    #[serde(other)]
    #[schemars(skip)]
    Unknown,
}

/// A new or changed message (`message.upsert`).
///
/// A message is identified by `remoteId` within its account. Receiving the
/// same message again changes nothing, unless `editedAt` is newer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageUpsert {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Id of the message at the source.
    pub remote_id: String,
    /// Id of the author at the source.
    pub author: String,
    /// Name of the author, when the connector has it at hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    /// The author is the person who owns the account.
    #[serde(default, skip_serializing_if = "is_false")]
    pub from_me: bool,
    /// When it was sent (RFC 3339).
    pub sent_at: String,
    /// Content of the message.
    pub body: Body,
    /// It mentions the person.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mentions_me: bool,
    /// Mail: the person is in `To`, not only in `Cc`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub to_me: bool,
    /// Mail: how many people received it in `To` and `Cc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_count: Option<u32>,
    /// Mail: sent in bulk, such as a newsletter or a mailing list.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bulk: bool,
    /// Ids of the direct recipients. Used for messages from the person, to
    /// know whom they have written to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// Id of the message this one answers or quotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// When it was last edited (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<String>,
    /// The `clientId` of `message/send`, when this is a message sent from the
    /// app and the source echoes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Attached files, without their content.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentInfo>,
}

/// A message deleted at the source (`message.delete`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageDelete {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Id of the message at the source.
    pub remote_id: String,
}

/// A new or changed conversation (`conversation.upsert`).
///
/// Fields left out keep their stored value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationUpsert {
    /// Id of the conversation at the source.
    pub conversation_id: String,
    /// What kind of conversation it is.
    pub kind: ConversationKind,
    /// Its name at the source: the person in a direct chat, the channel or
    /// group name, the mail subject, or the title of an agent session.
    pub title: String,
    /// Agent sessions: the folder where the agent works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Direct chats and agent sessions: id of the other side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterpart: Option<String>,
    /// The person muted it at the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    /// Threads: the person follows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub following: Option<bool>,
    /// It is archived at the source, which closes it in the inbox. `false`
    /// after `true` brings it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// Agent sessions: whether the agent works or waits for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_state: Option<AgentState>,
    /// Everything sent up to this time (RFC 3339) was read at the source,
    /// for example on the phone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_up_to: Option<String>,
}

/// A person as the source knows them (`identity.upsert`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IdentityUpsert {
    /// Id of the person at the source.
    pub identity_id: String,
    /// Name to show.
    pub name: String,
    /// Address, phone or handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The person has them as a contact (saved number, address book, same team).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<bool>,
    /// This identity is the person who owns the account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_me: Option<bool>,
}

/// An agent asks to run a command (`approval.request`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    /// Id of the request at the source.
    pub approval_id: String,
    /// Agent session at the source.
    pub conversation_id: String,
    /// Name of the agent.
    pub agent: String,
    /// The full command, exactly as it would run.
    pub command: String,
    /// Folder where it would run.
    pub cwd: String,
    /// When it was asked (RFC 3339).
    pub requested_at: String,
    /// When it stops being valid (RFC 3339), if it expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// What the agent says about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// An approval ended (`approval.resolved`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResolved {
    /// Id of the request at the source.
    pub approval_id: String,
    /// How it ended.
    pub outcome: ApprovalOutcome,
    /// When it ended (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<String>,
}
