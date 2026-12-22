// SPDX-License-Identifier: GPL-3.0-or-later

//! The inbox service the app calls.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use acoro_protocol::{
    ApprovalDecision, ApprovalRespondParams, ArchiveParams, Body, Capabilities, DedupeMode,
    DoneAction, InitializeParams, MarkReadParams, MessageSendParams, PROTOCOL_VERSION, ProgramInfo,
    RpcError, StatusChangedParams, SyncEventsParams, SyncEventsResult, SyncStartParams, codes,
};
use acoro_store::{
    AccountRecord, ApprovalStatus as StoredApproval, ConversationFacts, ConversationRecord,
    DeferredRecord, KEY_LEN, MessageRecord, NewAccount, NewAuditEntry, NewMessage, NewOutboxItem,
    OutboxKind, OutboxStatus, Reader, RuleMatch, RuleTarget, Store, TriageStatus, Writer,
};
use serde_json::json;
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::clock::{Clock, SystemClock};
use crate::connector::{AccountSpec, Connector, CoreLink, RpcResult};
use crate::error::{CoreError, Result};
use crate::outbox;
use crate::settings::Settings;
use crate::sync::{self, ApplyError};
use crate::time::{DAY_MS, parse_millis, rfc3339};
use crate::triage::{self, SnapshotInput};
use crate::view::{
    ApprovalView, AttachmentView, ConnectionStatus, ConversationDetail, CoreEvent, Decision,
    DeferResult, GroupKind, MessageView, Moment, OutboxState, SearchHit, Snapshot, SourceKind,
};

/// Newest messages returned with a conversation.
const MESSAGES_LIMIT: u32 = 200;

/// Most conversations in the snapshot's done list.
const DONE_LIMIT: u32 = 50;

/// Longest wait for an approval to reach the agent before answering the view.
const APPROVAL_WAIT: Duration = Duration::from_secs(3);

/// Events kept for slow subscribers.
const EVENTS_CAPACITY: usize = 256;

/// Default period of [`Inbox::housekeeping`].
const HOUSEKEEPING_EVERY: Duration = Duration::from_secs(30);

/// How the inbox opens.
pub struct InboxConfig {
    /// The database file. It is created when missing.
    pub db_path: PathBuf,
    /// The 32-byte key of the database, which the app keeps in the system
    /// keychain. It is never printed.
    pub key: [u8; KEY_LEN],
    /// Working hours and other settings.
    pub settings: Settings,
    /// Where the inbox reads the time.
    pub clock: Arc<dyn Clock>,
    /// A moment of the day that wins over the clock, for development.
    pub moment_override: Option<Moment>,
    /// How often the inbox wakes snoozed conversations, expires approvals
    /// and follows the moment of the day. `None` leaves it to calls to
    /// [`Inbox::housekeeping`].
    pub housekeeping_every: Option<Duration>,
}

impl InboxConfig {
    /// A configuration with the default settings and the system clock.
    pub fn new(db_path: impl Into<PathBuf>, key: [u8; KEY_LEN]) -> InboxConfig {
        InboxConfig {
            db_path: db_path.into(),
            key,
            settings: Settings::default(),
            clock: Arc::new(SystemClock),
            moment_override: None,
            housekeeping_every: Some(HOUSEKEEPING_EVERY),
        }
    }
}

impl fmt::Debug for InboxConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InboxConfig")
            .field("db_path", &self.db_path)
            .field("key", &"<hidden>")
            .field("settings", &self.settings)
            .field("moment_override", &self.moment_override)
            .field("housekeeping_every", &self.housekeeping_every)
            .finish_non_exhaustive()
    }
}

/// An account that runs in this process.
#[derive(Clone)]
pub(crate) struct Runtime {
    pub(crate) key: i64,
    pub(crate) connector: Arc<dyn Connector>,
    pub(crate) capabilities: Capabilities,
    pub(crate) generation: u64,
    pub(crate) status: ConnectionStatus,
    pub(crate) wake: Arc<Notify>,
}

/// State shared by the inbox handles, the outbox workers and the links of
/// the connectors.
pub(crate) struct Shared {
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
    settings: Settings,
    moment_override: Mutex<Option<Moment>>,
    last_moment: Mutex<Option<Moment>>,
    events: broadcast::Sender<CoreEvent>,
    accounts: Mutex<HashMap<String, Runtime>>,
    workers: Mutex<HashMap<String, JoinHandle<()>>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    generations: AtomicU64,
}

/// Locks a mutex, also after a panic elsewhere: the data stays usable.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    /// Stops the background work and lets go of the connectors. Their links
    /// close, so they stop too.
    fn close(&self) {
        for task in lock(&self.tasks).drain(..) {
            task.abort();
        }
        for (_, worker) in lock(&self.workers).drain() {
            worker.abort();
        }
        lock(&self.accounts).clear();
    }

    /// See [`Inbox::housekeeping`].
    async fn housekeeping(&self) -> Result<bool> {
        let now = self.now_ms();
        let changed = self
            .write(move |w| {
                let woken = w.wake_snoozed(now)?;
                let expired = w.expire_approvals(now)?;
                Ok(!woken.is_empty() || !expired.is_empty())
            })
            .await?;
        let moment = self.moment();
        let moved = lock(&self.last_moment).replace(moment) != Some(moment);
        if changed || moved {
            self.emit(CoreEvent::InboxChanged);
        }
        Ok(changed || moved)
    }

    pub(crate) fn now_ms(&self) -> i64 {
        self.clock.now().as_millisecond()
    }

    pub(crate) fn emit(&self, event: CoreEvent) {
        // Nobody listening is fine.
        let _ = self.events.send(event);
    }

    /// Tells the views that a message of `conversation_id` moved in the outbox.
    pub(crate) fn emit_outbox(&self, conversation_id: Option<i64>) {
        if let Some(conversation_id) = conversation_id {
            self.emit(CoreEvent::OutboxChanged {
                conversation_id: conversation_id.to_string(),
            });
        }
        self.emit(CoreEvent::InboxChanged);
    }

    fn moment(&self) -> Moment {
        lock(&self.moment_override).unwrap_or_else(|| self.settings.moment_at(self.clock.now()))
    }

    /// Runs `work` on a blocking thread with read access to the database.
    pub(crate) async fn read<T, F>(&self, work: F) -> Result<T>
    where
        F: FnOnce(Reader<'_>) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || work(lock(&store).reader()))
            .await
            .map_err(|_| CoreError::Closed)?
    }

    /// Runs `work` on a blocking thread inside one write transaction.
    pub(crate) async fn write<T, F>(&self, work: F) -> Result<T>
    where
        F: FnOnce(&Writer<'_>) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || lock(&store).write(work))
            .await
            .map_err(|_| CoreError::Closed)?
    }

    /// The account runs, with this connector.
    pub(crate) fn is_current(&self, account_id: &str, generation: u64) -> bool {
        lock(&self.accounts)
            .get(account_id)
            .is_some_and(|runtime| runtime.generation == generation)
    }

    pub(crate) fn runtime(&self, account_id: &str, generation: u64) -> Option<Runtime> {
        lock(&self.accounts)
            .get(account_id)
            .filter(|runtime| runtime.generation == generation)
            .cloned()
    }

    /// Wakes the outbox worker of an account.
    pub(crate) fn nudge(&self, account_key: i64) {
        if let Some(runtime) = lock(&self.accounts)
            .values()
            .find(|runtime| runtime.key == account_key)
        {
            runtime.wake.notify_one();
        }
    }

    /// `sync/events`: saves the batch and its cursor in one transaction, and
    /// answers only after it commits (rule 1).
    pub(crate) async fn sync_events(
        &self,
        account_id: &str,
        generation: u64,
        params: SyncEventsParams,
    ) -> RpcResult<SyncEventsResult> {
        let Some(runtime) = self.runtime(account_id, generation) else {
            return Err(RpcError::new(
                codes::NOT_FOUND,
                "this account no longer runs with this connector",
            ));
        };
        let key = runtime.key;
        let now = self.now_ms();
        let cursor = params.cursor.clone();
        let store = Arc::clone(&self.store);
        let saved = tokio::task::spawn_blocking(move || {
            lock(&store).write(|w| {
                let applied = sync::apply_batch(w, key, &params.events, now)?;
                w.set_cursor(key, &params.cursor, now)?;
                Ok::<_, ApplyError>(applied)
            })
        })
        .await
        .map_err(|_| RpcError::internal("the inbox stopped"))?;
        match saved {
            Ok(applied) => {
                for conversation_id in applied.outbox {
                    self.emit(CoreEvent::OutboxChanged {
                        conversation_id: conversation_id.to_string(),
                    });
                }
                if applied.inbox {
                    self.emit(CoreEvent::InboxChanged);
                }
                Ok(SyncEventsResult { cursor })
            }
            Err(ApplyError::Invalid(reason)) => Err(RpcError::invalid_params(reason)),
            Err(ApplyError::Store(error)) => Err(RpcError::internal(error.to_string())),
        }
    }

    /// `status/changed`.
    pub(crate) async fn status_changed(
        &self,
        account_id: &str,
        generation: u64,
        params: StatusChangedParams,
    ) {
        let status = connection_status(params.status);
        let (key, wake) = {
            let mut accounts = lock(&self.accounts);
            let Some(runtime) = accounts
                .get_mut(account_id)
                .filter(|runtime| runtime.generation == generation)
            else {
                return;
            };
            runtime.status = status;
            (runtime.key, Arc::clone(&runtime.wake))
        };
        if let Err(error) = self
            .write(move |w| Ok(w.set_account_status(key, status.as_str())?))
            .await
        {
            tracing::warn!(%error, account = account_id, "could not save the connection state");
        }
        if status == ConnectionStatus::Connected {
            wake.notify_one();
        }
        self.emit(CoreEvent::SourceStatus {
            account_id: account_id.to_owned(),
            status,
        });
    }
}

fn connection_status(status: acoro_protocol::ConnectionStatus) -> ConnectionStatus {
    use acoro_protocol::ConnectionStatus as Wire;
    match status {
        Wire::Connected => ConnectionStatus::Connected,
        Wire::Connecting => ConnectionStatus::Connecting,
        Wire::Reconnecting => ConnectionStatus::Reconnecting,
        Wire::NeedsReauth => ConnectionStatus::NeedsReauth,
        Wire::Offline => ConnectionStatus::Offline,
    }
}

/// What a conversation rule matches, taken from a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleBy {
    /// The person who wrote the newest message, or the other side of a chat.
    Person,
    /// The conversation itself: a channel, group or thread.
    Channel,
    /// The mail domain of the person who wrote the newest message.
    Domain,
}

/// The inbox: triage, outbox, approvals, moments of the day and search.
///
/// Cloning gives another handle to the same inbox. When the last handle is
/// dropped, its background work stops and the database closes.
#[derive(Clone)]
pub struct Inbox {
    shared: Arc<Shared>,
    _open: Arc<OpenHandle>,
}

/// Closes the inbox when the last [`Inbox`] handle goes, even while an
/// outbox worker still holds the shared state in a call to a connector.
struct OpenHandle(Weak<Shared>);

impl Drop for OpenHandle {
    fn drop(&mut self) {
        if let Some(shared) = self.0.upgrade() {
            shared.close();
        }
    }
}

impl fmt::Debug for Inbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inbox")
            .field(
                "accounts",
                &lock(&self.shared.accounts).keys().collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

fn not_found(what: &str, id: impl fmt::Display) -> CoreError {
    CoreError::NotFound(format!("{what} {id}"))
}

fn parse_id(id: &str, what: &str) -> Result<i64> {
    id.trim().parse::<i64>().map_err(|_| not_found(what, id))
}

pub(crate) fn capabilities(account: &AccountRecord) -> Capabilities {
    account
        .capabilities
        .as_deref()
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default()
}

fn require_send(account: &AccountRecord) -> Result<Capabilities> {
    let caps = capabilities(account);
    if !caps.send_messages {
        return Err(CoreError::Invalid("read_only".into()));
    }
    Ok(caps)
}

fn account_of(w: &Reader<'_>, account_key: i64) -> Result<AccountRecord> {
    w.account_by_key(account_key)?
        .ok_or_else(|| not_found("account", account_key))
}

fn payload<T: serde::Serialize>(params: &T) -> Result<String> {
    serde_json::to_string(params).map_err(|error| CoreError::Invalid(error.to_string()))
}

fn audit(
    w: &Writer<'_>,
    action: &str,
    account: &AccountRecord,
    conversation_id: Option<i64>,
    outbox_id: Option<&str>,
    detail: serde_json::Value,
    now: i64,
) -> Result<()> {
    let detail = detail.to_string();
    w.audit(
        &NewAuditEntry {
            action,
            account_id: Some(&account.id),
            conversation_id,
            outbox_id,
            detail: Some(&detail),
        },
        now,
    )?;
    Ok(())
}

/// Queues `conversation/markRead` up to the newest message from others,
/// unless an earlier item already covers it. Returns whether it queued.
fn queue_mark_read(
    w: &Writer<'_>,
    account: &AccountRecord,
    facts: &ConversationFacts,
    why: &str,
    now: i64,
) -> Result<bool> {
    let Some(newest) = facts.last_incoming.as_ref().map(|message| message.sent_at) else {
        return Ok(false);
    };
    let covered = w
        .outbox_for_conversation(facts.conversation.id)?
        .iter()
        .filter(|item| item.kind == OutboxKind::MarkRead && item.state != OutboxStatus::Failed)
        .filter_map(|item| serde_json::from_str::<MarkReadParams>(&item.payload).ok())
        .filter_map(|params| params.up_to.as_deref().and_then(parse_millis))
        .any(|up_to| up_to >= newest);
    if covered {
        return Ok(false);
    }
    let id = Uuid::now_v7().to_string();
    let params = MarkReadParams {
        conversation_id: facts.conversation.remote_id.clone(),
        up_to: Some(rfc3339(newest)),
    };
    w.enqueue(
        &NewOutboxItem {
            id: &id,
            account_key: account.key,
            conversation_id: Some(facts.conversation.id),
            kind: OutboxKind::MarkRead,
            message_id: None,
            approval_id: None,
            payload: &payload(&params)?,
        },
        now,
    )?;
    audit(
        w,
        "conversation.markRead",
        account,
        Some(facts.conversation.id),
        Some(&id),
        json!({ "why": why }),
        now,
    )?;
    Ok(true)
}

/// Queues `conversation/archive`. What was queued before and never left is
/// dropped: the newest wish wins. Returns whether it queued.
fn queue_archive(
    w: &Writer<'_>,
    account: &AccountRecord,
    conversation: &ConversationRecord,
    archived: bool,
    now: i64,
) -> Result<bool> {
    let items: Vec<_> = w
        .outbox_for_conversation(conversation.id)?
        .into_iter()
        .filter(|item| item.kind == OutboxKind::Archive)
        .collect();
    for item in items
        .iter()
        .filter(|item| item.state == OutboxStatus::Queued)
    {
        w.cancel_queued(&item.id)?;
    }
    let in_flight = items.iter().any(|item| {
        matches!(
            item.state,
            OutboxStatus::Sending | OutboxStatus::Unconfirmed
        )
    });
    if conversation.archived.unwrap_or(false) == archived && !in_flight {
        return Ok(false);
    }
    let id = Uuid::now_v7().to_string();
    let params = ArchiveParams {
        conversation_id: conversation.remote_id.clone(),
        archived,
    };
    w.enqueue(
        &NewOutboxItem {
            id: &id,
            account_key: account.key,
            conversation_id: Some(conversation.id),
            kind: OutboxKind::Archive,
            message_id: None,
            approval_id: None,
            payload: &payload(&params)?,
        },
        now,
    )?;
    let action = if archived {
        "conversation.archive"
    } else {
        "conversation.unarchive"
    };
    audit(
        w,
        action,
        account,
        Some(conversation.id),
        Some(&id),
        json!({}),
        now,
    )?;
    Ok(true)
}

fn message_view(r: &Reader<'_>, message: MessageRecord) -> Result<MessageView> {
    let item = if message.from_me && message.client_id.is_some() {
        r.outbox_for_message(message.id)?
    } else {
        None
    };
    let outbox = item.as_ref().map(|item| triage::outbox_state(item.state));
    let trouble = item
        .filter(|item| item.state != OutboxStatus::Sent)
        .and_then(|item| item.last_error);
    let attachments = r
        .attachments(message.id)?
        .into_iter()
        .map(|file| AttachmentView {
            id: file.id.to_string(),
            name: file.name,
            mime_type: file.mime_type,
            size: file.size,
        })
        .collect();
    Ok(MessageView {
        id: message.id.to_string(),
        author: message.author_name,
        from_me: message.from_me,
        sent_at: rfc3339(message.sent_at),
        text: message.body,
        outbox,
        trouble,
        attachments,
    })
}

fn detail(r: &Reader<'_>, conversation_id: i64) -> Result<ConversationDetail> {
    let facts = r
        .conversation_facts(conversation_id)?
        .ok_or_else(|| not_found("conversation", conversation_id))?;
    let rules = r.rules()?;
    let (row, _) = triage::row(&facts, &triage::place(&facts, &rules));
    let messages = r
        .messages(conversation_id, MESSAGES_LIMIT)?
        .into_iter()
        .map(|message| message_view(r, message))
        .collect::<Result<_>>()?;
    Ok(ConversationDetail {
        row,
        topic: facts.conversation.title,
        messages,
    })
}

enum Answer {
    Refused(ApprovalView),
    Queued(i64),
}

impl Inbox {
    /// Opens the database and starts the background work. Accounts start
    /// with [`Inbox::register_account`].
    pub async fn open(config: InboxConfig) -> Result<Inbox> {
        let path = config.db_path.clone();
        let key = config.key;
        let store = tokio::task::spawn_blocking(move || Store::open(&path, &key))
            .await
            .map_err(|_| CoreError::Closed)??;
        Self::start(config, store)
    }

    /// Session-only connections never touch the demo database or its on-disk key.
    pub async fn session() -> Result<Inbox> {
        let store = tokio::task::spawn_blocking(Store::open_in_memory)
            .await
            .map_err(|_| CoreError::Closed)??;
        Self::start(InboxConfig::new(PathBuf::new(), [0; KEY_LEN]), store)
    }

    fn start(config: InboxConfig, store: Store) -> Result<Inbox> {
        let InboxConfig {
            db_path: _,
            key: _,
            settings,
            clock,
            moment_override,
            housekeeping_every,
        } = config;
        let (events, _) = broadcast::channel(EVENTS_CAPACITY);
        let shared = Arc::new(Shared {
            store: Arc::new(Mutex::new(store)),
            clock,
            settings,
            moment_override: Mutex::new(moment_override),
            last_moment: Mutex::new(None),
            events,
            accounts: Mutex::new(HashMap::new()),
            workers: Mutex::new(HashMap::new()),
            tasks: Mutex::new(Vec::new()),
            generations: AtomicU64::new(0),
        });
        *lock(&shared.last_moment) = Some(shared.moment());

        if let Some(every) = housekeeping_every {
            let weak = Arc::downgrade(&shared);
            let task = tokio::spawn(async move {
                let mut ticks = tokio::time::interval(every);
                ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                ticks.tick().await;
                loop {
                    ticks.tick().await;
                    let Some(shared) = weak.upgrade() else { return };
                    if let Err(error) = shared.housekeeping().await {
                        tracing::warn!(%error, "housekeeping failed");
                    }
                }
            });
            lock(&shared.tasks).push(task);
        }
        let open = Arc::new(OpenHandle(Arc::downgrade(&shared)));
        Ok(Inbox {
            shared,
            _open: open,
        })
    }

    /// Recover model context without marking anything read. Never start a new
    /// billable request on launch. Unsent prompts require a manual retry.
    pub async fn resume_model(&self, id: &str) -> Result<Vec<MessageView>> {
        let id = id.to_owned();
        let now = self.shared.now_ms();
        self.shared
            .write(move |w| {
                let Some(account) = w.account(&id)? else {
                    return Ok(vec![]);
                };
                if account.source != "model" {
                    return Err(CoreError::Invalid("not a model".into()));
                }
                for item in w.outbox_work(account.key)? {
                    if item.kind == OutboxKind::Message && item.state == OutboxStatus::Queued {
                        w.set_outbox_state(&item.id, OutboxStatus::Failed, None, now)?;
                    }
                }
                let Some(chat) = w.conversation_by_remote(account.key, "chat")? else {
                    return Ok(vec![]);
                };
                Ok(detail(w, chat.id)?.messages)
            })
            .await
    }

    /// Stop the worker and discard local messages and credentials for one source.
    pub async fn disconnect(&self, id: &str) -> Result<()> {
        if let Some(worker) = lock(&self.shared.workers).remove(id) {
            worker.abort();
        }
        lock(&self.shared.accounts).remove(id);
        let id = id.to_owned();
        self.shared
            .write(move |w| {
                if let Some(account) = w.account(&id)? {
                    w.delete_account(account.key)?;
                }
                Ok(())
            })
            .await?;
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// Starts an account with its built-in connector: `initialize`, then
    /// `sync/start` from the saved cursor, then its outbox.
    ///
    /// Registering an account again replaces its connector. Items left
    /// `sending` by a crash become `unconfirmed`, to be checked at the
    /// source before anything is sent again.
    pub async fn register_account(
        &self,
        spec: AccountSpec,
        connector: Arc<dyn Connector>,
    ) -> Result<()> {
        let failed = |error: RpcError| CoreError::Connector {
            account: spec.id.clone(),
            error,
        };
        let init = connector
            .initialize(InitializeParams {
                protocol_version: PROTOCOL_VERSION,
                client: ProgramInfo {
                    name: "Acoro".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                },
                account_id: spec.id.clone(),
                data_dir: None,
                data_key: None,
                locale: None,
            })
            .await
            .map_err(failed)?;
        if init.protocol_version != PROTOCOL_VERSION {
            return Err(failed(RpcError::new(
                codes::UNSUPPORTED_PROTOCOL_VERSION,
                format!(
                    "the connector speaks protocol {}, the app {PROTOCOL_VERSION}",
                    init.protocol_version
                ),
            )));
        }

        let now = self.shared.now_ms();
        let capabilities_json = payload(&init.capabilities)?;
        let (account_id, connector_id, source, name) = (
            spec.id.clone(),
            init.connector.id.clone(),
            spec.source,
            spec.name.clone(),
        );
        let (key, cursor, moved) = self
            .shared
            .write(move |w| {
                let account = w.upsert_account(&NewAccount {
                    id: &account_id,
                    connector: &connector_id,
                    source: source.as_str(),
                    name: &name,
                })?;
                w.set_account_capabilities(account.key, &capabilities_json)?;
                w.set_account_status(account.key, ConnectionStatus::Connecting.as_str())?;
                let moved = w.sending_to_unconfirmed(account.key, now)?;
                Ok((account.key, w.cursor(account.key)?, moved))
            })
            .await?;
        if moved > 0 {
            tracing::info!(account = %spec.id, moved, "unfinished sends are now unconfirmed");
        }

        let generation = self.shared.generations.fetch_add(1, Ordering::SeqCst) + 1;
        let wake = Arc::new(Notify::new());
        {
            let mut accounts = lock(&self.shared.accounts);
            accounts.insert(
                spec.id.clone(),
                Runtime {
                    key,
                    connector: Arc::clone(&connector),
                    capabilities: init.capabilities,
                    generation,
                    status: ConnectionStatus::Connecting,
                    wake: Arc::clone(&wake),
                },
            );
        }
        if let Some(old) = lock(&self.shared.workers).remove(&spec.id) {
            old.abort();
        }

        let link = CoreLink {
            account_id: spec.id.as_str().into(),
            generation,
            inbox: Arc::downgrade(&self.shared),
        };
        if let Err(error) = connector.sync_start(SyncStartParams { cursor }, link).await {
            if let Some(runtime) = lock(&self.shared.accounts).get_mut(&spec.id) {
                runtime.status = ConnectionStatus::Offline;
            }
            self.shared.emit(CoreEvent::SourceStatus {
                account_id: spec.id.clone(),
                status: ConnectionStatus::Offline,
            });
            return Err(failed(error));
        }

        let worker = tokio::spawn(outbox::run(
            Arc::downgrade(&self.shared),
            spec.id.clone(),
            generation,
            wake,
        ));
        let status = {
            let accounts = lock(&self.shared.accounts);
            match accounts.get(&spec.id) {
                Some(runtime) if runtime.generation == generation => Some(runtime.status),
                _ => None,
            }
        };
        match status {
            Some(status) => {
                lock(&self.shared.workers).insert(spec.id.clone(), worker);
                self.shared.emit(CoreEvent::SourceStatus {
                    account_id: spec.id.clone(),
                    status,
                });
            }
            // Registered again meanwhile: this worker is not needed.
            None => worker.abort(),
        }
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// Everything the panel shows: the three groups, what is snoozed, what
    /// was done in the last day, the accounts and the moment of the day.
    pub async fn snapshot(&self) -> Result<Snapshot> {
        let now = self.shared.now_ms();
        let moment = self.moment();
        let statuses: HashMap<String, ConnectionStatus> = lock(&self.shared.accounts)
            .iter()
            .map(|(id, runtime)| (id.clone(), runtime.status))
            .collect();
        let (changed, facts, done, accounts, rules) = self
            .shared
            .write(move |w| {
                let woken = w.wake_snoozed(now)?;
                let expired = w.expire_approvals(now)?;
                let changed = !woken.is_empty() || !expired.is_empty();
                let mut done = Vec::new();
                for id in w.done_since(now - DAY_MS, DONE_LIMIT)? {
                    done.extend(w.conversation_facts(id)?);
                }
                Ok((changed, w.inbox_facts()?, done, w.accounts()?, w.rules()?))
            })
            .await?;
        if changed {
            self.shared.emit(CoreEvent::InboxChanged);
        }
        Ok(triage::snapshot(SnapshotInput {
            now,
            moment,
            facts,
            done,
            accounts,
            rules,
            statuses,
        }))
    }

    /// Opens a conversation: its row and newest messages.
    ///
    /// Opening is an action of the person: what was unread is marked read
    /// here and, when the connector can and the settings allow, at the
    /// source through the outbox (rule 7). Nothing else marks read.
    pub async fn conversation(&self, id: &str) -> Result<ConversationDetail> {
        let conversation_id = parse_id(id, "conversation")?;
        let now = self.shared.now_ms();
        let mark_at_source = self.shared.settings.mark_read_on_open;
        let (detail, marked, queued) = self
            .shared
            .write(move |w| {
                let facts = w
                    .conversation_facts(conversation_id)?
                    .ok_or_else(|| not_found("conversation", conversation_id))?;
                let mut marked = false;
                let mut queued = None;
                if facts.unread > 0
                    && let Some(newest) = facts.last_incoming.as_ref().map(|m| m.sent_at)
                {
                    w.mark_read_up_to(conversation_id, newest)?;
                    marked = true;
                    let account = account_of(w, facts.conversation.account_key)?;
                    if mark_at_source
                        && capabilities(&account).mark_read
                        && queue_mark_read(w, &account, &facts, "opened", now)?
                    {
                        queued = Some(account.key);
                    }
                }
                Ok((detail(w, conversation_id)?, marked, queued))
            })
            .await?;
        if let Some(key) = queued {
            self.shared.nudge(key);
        }
        if marked {
            self.shared.emit(CoreEvent::InboxChanged);
        }
        Ok(detail)
    }

    /// Where a conversation comes from: its account and its id at the source.
    /// It marks nothing read.
    pub async fn origin(&self, id: &str) -> Result<(String, String)> {
        let conversation_id = parse_id(id, "conversation")?;
        self.shared
            .read(move |r| {
                let facts = r
                    .conversation_facts(conversation_id)?
                    .ok_or_else(|| not_found("conversation", conversation_id))?;
                Ok((facts.account_id, facts.conversation.remote_id))
            })
            .await
    }

    /// One message, without opening its conversation: it marks nothing
    /// read. Useful to follow a reply through the outbox.
    pub async fn message(&self, id: &str) -> Result<MessageView> {
        let message_id = parse_id(id, "message")?;
        self.shared
            .read(move |r| {
                let message = r
                    .message(message_id)?
                    .filter(|message| !message.deleted)
                    .ok_or_else(|| not_found("message", message_id))?;
                message_view(&r, message)
            })
            .await
    }

    /// Answers a conversation. The reply is saved in the outbox before
    /// anything touches the network (rule 3) and logged (rule 8); it goes
    /// out in the background. When it arrives, the conversation is done,
    /// unless something newer came in meanwhile.
    pub async fn reply(&self, id: &str, text: &str) -> Result<MessageView> {
        let conversation_id = parse_id(id, "conversation")?;
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err(CoreError::Invalid("the reply is empty".into()));
        }
        let now = self.shared.now_ms();
        let client_id = Uuid::now_v7().to_string();
        let (view, account_key) = self
            .shared
            .write(move |w| {
                let facts = w
                    .conversation_facts(conversation_id)?
                    .ok_or_else(|| not_found("conversation", conversation_id))?;
                let conversation = &facts.conversation;
                let account = account_of(w, conversation.account_key)?;
                require_send(&account)?;
                let me = w.me(account.key)?;
                let author_name = me
                    .as_ref()
                    .map(|me| me.display_name.clone())
                    .unwrap_or_default();
                let reply_to = facts
                    .last_incoming
                    .as_ref()
                    .and_then(|message| message.remote_id.clone());
                let message_id = w
                    .upsert_message(&NewMessage {
                        account_key: account.key,
                        conversation_id,
                        remote_id: None,
                        client_id: Some(&client_id),
                        author_id: me.as_ref().map(|me| me.id),
                        author_name: &author_name,
                        from_me: true,
                        sent_at: now,
                        body_format: "markdown",
                        body: &text,
                        mentions_me: false,
                        to_me: false,
                        recipient_count: None,
                        bulk: false,
                        reply_to: reply_to.as_deref(),
                        edited_at: None,
                    })?
                    .id();
                let params = MessageSendParams {
                    conversation_id: conversation.remote_id.clone(),
                    client_id: client_id.clone(),
                    reply_to,
                    body: Body::markdown(text.clone()),
                    attachments: Vec::new(),
                };
                w.enqueue(
                    &NewOutboxItem {
                        id: &client_id,
                        account_key: account.key,
                        conversation_id: Some(conversation_id),
                        kind: OutboxKind::Message,
                        message_id: Some(message_id),
                        approval_id: None,
                        payload: &payload(&params)?,
                    },
                    now,
                )?;
                audit(
                    w,
                    "message.send",
                    &account,
                    Some(conversation_id),
                    Some(&client_id),
                    json!({ "messageId": message_id.to_string(), "chars": text.chars().count() }),
                    now,
                )?;
                // The person writes to them now.
                if let Some(author) = facts.last_incoming.as_ref().and_then(|m| m.author_id) {
                    w.mark_written_to(author, now)?;
                }
                if let Some(counterpart) = conversation.counterpart_id {
                    w.mark_written_to(counterpart, now)?;
                }
                let view = MessageView {
                    id: message_id.to_string(),
                    author: author_name,
                    from_me: true,
                    sent_at: rfc3339(now),
                    text,
                    outbox: Some(OutboxState::Queued),
                    trouble: None,
                    attachments: Vec::new(),
                };
                Ok((view, account.key))
            })
            .await?;
        self.shared.nudge(account_key);
        self.shared.emit_outbox(Some(conversation_id));
        Ok(view)
    }

    /// Marks a conversation done. It works offline: the effect at the
    /// source (mark read in Mattermost, archive in mail) goes through the
    /// outbox (rule 5).
    pub async fn done(&self, id: &str) -> Result<()> {
        let conversation_id = parse_id(id, "conversation")?;
        let now = self.shared.now_ms();
        let changed = self
            .shared
            .write(move |w| {
                let facts = w
                    .conversation_facts(conversation_id)?
                    .ok_or_else(|| not_found("conversation", conversation_id))?;
                if facts.triage.state == TriageStatus::Done {
                    return Ok(None);
                }
                let account = account_of(w, facts.conversation.account_key)?;
                let can = capabilities(&account);
                w.set_triage(conversation_id, TriageStatus::Done, None, now)?;
                let queued = match can.done_action {
                    DoneAction::MarkRead if can.mark_read => {
                        if let Some(newest) = facts.last_incoming.as_ref().map(|m| m.sent_at) {
                            w.mark_read_up_to(conversation_id, newest)?;
                        }
                        queue_mark_read(w, &account, &facts, "done", now)?
                    }
                    DoneAction::Archive if can.archive => {
                        queue_archive(w, &account, &facts.conversation, true, now)?
                    }
                    _ => false,
                };
                Ok(Some((account.key, queued)))
            })
            .await?;
        if let Some((account_key, queued)) = changed {
            if queued {
                self.shared.nudge(account_key);
            }
            self.shared.emit(CoreEvent::InboxChanged);
        }
        Ok(())
    }

    /// Snoozes a conversation until `until`, an RFC 3339 time. Only in the
    /// inbox; nothing changes at the source. Something new brings it back
    /// earlier.
    pub async fn snooze(&self, id: &str, until: &str) -> Result<()> {
        let conversation_id = parse_id(id, "conversation")?;
        let until = parse_millis(until)
            .ok_or_else(|| CoreError::Invalid(format!("not an RFC 3339 time: {until}")))?;
        let now = self.shared.now_ms();
        if until <= now {
            return Err(CoreError::Invalid("that time has passed".into()));
        }
        self.shared
            .write(move |w| {
                if w.conversation(conversation_id)?.is_none() {
                    return Err(not_found("conversation", conversation_id));
                }
                w.set_triage(conversation_id, TriageStatus::Snoozed, Some(until), now)?;
                Ok(())
            })
            .await?;
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// Brings a conversation back to the inbox, also to undo *Done* or a
    /// snooze. A mail archived by *Done* is unarchived at the source; an
    /// archive that has not left yet is simply dropped.
    pub async fn reopen(&self, id: &str) -> Result<()> {
        let conversation_id = parse_id(id, "conversation")?;
        let now = self.shared.now_ms();
        let (account_key, queued) = self
            .shared
            .write(move |w| {
                let conversation = w
                    .conversation(conversation_id)?
                    .ok_or_else(|| not_found("conversation", conversation_id))?;
                let account = account_of(w, conversation.account_key)?;
                let can = capabilities(&account);
                w.set_triage(conversation_id, TriageStatus::Open, None, now)?;
                let queued = can.done_action == DoneAction::Archive
                    && can.archive
                    && queue_archive(w, &account, &conversation, false, now)?;
                Ok((account.key, queued))
            })
            .await?;
        if queued {
            self.shared.nudge(account_key);
        }
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// Answers an agent's request: allow once or reject. There is no "allow
    /// always".
    ///
    /// A request that expired or was answered elsewhere cannot be answered:
    /// nothing is sent and the view comes back with that state. Otherwise
    /// the answer goes through the outbox and is logged (rule 8); this waits
    /// briefly for the agent to receive it, so the returned state says
    /// whether it arrived.
    pub async fn respond_approval(
        &self,
        approval_id: &str,
        decision: Decision,
    ) -> Result<ApprovalView> {
        let id = parse_id(approval_id, "approval")?;
        let now = self.shared.now_ms();
        let client_id = Uuid::now_v7().to_string();
        let item_id = client_id.clone();
        let answer = self
            .shared
            .write(move |w| {
                let approval = w.approval(id)?.ok_or_else(|| not_found("approval", id))?;
                let account = account_of(w, approval.account_key)?;
                let mut status = approval.status;
                if status == StoredApproval::Pending
                    && approval.expires_at.is_some_and(|at| at <= now)
                {
                    w.set_approval_status(id, StoredApproval::Expired, now)?;
                    status = StoredApproval::Expired;
                }
                if status != StoredApproval::Pending {
                    audit(
                        w,
                        "approval.refused",
                        &account,
                        Some(approval.conversation_id),
                        None,
                        json!({ "approvalId": id.to_string(), "status": status.as_str() }),
                        now,
                    )?;
                    let current = w.approval(id)?.ok_or_else(|| not_found("approval", id))?;
                    return Ok(Answer::Refused(triage::approval_view(&current)));
                }
                let params = ApprovalRespondParams {
                    approval_id: approval.remote_id.clone(),
                    decision: match decision {
                        Decision::Once => ApprovalDecision::Once,
                        Decision::Reject => ApprovalDecision::Reject,
                    },
                    client_id: client_id.clone(),
                };
                w.enqueue(
                    &NewOutboxItem {
                        id: &client_id,
                        account_key: account.key,
                        conversation_id: Some(approval.conversation_id),
                        kind: OutboxKind::Approval,
                        message_id: None,
                        approval_id: Some(id),
                        payload: &payload(&params)?,
                    },
                    now,
                )?;
                let (decided, action) = match decision {
                    Decision::Once => (StoredApproval::Approved, "approval.approve"),
                    Decision::Reject => (StoredApproval::Rejected, "approval.reject"),
                };
                w.set_approval_status(id, decided, now)?;
                audit(
                    w,
                    action,
                    &account,
                    Some(approval.conversation_id),
                    Some(&client_id),
                    json!({
                        "approvalId": id.to_string(),
                        "agent": approval.agent,
                        "command": approval.command,
                        "cwd": approval.cwd,
                    }),
                    now,
                )?;
                // Answered: the session leaves the inbox until the agent writes again.
                if let Some(facts) = w.conversation_facts(approval.conversation_id)?
                    && facts.pending_approval.is_none()
                    && facts.triage.state == TriageStatus::Open
                {
                    w.set_triage(approval.conversation_id, TriageStatus::Done, None, now)?;
                }
                Ok(Answer::Queued(account.key))
            })
            .await?;
        self.shared.emit(CoreEvent::InboxChanged);
        match answer {
            Answer::Refused(view) => return Ok(view),
            Answer::Queued(account_key) => {
                self.shared.nudge(account_key);
                self.wait_first_attempt(&item_id, APPROVAL_WAIT).await;
            }
        }
        self.shared
            .read(move |r| {
                let approval = r.approval(id)?.ok_or_else(|| not_found("approval", id))?;
                Ok(triage::approval_view(&approval))
            })
            .await
    }

    /// Waits until the outbox tried `item_id` once, or `limit` passes.
    async fn wait_first_attempt(&self, item_id: &str, limit: Duration) {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            let id = item_id.to_owned();
            let item = self.shared.read(move |r| Ok(r.outbox_item(&id)?)).await;
            let settled = match item {
                Ok(Some(item)) => match item.state {
                    OutboxStatus::Sending => false,
                    OutboxStatus::Queued => item.attempts > 0,
                    _ => true,
                },
                _ => true,
            };
            if settled || tokio::time::Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Tries again to send a message from the app.
    ///
    /// A failed message goes back to the outbox. An unconfirmed one goes
    /// back only when the connector cannot check at the source
    /// (`sendDedupe: none`), and then this call is the person's decision;
    /// otherwise the check at the source runs first (rule 4).
    pub async fn retry_send(&self, message_id: &str) -> Result<()> {
        let id = parse_id(message_id, "message")?;
        let now = self.shared.now_ms();
        let (account_key, conversation_id, requeued) = self
            .shared
            .write(move |w| {
                let item = w
                    .outbox_for_message(id)?
                    .ok_or_else(|| not_found("message sent from the app", id))?;
                let account = account_of(w, item.account_key)?;
                let caps = require_send(&account)?;
                let requeue = match item.state {
                    OutboxStatus::Failed => true,
                    OutboxStatus::Unconfirmed => caps.send_dedupe == DedupeMode::None,
                    _ => false,
                };
                if requeue {
                    w.set_outbox_state(&item.id, OutboxStatus::Queued, None, now)?;
                    audit(
                        w,
                        "message.retry",
                        &account,
                        item.conversation_id,
                        Some(&item.id),
                        json!({ "messageId": id.to_string(), "was": item.state.as_str() }),
                        now,
                    )?;
                }
                Ok((account.key, item.conversation_id, requeue))
            })
            .await?;
        self.shared.nudge(account_key);
        if requeued {
            self.shared.emit_outbox(conversation_id);
        }
        Ok(())
    }

    /// Searches every message of every account, with or without accents,
    /// newest words matching as prefixes. At most 200 results.
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<SearchHit>> {
        let query = query.to_owned();
        let limit = limit.clamp(1, 200);
        let rows = self
            .shared
            .read(move |r| Ok(r.search(&query, limit)?))
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| SearchHit {
                conversation_id: row.conversation_id.to_string(),
                message_id: row.message_id.to_string(),
                title: row.title,
                source: SourceKind::parse(&row.source),
                snippet: row.snippet,
                sent_at: rfc3339(row.sent_at),
            })
            .collect())
    }

    /// The day close: moves what is open in *Te necesitan* and *Agentes* to
    /// the next workday. Pending approvals stay, because they expire. The
    /// returned token undoes it.
    pub async fn defer_rest_of_day(&self) -> Result<DeferResult> {
        let now = self.shared.now_ms();
        let until = self
            .shared
            .settings
            .next_workday(self.shared.clock.now())
            .as_millisecond();
        let token = Uuid::new_v4().simple().to_string();
        let saved_token = token.clone();
        let count = self
            .shared
            .write(move |w| {
                let rules = w.rules()?;
                let mut moved = Vec::new();
                for facts in w.inbox_facts()? {
                    let waiting = facts.last.is_some() || facts.latest_approval.is_some();
                    if facts.triage.state != TriageStatus::Open
                        || facts.pending_approval.is_some()
                        || !waiting
                        || triage::is_over(&facts)
                        || triage::place(&facts, &rules).group == GroupKind::Rest
                    {
                        continue;
                    }
                    moved.push(DeferredRecord {
                        conversation_id: facts.conversation.id,
                        prev_state: TriageStatus::Open,
                        prev_snoozed_until: None,
                        set_until: until,
                    });
                }
                for item in &moved {
                    w.set_triage(
                        item.conversation_id,
                        TriageStatus::Snoozed,
                        Some(until),
                        now,
                    )?;
                }
                w.save_deferred(&saved_token, &moved, now)?;
                Ok(u32::try_from(moved.len()).unwrap_or(u32::MAX))
            })
            .await?;
        if count > 0 {
            self.shared.emit(CoreEvent::InboxChanged);
        }
        Ok(DeferResult {
            count,
            until: rfc3339(until),
            undo: token,
        })
    }

    /// Undoes a day close. Conversations that changed since stay as they
    /// are. An unknown or used token does nothing.
    pub async fn undo_defer(&self, token: &str) -> Result<()> {
        let token = token.to_owned();
        let now = self.shared.now_ms();
        let restored = self
            .shared
            .write(move |w| {
                let mut restored = 0u32;
                for item in w.take_deferred(&token)? {
                    if w.conversation(item.conversation_id)?.is_none() {
                        continue;
                    }
                    let triage = w.triage(item.conversation_id)?;
                    if triage.state == TriageStatus::Snoozed
                        && triage.snoozed_until == Some(item.set_until)
                    {
                        w.set_triage(
                            item.conversation_id,
                            item.prev_state,
                            item.prev_snoozed_until,
                            now,
                        )?;
                        restored += 1;
                    }
                }
                Ok(restored)
            })
            .await?;
        if restored > 0 {
            self.shared.emit(CoreEvent::InboxChanged);
        }
        tracing::debug!(restored, "day close undone");
        Ok(())
    }

    /// Saves a correction of the person as a rule: from now on, what comes
    /// from this person, conversation or mail domain goes to `target`.
    pub async fn add_rule(
        &self,
        conversation_id: &str,
        by: RuleBy,
        target: GroupKind,
    ) -> Result<()> {
        let id = parse_id(conversation_id, "conversation")?;
        let now = self.shared.now_ms();
        self.shared
            .write(move |w| {
                let facts = w
                    .conversation_facts(id)?
                    .ok_or_else(|| not_found("conversation", id))?;
                let person = facts
                    .last_incoming_author
                    .as_ref()
                    .or(facts.counterpart.as_ref());
                let (kind, value) = match by {
                    RuleBy::Person => (RuleMatch::Person, person.map(|p| p.remote_id.clone())),
                    RuleBy::Channel => (
                        RuleMatch::Channel,
                        Some(facts.conversation.remote_id.clone()),
                    ),
                    RuleBy::Domain => (
                        RuleMatch::Domain,
                        person
                            .and_then(|p| p.address.as_deref())
                            .and_then(|address| address.rsplit_once('@'))
                            .map(|(_, domain)| domain.to_lowercase()),
                    ),
                };
                let value = value.ok_or_else(|| {
                    CoreError::Invalid("this conversation has nothing to match".into())
                })?;
                let target = match target {
                    GroupKind::NeedsYou => RuleTarget::NeedsYou,
                    GroupKind::Agents => RuleTarget::Agents,
                    GroupKind::Rest => RuleTarget::Rest,
                };
                w.add_rule(
                    Some(facts.conversation.account_key),
                    kind,
                    &value,
                    target,
                    now,
                )?;
                Ok(())
            })
            .await?;
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// Wakes snoozed conversations whose time came, expires approvals and
    /// follows the moment of the day. The inbox runs it periodically when
    /// [`InboxConfig::housekeeping_every`] is set. Returns whether
    /// something changed.
    pub async fn housekeeping(&self) -> Result<bool> {
        self.shared.housekeeping().await
    }

    /// The moment of the day now: the override if there is one, otherwise
    /// the clock and the working hours.
    pub fn moment(&self) -> Moment {
        self.shared.moment()
    }

    /// Forces a moment of the day, or follows the clock again with `None`.
    /// For development and demonstrations.
    pub async fn set_moment_override(&self, moment: Option<Moment>) -> Result<()> {
        *lock(&self.shared.moment_override) = moment;
        *lock(&self.shared.last_moment) = Some(self.moment());
        self.shared.emit(CoreEvent::InboxChanged);
        Ok(())
    }

    /// The settings the inbox runs with.
    pub fn settings(&self) -> &Settings {
        &self.shared.settings
    }

    /// Events of the inbox. The views fetch what they show again when one
    /// arrives.
    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.shared.events.subscribe()
    }
}
