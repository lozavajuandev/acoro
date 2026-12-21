// SPDX-License-Identifier: GPL-3.0-or-later

//! Helpers shared by the integration tests: a fixed clock, the fictional
//! world, ways to wait, and a second connection to look inside the
//! database.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use acoro_connector_fake::{FakeAccount, FakeCall, FakeWorld, register_all};
use acoro_core::{
    AccountSpec, BoxFuture, Connector, ConversationRow, CoreLink, GroupKind, Inbox, InboxConfig,
    ManualClock, OutboxState, RpcResult, Settings, Snapshot, SourceKind,
};
use acoro_protocol::{
    Capabilities, ConnectorInfo, Empty, InitializeParams, InitializeResult, MessageSendParams,
    MessageSendResult, PROTOCOL_VERSION, RpcError, SyncStartParams,
};
use acoro_store::{OutboxRecord, Store};
use jiff::Timestamp;
use jiff::tz::{TimeZone, offset};

/// Key of the test databases.
pub const KEY: [u8; 32] = [7; 32];

/// Seed of the fictional world.
pub const SEED: u64 = 18;

/// Friday 18 December 2026 at 15:24 in UTC−5: the time of the mockup.
pub fn friday() -> Timestamp {
    at("2026-12-18T15:24:00-05:00")
}

/// A time written in RFC 3339.
pub fn at(text: &str) -> Timestamp {
    text.parse().expect("a valid time")
}

/// The default working hours in a fixed zone, so the tests do not depend
/// on the machine.
pub fn settings() -> Settings {
    Settings::in_time_zone(TimeZone::fixed(offset(-5)))
}

/// Opens an inbox on `path` with the test clock. Housekeeping runs only
/// when a test calls it.
pub async fn open(path: &Path, clock: &Arc<ManualClock>) -> Inbox {
    let config = InboxConfig {
        db_path: path.to_path_buf(),
        key: KEY,
        settings: settings(),
        clock: Arc::clone(clock) as Arc<dyn acoro_core::Clock>,
        moment_override: None,
        housekeeping_every: None,
    };
    Inbox::open(config).await.expect("the inbox opens")
}

/// An inbox on a temporary file, the fictional world, and the clock.
pub struct Harness {
    _dir: tempfile::TempDir,
    /// The database file.
    pub path: PathBuf,
    /// The time the inbox reads.
    pub clock: Arc<ManualClock>,
    /// The fictional sources.
    pub world: FakeWorld,
    /// The inbox under test.
    pub inbox: Inbox,
}

impl Harness {
    /// The workday of the mockup, Friday at 15:24, with the four accounts
    /// registered and synced.
    pub async fn start() -> Harness {
        Harness::start_with(|_| {}).await
    }

    /// Same, after `prepare` changed the world.
    pub async fn start_with(prepare: impl FnOnce(&FakeWorld)) -> Harness {
        let harness = Harness::connect(prepare).await;
        harness.caught_up().await;
        harness
    }

    /// Same, with another seed for the faults of the world.
    pub async fn start_seeded(seed: u64, prepare: impl FnOnce(&FakeWorld)) -> Harness {
        let harness = Harness::connect_seeded(seed, prepare).await;
        harness.caught_up().await;
        harness
    }

    /// The four accounts registered, without waiting for their history.
    pub async fn connect(prepare: impl FnOnce(&FakeWorld)) -> Harness {
        Harness::connect_seeded(SEED, prepare).await
    }

    async fn connect_seeded(seed: u64, prepare: impl FnOnce(&FakeWorld)) -> Harness {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let path = dir.path().join("acoro.db");
        let clock = Arc::new(ManualClock::new(friday()));
        let world = FakeWorld::new(seed, friday());
        prepare(&world);
        let inbox = open(&path, &clock).await;
        register_all(&inbox, &world)
            .await
            .expect("the accounts start");
        Harness {
            _dir: dir,
            path,
            clock,
            world,
            inbox,
        }
    }

    /// Waits until the app saved everything every source has.
    pub async fn caught_up(&self) {
        let world = self.world.clone();
        eventually("the sources to sync", async || {
            FakeAccount::ALL
                .into_iter()
                .all(|account| world.caught_up(account))
                .then_some(())
        })
        .await;
    }

    /// Drops the inbox, as when the app dies, and opens the same database
    /// again. The accounts are not registered yet; the world stays as it
    /// was.
    pub async fn restart(self) -> Harness {
        let Harness {
            _dir,
            path,
            clock,
            world,
            inbox,
        } = self;
        drop(inbox);
        let inbox = open(&path, &clock).await;
        Harness {
            _dir,
            path,
            clock,
            world,
            inbox,
        }
    }

    /// Calls to the fictional sources that match `wanted`, oldest first.
    pub fn calls(&self, wanted: impl Fn(&FakeCall) -> bool) -> Vec<FakeCall> {
        self.world
            .calls()
            .into_iter()
            .filter(|call| wanted(call))
            .collect()
    }

    /// The outbox state of a message, as the views show it.
    pub async fn outbox_state(&self, message_id: &str) -> Option<OutboxState> {
        self.inbox
            .message(message_id)
            .await
            .expect("the message")
            .outbox
    }

    /// Waits until a message reaches `state`.
    pub async fn wait_outbox(&self, message_id: &str, state: OutboxState) {
        eventually(&format!("the message to be {state:?}"), async || {
            (self.outbox_state(message_id).await == Some(state)).then_some(())
        })
        .await;
    }

    /// Messages from the person in a conversation, as the views show it.
    pub async fn mine(&self, conversation_id: &str) -> Vec<String> {
        self.inbox
            .conversation(conversation_id)
            .await
            .expect("the conversation")
            .messages
            .into_iter()
            .filter(|message| message.from_me)
            .map(|message| message.text)
            .collect()
    }

    /// A connection of its own to the database.
    pub fn store(&self) -> Store {
        Store::open(&self.path, &KEY).expect("the database opens")
    }

    /// Every outbox item, oldest first.
    pub fn outbox(&self) -> Vec<OutboxRecord> {
        self.store()
            .reader()
            .outbox_all()
            .expect("the outbox reads")
    }

    /// Actions in the audit log, oldest first.
    pub fn audit_actions(&self) -> Vec<String> {
        self.store()
            .reader()
            .audit_log()
            .expect("the audit log reads")
            .into_iter()
            .map(|entry| entry.action)
            .collect()
    }

    /// The current snapshot.
    pub async fn snapshot(&self) -> Snapshot {
        self.inbox.snapshot().await.expect("a snapshot")
    }

    /// Id of the conversation shown with `title`.
    pub async fn id_of(&self, title: &str) -> String {
        row(&self.snapshot().await, title).id.clone()
    }
}

/// What a snapshot shows, without the ids of the database.
pub fn summary(snapshot: &Snapshot) -> Vec<String> {
    rows(snapshot)
        .into_iter()
        .map(|(place, row)| {
            format!(
                "{place:?} | {} | {:?} | {} | {} | {:?} | {:?} | new {} | unread {} | {:?}",
                row.title,
                row.channel,
                row.preview,
                row.last_at,
                row.reason,
                row.lamp,
                row.is_new,
                row.unread,
                row.approval.as_ref().map(|approval| approval.status),
            )
        })
        .collect()
}

/// Checks `probe` every 20 ms until it gives a value, for at most ten
/// seconds.
pub async fn eventually<T>(what: &str, mut probe: impl AsyncFnMut() -> Option<T>) -> T {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = probe().await {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Where a conversation is in a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In one of the three groups.
    In(GroupKind),
    /// Snoozed.
    Held,
    /// Done in the last day.
    Done,
}

/// Every row of a snapshot with its place.
pub fn rows(snapshot: &Snapshot) -> Vec<(Place, &ConversationRow)> {
    let mut all = Vec::new();
    for group in &snapshot.groups {
        all.extend(group.rows.iter().map(|row| (Place::In(group.kind), row)));
    }
    all.extend(snapshot.held.iter().map(|row| (Place::Held, row)));
    all.extend(snapshot.done.iter().map(|row| (Place::Done, row)));
    all
}

/// The rows of one group.
pub fn group(snapshot: &Snapshot, kind: GroupKind) -> &[ConversationRow] {
    snapshot
        .groups
        .iter()
        .find(|group| group.kind == kind)
        .map(|group| group.rows.as_slice())
        .unwrap_or_default()
}

/// Titles of the rows of one group, in order.
pub fn titles(snapshot: &Snapshot, kind: GroupKind) -> Vec<&str> {
    group(snapshot, kind)
        .iter()
        .map(|row| row.title.as_str())
        .collect()
}

/// The row shown with `title`, wherever it is.
pub fn row<'a>(snapshot: &'a Snapshot, title: &str) -> &'a ConversationRow {
    rows(snapshot)
        .into_iter()
        .find(|(_, row)| row.title == title)
        .map(|(_, row)| row)
        .unwrap_or_else(|| panic!("no row titled {title}"))
}

/// Where the conversation `id` is, if it shows at all.
pub fn place(snapshot: &Snapshot, id: &str) -> Option<Place> {
    rows(snapshot)
        .into_iter()
        .find(|(_, row)| row.id == id)
        .map(|(place, _)| place)
}

/// The row of the conversation `id`.
pub fn by_id<'a>(snapshot: &'a Snapshot, id: &str) -> &'a ConversationRow {
    rows(snapshot)
        .into_iter()
        .find(|(_, row)| row.id == id)
        .map(|(_, row)| row)
        .unwrap_or_else(|| panic!("no row with id {id}"))
}

/// Id of the account of the manual connector.
pub const MANUAL: &str = "manual";

/// The account of the manual connector.
pub fn manual_spec() -> AccountSpec {
    AccountSpec {
        id: MANUAL.into(),
        source: SourceKind::Other,
        name: "Manual".into(),
    }
}

/// A connector driven by hand: it keeps the link that `sync/start` gives
/// and cannot send.
#[derive(Default)]
pub struct ManualConnector {
    link: Mutex<Option<CoreLink>>,
    cursors: Mutex<Vec<Option<String>>>,
}

impl ManualConnector {
    /// The link of the last `sync/start`.
    pub fn link(&self) -> CoreLink {
        self.link
            .lock()
            .expect("the lock")
            .clone()
            .expect("sync started")
    }

    /// The cursor of every `sync/start`, in order.
    pub fn cursors(&self) -> Vec<Option<String>> {
        self.cursors.lock().expect("the lock").clone()
    }
}

impl Connector for ManualConnector {
    fn initialize(&self, _params: InitializeParams) -> BoxFuture<'_, RpcResult<InitializeResult>> {
        Box::pin(async {
            Ok(InitializeResult {
                protocol_version: PROTOCOL_VERSION,
                connector: ConnectorInfo {
                    id: "org.acoro.test.manual".into(),
                    name: "Manual".into(),
                    version: "0.0.0".into(),
                },
                capabilities: Capabilities::default(),
            })
        })
    }

    fn sync_start(
        &self,
        params: SyncStartParams,
        link: CoreLink,
    ) -> BoxFuture<'_, RpcResult<Empty>> {
        self.cursors.lock().expect("the lock").push(params.cursor);
        *self.link.lock().expect("the lock") = Some(link);
        Box::pin(async { Ok(Empty {}) })
    }

    fn send(&self, _params: MessageSendParams) -> BoxFuture<'_, RpcResult<MessageSendResult>> {
        Box::pin(async { Err(RpcError::not_connected()) })
    }
}
