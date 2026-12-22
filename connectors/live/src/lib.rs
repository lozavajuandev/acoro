// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in local sources. No provider ever receives another source's data.
mod agents;
pub use agents::Session;
#[cfg(test)]
mod e2e;
mod gmail;
mod http;
mod mattermost;
mod oauth;
mod person;
pub use person::{Person, Sielio};
mod vault;
mod workspace;
use acoro_core::{
    AccountSpec, BoxFuture, Connector, CoreLink, Inbox, RpcResult, SourceKind, protocol::*,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};
use tokio::sync::{Mutex, Notify};
use vault::{Saved, Vault};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, &'static str>;
/// How often the agent threads are read again.
const FOLLOW: std::time::Duration = std::time::Duration::from_secs(20);
/// How often the chats of the team are asked for news.
const NEWS: std::time::Duration =
    std::time::Duration::from_millis(if cfg!(test) { 200 } else { 10_000 });
/// The longest wait for a server that does not answer or no longer lets the person in.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
/// How soon they are read after one gets a message.
const BEGINS: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Openai,
    Claude,
    Slack,
    Gmail,
    GoogleChat,
    Teams,
    Mattermost,
    /// The sessions of Claude Code and Codex.
    Agents,
}

impl Provider {
    const ALL: [Self; 8] = [
        Self::Openai,
        Self::Claude,
        Self::Slack,
        Self::Gmail,
        Self::GoogleChat,
        Self::Teams,
        Self::Mattermost,
        Self::Agents,
    ];
    fn spec(self) -> AccountSpec {
        let (id, name, source) = match self {
            Self::Openai => ("live-openai", "OpenAI", SourceKind::Model),
            Self::Claude => ("live-claude", "Claude", SourceKind::Model),
            Self::Mattermost => ("live-mattermost", "Mattermost", SourceKind::Mattermost),
            Self::Slack => ("live-slack", "Slack", SourceKind::Slack),
            Self::Gmail => ("live-gmail", "Gmail", SourceKind::Mail),
            Self::GoogleChat => ("live-googlechat", "Google Chat", SourceKind::GoogleChat),
            Self::Teams => ("live-teams", "Teams", SourceKind::Teams),
            Self::Agents => ("live-agents", "Claude Code · Codex", SourceKind::Agent),
        };
        AccountSpec {
            id: id.into(),
            name: name.into(),
            source,
        }
    }
    fn chat(self) -> bool {
        matches!(self, Self::Openai | Self::Claude)
    }
    /// The person can answer from Inbox.
    fn sends(self) -> bool {
        self.chat() || matches!(self, Self::Mattermost | Self::Agents)
    }
    /// It runs on a server the person chooses and gives access without a way to renew it.
    fn hosted(self) -> bool {
        self == Self::Mattermost
    }
}

struct Live {
    provider: Provider,
    target: String,
    secret: Zeroizing<String>,
    link: OnceLock<CoreLink>,
    initial: Mutex<Option<Vec<Event>>>,
    /// Where the last update ended, for a source that can tell what changed since.
    cursor: Mutex<Option<String>>,
    /// A session was sent a message: it is worth reading again soon.
    moved: Notify,
    turns: Mutex<Vec<Value>>,
    #[cfg(test)]
    fixture: Option<Value>,
}

type Cached = (Zeroizing<String>, std::time::Instant);
fn cache(token: &oauth::Tokens) -> Cached {
    (
        token.access.clone(),
        std::time::Instant::now()
            + std::time::Duration::from_secs(token.lifetime.saturating_sub(90)),
    )
}
struct Account {
    live: Arc<Live>,
    saved: Saved,
    access: Option<Cached>,
    /// What the inbox was last told.
    status: ConnectionStatus,
}
/// One connected account. Its lock is its own: a server that does not answer never holds the
/// others back.
struct Slot {
    account: Mutex<Account>,
    live: Arc<Live>,
    /// The registration is public or belongs to a desktop app, so it can be read at any time.
    client: Option<oauth::Client>,
    /// True once the account is being removed or replaced. It ends the work in progress.
    gone: tokio::sync::watch::Sender<bool>,
}
impl Slot {
    fn new(live: Arc<Live>, saved: Saved, access: Option<Cached>) -> Arc<Self> {
        Arc::new(Self {
            client: saved.client.clone(),
            live: live.clone(),
            account: Mutex::new(Account {
                live,
                saved,
                access,
                status: ConnectionStatus::Connected,
            }),
            gone: tokio::sync::watch::Sender::new(false),
        })
    }
}
/// What a source answered, and whose account it is when the source tells.
#[derive(Default)]
struct Batch {
    events: Vec<Event>,
    who: Option<String>,
    cursor: Option<String>,
    /// The cursor it was read from, when others may move it meanwhile.
    since: Option<String>,
    /// A part of the source did not answer. The rest is good.
    late: bool,
}
pub struct Connections {
    accounts: Mutex<HashMap<Provider, Arc<Slot>>>,
    vault: Arc<dyn Vault>,
    _guard: std::fs::File,
    pending: Mutex<Option<tokio::sync::watch::Sender<()>>>,
    choice: Mutex<Option<tokio::sync::oneshot::Sender<String>>>,
}
impl Connections {
    /// Google Chat and Gmail may reuse a desktop registration, never an account grant.
    pub async fn google_id(&self) -> Option<String> {
        let accounts = self.accounts.lock().await;
        [Provider::Gmail, Provider::GoogleChat]
            .iter()
            .find_map(|p| accounts.get(p)?.client.as_ref().map(|c| c.id.clone()))
            .or_else(|| Provider::Gmail.client_id().map(str::to_owned))
    }
    pub async fn connect(
        &self,
        inbox: &Inbox,
        provider: Provider,
        target: String,
        secret: String,
    ) -> Result<()> {
        if matches!(provider, Provider::Teams | Provider::GoogleChat) {
            return Err("invalid");
        }
        let target = match provider {
            Provider::Slack => http::slack_target(&target)?,
            Provider::Mattermost => mattermost::server(&target)?,
            Provider::Agents => agents::Machine::join(&agents::Machine::list(&target)?),
            _ => target,
        };
        let live = Live::new(provider, target, secret)?;
        self.resume(&live).await;
        let batch = live.load().await?;
        if batch.late {
            return Err("machine");
        }
        let saved = Saved {
            target: live.target.clone(),
            secret: live.secret.to_string(),
            client: None,
            who: batch.who.clone(),
        };
        self.register(inbox, live, saved, None, batch).await
    }
    pub async fn cancel(&self) -> Result<()> {
        if let Some(sender) = self.pending.lock().await.as_ref() {
            let _ = sender.send(());
        }
        Ok(())
    }
    pub async fn choose_slack(&self, id: String) -> Result<()> {
        self.choice
            .lock()
            .await
            .take()
            .ok_or("timeout")?
            .send(id)
            .map_err(|_| "timeout")
    }
    pub async fn oauth(
        &self,
        inbox: &Inbox,
        provider: Provider,
        target: String,
        id: String,
        secret: String,
        offer: impl FnOnce(&[(String, String)]) -> Result<()> + Send,
    ) -> Result<()> {
        let (tx, mut rx) = tokio::sync::watch::channel(());
        {
            let mut pending = self.pending.lock().await;
            if pending.is_some() {
                return Err("busy");
            }
            *pending = Some(tx);
        }
        let result = tokio::select! {
            biased;
            _=rx.changed()=>Err("cancelled"),
            result=self.initial_oauth(provider, target, id, secret, offer)=>result,
        };
        self.choice.lock().await.take();
        self.pending.lock().await.take();
        let (live, saved, access, batch) = result?;
        self.register(inbox, live, saved, access, batch).await
    }
    async fn initial_oauth(
        &self,
        provider: Provider,
        target: String,
        id: String,
        secret: String,
        offer: impl FnOnce(&[(String, String)]) -> Result<()> + Send,
    ) -> Result<(Live, Saved, Option<Cached>, Batch)> {
        let target = match provider {
            Provider::Slack if !target.is_empty() => http::slack_target(&target)?,
            Provider::Mattermost => mattermost::server(&target)?,
            _ => target,
        };
        let mut client = if provider.hosted() {
            let id = match id.trim() {
                "" => mattermost::register(&target).await?,
                id => id.to_owned(),
            };
            oauth::Client::hosted(&target, id)?
        } else {
            oauth::Client::new(provider, id, secret)?
        };
        if matches!(provider, Provider::Gmail | Provider::GoogleChat)
            && client.desktop_secret.is_empty()
        {
            let accounts = self.accounts.lock().await;
            for p in [Provider::Gmail, Provider::GoogleChat] {
                if let Some(existing) = accounts.get(&p).and_then(|a| a.client.as_ref())
                    && existing.id == client.id
                {
                    client.desktop_secret.clone_from(&existing.desktop_secret);
                    break;
                }
            }
        }
        if provider == Provider::Slack && !target.is_empty() {
            Live::new(provider, target.clone(), "pending".into())?;
        }
        let token = client.authorize(provider, &target).await?;
        let target = match provider {
            Provider::Gmail => gmail::address(&token.access).await?,
            Provider::Slack if target.is_empty() => {
                let rooms = http::slack_rooms(&token.access).await?;
                let (tx, rx) = tokio::sync::oneshot::channel();
                *self.choice.lock().await = Some(tx);
                offer(&rooms)?;
                let id = tokio::time::timeout(std::time::Duration::from_secs(180), rx)
                    .await
                    .map_err(|_| "timeout")?
                    .map_err(|_| "cancelled")?;
                if !rooms.iter().any(|(key, _)| key == &id) {
                    return Err("channel");
                }
                id
            }
            Provider::Slack | Provider::Mattermost => target,
            _ => "chats".into(),
        };
        let access = Some(cache(&token));
        let (secret, client) = match token.refresh {
            _ if provider.hosted() => (token.access.to_string(), None),
            Some(refresh) => (refresh.to_string(), Some(client)),
            None if provider == Provider::Slack && token.lifetime == 0 => {
                (token.access.to_string(), None)
            }
            _ => return Err("grant"),
        };
        let live = Live::new(provider, target.clone(), token.access.to_string())?;
        self.resume(&live).await;
        let batch = live.read_source(&token.access, true, true).await?;
        let saved = Saved {
            target,
            secret,
            client,
            who: batch.who.clone(),
        };
        Ok((live, saved, access, batch))
    }
    /// Signing in again goes on from where the last access ended, so nothing said meanwhile is lost.
    async fn resume(&self, live: &Live) {
        if live.provider != Provider::Mattermost {
            return;
        }
        let old = self.accounts.lock().await.get(&live.provider).cloned();
        if let Some(old) = old.filter(|old| old.live.target == live.target) {
            let cursor = old.live.cursor.lock().await.clone();
            *live.cursor.lock().await = cursor;
        }
    }
    async fn register(
        &self,
        inbox: &Inbox,
        mut live: Live,
        saved: Saved,
        access: Option<Cached>,
        batch: Batch,
    ) -> Result<()> {
        let provider = live.provider;
        let id = provider.spec().id;
        let mut accounts = self.accounts.lock().await;
        let known = inbox.snapshot().await.map_err(|_| "local")?.sources;
        let old = accounts.get(&provider).cloned();
        if old.is_none() && known.iter().any(|s| s.account_id == id) {
            return Err("duplicate");
        }
        // Signing in again keeps the history, but only for the same person in the same place.
        // Updates of the old connection wait on its lock: they go on if this fails, and end if it
        // works, so none saves the old credential over the new one.
        let mut _waiting = None;
        if let Some(old) = &old {
            old.gone.send_replace(true);
            let current = old.account.lock().await;
            old.gone.send_replace(false);
            match (&current.saved.who, &saved.who) {
                (Some(a), Some(b)) if a != b => return Err("other_account"),
                // The person may change which computers are read.
                (Some(_), Some(_))
                    if current.saved.target == saved.target || provider == Provider::Agents => {}
                _ => return Err("duplicate"),
            }
            _waiting = Some(current);
        }
        // The others get their credential with each update.
        if !provider.sends() {
            live.secret = Zeroizing::new(String::new())
        }
        let live = Arc::new(live);
        *live.initial.lock().await = Some(batch.events);
        *live.cursor.lock().await = batch.cursor;
        saved.save(&*self.vault, provider)?;
        if inbox
            .register_account(provider.spec(), live.clone())
            .await
            .is_err()
        {
            if old.is_none() {
                self.vault.delete(&id)?;
                inbox.disconnect(&id).await.map_err(|_| "local")?;
            }
            return Err("local");
        }
        if let Some(old) = &old {
            old.gone.send_replace(true);
        }
        accounts.insert(provider, Slot::new(live, saved, access));
        Ok(())
    }
    /// The person asks for news.
    pub async fn refresh(&self, provider: Provider) -> Result<()> {
        self.renew(provider, true).await
    }
    async fn renew(&self, provider: Provider, whole: bool) -> Result<()> {
        if provider.chat() {
            return Err("invalid");
        }
        let slot = self.accounts.lock().await.get(&provider).cloned();
        let slot = slot.ok_or("missing")?;
        let mut gone = slot.gone.subscribe();
        tokio::select! {
            biased;
            _ = gone.wait_for(|gone| *gone) => Err("cancelled"),
            result = async {
                let mut account = slot.account.lock().await;
                let result = self.update(provider, &mut account, whole).await;
                let status = match result {
                    Ok(()) => ConnectionStatus::Connected,
                    Err("grant" | "auth" | "denied" | "missing") => ConnectionStatus::NeedsReauth,
                    Err(_) => ConnectionStatus::Offline,
                };
                // An automatic update only speaks when something changes.
                if account.status != status
                    && let Some(link) = account.live.link.get().cloned()
                {
                    account.status = status;
                    link.status_changed(StatusChangedParams {
                        status,
                        message: None,
                        retry_at: None,
                    })
                    .await;
                }
                result
            } => result,
        }
    }
    async fn update(&self, provider: Provider, account: &mut Account, whole: bool) -> Result<()> {
        let grant = account.saved.client.as_ref();
        let secret = if let Some(client) = grant {
            if !account
                .access
                .as_ref()
                .is_some_and(|(_, until)| *until > std::time::Instant::now())
            {
                let token = client.refresh(provider, &account.saved.secret).await?;
                account.access = Some(cache(&token));
                if let Some(refresh) = token.refresh {
                    use zeroize::Zeroize;
                    account.saved.secret.zeroize();
                    account.saved.secret = refresh.to_string();
                    account.saved.save(&*self.vault, provider)?;
                }
            }
            &account.access.as_ref().ok_or("grant")?.0[..]
        } else {
            account.saved.secret.as_str()
        };
        let result = account
            .live
            .read_source(secret, account.saved.client.is_some(), whole)
            .await;
        if matches!(result, Err("auth")) {
            account.access = None
        }
        let batch = result?;
        if account.saved.who.is_none() && batch.who.is_some() {
            // Connected before Inbox kept whose account it is.
            account.saved.who.clone_from(&batch.who);
            account.saved.save(&*self.vault, provider)?;
        }
        let late = batch.late;
        account.live.update(batch).await.map_err(|_| "local")?;
        if late {
            return Err("machine");
        }
        Ok(())
    }
    /// Keeps the agent sessions and the chats of the team up to date, from the moment the app
    /// opens. The other sources are asked only when the person says so. It never ends.
    pub async fn follow(&self) {
        tokio::join!(
            // One computer that does not answer never slows the others down.
            self.keep(Provider::Agents, FOLLOW, FOLLOW),
            self.keep(Provider::Mattermost, NEWS, PATIENCE),
        );
    }
    async fn keep(&self, provider: Provider, pace: std::time::Duration, most: std::time::Duration) {
        let mut wait = std::time::Duration::ZERO;
        loop {
            let slot = self.accounts.lock().await.get(&provider).cloned();
            let Some(slot) = slot else {
                tokio::time::sleep(pace).await;
                continue;
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                // An agent takes a moment to begin.
                _ = slot.live.moved.notified() => tokio::time::sleep(BEGINS).await,
            }
            wait = match self.renew(provider, false).await {
                Ok(()) => pace,
                Err(_) => (wait * 2).clamp(pace, most),
            };
        }
    }
    /// What can be done with an agent session, by its account and its id at the source.
    pub async fn session(&self, account: &str, conversation: &str) -> Option<agents::Session> {
        if account != Provider::Agents.spec().id {
            return None;
        }
        let slot = self.accounts.lock().await.get(&Provider::Agents).cloned()?;
        // Not the lock of the account: an update may hold it while a computer answers.
        let cursor = slot.live.cursor.lock().await.clone();
        agents::Seen::parse(cursor.as_deref()).session(conversation)
    }
    /// The other computers whose agents are read, as the person wrote them.
    pub async fn machines(&self) -> Option<String> {
        let slot = self.accounts.lock().await.get(&Provider::Agents).cloned()?;
        let all = agents::Machine::list(&slot.live.target).ok()?;
        Some(agents::Machine::join(&all[1..]))
    }
    pub async fn remove(&self, inbox: &Inbox, provider: Provider) -> Result<()> {
        let mut accounts = self.accounts.lock().await;
        // End an update in progress first, or it could save its credential again afterwards.
        let slot = accounts.get(&provider).cloned();
        let _ended = match &slot {
            Some(slot) => {
                slot.gone.send_replace(true);
                Some(slot.account.lock().await)
            }
            None => None,
        };
        if let Err(error) = self.vault.delete(&provider.spec().id) {
            if let Some(slot) = &slot {
                slot.gone.send_replace(false);
            }
            return Err(error);
        }
        accounts.remove(&provider);
        inbox
            .disconnect(&provider.spec().id)
            .await
            .map_err(|_| "local")
    }
}
impl Live {
    fn new(provider: Provider, target: String, secret: String) -> Result<Self> {
        let secret = Zeroizing::new(secret);
        let target = target.trim().to_owned();
        // The agents need no credential: their programs already run as the person.
        if (secret.trim().is_empty() && provider != Provider::Agents)
            || secret.len() > 32768
            || secret.contains(['\n', '\r', '\0'])
            || target.is_empty()
            || target.len() > 254
            || target.chars().any(char::is_control)
        {
            return Err("invalid");
        }
        let valid = match provider {
            Provider::Mattermost => mattermost::server(&target).is_ok(),
            Provider::Agents => agents::Machine::list(&target).is_ok(),
            Provider::Gmail => target.contains('@') && !target.contains(char::is_whitespace),
            Provider::Slack => {
                target.starts_with(['C', 'D', 'G'])
                    && target.len() >= 7
                    && target
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            }
            _ => {
                target.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && target
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            }
        };
        if !valid {
            return Err("invalid");
        }
        Ok(Self {
            provider,
            target,
            secret,
            link: OnceLock::new(),
            initial: Mutex::new(None),
            cursor: Mutex::new(None),
            moved: Notify::new(),
            turns: Mutex::new(vec![]),
            #[cfg(test)]
            fixture: None,
        })
    }
    /// Every request has its own limit. This one is for all of them together.
    /// `whole` also reads again what did not change since the last time.
    async fn read_source(&self, secret: &str, oauth: bool, whole: bool) -> Result<Batch> {
        tokio::time::timeout(
            std::time::Duration::from_secs(60),
            self.read_all(secret, oauth, whole),
        )
        .await
        .map_err(|_| "network")?
    }
    async fn read_all(&self, secret: &str, oauth: bool, whole: bool) -> Result<Batch> {
        match self.provider {
            Provider::Gmail => {
                let secret = Zeroizing::new(secret.to_owned());
                Ok(Batch {
                    events: gmail::read(self.target.clone(), secret, oauth).await?,
                    who: Some(self.target.to_lowercase()),
                    ..Batch::default()
                })
            }
            Provider::Slack => self.slack(secret).await,
            Provider::Mattermost => {
                let cursor = self.cursor.lock().await.clone();
                mattermost::read(&self.target, secret, cursor.as_deref(), whole).await
            }
            Provider::Agents => {
                let cursor = self.cursor.lock().await.clone();
                agents::read(&self.target, cursor.as_deref()).await
            }
            Provider::GoogleChat | Provider::Teams => Ok(Batch {
                events: workspace::read(self.provider, secret).await?,
                ..Batch::default()
            }),
            _ => Err("invalid"),
        }
    }
    async fn load(&self) -> Result<Batch> {
        match self.provider {
            p if !p.chat() => self.read_source(&self.secret, false, true).await,
            _ => {
                self.check_model().await?;
                let name = self.provider.spec().name;
                Ok(Batch {
                    events: vec![
                        conversation("chat", ConversationKind::ModelChat, &self.target),
                        message(
                            "chat",
                            "model",
                            &name,
                            &self.target,
                            &jiff::Timestamp::now().to_string(),
                        ),
                    ],
                    ..Batch::default()
                })
            }
        }
    }
    async fn apply(&self, events: Vec<Event>, cursor: Option<String>) -> RpcResult<()> {
        self.save(&mut *self.cursor.lock().await, events, cursor)
            .await
    }
    /// Saves what a source answered.
    async fn update(&self, batch: Batch) -> RpcResult<()> {
        let mut last = self.cursor.lock().await;
        if self.provider == Provider::Agents && *last != batch.since {
            // A message left while this was read, so it may tell its session as it was before.
            self.moved.notify_one();
            return Ok(());
        }
        self.save(&mut last, batch.events, batch.cursor).await
    }
    async fn save(
        &self,
        last: &mut Option<String>,
        events: Vec<Event>,
        cursor: Option<String>,
    ) -> RpcResult<()> {
        if events.is_empty() && *last == cursor {
            return Ok(());
        }
        let link = self.link.get().ok_or_else(RpcError::not_connected)?;
        link.sync_events(SyncEventsParams {
            cursor: cursor
                .clone()
                .unwrap_or_else(|| jiff::Timestamp::now().to_string()),
            events,
        })
        .await?;
        // Only now: what was not saved is told again.
        *last = cursor;
        Ok(())
    }
    /// Changes what is known of the agent sessions, and gives what was known before.
    async fn note(
        &self,
        change: impl FnOnce(&mut agents::Seen) -> Vec<Event>,
    ) -> RpcResult<agents::Seen> {
        let mut last = self.cursor.lock().await;
        let mut seen = agents::Seen::parse(last.as_deref());
        let events = change(&mut seen);
        let cursor = seen.cursor().map_err(RpcError::internal)?;
        let before = agents::Seen::parse(last.as_deref());
        self.save(&mut last, events, Some(cursor)).await?;
        Ok(before)
    }
    /// A message of the person to an agent session.
    async fn tell(&self, p: MessageSendParams) -> RpcResult<MessageSendResult> {
        let (id, text) = (&p.conversation_id, &p.body.text);
        // Noted first: the session may tell the message back before its program answers.
        let before = self
            .note(|seen| seen.sending(id, &p.client_id, text))
            .await
            .map_err(|_| RpcError::new(codes::REJECTED, "program"))?;
        let sent = agents::send(&before, id, text).await;
        if sent.as_ref().is_err_and(|e| !e.is(codes::OUTCOME_UNKNOWN)) {
            self.note(|seen| seen.unsent(id, &p.client_id, &before))
                .await?;
        }
        self.moved.notify_one();
        sent.map(|()| MessageSendResult {
            // The session gives it when it tells the message back.
            remote_id: String::new(),
            sent_at: jiff::Timestamp::now().to_string(),
        })
    }
    async fn prompt(&self, p: MessageSendParams) -> RpcResult<MessageSendResult> {
        let mut turns = self.turns.lock().await;
        let mut messages = turns.clone();
        messages.push(json!({"role":"user","content":p.body.text}));
        let answer = self.ask(&messages).await?;
        let sent_at = jiff::Timestamp::now().to_string();
        let reply = message(
            "chat",
            &format!("reply-{}", p.client_id),
            &self.provider.spec().name,
            &answer,
            &sent_at,
        );
        self.apply(vec![reply], None).await?;
        messages.push(json!({"role":"assistant","content":answer}));
        *turns = messages.split_off(messages.len().saturating_sub(16));
        Ok(MessageSendResult {
            remote_id: format!("prompt-{}", p.client_id),
            sent_at,
        })
    }
}
impl Connector for Live {
    fn initialize(&self, _: InitializeParams) -> BoxFuture<'_, RpcResult<InitializeResult>> {
        Box::pin(async move {
            let spec = self.provider.spec();
            Ok(InitializeResult {
                protocol_version: PROTOCOL_VERSION,
                connector: ConnectorInfo {
                    id: spec.id,
                    name: spec.name,
                    version: env!("CARGO_PKG_VERSION").into(),
                },
                capabilities: Capabilities {
                    send_messages: self.provider.sends(),
                    send_dedupe: match self.provider {
                        Provider::Mattermost => DedupeMode::Lookup,
                        _ => DedupeMode::None,
                    },
                    ..Default::default()
                },
            })
        })
    }
    fn sync_start(
        &self,
        start: SyncStartParams,
        link: CoreLink,
    ) -> BoxFuture<'_, RpcResult<Empty>> {
        Box::pin(async move {
            self.link
                .set(link.clone())
                .map_err(|_| RpcError::internal("already connected"))?;
            let mut events = self
                .initial
                .lock()
                .await
                .take()
                .ok_or_else(RpcError::not_connected)?;
            let fresh = self.cursor.lock().await.take();
            if self.provider == Provider::Agents {
                match &fresh {
                    // Connected again: what closed meanwhile is not in the new list.
                    Some(now) => {
                        let before = agents::Seen::parse(start.cursor.as_deref());
                        events.extend(before.gone(&agents::Seen::parse(Some(now))));
                    }
                    None => *self.cursor.lock().await = start.cursor,
                }
            } else if self.provider == Provider::Mattermost && fresh.is_none() {
                *self.cursor.lock().await = start.cursor;
            }
            if !events.is_empty() || fresh.is_some() {
                self.apply(events, fresh).await?;
            }
            link.status_changed(StatusChangedParams {
                status: ConnectionStatus::Connected,
                message: None,
                retry_at: None,
            })
            .await;
            Ok(Empty {})
        })
    }
    fn send(&self, p: MessageSendParams) -> BoxFuture<'_, RpcResult<MessageSendResult>> {
        Box::pin(async move {
            match self.provider {
                _ if !p.attachments.is_empty() => Err(RpcError::not_supported("message/send")),
                Provider::Mattermost => mattermost::send(&self.target, &self.secret, p).await,
                Provider::Agents => self.tell(p).await,
                chat if chat.chat() && p.conversation_id == "chat" => self.prompt(p).await,
                _ => Err(RpcError::not_supported("message/send")),
            }
        })
    }
    fn lookup(&self, p: MessageLookupParams) -> BoxFuture<'_, RpcResult<MessageLookupResult>> {
        Box::pin(async move {
            match self.provider {
                Provider::Mattermost => mattermost::find(&self.target, &self.secret, p).await,
                _ => Err(RpcError::not_supported("message/lookup")),
            }
        })
    }
}
fn describe(id: &str, kind: ConversationKind, title: &str) -> ConversationUpsert {
    ConversationUpsert {
        conversation_id: id.into(),
        title: title.into(),
        kind,
        folder: None,
        counterpart: None,
        muted: None,
        following: None,
        archived: None,
        agent_state: None,
        read_up_to: None,
    }
}
fn conversation(id: &str, kind: ConversationKind, title: &str) -> Event {
    Event::ConversationUpsert(describe(id, kind, title))
}
fn upsert(chat: &str, id: &str, author: &str, text: &str, time: &str) -> MessageUpsert {
    MessageUpsert {
        conversation_id: chat.into(),
        remote_id: id.into(),
        author: author.into(),
        author_name: Some(author.into()),
        sent_at: time.into(),
        body: Body::plain(text),
        from_me: false,
        mentions_me: false,
        to_me: false,
        recipient_count: None,
        bulk: false,
        to: vec![],
        reply_to: None,
        edited_at: None,
        client_id: None,
        attachments: vec![],
    }
}
fn message(chat: &str, id: &str, author: &str, text: &str, time: &str) -> Event {
    Event::MessageUpsert(upsert(chat, id, author, text, time))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_sessions_keep_accounts_separate_and_remove_their_data() {
        let inbox = Inbox::session().await.unwrap();
        for provider in [
            Provider::Slack,
            Provider::Gmail,
            Provider::Claude,
            Provider::Openai,
        ] {
            let live = Arc::new(
                Live::new(
                    provider,
                    match provider {
                        Provider::Slack => "C123456",
                        Provider::Gmail => "sample@example.invalid",
                        _ => "example-model",
                    }
                    .into(),
                    "example".into(),
                )
                .unwrap(),
            );
            let kind = match provider {
                Provider::Slack => ConversationKind::Channel,
                Provider::Gmail => ConversationKind::Mail,
                _ => ConversationKind::ModelChat,
            };
            let batch = vec![
                conversation("chat", kind, "Example"),
                message(
                    "chat",
                    "same",
                    "Sample",
                    "Tangerine",
                    &jiff::Timestamp::now().to_string(),
                ),
            ];
            *live.initial.lock().await = Some(batch.clone());
            inbox
                .register_account(provider.spec(), live.clone())
                .await
                .unwrap();
            live.apply(batch, None).await.unwrap();
        }
        assert_eq!(inbox.snapshot().await.unwrap().sources.len(), 4);
        assert_eq!(inbox.search("Tangerine", 20).await.unwrap().len(), 4);
        inbox.disconnect("live-slack").await.unwrap();
        assert_eq!(inbox.snapshot().await.unwrap().sources.len(), 3);
        assert_eq!(inbox.search("Tangerine", 20).await.unwrap().len(), 3);
        assert!(
            Inbox::session()
                .await
                .unwrap()
                .snapshot()
                .await
                .unwrap()
                .sources
                .is_empty()
        );
    }
    #[tokio::test]
    async fn read_only_sources_reject_replies_before_they_enter_the_outbox() {
        for provider in [
            Provider::Slack,
            Provider::Gmail,
            Provider::GoogleChat,
            Provider::Teams,
        ] {
            let target = match provider {
                Provider::Slack => "C123456",
                Provider::Gmail => "sample@example.invalid",
                _ => "chats",
            };
            let inbox = Inbox::session().await.unwrap();
            let live = Arc::new(Live::new(provider, target.into(), "fictional".into()).unwrap());
            *live.initial.lock().await = Some(vec![
                conversation("in", ConversationKind::Group, "Sample"),
                message(
                    "in",
                    "one",
                    "Sample",
                    "Original",
                    &jiff::Timestamp::now().to_string(),
                ),
            ]);
            inbox.register_account(provider.spec(), live).await.unwrap();
            let before = inbox.snapshot().await.unwrap();
            assert!(!before.sources[0].can_reply);
            let id = &inbox.search("Original", 1).await.unwrap()[0].conversation_id;
            assert_eq!(
                inbox.reply(id, "Forbidden").await.unwrap_err().to_string(),
                "read_only"
            );
            assert!(inbox.search("Forbidden", 1).await.unwrap().is_empty());
            let after = inbox.snapshot().await.unwrap();
            assert_eq!(before.groups, after.groups);
        }
    }

    #[tokio::test]
    async fn explicit_prompts_receive_one_answer_and_leave_the_chat_open() {
        use acoro_core::{OutboxState, TriageState};
        for provider in [Provider::Openai, Provider::Claude] {
            let inbox = Inbox::session().await.unwrap();
            let mut live = Live::new(provider, "sample".into(), "fictional".into()).unwrap();
            live.fixture = Some(if provider == Provider::Openai {
                json!({"output":[{"type":"message","content":[{"type":"output_text","text":"Hello"}]}]})
            } else {
                json!({"content":[{"type":"text","text":"Hello"}]})
            });
            let live = Arc::new(live);
            *live.initial.lock().await = Some(vec![
                conversation("chat", ConversationKind::ModelChat, "sample"),
                message(
                    "chat",
                    "model",
                    "Sample",
                    "sample",
                    &jiff::Timestamp::now().to_string(),
                ),
            ]);
            inbox
                .register_account(provider.spec(), live.clone())
                .await
                .unwrap();
            assert!(inbox.snapshot().await.unwrap().sources[0].can_reply);
            let id = inbox.search("sample", 1).await.unwrap()[0]
                .conversation_id
                .clone();
            assert!(live.turns.lock().await.is_empty());
            let mut events = inbox.subscribe();
            inbox.reply(&id, "Hi").await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    events.recv().await.unwrap();
                    let chat = inbox.conversation(&id).await.unwrap();
                    if chat.messages.len() == 3
                        && chat.messages[1].outbox == Some(OutboxState::Sent)
                    {
                        assert_eq!(chat.messages[2].text, "Hello");
                        assert_eq!(chat.row.state, TriageState::Open);
                        break;
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(live.turns.lock().await.len(), 2);
            inbox.disconnect(&provider.spec().id).await.unwrap();
            drop(live);
            assert!(inbox.search("Hello", 1).await.unwrap().is_empty());
        }
    }

    #[test]
    fn credentials_and_targets_are_constrained() {
        assert!(Live::new(Provider::Openai, "../other".into(), "example".into()).is_err());
        assert!(Live::new(Provider::Claude, "model".into(), "example\n".into()).is_err());
        assert!(
            Live::new(
                Provider::Slack,
                "https://example.invalid".into(),
                "example".into()
            )
            .is_err()
        );
    }
}
