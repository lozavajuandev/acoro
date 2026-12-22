// SPDX-License-Identifier: Apache-2.0

//! Values shared by several methods and events.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Text of a message and the format it is written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    /// How to read `text`.
    pub format: BodyFormat,
    /// The text itself.
    pub text: String,
}

impl Body {
    /// Plain text.
    pub fn plain(text: impl Into<String>) -> Body {
        Body {
            format: BodyFormat::Plain,
            text: text.into(),
        }
    }

    /// The common Markdown subset of the editor: bold, code, lists, quotes and links.
    pub fn markdown(text: impl Into<String>) -> Body {
        Body {
            format: BodyFormat::Markdown,
            text: text.into(),
        }
    }
}

/// Format of a [`Body`]. An unknown format is read as plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BodyFormat {
    /// The common Markdown subset; each connector translates it for its source.
    Markdown,
    /// HTML, as mail sends it. The app cleans it before showing it.
    Html,
    /// Plain text.
    #[serde(other)]
    Plain,
}

/// What kind of conversation a source has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConversationKind {
    /// One-to-one chat with a person.
    Direct,
    /// Chat with several people, such as a WhatsApp group or a group message.
    Group,
    /// Channel with many members.
    Channel,
    /// Thread inside a channel.
    Thread,
    /// Mail thread.
    Mail,
    /// Session with a coding agent.
    AgentSession,
    /// Chat with a language model.
    ModelChat,
    /// A kind this version does not know. Treated like a group.
    #[serde(other)]
    Other,
}

/// State of the connection to a source.
///
/// An unknown value is read as `offline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionStatus {
    /// Connected and up to date.
    Connected,
    /// Connecting for the first time.
    Connecting,
    /// Lost the connection and trying again.
    Reconnecting,
    /// The credentials stopped working; the person has to sign in again.
    NeedsReauth,
    /// Not connected.
    #[serde(other)]
    Offline,
}

/// State of an agent session.
///
/// An unknown value is read as `working`, which does not ask for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AgentState {
    /// The agent finished its turn and waits for the person.
    Waiting,
    /// The session ended.
    Ended,
    /// The agent is working on its turn.
    #[serde(other)]
    Working,
}

/// Answer to an approval. There is no "allow always": every command is
/// allowed once or rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalDecision {
    /// Run the command this one time.
    Once,
    /// Do not run the command.
    Reject,
}

/// How an approval ended, as reported by the agent.
///
/// An unknown value is read as `cancelled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalOutcome {
    /// The command was allowed.
    Approved,
    /// The command was rejected.
    Rejected,
    /// Nobody answered in time.
    Expired,
    /// The agent withdrew the request.
    #[serde(other)]
    Cancelled,
}

/// How a connector avoids sending a message twice.
///
/// An unknown value is read as `none`, the most careful choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DedupeMode {
    /// The source accepts the `clientId` and ignores a repeated send with it.
    Native,
    /// The connector can look for a sent message with `message/lookup`.
    Lookup,
    /// Neither: the app asks the person before trying again.
    #[default]
    #[serde(other)]
    None,
}

/// What *Done* does at the source, besides closing the conversation in the inbox.
///
/// An unknown value is read as `none`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DoneAction {
    /// Mark the conversation as read at the source (Mattermost).
    MarkRead,
    /// Archive the conversation at the source (mail).
    Archive,
    /// Nothing at the source; it only leaves the inbox.
    #[default]
    #[serde(other)]
    None,
}

/// What a connector can do. The interface only shows these actions.
///
/// Every field is optional and false or `none` when missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Capabilities {
    /// The account can send messages (`message/send`). Read-only by default.
    pub send_messages: bool,
    /// Replies can go to a thread.
    pub threads: bool,
    /// Messages accept reactions (`message/react`).
    pub reactions: bool,
    /// Sent messages can be edited (`message/edit`).
    pub edit: bool,
    /// Sent messages can be deleted (`message/delete`).
    pub delete: bool,
    /// Messages carry attachments (`attachment/fetch`, attachments in `message/send`).
    pub attachments: bool,
    /// The source asks for approvals (`approval.request`, `approval/respond`).
    pub approvals: bool,
    /// Conversations can be marked read at the source (`conversation/markRead`).
    pub mark_read: bool,
    /// Conversations can be archived at the source (`conversation/archive`).
    pub archive: bool,
    /// Conversations can be muted at the source (`conversation/mute`).
    pub mute: bool,
    /// Older history can be brought on request (`conversation/backfill`).
    pub backfill: bool,
    /// People can be searched (`contacts/search`).
    pub contacts: bool,
    /// What *Done* does at the source.
    pub done_action: DoneAction,
    /// How a repeated send is avoided.
    pub send_dedupe: DedupeMode,
}

/// A file attached to a message, without its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    /// Id of the attachment at the source.
    pub id: String,
    /// File name.
    pub name: String,
    /// Media type, such as `application/pdf`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Size in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// A file to attach to an outgoing message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingAttachment {
    /// Path of the file on this computer.
    pub path: String,
    /// File name to show.
    pub name: String,
    /// Media type, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}
