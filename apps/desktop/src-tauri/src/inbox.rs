// SPDX-License-Identifier: GPL-3.0-or-later
//! Local encrypted sources and an explicitly separate fictional demo.
use acoro_connector_live::{Connections, Provider};

use std::io::Write;
use std::path::Path;

use acoro_core::{
    ApprovalView, ConversationDetail, CoreEvent, Decision, DeferResult, Inbox, MessageView, Moment,
    SearchHit, Snapshot,
};
use anyhow::Context;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use crate::tray;

/// The event that tells the views something changed in the core.
pub const EVENT: &str = "acoro://core";
/// Search results the views get when they do not ask for a number.
const SEARCH_LIMIT: u32 = 50;

/// Opens the inbox and keeps the views and the mark up to date.
pub fn start(app: &AppHandle) -> anyhow::Result<()> {
    let dir = app
        .path()
        .app_data_dir()
        .context("no data folder for Sielio Inbox")?;
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {}", dir.display()))?;
    // ACORO_LIVE=1 makes the fictional day go on: a new message every few seconds.
    let live = std::env::var_os("ACORO_LIVE").is_some();
    let inbox = if live || std::env::var_os("ACORO_DEMO").is_some() {
        tauri::async_runtime::block_on(open_dev(&dir, live))?
    } else {
        let (sources,inbox)=tauri::async_runtime::block_on(Connections::open(&dir))
            .map_err(|kind|anyhow::anyhow!("Cannot open the encrypted inbox ({kind}). Check the system keyring and close other instances."))?;
        app.manage(sources);
        inbox
    };
    let events = inbox.subscribe();
    app.manage(inbox);
    tauri::async_runtime::spawn(forward(app.clone(), events));
    Ok(())
}

/// Keep existing files intact if the database cannot be opened.
async fn open_dev(dir: &Path, live: bool) -> anyhow::Result<Inbox> {
    let key = key::load_or_create(&dir.join("acoro-dev.key"))?;
    Ok(acoro_connector_fake::dev_inbox(dir.join("acoro-dev.db"), key, live).await?)
}

/// Passes the core's events to the views and keeps the mark in step.
async fn forward(app: AppHandle, mut events: tokio::sync::broadcast::Receiver<CoreEvent>) {
    // The core already emits changes for time transitions and expired snoozes.
    refresh_mark(&app).await;
    loop {
        match events.recv().await {
            Ok(event) => {
                let _ = app.emit(EVENT, &event);
                if matches!(event, CoreEvent::InboxChanged) {
                    refresh_mark(&app).await;
                }
            }
            // Some events were missed: the views load everything again.
            Err(RecvError::Lagged(_)) => {
                let _ = app.emit(EVENT, CoreEvent::InboxChanged);
                refresh_mark(&app).await;
            }
            Err(RecvError::Closed) => break,
        }
    }
}

/// Updates the mark from a fresh snapshot.
async fn refresh_mark(app: &AppHandle) {
    let Some(inbox) = app.try_state::<Inbox>() else {
        return;
    };
    match inbox.snapshot().await {
        Ok(s) => tray::show(app, s.waiting, s.moment == Moment::Rest),
        Err(err) => tracing::warn!(%err, "could not read the inbox for the mark"),
    }
}

/// What a command answers: the result, or a message for the terminal. The views show their own
/// words for a failure.
type Answer<T> = Result<T, String>;

fn failed(err: impl std::fmt::Display) -> String {
    tracing::warn!(%err, "a command failed");
    err.to_string()
}

#[tauri::command]
pub async fn snapshot(inbox: State<'_, Inbox>) -> Answer<Snapshot> {
    inbox.snapshot().await.map_err(failed)
}

#[tauri::command]
pub async fn conversation(inbox: State<'_, Inbox>, id: String) -> Answer<ConversationDetail> {
    inbox.conversation(&id).await.map_err(failed)
}

#[tauri::command]
pub async fn reply(inbox: State<'_, Inbox>, id: String, text: String) -> Answer<MessageView> {
    let detail = inbox.conversation(&id).await.map_err(failed)?;
    if matches!(
        detail.row.account_id.as_str(),
        "live-gmail" | "live-slack" | "live-googlechat" | "live-teams"
    ) {
        return Err("read_only".into());
    }
    inbox.reply(&id, &text).await.map_err(failed)
}

#[tauri::command]
pub async fn done(inbox: State<'_, Inbox>, id: String) -> Answer<()> {
    inbox.done(&id).await.map_err(failed)
}

#[tauri::command]
pub async fn snooze(inbox: State<'_, Inbox>, id: String, until: String) -> Answer<()> {
    inbox.snooze(&id, &until).await.map_err(failed)
}

#[tauri::command]
pub async fn reopen(inbox: State<'_, Inbox>, id: String) -> Answer<()> {
    inbox.reopen(&id).await.map_err(failed)
}

#[tauri::command]
pub async fn respond_approval(
    inbox: State<'_, Inbox>,
    approval_id: String,
    decision: Decision,
) -> Answer<ApprovalView> {
    inbox
        .respond_approval(&approval_id, decision)
        .await
        .map_err(failed)
}

#[tauri::command]
pub async fn retry_send(inbox: State<'_, Inbox>, message_id: String) -> Answer<()> {
    inbox.retry_send(&message_id).await.map_err(failed)
}

#[tauri::command]
pub async fn search(
    inbox: State<'_, Inbox>,
    query: String,
    limit: Option<u32>,
) -> Answer<Vec<SearchHit>> {
    inbox
        .search(&query, limit.unwrap_or(SEARCH_LIMIT))
        .await
        .map_err(failed)
}

#[tauri::command]
pub async fn defer_rest_of_day(inbox: State<'_, Inbox>) -> Answer<DeferResult> {
    inbox.defer_rest_of_day().await.map_err(failed)
}

#[tauri::command]
pub async fn undo_defer(inbox: State<'_, Inbox>, token: String) -> Answer<()> {
    inbox.undo_defer(&token).await.map_err(failed)
}

#[tauri::command]
pub async fn set_moment_override(inbox: State<'_, Inbox>, moment: Option<Moment>) -> Answer<()> {
    inbox.set_moment_override(moment).await.map_err(failed)
}

/// Only public registration IDs, never a token or a desktop secret.
#[tauri::command]
pub async fn oauth_clients(sources: State<'_, Connections>) -> Answer<serde_json::Value> {
    let google = sources.google_id().await;
    Ok(serde_json::json!({
        "gmail": google,
        "googlechat": google,
        "teams": Provider::Teams.client_id(),
        "slack": Provider::Slack.client_id(),
    }))
}

// Only the full local window may configure providers. Never forward raw provider errors.
#[tauri::command]
pub async fn manage_source(
    window: tauri::WebviewWindow,
    inbox: State<'_, Inbox>,
    provider: Provider,
    action: String,
    target: Option<String>,
    secret: Option<String>,
    client_id: Option<String>,
) -> Result<(), &'static str> {
    if window.label() != crate::window::LABEL {
        return Err("invalid");
    }
    let sources = window.try_state::<Connections>().ok_or("demo")?;
    match action.as_str() {
        "connect" => {
            sources
                .connect(
                    &inbox,
                    provider,
                    target.ok_or("invalid")?,
                    secret.ok_or("invalid")?,
                )
                .await
        }
        "oauth" => {
            sources
                .oauth(
                    &inbox,
                    provider,
                    target.unwrap_or_default(),
                    client_id.unwrap_or_default(),
                    secret.unwrap_or_default(),
                )
                .await
        }
        "cancel" => sources.cancel().await,
        "refresh" => sources.refresh(provider).await,
        "disconnect" => sources.remove(&inbox, provider).await,
        _ => Err("invalid"),
    }
}

mod key {
    use super::*;

    /// The development database key: 32 random bytes in a file only this user can read. The real
    /// database keeps its key in the Keychain.
    pub fn load_or_create(path: &Path) -> anyhow::Result<[u8; 32]> {
        if path.exists() {
            let bytes = std::fs::read(path)
                .with_context(|| format!("could not read {}", path.display()))?;
            return bytes
                .try_into()
                .map_err(|_| anyhow::anyhow!("{} is not a key", path.display()));
        }
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|e| anyhow::anyhow!("no random bytes: {e}"))?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options
            .open(path)
            .with_context(|| format!("could not create {}", path.display()))?;
        file.write_all(&key)?;
        file.sync_all()?;
        Ok(key)
    }

    #[cfg(test)]
    mod tests {
        use super::load_or_create;

        #[test]
        fn the_key_is_made_once_and_kept() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("k");
            let first = load_or_create(&path).unwrap();
            assert_eq!(load_or_create(&path).unwrap(), first);
            assert_ne!(first, [0u8; 32]);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600);
            }
        }

        #[test]
        fn a_damaged_key_is_an_error() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("k");
            std::fs::write(&path, b"short").unwrap();
            assert!(load_or_create(&path).is_err());
        }
    }
}
