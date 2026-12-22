// SPDX-License-Identifier: GPL-3.0-or-later

//! The inbox service of Acoro.
//!
//! [`Inbox`] owns the encrypted database and the built-in connectors. It
//! places every conversation in one of the three groups of the inbox (*Te
//! necesitan*, *Agentes*, *Lo demás*) with the reason, keeps the outbox,
//! answers the requests of agents, follows the moment of the day, closes the
//! day and searches. It knows neither Tauri nor any particular source:
//! sources come in as [`Connector`]s that speak the protocol types.
//!
//! The rules of section 8 of the plan hold here:
//!
//! 1. A batch from `sync/events` and its cursor are saved in one
//!    transaction, and the batch is acknowledged only after it commits.
//! 2. A remote message exists once per account; receiving it again changes
//!    nothing.
//! 3. Nothing goes to the network before it is in the outbox.
//! 4. An uncertain send is checked at the source before a retry is offered.
//! 5. *Done* and snooze work offline; their effect at the source goes
//!    through the outbox.
//! 6. A new message reopens its conversation, unless it is muted.
//! 7. Nothing is marked read at the source without an action of the person:
//!    opening the conversation or marking it done.
//! 8. Every send and every approval comes from an action of the person and
//!    is logged.

mod clean;
mod clock;
mod connector;
mod error;
mod inbox;
mod outbox;
mod settings;
mod sync;
mod time;
mod triage;
mod view;

pub use acoro_protocol as protocol;
pub use clock::{Clock, ManualClock, SystemClock};
pub use connector::{AccountSpec, BoxFuture, Connector, CoreLink, RpcResult};
pub use error::{CoreError, Result};
pub use inbox::{Inbox, InboxConfig, RuleBy};
pub use settings::{Settings, defaults};
pub use view::{
    ApprovalStatus, ApprovalView, AttachmentView, ConnectionStatus, ConversationDetail,
    ConversationRow, CoreEvent, Decision, DeferResult, Group, GroupKind, Lamp, MessageView, Moment,
    OutboxState, Reason, SearchHit, Snapshot, SourceKind, SourceLine, TriageState,
};
