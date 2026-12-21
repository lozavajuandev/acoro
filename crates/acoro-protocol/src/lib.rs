// SPDX-License-Identifier: Apache-2.0

//! Types of the Acoro connector protocol, version 1.
//!
//! A connector is a program that speaks JSON-RPC 2.0, one message per line,
//! over its standard input and output. Built-in connectors run inside the app
//! and exchange the same types without serializing them.
//!
//! | Direction | Methods |
//! |---|---|
//! | Core to connector | `initialize`, `auth/start`, `auth/submit`, `sync/start`, `conversation/backfill`, `message/send`, `message/lookup`, `message/edit`, `message/delete`, `message/react`, `conversation/markRead`, `conversation/archive`, `conversation/mute`, `attachment/fetch`, `contacts/search`, `approval/respond` |
//! | Connector to core | `sync/events`, `status/changed` (notification), `secret/get`, `secret/set` |
//!
//! Rules of the contract:
//!
//! - The connector declares what it can do in [`Capabilities`]; the interface
//!   only offers those actions.
//! - It also declares how it avoids sending twice ([`DedupeMode`]).
//! - Unknown fields are ignored, and so are events of an unknown `type`. An
//!   incompatible change raises [`PROTOCOL_VERSION`].
//!
//! The JSON Schema of every type is in `schema/protocol-v1.json`, generated
//! by [`schema()`].

pub mod events;
pub mod jsonrpc;
pub mod manifest;
pub mod methods;
pub mod params;
mod schema;
pub mod types;

pub use events::{
    ApprovalRequest, ApprovalResolved, ConversationUpsert, Event, IdentityUpsert, MessageDelete,
    MessageUpsert, SyncEventsParams, SyncEventsResult,
};
pub use jsonrpc::{Message, Notification, Request, RequestId, Response, RpcError, codes};
pub use manifest::{AuthMethod, Manifest, ManifestError};
pub use methods::{Direction, Method};
pub use params::*;
pub use schema::schema;
pub use types::{
    AgentState, ApprovalDecision, ApprovalOutcome, AttachmentInfo, Body, BodyFormat, Capabilities,
    ConnectionStatus, ConversationKind, DedupeMode, DoneAction, OutgoingAttachment,
};

/// Version of the protocol this crate describes.
pub const PROTOCOL_VERSION: u32 = 1;
