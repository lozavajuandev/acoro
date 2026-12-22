// SPDX-License-Identifier: GPL-3.0-or-later

//! The fictional sources: what they hold, how they fail, and the connectors
//! that talk to them.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use acoro_core::{AccountSpec, BoxFuture, Connector, CoreLink, RpcResult, SourceKind};
use acoro_protocol::{
    AgentState, ApprovalDecision, ApprovalOutcome, ApprovalRequest, ApprovalResolved,
    ApprovalRespondParams, ArchiveParams, Capabilities, ConnectionStatus, ConnectorInfo,
    ConversationKind, ConversationUpsert, DedupeMode, DoneAction, Empty, Event, InitializeParams,
    InitializeResult, MarkReadParams, MessageLookupParams, MessageLookupResult, MessageSendParams,
    MessageSendResult, MessageUpsert, PROTOCOL_VERSION, RpcError, StatusChangedParams,
    SyncEventsParams, SyncStartParams, codes,
};
use jiff::{SignedDuration, Timestamp};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::day::{self, ME_NAME, ids};
use crate::rng::Rng;

/// How often a waiting connector looks for news, besides being woken.
const POLL: Duration = Duration::from_millis(100);

/// One of the four fictional accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FakeAccount {
    /// A Mattermost server: native dedupe, *Done* marks read.
    Mattermost,
    /// A mailbox: dedupe by lookup, *Done* archives.
    Mail,
    /// WhatsApp: native dedupe, *Done* only in the inbox.
    Whatsapp,
    /// Coding agents with approvals: no dedupe, *Done* only in the inbox.
    Agents,
}

impl FakeAccount {
    /// The four accounts, in the order of the mockup.
    pub const ALL: [FakeAccount; 4] = [
        FakeAccount::Mattermost,
        FakeAccount::Mail,
        FakeAccount::Whatsapp,
        FakeAccount::Agents,
    ];

    fn index(self) -> usize {
        match self {
            FakeAccount::Mattermost => 0,
            FakeAccount::Mail => 1,
            FakeAccount::Whatsapp => 2,
            FakeAccount::Agents => 3,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            FakeAccount::Mattermost => "mm",
            FakeAccount::Mail => "mail",
            FakeAccount::Whatsapp => "wa",
            FakeAccount::Agents => "ag",
        }
    }

    /// Public id of the account.
    pub fn id(self) -> &'static str {
        match self {
            FakeAccount::Mattermost => "fake-mattermost",
            FakeAccount::Mail => "fake-mail",
            FakeAccount::Whatsapp => "fake-whatsapp",
            FakeAccount::Agents => "fake-agents",
        }
    }

    /// Name shown to the person.
    pub fn name(self) -> &'static str {
        match self {
            FakeAccount::Mattermost => "Mattermost",
            FakeAccount::Mail => "Correo",
            FakeAccount::Whatsapp => "WhatsApp",
            FakeAccount::Agents => "Agentes",
        }
    }

    /// Kind of source.
    pub fn source(self) -> SourceKind {
        match self {
            FakeAccount::Mattermost => SourceKind::Mattermost,
            FakeAccount::Mail => SourceKind::Mail,
            FakeAccount::Whatsapp => SourceKind::Whatsapp,
            FakeAccount::Agents => SourceKind::Agent,
        }
    }

    /// The account, ready for [`acoro_core::Inbox::register_account`].
    pub fn spec(self) -> AccountSpec {
        AccountSpec {
            id: self.id().into(),
            source: self.source(),
            name: self.name().into(),
        }
    }

    /// What its connector declares.
    pub fn capabilities(self) -> Capabilities {
        let base = Capabilities {
            send_messages: true,
            ..Default::default()
        };
        match self {
            FakeAccount::Mattermost => Capabilities {
                threads: true,
                reactions: true,
                edit: true,
                delete: true,
                attachments: true,
                mark_read: true,
                done_action: DoneAction::MarkRead,
                send_dedupe: DedupeMode::Native,
                ..base
            },
            FakeAccount::Mail => Capabilities {
                attachments: true,
                mark_read: true,
                archive: true,
                done_action: DoneAction::Archive,
                send_dedupe: DedupeMode::Lookup,
                ..base
            },
            FakeAccount::Whatsapp => Capabilities {
                reactions: true,
                edit: true,
                delete: true,
                attachments: true,
                mark_read: true,
                done_action: DoneAction::None,
                send_dedupe: DedupeMode::Native,
                ..base
            },
            FakeAccount::Agents => Capabilities {
                approvals: true,
                done_action: DoneAction::None,
                send_dedupe: DedupeMode::None,
                ..base
            },
        }
    }
}

/// How the sources deliver their news.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Faults {
    /// Events per `sync/events` batch.
    pub batch_size: usize,
    /// Repeat some events inside a batch, and deliver some batches twice.
    pub duplicates: bool,
    /// Shuffle the events of every batch: a message can come before its
    /// conversation, an edit before its message.
    pub reorder: bool,
}

impl Default for Faults {
    fn default() -> Faults {
        Faults {
            batch_size: 50,
            duplicates: false,
            reorder: false,
        }
    }
}

/// How the next `message/send` or `approval/respond` of an account fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendFault {
    /// The connection drops before anything leaves: `not connected`, and the
    /// account goes offline.
    CutBeforeDelivery,
    /// The connection drops after the source accepted it: `outcome unknown`,
    /// and the account goes offline.
    CutAfterDelivery,
    /// The source accepted it, but the answer was lost: `outcome unknown`.
    LostResult,
    /// The request was lost on the way: `outcome unknown`, nothing arrived.
    LostRequest,
    /// The source refuses it.
    Refused,
    /// The source accepts it and the call never returns, as when the app
    /// dies in the middle of a send.
    Hang,
}

/// A call the app made to a fictional connector.
#[derive(Debug, Clone, PartialEq)]
pub enum FakeCall {
    /// `initialize`.
    Initialize {
        /// The account.
        account: FakeAccount,
    },
    /// `sync/start`.
    SyncStart {
        /// The account.
        account: FakeAccount,
        /// The cursor the app saved.
        cursor: Option<String>,
    },
    /// `message/send`.
    Send {
        /// The account.
        account: FakeAccount,
        /// What was asked.
        params: MessageSendParams,
    },
    /// `message/lookup`.
    Lookup {
        /// The account.
        account: FakeAccount,
        /// What was asked.
        params: MessageLookupParams,
    },
    /// `conversation/markRead`.
    MarkRead {
        /// The account.
        account: FakeAccount,
        /// What was asked.
        params: MarkReadParams,
    },
    /// `conversation/archive`.
    Archive {
        /// The account.
        account: FakeAccount,
        /// What was asked.
        params: ArchiveParams,
    },
    /// `approval/respond`.
    RespondApproval {
        /// The account.
        account: FakeAccount,
        /// What was asked.
        params: ApprovalRespondParams,
    },
}

impl FakeCall {
    /// The account called.
    pub fn account(&self) -> FakeAccount {
        match self {
            FakeCall::Initialize { account }
            | FakeCall::SyncStart { account, .. }
            | FakeCall::Send { account, .. }
            | FakeCall::Lookup { account, .. }
            | FakeCall::MarkRead { account, .. }
            | FakeCall::Archive { account, .. }
            | FakeCall::RespondApproval { account, .. } => *account,
        }
    }
}

/// A message from the app that reached a fictional source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    /// Conversation at the source.
    pub conversation_id: String,
    /// The app's id for it.
    pub client_id: String,
    /// The source's id for it.
    pub remote_id: String,
    /// Its text.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ApprovalState {
    Pending,
    AnsweredByApp { client_id: String },
    AnsweredElsewhere,
    Expired,
}

#[derive(Debug, Clone)]
struct Approval {
    account: FakeAccount,
    conversation_id: String,
    expires_at: Option<i64>,
    state: ApprovalState,
}

#[derive(Default)]
struct Source {
    log: Vec<Event>,
    conversations: HashMap<String, ConversationUpsert>,
    online: bool,
    sent: Vec<SentMessage>,
    by_client: HashMap<String, MessageSendResult>,
    faults: VecDeque<SendFault>,
    forget_cursor: bool,
    held: bool,
    acked: Option<usize>,
    pumps: Vec<Arc<Notify>>,
}

impl Source {
    fn push(&mut self, event: Event) {
        if let Event::ConversationUpsert(conversation) = &event {
            self.conversations
                .insert(conversation.conversation_id.clone(), conversation.clone());
        }
        self.log.push(event);
    }
}

struct State {
    rng: Rng,
    faults: Faults,
    sources: [Source; 4],
    approvals: HashMap<String, Approval>,
    calls: Vec<FakeCall>,
    counter: u64,
}

type Observer = Arc<dyn Fn(&FakeCall) + Send + Sync>;

struct Inner {
    state: Mutex<State>,
    observer: Mutex<Option<Observer>>,
    anchor: Timestamp,
    started: Instant,
}

/// The four fictional sources and their history, shared by their
/// connectors. It outlives an inbox, so a test can drop the inbox, open the
/// same database again and find the sources as they were.
#[derive(Clone)]
pub struct FakeWorld {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for FakeWorld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeWorld")
            .field("anchor", &self.inner.anchor)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A batch ready for `sync/events`.
struct Batch {
    events: Vec<Event>,
    end: usize,
    twice: bool,
}

impl FakeWorld {
    /// The fictional workday of the mockup as of `anchor`: the newest
    /// message is two minutes old. The same seed gives the same faults.
    pub fn new(seed: u64, anchor: Timestamp) -> FakeWorld {
        let now = anchor.as_millisecond();
        let sources = FakeAccount::ALL.map(|account| {
            let mut source = Source {
                online: true,
                ..Source::default()
            };
            for event in day::workday(account, now) {
                source.push(event);
            }
            source
        });
        let mut approvals = HashMap::new();
        approvals.insert(
            ids::PUSH.to_owned(),
            Approval {
                account: FakeAccount::Agents,
                conversation_id: ids::COBRO.to_owned(),
                expires_at: None,
                state: ApprovalState::Pending,
            },
        );
        FakeWorld {
            inner: Arc::new(Inner {
                state: Mutex::new(State {
                    rng: Rng::new(seed),
                    faults: Faults::default(),
                    sources,
                    approvals,
                    calls: Vec::new(),
                    counter: 0,
                }),
                observer: Mutex::new(None),
                anchor,
                started: Instant::now(),
            }),
        }
    }

    /// The moment the fictional day was written for.
    pub fn anchor(&self) -> Timestamp {
        self.inner.anchor
    }

    /// Time at the sources: the anchor plus the real time since the world
    /// was made.
    pub fn now_ms(&self) -> i64 {
        let elapsed = i64::try_from(self.inner.started.elapsed().as_millis()).unwrap_or(i64::MAX);
        self.inner.anchor.as_millisecond().saturating_add(elapsed)
    }

    /// The connector of one account.
    pub fn connector(&self, account: FakeAccount) -> Arc<FakeConnector> {
        Arc::new(FakeConnector {
            world: self.clone(),
            account,
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.inner.state)
    }

    fn wake(&self, account: FakeAccount) {
        for pump in &self.state().sources[account.index()].pumps {
            pump.notify_one();
        }
    }

    fn observe(&self, call: FakeCall) {
        self.state().calls.push(call.clone());
        let observer = lock(&self.inner.observer).clone();
        if let Some(observer) = observer {
            observer(&call);
        }
    }

    /// Changes how the sources deliver their news.
    pub fn set_faults(&self, faults: Faults) {
        self.state().faults = faults;
    }

    /// Takes an account offline or back online. Its connector says so with
    /// `status/changed`.
    pub fn set_online(&self, account: FakeAccount, online: bool) {
        self.state().sources[account.index()].online = online;
        self.wake(account);
    }

    /// Whether an account is online.
    pub fn is_online(&self, account: FakeAccount) -> bool {
        self.state().sources[account.index()].online
    }

    /// Holds back the news of an account, as a slow connection would: the
    /// source keeps working and answering calls, but none of its events
    /// reach the app until it is released.
    pub fn hold_sync(&self, account: FakeAccount, held: bool) {
        self.state().sources[account.index()].held = held;
        self.wake(account);
    }

    /// Makes the next `message/send` or `approval/respond` of an account fail.
    pub fn fail_next(&self, account: FakeAccount, fault: SendFault) {
        self.state().sources[account.index()]
            .faults
            .push_back(fault);
    }

    /// The next `sync/start` of the account ignores the app's cursor and
    /// sends the whole history again, as a source that lost its place.
    pub fn forget_cursor(&self, account: FakeAccount) {
        self.state().sources[account.index()].forget_cursor = true;
    }

    /// Adds an event to the history of an account.
    pub fn inject(&self, account: FakeAccount, event: Event) {
        self.state().sources[account.index()].push(event);
        self.wake(account);
    }

    /// Someone writes in a conversation. Returns the message's remote id.
    pub fn new_message(
        &self,
        account: FakeAccount,
        conversation_id: &str,
        author: &str,
        author_name: &str,
        text: &str,
    ) -> String {
        let remote_id = {
            let mut state = self.state();
            state.counter += 1;
            format!("{}-new-{}", account.prefix(), state.counter)
        };
        let mut message = day::message(
            conversation_id,
            &remote_id,
            author,
            author_name,
            self.now_ms(),
            text,
        );
        if account == FakeAccount::Mail {
            message = day::mail_to_me(message);
        }
        self.inject(account, Event::MessageUpsert(message));
        remote_id
    }

    /// Changes what the source says about a conversation of the workday.
    pub fn update_conversation(
        &self,
        account: FakeAccount,
        conversation_id: &str,
        change: impl FnOnce(&mut ConversationUpsert),
    ) {
        let updated = {
            let state = self.state();
            state.sources[account.index()]
                .conversations
                .get(conversation_id)
                .cloned()
        };
        if let Some(mut conversation) = updated {
            change(&mut conversation);
            self.inject(account, Event::ConversationUpsert(conversation));
        }
    }

    /// An agent asks for permission in the Claude Code session.
    pub fn request_approval(
        &self,
        approval_id: &str,
        command: &str,
        expires_in: Option<SignedDuration>,
    ) {
        let now = self.now_ms();
        let expires_at = expires_in
            .map(|span| now.saturating_add(i64::try_from(span.as_millis()).unwrap_or(i64::MAX)));
        self.state().approvals.insert(
            approval_id.to_owned(),
            Approval {
                account: FakeAccount::Agents,
                conversation_id: ids::COBRO.to_owned(),
                expires_at,
                state: ApprovalState::Pending,
            },
        );
        self.inject(
            FakeAccount::Agents,
            Event::ApprovalRequest(ApprovalRequest {
                approval_id: approval_id.into(),
                conversation_id: ids::COBRO.into(),
                agent: "Claude Code".into(),
                command: command.into(),
                cwd: "~/proyectos/tienda-web".into(),
                requested_at: day::rfc3339(now),
                expires_at: expires_at.map(day::rfc3339),
                description: None,
            }),
        );
    }

    fn close_approval(
        &self,
        approval_id: &str,
        state: ApprovalState,
        outcome: ApprovalOutcome,
        announce: bool,
    ) {
        let account = {
            let mut world = self.state();
            let Some(approval) = world.approvals.get_mut(approval_id) else {
                return;
            };
            approval.state = state;
            approval.account
        };
        if announce {
            self.inject(
                account,
                Event::ApprovalResolved(ApprovalResolved {
                    approval_id: approval_id.into(),
                    outcome,
                    resolved_at: Some(day::rfc3339(self.now_ms())),
                }),
            );
        }
    }

    /// The request expires at the source. With `announce`, the source tells
    /// the app; otherwise the app learns when it tries to answer.
    pub fn expire_approval(&self, approval_id: &str, announce: bool) {
        self.close_approval(
            approval_id,
            ApprovalState::Expired,
            ApprovalOutcome::Expired,
            announce,
        );
    }

    /// The person answers the request somewhere else, such as the terminal.
    /// With `announce`, the source tells the app.
    pub fn answer_elsewhere(&self, approval_id: &str, announce: bool) {
        self.close_approval(
            approval_id,
            ApprovalState::AnsweredElsewhere,
            ApprovalOutcome::Approved,
            announce,
        );
    }

    /// Every call the app made, oldest first.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.state().calls.clone()
    }

    /// Messages from the app that reached the source of an account.
    pub fn sent(&self, account: FakeAccount) -> Vec<SentMessage> {
        self.state().sources[account.index()].sent.clone()
    }

    /// Number of events in the history of an account.
    pub fn history_len(&self, account: FakeAccount) -> usize {
        self.state().sources[account.index()].log.len()
    }

    /// Calls `observer` at the start of every call from the app, before the
    /// fictional source does anything.
    pub fn on_call(&self, observer: impl Fn(&FakeCall) + Send + Sync + 'static) {
        *lock(&self.inner.observer) = Some(Arc::new(observer));
    }

    /// Brings a new fictional message every `every`, in turn from the
    /// accounts of the workday. It stops when the world is dropped.
    pub fn start_live(&self, every: Duration) -> JoinHandle<()> {
        let weak: Weak<Inner> = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(every);
            ticks.tick().await;
            loop {
                ticks.tick().await;
                let Some(inner) = weak.upgrade() else { return };
                FakeWorld { inner }.live_message();
            }
        })
    }

    /// Adds the next message of live mode now. Returns its remote id.
    pub fn live_message(&self) -> String {
        let (live, remote_id) = {
            let mut state = self.state();
            state.counter += 1;
            let pick = state.rng.below(day::LIVE.len());
            let live = &day::LIVE[pick];
            let remote_id = format!(
                "{}-live-{}-{}",
                live.account.prefix(),
                self.inner.anchor.as_millisecond(),
                state.counter
            );
            (live, remote_id)
        };
        let mut message = day::message(
            live.conversation,
            &remote_id,
            live.author,
            live.author_name,
            self.now_ms(),
            live.text,
        );
        message.mentions_me = live.mentions_me;
        if live.account == FakeAccount::Mail {
            message = day::mail_to_me(message);
        }
        self.inject(live.account, Event::MessageUpsert(message));
        remote_id
    }

    fn start_position(&self, account: FakeAccount, cursor: Option<&str>) -> usize {
        let mut state = self.state();
        let source = &mut state.sources[account.index()];
        let start = if std::mem::take(&mut source.forget_cursor) {
            0
        } else {
            cursor
                .and_then(|cursor| cursor.parse::<usize>().ok())
                .unwrap_or(0)
                .min(source.log.len())
        };
        source.acked = Some(start);
        start
    }

    fn set_acked(&self, account: FakeAccount, position: usize) {
        self.state().sources[account.index()].acked = Some(position);
    }

    /// Whether the app saved the whole history of an account: its last
    /// `sync/events` acknowledged everything the source has.
    pub fn caught_up(&self, account: FakeAccount) -> bool {
        let state = self.state();
        let source = &state.sources[account.index()];
        !source.held && source.acked == Some(source.log.len())
    }

    fn add_pump(&self, account: FakeAccount) -> Arc<Notify> {
        let wake = Arc::new(Notify::new());
        self.state().sources[account.index()]
            .pumps
            .push(Arc::clone(&wake));
        wake
    }

    fn remove_pump(&self, account: FakeAccount, wake: &Arc<Notify>) {
        self.state().sources[account.index()]
            .pumps
            .retain(|pump| !Arc::ptr_eq(pump, wake));
    }

    fn batch(&self, account: FakeAccount, position: usize) -> Option<Batch> {
        let mut state = self.state();
        let faults = state.faults;
        let source = &state.sources[account.index()];
        if source.held {
            return None;
        }
        let log = &source.log;
        let start = position.min(log.len());
        if start >= log.len() {
            return None;
        }
        let end = (start + faults.batch_size.max(1)).min(log.len());
        let mut events = log[start..end].to_vec();
        let mut twice = false;
        if faults.duplicates {
            let mut copies = Vec::new();
            for event in &events {
                if state.rng.one_in(3) {
                    copies.push(event.clone());
                }
            }
            events.extend(copies);
            twice = state.rng.one_in(3);
        }
        if faults.reorder {
            state.rng.shuffle(&mut events);
        }
        Some(Batch { events, end, twice })
    }

    /// Accepts a message at the source: it gets an id, and the source
    /// echoes it back in its history.
    fn accept(
        &self,
        state: &mut State,
        account: FakeAccount,
        params: &MessageSendParams,
    ) -> MessageSendResult {
        state.counter += 1;
        let remote_id = format!("{}-sent-{}", account.prefix(), state.counter);
        let sent_at = day::rfc3339(self.now_ms());
        let result = MessageSendResult {
            remote_id: remote_id.clone(),
            sent_at: sent_at.clone(),
        };
        let keeps_client_id = account.capabilities().send_dedupe != DedupeMode::None;
        let source = &mut state.sources[account.index()];
        source
            .by_client
            .insert(params.client_id.clone(), result.clone());
        source.sent.push(SentMessage {
            conversation_id: params.conversation_id.clone(),
            client_id: params.client_id.clone(),
            remote_id: remote_id.clone(),
            text: params.body.text.clone(),
        });
        let mut echo = day::message(
            &params.conversation_id,
            &remote_id,
            day::me(account),
            ME_NAME,
            0,
            &params.body.text,
        );
        echo.sent_at = sent_at;
        echo.from_me = true;
        echo.body = params.body.clone();
        echo.reply_to.clone_from(&params.reply_to);
        echo.client_id = keeps_client_id.then(|| params.client_id.clone());
        source.push(Event::MessageUpsert(echo));
        result
    }

    async fn send(
        &self,
        account: FakeAccount,
        params: MessageSendParams,
    ) -> RpcResult<MessageSendResult> {
        self.observe(FakeCall::Send {
            account,
            params: params.clone(),
        });
        let (result, hang) = {
            let mut state = self.state();
            let source = &mut state.sources[account.index()];
            if !source.online {
                return Err(RpcError::not_connected());
            }
            if account.capabilities().send_dedupe == DedupeMode::Native
                && let Some(done) = source.by_client.get(&params.client_id)
            {
                return Ok(done.clone());
            }
            let fault = source.faults.pop_front();
            match fault {
                None => (Ok(self.accept(&mut state, account, &params)), false),
                Some(SendFault::CutBeforeDelivery) => {
                    state.sources[account.index()].online = false;
                    (Err(RpcError::not_connected()), false)
                }
                Some(SendFault::CutAfterDelivery) => {
                    self.accept(&mut state, account, &params);
                    state.sources[account.index()].online = false;
                    (
                        Err(RpcError::outcome_unknown("the connection dropped")),
                        false,
                    )
                }
                Some(SendFault::LostResult) => {
                    self.accept(&mut state, account, &params);
                    (Err(RpcError::outcome_unknown("the answer was lost")), false)
                }
                Some(SendFault::LostRequest) => (
                    Err(RpcError::outcome_unknown("the request was lost")),
                    false,
                ),
                Some(SendFault::Refused) => (
                    Err(RpcError::new(
                        codes::REJECTED,
                        "the source refused the message",
                    )),
                    false,
                ),
                Some(SendFault::Hang) => (Ok(self.accept(&mut state, account, &params)), true),
            }
        };
        self.wake(account);
        if hang {
            std::future::pending::<()>().await;
        }
        result
    }

    fn lookup(
        &self,
        account: FakeAccount,
        params: MessageLookupParams,
    ) -> RpcResult<MessageLookupResult> {
        self.observe(FakeCall::Lookup {
            account,
            params: params.clone(),
        });
        let state = self.state();
        let source = &state.sources[account.index()];
        if !source.online {
            return Err(RpcError::not_connected());
        }
        Ok(match source.by_client.get(&params.client_id) {
            Some(found) => MessageLookupResult {
                found: true,
                remote_id: Some(found.remote_id.clone()),
                sent_at: Some(found.sent_at.clone()),
            },
            None => MessageLookupResult {
                found: false,
                remote_id: None,
                sent_at: None,
            },
        })
    }

    fn mark_read(&self, account: FakeAccount, params: MarkReadParams) -> RpcResult<Empty> {
        self.observe(FakeCall::MarkRead { account, params });
        if !self.is_online(account) {
            return Err(RpcError::not_connected());
        }
        Ok(Empty {})
    }

    fn archive(&self, account: FakeAccount, params: ArchiveParams) -> RpcResult<Empty> {
        self.observe(FakeCall::Archive {
            account,
            params: params.clone(),
        });
        if !self.is_online(account) {
            return Err(RpcError::not_connected());
        }
        self.update_conversation(account, &params.conversation_id, |conversation| {
            conversation.archived = Some(params.archived);
        });
        Ok(Empty {})
    }

    async fn respond_approval(
        &self,
        account: FakeAccount,
        params: ApprovalRespondParams,
    ) -> RpcResult<Empty> {
        self.observe(FakeCall::RespondApproval {
            account,
            params: params.clone(),
        });
        let now = self.now_ms();
        let (result, hang, resolved, session) = {
            let mut guard = self.state();
            let state: &mut State = &mut guard;
            let source = &mut state.sources[account.index()];
            if !source.online {
                return Err(RpcError::not_connected());
            }
            let Some(approval) = state.approvals.get_mut(&params.approval_id) else {
                return Err(RpcError::new(codes::NOT_FOUND, "no such request"));
            };
            match &approval.state {
                ApprovalState::AnsweredByApp { client_id } if *client_id == params.client_id => {
                    // The same answer again, after its result was lost.
                    return Ok(Empty {});
                }
                ApprovalState::AnsweredByApp { .. } | ApprovalState::AnsweredElsewhere => {
                    return Err(already_answered());
                }
                ApprovalState::Expired => return Err(expired()),
                ApprovalState::Pending => {}
            }
            if approval.expires_at.is_some_and(|at| at <= now) {
                approval.state = ApprovalState::Expired;
                return Err(expired());
            }
            let fault = source.faults.pop_front();
            let arrives = !matches!(
                fault,
                Some(SendFault::CutBeforeDelivery | SendFault::LostRequest | SendFault::Refused)
            );
            if arrives {
                approval.state = ApprovalState::AnsweredByApp {
                    client_id: params.client_id.clone(),
                };
            }
            if matches!(
                fault,
                Some(SendFault::CutBeforeDelivery | SendFault::CutAfterDelivery)
            ) {
                source.online = false;
            }
            let result = match fault {
                None | Some(SendFault::Hang) => Ok(Empty {}),
                Some(SendFault::CutBeforeDelivery) => Err(RpcError::not_connected()),
                Some(SendFault::CutAfterDelivery) => {
                    Err(RpcError::outcome_unknown("the connection dropped"))
                }
                Some(SendFault::LostResult) => {
                    Err(RpcError::outcome_unknown("the answer was lost"))
                }
                Some(SendFault::LostRequest) => {
                    Err(RpcError::outcome_unknown("the request was lost"))
                }
                Some(SendFault::Refused) => Err(RpcError::new(
                    codes::REJECTED,
                    "the agent refused the answer",
                )),
            };
            let resolved = arrives.then(|| ApprovalResolved {
                approval_id: params.approval_id.clone(),
                outcome: match params.decision {
                    ApprovalDecision::Once => ApprovalOutcome::Approved,
                    ApprovalDecision::Reject => ApprovalOutcome::Rejected,
                },
                resolved_at: Some(day::rfc3339(now)),
            });
            let session = (arrives && params.decision == ApprovalDecision::Once)
                .then(|| approval.conversation_id.clone());
            (result, fault == Some(SendFault::Hang), resolved, session)
        };
        if let Some(resolved) = resolved {
            self.inject(account, Event::ApprovalResolved(resolved));
        }
        if let Some(session) = session {
            // Allowed: the agent goes back to work.
            self.update_conversation(account, &session, |conversation| {
                conversation.agent_state = Some(AgentState::Working);
            });
        }
        self.wake(account);
        if hang {
            std::future::pending::<()>().await;
        }
        result
    }
}

fn already_answered() -> RpcError {
    RpcError::new(
        codes::APPROVAL_ALREADY_ANSWERED,
        "the request was already answered",
    )
}

fn expired() -> RpcError {
    RpcError::new(codes::APPROVAL_EXPIRED, "the request expired")
}

/// Sends the history of an account to the app, a batch at a time, and
/// waits for more. It stops when the link closes.
async fn pump(
    world: FakeWorld,
    account: FakeAccount,
    link: CoreLink,
    start: usize,
    wake: Arc<Notify>,
) {
    let mut position = start;
    let mut announced = None;
    loop {
        if link.is_closed() {
            world.remove_pump(account, &wake);
            return;
        }
        let online = world.is_online(account);
        if announced != Some(online) {
            link.status_changed(StatusChangedParams {
                status: if online {
                    ConnectionStatus::Connected
                } else {
                    ConnectionStatus::Offline
                },
                message: None,
                retry_at: None,
            })
            .await;
            announced = Some(online);
        }
        let batch = if online {
            world.batch(account, position)
        } else {
            None
        };
        let Some(batch) = batch else {
            tokio::select! {
                () = wake.notified() => {}
                () = tokio::time::sleep(POLL) => {}
            }
            continue;
        };
        let params = SyncEventsParams {
            cursor: batch.end.to_string(),
            events: batch.events,
        };
        match link.sync_events(params.clone()).await {
            Ok(saved) => {
                position = saved.cursor.parse().unwrap_or(batch.end);
                world.set_acked(account, position);
                if batch.twice {
                    // Delivered again, as after a lost acknowledgement.
                    let _ = link.sync_events(params).await;
                }
            }
            Err(error) => {
                if link.is_closed() {
                    world.remove_pump(account, &wake);
                    return;
                }
                tracing::debug!(code = error.code, account = account.id(), "batch refused");
                tokio::time::sleep(POLL).await;
            }
        }
    }
}

/// The connector of one fictional account.
#[derive(Debug)]
pub struct FakeConnector {
    world: FakeWorld,
    account: FakeAccount,
}

impl FakeConnector {
    /// Its account.
    pub fn account(&self) -> FakeAccount {
        self.account
    }

    /// The world it belongs to.
    pub fn world(&self) -> &FakeWorld {
        &self.world
    }
}

impl Connector for FakeConnector {
    fn initialize(&self, params: InitializeParams) -> BoxFuture<'_, RpcResult<InitializeResult>> {
        let _ = params;
        self.world.observe(FakeCall::Initialize {
            account: self.account,
        });
        let result = InitializeResult {
            protocol_version: PROTOCOL_VERSION,
            connector: ConnectorInfo {
                id: format!("org.acoro.fake.{}", self.account.prefix()),
                name: format!("{} (ficticio)", self.account.name()),
                version: env!("CARGO_PKG_VERSION").into(),
            },
            capabilities: self.account.capabilities(),
        };
        Box::pin(async move { Ok(result) })
    }

    fn sync_start(
        &self,
        params: SyncStartParams,
        link: CoreLink,
    ) -> BoxFuture<'_, RpcResult<Empty>> {
        self.world.observe(FakeCall::SyncStart {
            account: self.account,
            cursor: params.cursor.clone(),
        });
        let start = self
            .world
            .start_position(self.account, params.cursor.as_deref());
        let wake = self.world.add_pump(self.account);
        let (world, account) = (self.world.clone(), self.account);
        Box::pin(async move {
            tokio::spawn(pump(world, account, link, start, wake));
            Ok(Empty {})
        })
    }

    fn send(&self, params: MessageSendParams) -> BoxFuture<'_, RpcResult<MessageSendResult>> {
        Box::pin(self.world.send(self.account, params))
    }

    fn lookup(&self, params: MessageLookupParams) -> BoxFuture<'_, RpcResult<MessageLookupResult>> {
        let result = self.world.lookup(self.account, params);
        Box::pin(async move { result })
    }

    fn mark_read(&self, params: MarkReadParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let result = self.world.mark_read(self.account, params);
        Box::pin(async move { result })
    }

    fn archive(&self, params: ArchiveParams) -> BoxFuture<'_, RpcResult<Empty>> {
        let result = self.world.archive(self.account, params);
        Box::pin(async move { result })
    }

    fn respond_approval(&self, params: ApprovalRespondParams) -> BoxFuture<'_, RpcResult<Empty>> {
        Box::pin(self.world.respond_approval(self.account, params))
    }
}

/// A conversation with only its id, kind and title, for tests that build
/// their own events.
pub fn conversation(id: &str, kind: ConversationKind, title: &str) -> ConversationUpsert {
    day::conversation(id, kind, title)
}

/// An incoming message, for tests that build their own events.
pub fn incoming(
    conversation_id: &str,
    remote_id: &str,
    author: &str,
    author_name: &str,
    sent_at: Timestamp,
    body: &str,
) -> MessageUpsert {
    day::message(
        conversation_id,
        remote_id,
        author,
        author_name,
        sent_at.as_millisecond(),
        body,
    )
}

#[cfg(test)]
mod tests {
    use acoro_protocol::{Body, codes};

    use super::*;

    fn world() -> FakeWorld {
        FakeWorld::new(5, "2026-12-18T20:24:00Z".parse().expect("a time"))
    }

    fn send_params(conversation: &str, client_id: &str) -> MessageSendParams {
        MessageSendParams {
            conversation_id: conversation.into(),
            client_id: client_id.into(),
            reply_to: None,
            body: Body::markdown("Recibido."),
            attachments: Vec::new(),
        }
    }

    fn answer(client_id: &str) -> ApprovalRespondParams {
        ApprovalRespondParams {
            approval_id: ids::PUSH.into(),
            decision: ApprovalDecision::Once,
            client_id: client_id.into(),
        }
    }

    #[test]
    fn the_same_seed_delivers_the_same_batches() {
        let faults = Faults {
            batch_size: 4,
            duplicates: true,
            reorder: true,
        };
        let batches = |world: &FakeWorld| {
            world.set_faults(faults);
            let mut all = Vec::new();
            for account in FakeAccount::ALL {
                let mut position = 0;
                while let Some(batch) = world.batch(account, position) {
                    position = batch.end;
                    all.push((batch.events, batch.twice));
                }
            }
            all
        };
        let first = batches(&world());
        assert_eq!(first, batches(&world()));
        let plain: usize = FakeAccount::ALL
            .into_iter()
            .map(|account| world().history_len(account))
            .sum();
        let delivered: usize = first.iter().map(|(events, _)| events.len()).sum();
        assert!(delivered > plain, "some events come twice");
    }

    #[test]
    fn the_workday_has_every_source_and_an_approval() {
        let world = world();
        for account in FakeAccount::ALL {
            assert!(world.history_len(account) > 3, "{account:?}");
        }
        let state = world.state();
        let agents = &state.sources[FakeAccount::Agents.index()].log;
        assert!(agents.iter().any(|event| matches!(event,
            Event::ApprovalRequest(request) if request.approval_id == ids::PUSH)));
    }

    #[tokio::test]
    async fn a_source_with_native_dedupe_keeps_one_copy() {
        let world = world();
        let first = world
            .send(FakeAccount::Mattermost, send_params(ids::DISENO, "c-1"))
            .await
            .expect("sent");
        let again = world
            .send(FakeAccount::Mattermost, send_params(ids::DISENO, "c-1"))
            .await
            .expect("sent");
        assert_eq!(first, again);
        assert_eq!(world.sent(FakeAccount::Mattermost).len(), 1);

        // Mail does not: it can only be asked.
        world
            .send(FakeAccount::Mail, send_params(ids::CONTRATO, "c-2"))
            .await
            .expect("sent");
        world
            .send(FakeAccount::Mail, send_params(ids::CONTRATO, "c-2"))
            .await
            .expect("sent");
        assert_eq!(world.sent(FakeAccount::Mail).len(), 2);
        let found = world
            .lookup(
                FakeAccount::Mail,
                MessageLookupParams {
                    conversation_id: ids::CONTRATO.into(),
                    client_id: "c-2".into(),
                    body: Body::markdown("Recibido."),
                    since: "2026-12-18T20:00:00Z".into(),
                },
            )
            .expect("looked up");
        assert!(found.found);
    }

    #[tokio::test]
    async fn send_faults_happen_once_and_in_order() {
        let world = world();
        world.fail_next(FakeAccount::Whatsapp, SendFault::LostRequest);
        world.fail_next(FakeAccount::Whatsapp, SendFault::CutAfterDelivery);
        let lost = world
            .send(FakeAccount::Whatsapp, send_params(ids::CAMILA, "c-1"))
            .await
            .expect_err("lost");
        assert_eq!(lost.code, codes::OUTCOME_UNKNOWN);
        assert!(world.sent(FakeAccount::Whatsapp).is_empty());
        let cut = world
            .send(FakeAccount::Whatsapp, send_params(ids::CAMILA, "c-2"))
            .await
            .expect_err("cut");
        assert_eq!(cut.code, codes::OUTCOME_UNKNOWN);
        assert_eq!(world.sent(FakeAccount::Whatsapp).len(), 1);
        assert!(!world.is_online(FakeAccount::Whatsapp));
        let offline = world
            .send(FakeAccount::Whatsapp, send_params(ids::CAMILA, "c-3"))
            .await
            .expect_err("offline");
        assert_eq!(offline.code, codes::NOT_CONNECTED);
        world.set_online(FakeAccount::Whatsapp, true);
        world
            .send(FakeAccount::Whatsapp, send_params(ids::CAMILA, "c-3"))
            .await
            .expect("sent");
        assert_eq!(world.sent(FakeAccount::Whatsapp).len(), 2);
    }

    #[tokio::test]
    async fn an_approval_is_answered_once() {
        let world = world();
        world
            .respond_approval(FakeAccount::Agents, answer("a-1"))
            .await
            .expect("answered");
        // The same answer again, after a lost result, is fine.
        world
            .respond_approval(FakeAccount::Agents, answer("a-1"))
            .await
            .expect("the same answer");
        let other = world
            .respond_approval(FakeAccount::Agents, answer("a-2"))
            .await
            .expect_err("already answered");
        assert_eq!(other.code, codes::APPROVAL_ALREADY_ANSWERED);

        world.request_approval("ag-ap-x", "make", None);
        world.expire_approval("ag-ap-x", true);
        let mut late = answer("a-3");
        late.approval_id = "ag-ap-x".into();
        let expired = world
            .respond_approval(FakeAccount::Agents, late)
            .await
            .expect_err("expired");
        assert_eq!(expired.code, codes::APPROVAL_EXPIRED);
        let mut unknown = answer("a-4");
        unknown.approval_id = "ag-ap-nada".into();
        let missing = world
            .respond_approval(FakeAccount::Agents, unknown)
            .await
            .expect_err("unknown");
        assert_eq!(missing.code, codes::NOT_FOUND);
    }

    #[test]
    fn live_mode_adds_fictional_messages_in_turn() {
        let world = world();
        let before: Vec<usize> = FakeAccount::ALL
            .into_iter()
            .map(|account| world.history_len(account))
            .collect();
        let ids: Vec<String> = (0..5).map(|_| world.live_message()).collect();
        let after: usize = FakeAccount::ALL
            .into_iter()
            .map(|account| world.history_len(account))
            .sum();
        assert_eq!(after, before.iter().sum::<usize>() + 5);
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 5);
        // The same seed brings the same messages.
        let again = super::FakeWorld::new(5, world.anchor());
        let texts = |world: &FakeWorld| {
            let state = world.state();
            state
                .sources
                .iter()
                .flat_map(|source| source.log.iter())
                .filter_map(|event| match event {
                    Event::MessageUpsert(message) => Some(message.body.text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for _ in 0..5 {
            again.live_message();
        }
        assert_eq!(texts(&world), texts(&again));
    }
}
