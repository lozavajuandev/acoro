// SPDX-License-Identifier: GPL-3.0-or-later

//! Connectors that run inside the app.
//!
//! A built-in connector implements [`Connector`] with the same types as the
//! JSON-RPC protocol, without serializing them. The core calls it; it calls
//! the core back through the [`CoreLink`] it receives in `sync/start`.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Weak};

use acoro_protocol::methods;
use acoro_protocol::{
    ApprovalRespondParams, ArchiveParams, AttachmentFetchParams, AttachmentFetchResult,
    AuthStartParams, AuthStep, AuthSubmitParams, BackfillParams, BackfillResult,
    ContactsSearchParams, ContactsSearchResult, Empty, InitializeParams, InitializeResult,
    MarkReadParams, MessageDeleteParams, MessageEditParams, MessageEditResult, MessageLookupParams,
    MessageLookupResult, MessageReactParams, MessageSendParams, MessageSendResult, MuteParams,
    RpcError, StatusChangedParams, SyncEventsParams, SyncEventsResult, SyncStartParams,
};

use crate::inbox::Shared;
use crate::view::SourceKind;

/// A boxed future that can move between threads.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Result of a protocol call.
pub type RpcResult<T> = Result<T, RpcError>;

fn unsupported<T: Send + 'static>(method: &'static str) -> BoxFuture<'static, RpcResult<T>> {
    Box::pin(async move { Err(RpcError::not_supported(method)) })
}

/// A connector that runs inside the app and speaks the protocol types.
///
/// Every method is a request of section 7 of the plan, from the core to the
/// connector. Only `initialize` and `sync/start` are required. For other
/// methods the connector declares a capability and implements the call.
pub trait Connector: Send + Sync {
    /// `initialize`: agree on the version and declare capabilities.
    fn initialize(&self, params: InitializeParams) -> BoxFuture<'_, RpcResult<InitializeResult>>;

    /// `sync/start`: catch up from `params.cursor` and keep sending news
    /// through `link` until it closes.
    fn sync_start(
        &self,
        params: SyncStartParams,
        link: CoreLink,
    ) -> BoxFuture<'_, RpcResult<Empty>>;

    /// `message/send`.
    fn send(&self, _params: MessageSendParams) -> BoxFuture<'_, RpcResult<MessageSendResult>> {
        unsupported(methods::MESSAGE_SEND)
    }

    /// `message/lookup`: did an uncertain send arrive? For `sendDedupe: lookup`.
    fn lookup(&self, params: MessageLookupParams) -> BoxFuture<'_, RpcResult<MessageLookupResult>> {
        let _ = params;
        unsupported(methods::MESSAGE_LOOKUP)
    }

    /// `conversation/markRead`.
    fn mark_read(&self, params: MarkReadParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::CONVERSATION_MARK_READ)
    }

    /// `conversation/archive`.
    fn archive(&self, params: ArchiveParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::CONVERSATION_ARCHIVE)
    }

    /// `conversation/mute`.
    fn mute(&self, params: MuteParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::CONVERSATION_MUTE)
    }

    /// `approval/respond`.
    fn respond_approval(&self, params: ApprovalRespondParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::APPROVAL_RESPOND)
    }

    /// `auth/start`.
    fn auth_start(&self, params: AuthStartParams) -> BoxFuture<'_, RpcResult<AuthStep>> {
        let _ = params;
        unsupported(methods::AUTH_START)
    }

    /// `auth/submit`.
    fn auth_submit(&self, params: AuthSubmitParams) -> BoxFuture<'_, RpcResult<AuthStep>> {
        let _ = params;
        unsupported(methods::AUTH_SUBMIT)
    }

    /// `conversation/backfill`.
    fn backfill(&self, params: BackfillParams) -> BoxFuture<'_, RpcResult<BackfillResult>> {
        let _ = params;
        unsupported(methods::CONVERSATION_BACKFILL)
    }

    /// `message/edit`.
    fn edit(&self, params: MessageEditParams) -> BoxFuture<'_, RpcResult<MessageEditResult>> {
        let _ = params;
        unsupported(methods::MESSAGE_EDIT)
    }

    /// `message/delete`.
    fn delete(&self, params: MessageDeleteParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::MESSAGE_DELETE)
    }

    /// `message/react`.
    fn react(&self, params: MessageReactParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let _ = params;
        unsupported(methods::MESSAGE_REACT)
    }

    /// `attachment/fetch`.
    fn attachment_fetch(
        &self,
        params: AttachmentFetchParams,
    ) -> BoxFuture<'_, RpcResult<AttachmentFetchResult>> {
        let _ = params;
        unsupported(methods::ATTACHMENT_FETCH)
    }

    /// `contacts/search`.
    fn contacts_search(
        &self,
        params: ContactsSearchParams,
    ) -> BoxFuture<'_, RpcResult<ContactsSearchResult>> {
        let _ = params;
        unsupported(methods::CONTACTS_SEARCH)
    }
}

/// An account to register in the inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSpec {
    /// Public id of the account, stable across runs.
    pub id: String,
    /// Kind of source.
    pub source: SourceKind,
    /// Name shown to the person.
    pub name: String,
}

/// The way back from a connector to the core: `sync/events` and
/// `status/changed`.
///
/// It stops working when the inbox closes or the account is registered
/// again with another connector.
#[derive(Clone)]
pub struct CoreLink {
    pub(crate) account_id: Arc<str>,
    pub(crate) generation: u64,
    pub(crate) inbox: Weak<Shared>,
}

impl fmt::Debug for CoreLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CoreLink")
            .field("account_id", &self.account_id)
            .field("closed", &self.is_closed())
            .finish()
    }
}

impl CoreLink {
    /// The account this link belongs to.
    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    /// The inbox closed, or the account now has another connector. A
    /// connector should stop its work for this link.
    pub fn is_closed(&self) -> bool {
        match self.inbox.upgrade() {
            Some(shared) => !shared.is_current(&self.account_id, self.generation),
            None => true,
        }
    }

    /// `sync/events`: hands a batch and its cursor to the core.
    ///
    /// It returns once the batch and the cursor are saved in one
    /// transaction. Until then the connector must keep the batch: if the
    /// call fails, nothing was saved and the batch has to come again.
    pub async fn sync_events(&self, params: SyncEventsParams) -> RpcResult<SyncEventsResult> {
        let Some(shared) = self.inbox.upgrade() else {
            return Err(RpcError::internal("the inbox is closed"));
        };
        shared
            .sync_events(&self.account_id, self.generation, params)
            .await
    }

    /// `status/changed`: the connection state changed.
    pub async fn status_changed(&self, params: StatusChangedParams) {
        if let Some(shared) = self.inbox.upgrade() {
            shared
                .status_changed(&self.account_id, self.generation, params)
                .await;
        }
    }
}
