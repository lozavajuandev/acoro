// SPDX-License-Identifier: GPL-3.0-or-later

//! A fictional connector for Acoro, for tests and development.
//!
//! [`FakeWorld`] holds four fictional accounts (Mattermost, mail, WhatsApp
//! and coding agents) with the workday of the mockup: what needs the person,
//! the agents that wait, and the rest. Every name, address and message in it
//! is invented.
//!
//! The sources can misbehave on purpose:
//!
//! - [`Faults`]: events delivered twice or out of order.
//! - [`SendFault`]: the connection drops in the middle of a send, the answer
//!   of a send is lost, the source refuses, or the call never returns.
//! - [`FakeWorld::expire_approval`] and [`FakeWorld::answer_elsewhere`]: an
//!   approval expires or is answered somewhere else.
//!
//! The same seed always gives the same faults. [`FakeWorld::start_live`]
//! brings a new fictional message every few seconds.
//!
//! [`dev_inbox`] opens an inbox with the four accounts, to work on the
//! interface without real sources.

mod day;
mod rng;
mod world;

use std::path::PathBuf;
use std::time::Duration;

use acoro_core::{CoreError, Inbox, InboxConfig};

pub use day::ids;
pub use world::{
    FakeAccount, FakeCall, FakeConnector, FakeWorld, Faults, SendFault, SentMessage, conversation,
    incoming,
};

/// Seed of the development inbox.
pub const DEV_SEED: u64 = 2026;

/// How often live mode brings a new message in the development inbox.
pub const LIVE_EVERY: Duration = Duration::from_secs(45);

/// Registers the four fictional accounts of `world` in `inbox`.
pub async fn register_all(inbox: &Inbox, world: &FakeWorld) -> Result<(), CoreError> {
    for account in FakeAccount::ALL {
        inbox
            .register_account(account.spec(), world.connector(account))
            .await?;
    }
    Ok(())
}

/// Opens an inbox at `path`, encrypted with `key`, with the four fictional
/// accounts and the workday of the mockup as of now. With `live`, a new
/// fictional message arrives every [`LIVE_EVERY`].
///
/// The accounts keep syncing in the background: the inbox fills a moment
/// after it opens and says so with [`acoro_core::CoreEvent::InboxChanged`].
/// Opening the same file again keeps what the person did, and the workday
/// is not repeated.
pub async fn dev_inbox(
    path: impl Into<PathBuf>,
    key: [u8; 32],
    live: bool,
) -> Result<Inbox, CoreError> {
    let inbox = Inbox::open(InboxConfig::new(path, key)).await?;
    let world = FakeWorld::new(DEV_SEED, jiff::Timestamp::now());
    register_all(&inbox, &world).await?;
    if live {
        world.start_live(LIVE_EVERY);
    }
    Ok(inbox)
}
