// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in local sources. No provider ever receives another source's data.
mod gmail;
mod http;
mod oauth;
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
use tokio::sync::Mutex;
use vault::{Saved, Vault};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Openai,
    Claude,
    Slack,
    Gmail,
    GoogleChat,
    Teams,
}

impl Provider {
    const ALL: [Self; 6] = [
        Self::Openai,
        Self::Claude,
        Self::Slack,
        Self::Gmail,
        Self::GoogleChat,
        Self::Teams,
    ];
    fn spec(self) -> AccountSpec {
        let (id, name, source) = match self {
            Self::Openai => ("live-openai", "OpenAI", SourceKind::Model),
            Self::Claude => ("live-claude", "Claude", SourceKind::Model),
            Self::Slack => ("live-slack", "Slack", SourceKind::Slack),
            Self::Gmail => ("live-gmail", "Gmail", SourceKind::Mail),
            Self::GoogleChat => ("live-googlechat", "Google Chat", SourceKind::GoogleChat),
            Self::Teams => ("live-teams", "Teams", SourceKind::Teams),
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
}

struct Live {
    provider: Provider,
    target: String,
    secret: Zeroizing<String>,
    link: OnceLock<CoreLink>,
    initial: Mutex<Option<Vec<Event>>>,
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
}
pub struct Connections {
    accounts: Mutex<HashMap<Provider, Account>>,
    vault: Arc<dyn Vault>,
    _guard: std::fs::File,
    pending: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}
impl Connections {
    /// Google Chat and Gmail may reuse a desktop registration, never an account grant.
    pub async fn google_id(&self) -> Option<String> {
        let accounts = self.accounts.lock().await;
        [Provider::Gmail, Provider::GoogleChat]
            .iter()
            .find_map(|p| accounts.get(p)?.saved.client.as_ref().map(|c| c.id.clone()))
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
        let live = Live::new(provider, target, secret)?;
        let batch = live.load().await?;
        let saved = Saved {
            target: live.target.clone(),
            secret: live.secret.to_string(),
            client: None,
        };
        self.register(inbox, live, saved, None, batch).await
    }
    pub async fn cancel(&self) -> Result<()> {
        if let Some(sender) = self.pending.lock().await.take() {
            let _ = sender.send(());
        }
        Ok(())
    }
    pub async fn oauth(
        &self,
        inbox: &Inbox,
        provider: Provider,
        target: String,
        id: String,
        secret: String,
    ) -> Result<()> {
        let mut client = oauth::Client::new(provider, id, secret)?;
        if matches!(provider, Provider::Gmail | Provider::GoogleChat)
            && client.desktop_secret.is_empty()
        {
            let accounts = self.accounts.lock().await;
            for p in [Provider::Gmail, Provider::GoogleChat] {
                if let Some(existing) = accounts.get(&p).and_then(|a| a.saved.client.as_ref())
                    && existing.id == client.id
                {
                    client.desktop_secret.clone_from(&existing.desktop_secret);
                    break;
                }
            }
        }
        if provider == Provider::Slack {
            Live::new(provider, target.clone(), "pending".into())?;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut pending = self.pending.lock().await;
            if pending.is_some() {
                return Err("busy");
            }
            *pending = Some(tx);
        }
        let result = tokio::select! {
            biased;
            _=rx=>Err("cancelled"),
            result=Self::initial_oauth(client, provider, target)=>result,
        };
        self.pending.lock().await.take();
        let (live, saved, access, batch) = result?;
        self.register(inbox, live, saved, access, batch).await
    }
    async fn initial_oauth(
        client: oauth::Client,
        provider: Provider,
        target: String,
    ) -> Result<(Live, Saved, Option<Cached>, Vec<Event>)> {
        let token = client.authorize(provider, &target).await?;
        let target = match provider {
            Provider::Gmail => gmail::address(&token.access).await?,
            Provider::Slack => target,
            _ => "chats".into(),
        };
        let access = Some(cache(&token));
        let (secret, client) = match token.refresh {
            Some(refresh) => (refresh.to_string(), Some(client)),
            None if provider == Provider::Slack && token.lifetime == 0 => {
                (token.access.to_string(), None)
            }
            _ => return Err("grant"),
        };
        let saved = Saved {
            target: target.clone(),
            secret,
            client,
        };
        let live = Live::new(provider, target, token.access.to_string())?;
        let batch = live.read_source(&token.access, true).await?;
        Ok((live, saved, access, batch))
    }
    async fn register(
        &self,
        inbox: &Inbox,
        mut live: Live,
        saved: Saved,
        access: Option<Cached>,
        batch: Vec<Event>,
    ) -> Result<()> {
        let provider = live.provider;
        let mut accounts = self.accounts.lock().await;
        if accounts.contains_key(&provider)
            || inbox
                .snapshot()
                .await
                .map_err(|_| "local")?
                .sources
                .iter()
                .any(|s| s.account_id == provider.spec().id)
        {
            return Err("duplicate");
        }
        if !provider.chat() {
            live.secret = Zeroizing::new(String::new())
        }
        let live = Arc::new(live);
        *live.initial.lock().await = Some(batch);
        saved.save(&*self.vault, provider)?;
        if inbox
            .register_account(provider.spec(), live.clone())
            .await
            .is_err()
        {
            self.vault.delete(&provider.spec().id)?;
            inbox
                .disconnect(&provider.spec().id)
                .await
                .map_err(|_| "local")?;
            return Err("local");
        }
        accounts.insert(
            provider,
            Account {
                live,
                saved,
                access,
            },
        );
        Ok(())
    }
    pub async fn refresh(&self, provider: Provider) -> Result<()> {
        if provider.chat() {
            return Err("invalid");
        }
        let mut accounts = self.accounts.lock().await;
        let account = accounts.get_mut(&provider).ok_or("missing")?;
        let result = self.update(provider, account).await;
        let status = match result {
            Ok(()) => ConnectionStatus::Connected,
            Err("grant" | "auth" | "missing") => ConnectionStatus::NeedsReauth,
            Err(_) => ConnectionStatus::Offline,
        };
        if let Some(link) = account.live.link.get() {
            link.status_changed(StatusChangedParams {
                status,
                message: None,
                retry_at: None,
            })
            .await;
        }
        result
    }
    async fn update(&self, provider: Provider, account: &mut Account) -> Result<()> {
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
            .read_source(secret, account.saved.client.is_some())
            .await;
        if matches!(result, Err("auth")) {
            account.access = None
        }
        account.live.apply(result?).await.map_err(|_| "local")
    }
    pub async fn remove(&self, inbox: &Inbox, provider: Provider) -> Result<()> {
        let mut accounts = self.accounts.lock().await;
        self.vault.delete(&provider.spec().id)?;
        inbox
            .disconnect(&provider.spec().id)
            .await
            .map_err(|_| "local")?;
        accounts.remove(&provider);
        Ok(())
    }
}
impl Live {
    fn new(provider: Provider, target: String, secret: String) -> Result<Self> {
        let secret = Zeroizing::new(secret);
        let target = target.trim().to_owned();
        if secret.trim().is_empty()
            || secret.len() > 32768
            || secret.contains(['\n', '\r', '\0'])
            || target.is_empty()
            || target.len() > 254
            || target.chars().any(char::is_control)
        {
            return Err("invalid");
        }
        let valid = match provider {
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
            turns: Mutex::new(vec![]),
            #[cfg(test)]
            fixture: None,
        })
    }
    async fn read_source(&self, secret: &str, oauth: bool) -> Result<Vec<Event>> {
        match self.provider {
            Provider::Gmail => {
                gmail::read(
                    self.target.clone(),
                    Zeroizing::new(secret.to_owned()),
                    oauth,
                )
                .await
            }
            Provider::Slack => self.slack(secret).await,
            Provider::GoogleChat | Provider::Teams => workspace::read(self.provider, secret).await,
            _ => Err("invalid"),
        }
    }
    async fn load(&self) -> Result<Vec<Event>> {
        match self.provider {
            p if !p.chat() => self.read_source(&self.secret, false).await,
            _ => {
                self.check_model().await?;
                let name = self.provider.spec().name;
                Ok(vec![
                    conversation("chat", ConversationKind::ModelChat, &self.target),
                    message(
                        "chat",
                        "model",
                        &name,
                        &self.target,
                        &jiff::Timestamp::now().to_string(),
                    ),
                ])
            }
        }
    }
    async fn apply(&self, events: Vec<Event>) -> RpcResult<()> {
        let link = self.link.get().ok_or_else(RpcError::not_connected)?;
        link.sync_events(SyncEventsParams {
            cursor: jiff::Timestamp::now().to_string(),
            events,
        })
        .await?;
        Ok(())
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
                capabilities: Capabilities::default(),
            })
        })
    }
    fn sync_start(&self, _: SyncStartParams, link: CoreLink) -> BoxFuture<'_, RpcResult<Empty>> {
        Box::pin(async move {
            self.link
                .set(link.clone())
                .map_err(|_| RpcError::internal("already connected"))?;
            let events = self
                .initial
                .lock()
                .await
                .take()
                .ok_or_else(RpcError::not_connected)?;
            if !events.is_empty() {
                self.apply(events).await?;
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
            if !self.provider.chat() || p.conversation_id != "chat" || !p.attachments.is_empty() {
                return Err(RpcError::not_supported("message/send"));
            }
            let mut turns = self.turns.lock().await;
            let mut messages = turns.clone();
            messages.push(json!({"role":"user","content":p.body.text}));
            let answer = self.ask(&messages).await?;
            let sent_at = jiff::Timestamp::now().to_string();
            self.apply(vec![message(
                "chat",
                &format!("reply-{}", p.client_id),
                &self.provider.spec().name,
                &answer,
                &sent_at,
            )])
            .await?;
            messages.push(json!({"role":"assistant","content":answer}));
            *turns = messages.split_off(messages.len().saturating_sub(16));
            Ok(MessageSendResult {
                remote_id: format!("prompt-{}", p.client_id),
                sent_at,
            })
        })
    }
}
fn conversation(id: &str, kind: ConversationKind, title: &str) -> Event {
    Event::ConversationUpsert(ConversationUpsert {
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
    })
}
fn message(chat: &str, id: &str, author: &str, text: &str, time: &str) -> Event {
    Event::MessageUpsert(MessageUpsert {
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
    })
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
            live.apply(batch).await.unwrap();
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
