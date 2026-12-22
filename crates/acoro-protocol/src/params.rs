// SPDX-License-Identifier: Apache-2.0

//! Parameters and results of every method except `sync/events`, which lives in
//! [`crate::events`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::events::Event;
use crate::manifest::AuthMethod;
use crate::types::{
    ApprovalDecision, Body, Capabilities, ConnectionStatus, OutgoingAttachment, is_false,
};

/// Result of methods that only report success, serialized as `{}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Empty {}

/// Name and version of a program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProgramInfo {
    /// Name of the program.
    pub name: String,
    /// Its version.
    pub version: String,
}

/// Parameters of `initialize` (core to connector).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    /// Protocol version the core speaks.
    pub protocol_version: u32,
    /// The app that starts the connector.
    pub client: ProgramInfo,
    /// Local id of the account this connector serves.
    pub account_id: String,
    /// Folder that belongs to this connector, for whatever it needs to keep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<String>,
    /// Key (hex) to encrypt what the connector keeps in `dataDir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_key: Option<String>,
    /// Language of the person, such as `es` or `en`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
}

/// Result of `initialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    /// Protocol version the connector speaks.
    pub protocol_version: u32,
    /// The connector.
    pub connector: ConnectorInfo,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Capabilities,
}

/// Who the connector is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorInfo {
    /// Same id as in the manifest.
    pub id: String,
    /// Name shown to the person.
    pub name: String,
    /// Version of the connector.
    pub version: String,
}

/// Parameters of `auth/start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthStartParams {
    /// One of the methods in the manifest.
    pub method: AuthMethod,
    /// Values known beforehand, such as the server address.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
}

/// Parameters of `auth/submit`: what the person entered in the last step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthSubmitParams {
    /// Values by field name.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// Next step of a sign-in, the result of `auth/start` and `auth/submit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "step",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AuthStep {
    /// Open this address in the browser.
    OpenUrl {
        /// Address to open.
        url: String,
    },
    /// Show this QR code.
    ShowQr {
        /// Content of the code.
        data: String,
    },
    /// Show this code to type on another device.
    ShowCode {
        /// The code.
        code: String,
    },
    /// Ask for these fields, then call `auth/submit`.
    Form {
        /// Fields to ask for.
        fields: Vec<FormField>,
    },
    /// Signed in.
    Done {
        /// Name of the account, such as an address or a user name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display_name: Option<String>,
    },
}

/// A field of a sign-in form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FormField {
    /// Key in `auth/submit`.
    pub name: String,
    /// Label, already in the person's language.
    pub label: String,
    /// Hide what is typed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub secret: bool,
}

/// Parameters of `sync/start`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SyncStartParams {
    /// Last cursor the core saved, or none on the first run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Parameters of `conversation/backfill`: bring older history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackfillParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Bring messages older than this one; the newest ones when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Most messages to bring.
    pub limit: u32,
}

/// Result of `conversation/backfill`. These events do not move the cursor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackfillResult {
    /// The older messages, as events.
    #[serde(default)]
    pub events: Vec<Event>,
    /// There is nothing older.
    #[serde(default, skip_serializing_if = "is_false")]
    pub complete: bool,
}

/// Parameters of `message/send`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageSendParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Id chosen by the app before touching the network. Sending again with
    /// the same id must not create a second message when the connector
    /// declares `sendDedupe: native`.
    pub client_id: String,
    /// Message being answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Content.
    pub body: Body,
    /// Files to attach.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<OutgoingAttachment>,
}

/// Result of `message/send`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageSendResult {
    /// Id of the message at the source. Empty when the source took the
    /// message and gives its id later: its echo must then carry the
    /// `clientId`.
    pub remote_id: String,
    /// When the source accepted it (RFC 3339).
    pub sent_at: String,
}

/// Parameters of `message/lookup`: did a send with this `clientId` arrive?
///
/// Only for connectors that declare `sendDedupe: lookup`. The core calls it
/// when a send had an uncertain result, before offering to try again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageLookupParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// The `clientId` of the uncertain send.
    pub client_id: String,
    /// The content that was sent, for sources that can only match by text.
    pub body: Body,
    /// When the first attempt started (RFC 3339); nothing older can match.
    pub since: String,
}

/// Result of `message/lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageLookupResult {
    /// The message is at the source.
    pub found: bool,
    /// Its id at the source, when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// When the source accepted it (RFC 3339), when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<String>,
}

/// Parameters of `message/edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageEditParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Message at the source.
    pub remote_id: String,
    /// New content.
    pub body: Body,
}

/// Result of `message/edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageEditResult {
    /// When the source saved the edit (RFC 3339).
    pub edited_at: String,
}

/// Parameters of `message/delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageDeleteParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Message at the source.
    pub remote_id: String,
}

/// Parameters of `message/react`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageReactParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Message at the source.
    pub remote_id: String,
    /// The reaction, as an emoji or the source's short name.
    pub emoji: String,
    /// Take the reaction away instead of adding it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove: bool,
}

/// Parameters of `conversation/markRead`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MarkReadParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Last message the person saw; everything up to it is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<String>,
}

/// Parameters of `conversation/archive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// `true` archives it; `false` brings it back to the inbox.
    pub archived: bool,
}

/// Parameters of `conversation/mute`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MuteParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// `true` mutes it; `false` unmutes it.
    pub muted: bool,
}

/// Parameters of `attachment/fetch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentFetchParams {
    /// Conversation at the source.
    pub conversation_id: String,
    /// Message at the source.
    pub message_id: String,
    /// Attachment at the source.
    pub attachment_id: String,
}

/// Result of `attachment/fetch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentFetchResult {
    /// Where the connector left the file, inside its own folder.
    pub path: String,
    /// Media type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Size in bytes.
    pub size: u64,
}

/// Parameters of `contacts/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSearchParams {
    /// What the person typed.
    pub query: String,
    /// Most results to return.
    pub limit: u32,
}

/// Result of `contacts/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSearchResult {
    /// People found.
    pub contacts: Vec<Contact>,
}

/// A person found with `contacts/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    /// Id at the source.
    pub id: String,
    /// Name to show.
    pub name: String,
    /// Address, phone or handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// Parameters of `approval/respond`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRespondParams {
    /// Id of the request at the source.
    pub approval_id: String,
    /// Allow once or reject.
    pub decision: ApprovalDecision,
    /// Id the app chose for this answer, for its audit log. When the result
    /// of an answer was lost, the app sends it again with the same id: the
    /// connector must not answer twice, and replies with success if this
    /// answer already arrived.
    pub client_id: String,
}

/// Parameters of `status/changed`, a notification (connector to core).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatusChangedParams {
    /// The new state.
    pub status: ConnectionStatus,
    /// Detail for logs, in English.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// When the connector will try again (RFC 3339), if it knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<String>,
}

/// Parameters of `secret/get` (connector to core).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretGetParams {
    /// Name of the secret, unique within the account.
    pub key: String,
}

/// Result of `secret/get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretGetResult {
    /// The secret, or none if it was never set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// Parameters of `secret/set` (connector to core).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretSetParams {
    /// Name of the secret, unique within the account.
    pub key: String,
    /// New value; none deletes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}
