// SPDX-License-Identifier: Apache-2.0

//! Method names and the types each method carries.

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::events::{SyncEventsParams, SyncEventsResult};
use crate::params::*;

/// Core to connector: agree on the version and capabilities.
pub const INITIALIZE: &str = "initialize";
/// Core to connector: start a sign-in.
pub const AUTH_START: &str = "auth/start";
/// Core to connector: send what the person entered in a sign-in step.
pub const AUTH_SUBMIT: &str = "auth/submit";
/// Core to connector: start syncing from the saved cursor.
pub const SYNC_START: &str = "sync/start";
/// Core to connector: bring older history of a conversation.
pub const CONVERSATION_BACKFILL: &str = "conversation/backfill";
/// Core to connector: send a message.
pub const MESSAGE_SEND: &str = "message/send";
/// Core to connector: look for a message sent with a `clientId`.
pub const MESSAGE_LOOKUP: &str = "message/lookup";
/// Core to connector: edit a sent message.
pub const MESSAGE_EDIT: &str = "message/edit";
/// Core to connector: delete a sent message.
pub const MESSAGE_DELETE: &str = "message/delete";
/// Core to connector: add or remove a reaction.
pub const MESSAGE_REACT: &str = "message/react";
/// Core to connector: mark a conversation read at the source.
pub const CONVERSATION_MARK_READ: &str = "conversation/markRead";
/// Core to connector: archive or unarchive a conversation at the source.
pub const CONVERSATION_ARCHIVE: &str = "conversation/archive";
/// Core to connector: mute or unmute a conversation at the source.
pub const CONVERSATION_MUTE: &str = "conversation/mute";
/// Core to connector: download an attachment.
pub const ATTACHMENT_FETCH: &str = "attachment/fetch";
/// Core to connector: search people.
pub const CONTACTS_SEARCH: &str = "contacts/search";
/// Core to connector: answer an approval.
pub const APPROVAL_RESPOND: &str = "approval/respond";
/// Connector to core: deliver changes with their cursor.
pub const SYNC_EVENTS: &str = "sync/events";
/// Connector to core (notification): the connection changed.
pub const STATUS_CHANGED: &str = "status/changed";
/// Connector to core: read a secret from the system keychain.
pub const SECRET_GET: &str = "secret/get";
/// Connector to core: store or delete a secret in the system keychain.
pub const SECRET_SET: &str = "secret/set";

/// Who calls a method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// The core calls the connector.
    CoreToConnector,
    /// The connector calls the core.
    ConnectorToCore,
}

/// A method with its name and the types of its parameters and result.
pub trait Method {
    /// Name on the wire.
    const NAME: &'static str;
    /// Who calls it.
    const DIRECTION: Direction;
    /// Whether it is a notification, which has no response.
    const NOTIFICATION: bool = false;
    /// Type of `params`.
    type Params: Serialize + DeserializeOwned + JsonSchema;
    /// Type of `result`. Notifications use [`Empty`].
    type Result: Serialize + DeserializeOwned + JsonSchema;
}

macro_rules! methods {
    ($($(#[$doc:meta])* $marker:ident = $name:ident, $direction:ident, $params:ty, $result:ty $(, $notification:literal)?;)*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub struct $marker;

            impl Method for $marker {
                const NAME: &'static str = $name;
                const DIRECTION: Direction = Direction::$direction;
                $(const NOTIFICATION: bool = $notification;)?
                type Params = $params;
                type Result = $result;
            }
        )*

        /// Every method name of protocol version 1, in the order of the plan.
        pub const ALL: &[&str] = &[$($name),*];

        /// Calls `visit` once per method, for schema generation and tests.
        pub fn visit_all(visit: &mut impl MethodVisitor) {
            $(visit.visit::<$marker>();)*
        }
    };
}

/// Receives every method from [`visit_all`].
pub trait MethodVisitor {
    /// Called once for each method.
    fn visit<M: Method>(&mut self);
}

methods! {
    /// `initialize`.
    Initialize = INITIALIZE, CoreToConnector, InitializeParams, InitializeResult;
    /// `auth/start`.
    AuthStart = AUTH_START, CoreToConnector, AuthStartParams, AuthStep;
    /// `auth/submit`.
    AuthSubmit = AUTH_SUBMIT, CoreToConnector, AuthSubmitParams, AuthStep;
    /// `sync/start`.
    SyncStart = SYNC_START, CoreToConnector, SyncStartParams, Empty;
    /// `conversation/backfill`.
    ConversationBackfill = CONVERSATION_BACKFILL, CoreToConnector, BackfillParams, BackfillResult;
    /// `message/send`.
    MessageSend = MESSAGE_SEND, CoreToConnector, MessageSendParams, MessageSendResult;
    /// `message/lookup`.
    MessageLookup = MESSAGE_LOOKUP, CoreToConnector, MessageLookupParams, MessageLookupResult;
    /// `message/edit`.
    MessageEdit = MESSAGE_EDIT, CoreToConnector, MessageEditParams, MessageEditResult;
    /// `message/delete`.
    MessageDelete = MESSAGE_DELETE, CoreToConnector, MessageDeleteParams, Empty;
    /// `message/react`.
    MessageReact = MESSAGE_REACT, CoreToConnector, MessageReactParams, Empty;
    /// `conversation/markRead`.
    ConversationMarkRead = CONVERSATION_MARK_READ, CoreToConnector, MarkReadParams, Empty;
    /// `conversation/archive`.
    ConversationArchive = CONVERSATION_ARCHIVE, CoreToConnector, ArchiveParams, Empty;
    /// `conversation/mute`.
    ConversationMute = CONVERSATION_MUTE, CoreToConnector, MuteParams, Empty;
    /// `attachment/fetch`.
    AttachmentFetch = ATTACHMENT_FETCH, CoreToConnector, AttachmentFetchParams, AttachmentFetchResult;
    /// `contacts/search`.
    ContactsSearch = CONTACTS_SEARCH, CoreToConnector, ContactsSearchParams, ContactsSearchResult;
    /// `approval/respond`.
    ApprovalRespond = APPROVAL_RESPOND, CoreToConnector, ApprovalRespondParams, Empty;
    /// `sync/events`.
    SyncEvents = SYNC_EVENTS, ConnectorToCore, SyncEventsParams, SyncEventsResult;
    /// `status/changed`, a notification.
    StatusChanged = STATUS_CHANGED, ConnectorToCore, StatusChangedParams, Empty, true;
    /// `secret/get`.
    SecretGet = SECRET_GET, ConnectorToCore, SecretGetParams, SecretGetResult;
    /// `secret/set`.
    SecretSet = SECRET_SET, ConnectorToCore, SecretSetParams, Empty;
}
