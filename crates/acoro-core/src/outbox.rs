// SPDX-License-Identifier: GPL-3.0-or-later

//! The outbox worker of an account.
//!
//! Everything that goes to a source waits in the outbox first (rule 3). The
//! worker marks an item `sending` and commits before it calls the connector,
//! so after a crash the item is `unconfirmed`: never lost, never sent again
//! blindly. An uncertain send is checked at the source before a retry is
//! offered (rule 4), as the connector's dedupe mode allows:
//!
//! - `native`: send again with the same client id; the source ignores a repeat.
//! - `lookup`: ask whether it arrived. If it did not, it is failed and the
//!   person can retry.
//! - `none`: it stays unconfirmed until the person decides to retry.

use std::sync::{Arc, Weak};
use std::time::Duration;

use acoro_protocol::{
    ApprovalRespondParams, ArchiveParams, DedupeMode, MarkReadParams, MessageLookupParams,
    MessageSendParams, MessageSendResult, RpcError, codes,
};
use acoro_store::{
    ApprovalStatus, NewAuditEntry, OutboxKind, OutboxRecord, OutboxStatus, StoreError,
    TriageStatus, Writer,
};
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio::sync::Notify;

use crate::connector::{BoxFuture, RpcResult};
use crate::error::Result;
use crate::inbox::{Runtime, Shared};
use crate::time::{parse_millis, rfc3339};
use crate::view::CoreEvent;

/// First wait before trying again after a temporary failure.
const FIRST_RETRY: Duration = Duration::from_millis(250);

/// Longest wait between tries.
const LAST_RETRY: Duration = Duration::from_secs(60);

/// A connector that does not answer in this time may or may not have done
/// the work.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// How a pass over the outbox ended.
pub(crate) enum Pass {
    /// Nothing left to do: wait for a nudge.
    Idle,
    /// Something has to be tried again later.
    Retry,
    /// The account stopped or has another connector.
    Stop,
}

/// What to do after one item.
enum Step {
    /// Go on with the next item.
    Next,
    /// Stop this pass and try again later.
    Wait,
}

/// Why a call failed.
enum Trouble {
    /// Nothing happened at the source; try again later.
    Transient,
    /// It may or may not have happened.
    Unknown,
    /// The approval expired.
    Expired,
    /// The approval was answered somewhere else.
    AnsweredElsewhere,
    /// It will not work by trying again.
    Permanent,
}

fn trouble(error: &RpcError) -> Trouble {
    match error.code {
        codes::NOT_CONNECTED | codes::RATE_LIMITED | codes::NEEDS_REAUTH => Trouble::Transient,
        // A connector that failed inside may have sent before failing.
        codes::OUTCOME_UNKNOWN | codes::INTERNAL_ERROR => Trouble::Unknown,
        codes::APPROVAL_EXPIRED => Trouble::Expired,
        codes::APPROVAL_ALREADY_ANSWERED => Trouble::AnsweredElsewhere,
        _ => Trouble::Permanent,
    }
}

/// What a successful call returned.
enum Called {
    Sent(MessageSendResult),
    Done,
}

/// The worker of one account. It ends when the inbox closes or the account
/// is registered again.
pub(crate) async fn run(
    inbox: Weak<Shared>,
    account_id: String,
    generation: u64,
    wake: Arc<Notify>,
) {
    let mut delay = FIRST_RETRY;
    loop {
        let pass = {
            let Some(shared) = inbox.upgrade() else {
                return;
            };
            shared.outbox_pass(&account_id, generation).await
        };
        match pass {
            Pass::Stop => return,
            Pass::Idle => {
                delay = FIRST_RETRY;
                wake.notified().await;
            }
            Pass::Retry => {
                let nudged = tokio::select! {
                    () = wake.notified() => true,
                    () = tokio::time::sleep(delay) => false,
                };
                delay = if nudged {
                    FIRST_RETRY
                } else {
                    (delay * 2).min(LAST_RETRY)
                };
            }
        }
    }
}

fn decode<T: DeserializeOwned>(item: &OutboxRecord) -> RpcResult<T> {
    serde_json::from_str(&item.payload)
        .map_err(|error| RpcError::invalid_params(format!("stored payload: {error}")))
}

async fn timed<T>(call: BoxFuture<'_, RpcResult<T>>) -> RpcResult<T> {
    tokio::time::timeout(CALL_TIMEOUT, call)
        .await
        .unwrap_or_else(|_| {
            Err(RpcError::outcome_unknown(
                "the connector did not answer in time",
            ))
        })
}

async fn call(runtime: &Runtime, item: &OutboxRecord) -> RpcResult<Called> {
    let connector = &runtime.connector;
    match item.kind {
        OutboxKind::Message => {
            // Permissions may have changed since the message was queued.
            if !runtime.capabilities.send_messages {
                return Err(RpcError::not_supported("message/send"));
            }
            let params: MessageSendParams = decode(item)?;
            timed(connector.send(params)).await.map(Called::Sent)
        }
        OutboxKind::MarkRead => {
            let params: MarkReadParams = decode(item)?;
            timed(connector.mark_read(params))
                .await
                .map(|_| Called::Done)
        }
        OutboxKind::Archive => {
            let params: ArchiveParams = decode(item)?;
            timed(connector.archive(params)).await.map(|_| Called::Done)
        }
        OutboxKind::Approval => {
            let params: ApprovalRespondParams = decode(item)?;
            timed(connector.respond_approval(params))
                .await
                .map(|_| Called::Done)
        }
    }
}

fn audit_item(
    w: &Writer<'_>,
    item: &OutboxRecord,
    action: &str,
    detail: serde_json::Value,
    now: i64,
) -> Result<(), StoreError> {
    let account = w.account_by_key(item.account_key)?;
    let detail = detail.to_string();
    w.audit(
        &NewAuditEntry {
            action,
            account_id: account.as_ref().map(|account| account.id.as_str()),
            conversation_id: item.conversation_id,
            outbox_id: Some(&item.id),
            detail: Some(&detail),
        },
        now,
    )?;
    Ok(())
}

/// After a reply arrives, its conversation no longer needs the person: it
/// is done, unless something newer came in meanwhile. A session of an agent
/// stays: the reply is its next turn, and the source tells when it ends.
pub(crate) fn after_sent(w: &Writer<'_>, item: &OutboxRecord, now: i64) -> Result<(), StoreError> {
    let (OutboxKind::Message, Some(conversation_id)) = (item.kind, item.conversation_id) else {
        return Ok(());
    };
    if w.triage(conversation_id)?.state != TriageStatus::Open
        || w.conversation(conversation_id)?
            .is_some_and(|conversation| conversation.kind == "agentSession")
    {
        return Ok(());
    }
    let newer = w
        .newest_incoming_at(conversation_id)?
        .is_some_and(|at| at > item.created_at);
    if !newer {
        w.set_triage(conversation_id, TriageStatus::Done, None, now)?;
    }
    Ok(())
}

/// What a settled item changed.
struct Settled {
    step: Step,
    changed: bool,
}

fn settle_in_store(
    w: &Writer<'_>,
    item: &OutboxRecord,
    result: RpcResult<Called>,
    now: i64,
) -> Result<Settled> {
    // Something else may have settled it meanwhile, such as the source's echo.
    match w.outbox_item(&item.id)? {
        Some(current) if current.state != OutboxStatus::Sent => {}
        _ => {
            return Ok(Settled {
                step: Step::Next,
                changed: false,
            });
        }
    }
    let error = match result {
        Ok(Called::Sent(sent)) => {
            // Without an id, the echo brings it.
            if let Some(message_id) = item.message_id
                && !sent.remote_id.is_empty()
            {
                let sent_at = parse_millis(&sent.sent_at).unwrap_or(now);
                w.confirm_sent(message_id, &sent.remote_id, sent_at)?;
            }
            w.set_outbox_state(&item.id, OutboxStatus::Sent, None, now)?;
            audit_item(
                w,
                item,
                "message.sent",
                json!({ "attempts": item.attempts + 1 }),
                now,
            )?;
            after_sent(w, item, now)?;
            return Ok(Settled {
                step: Step::Next,
                changed: true,
            });
        }
        Ok(Called::Done) => {
            w.set_outbox_state(&item.id, OutboxStatus::Sent, None, now)?;
            if item.kind == OutboxKind::Archive
                && let Ok(params) = decode::<ArchiveParams>(item)
                && let Some(conversation_id) = item.conversation_id
                && let Some(mut conversation) = w.conversation(conversation_id)?
            {
                conversation.archived = Some(params.archived);
                w.update_conversation(&conversation, now)?;
            }
            return Ok(Settled {
                step: Step::Next,
                changed: item.kind == OutboxKind::Approval,
            });
        }
        Err(error) => error,
    };

    let message = Some(error.message.as_str());
    let is_message = item.kind == OutboxKind::Message;
    let settled = match trouble(&error) {
        Trouble::Transient => {
            w.set_outbox_state(&item.id, OutboxStatus::Queued, message, now)?;
            Settled {
                step: Step::Wait,
                changed: is_message,
            }
        }
        Trouble::Unknown => {
            if matches!(item.kind, OutboxKind::Message | OutboxKind::Approval) {
                w.set_outbox_state(&item.id, OutboxStatus::Unconfirmed, message, now)?;
                if is_message {
                    audit_item(
                        w,
                        item,
                        "message.unconfirmed",
                        json!({ "code": error.code }),
                        now,
                    )?;
                }
            } else {
                // Marking read and archiving can simply happen twice.
                w.set_outbox_state(&item.id, OutboxStatus::Queued, message, now)?;
            }
            Settled {
                step: Step::Wait,
                changed: is_message,
            }
        }
        Trouble::Expired | Trouble::AnsweredElsewhere if item.kind == OutboxKind::Approval => {
            w.set_outbox_state(&item.id, OutboxStatus::Failed, message, now)?;
            if let Some(approval_id) = item.approval_id {
                let status = if matches!(trouble(&error), Trouble::Expired) {
                    ApprovalStatus::Expired
                } else {
                    ApprovalStatus::AnsweredElsewhere
                };
                w.set_approval_status(approval_id, status, now)?;
            }
            Settled {
                step: Step::Next,
                changed: true,
            }
        }
        Trouble::Expired | Trouble::AnsweredElsewhere | Trouble::Permanent => {
            w.set_outbox_state(&item.id, OutboxStatus::Failed, message, now)?;
            if is_message {
                audit_item(
                    w,
                    item,
                    "message.failed",
                    json!({ "code": error.code }),
                    now,
                )?;
            }
            if item.kind == OutboxKind::Approval
                && let Some(approval_id) = item.approval_id
            {
                // The answer did not reach the agent: the person can answer again.
                w.set_approval_status(approval_id, ApprovalStatus::Pending, now)?;
                if let Some(conversation_id) = item.conversation_id {
                    w.set_triage(conversation_id, TriageStatus::Open, None, now)?;
                }
            }
            Settled {
                step: Step::Next,
                changed: true,
            }
        }
    };
    Ok(settled)
}

impl Shared {
    /// One pass over the outbox of an account, oldest first.
    pub(crate) async fn outbox_pass(self: &Arc<Self>, account_id: &str, generation: u64) -> Pass {
        let Some(runtime) = self.runtime(account_id, generation) else {
            return Pass::Stop;
        };
        let key = runtime.key;
        let items = match self.read(move |r| Ok(r.outbox_work(key)?)).await {
            Ok(items) => items,
            Err(error) => {
                tracing::warn!(%error, account = account_id, "could not read the outbox");
                return Pass::Retry;
            }
        };
        for item in items {
            if !self.is_current(account_id, generation) {
                return Pass::Stop;
            }
            let step = match item.state {
                OutboxStatus::Queued => self.deliver(&runtime, item).await,
                OutboxStatus::Unconfirmed => self.verify(&runtime, item).await,
                _ => Step::Next,
            };
            if matches!(step, Step::Wait) {
                return Pass::Retry;
            }
        }
        Pass::Idle
    }

    /// Hands one item to the connector.
    async fn deliver(self: &Arc<Self>, runtime: &Runtime, item: OutboxRecord) -> Step {
        let now = self.now_ms();
        if item.kind == OutboxKind::Approval {
            // An answer that waited until its request expired is not sent.
            let (item_id, approval_id) = (item.id.clone(), item.approval_id);
            let expired = self
                .write(move |w| {
                    let Some(approval) =
                        approval_id.map(|id| w.approval(id)).transpose()?.flatten()
                    else {
                        return Ok(false);
                    };
                    if !approval.expires_at.is_some_and(|at| at <= now) {
                        return Ok(false);
                    }
                    w.set_outbox_state(
                        &item_id,
                        OutboxStatus::Failed,
                        Some("the request expired before the answer left"),
                        now,
                    )?;
                    w.set_approval_status(approval.id, ApprovalStatus::Expired, now)?;
                    Ok(true)
                })
                .await;
            match expired {
                Ok(false) => {}
                Ok(true) => {
                    self.emit(CoreEvent::InboxChanged);
                    return Step::Next;
                }
                Err(_) => return Step::Wait,
            }
        }

        // Saved as sending, and committed, before the network (rule 3).
        let item_id = item.id.clone();
        if let Err(error) = self
            .write(move |w| Ok(w.set_outbox_state(&item_id, OutboxStatus::Sending, None, now)?))
            .await
        {
            tracing::warn!(%error, "could not mark an outbox item as sending");
            return Step::Wait;
        }
        if item.kind == OutboxKind::Message {
            self.emit_outbox(item.conversation_id);
        }

        let result = call(runtime, &item).await;
        let now = self.now_ms();
        let conversation_id = item.conversation_id;
        let is_message = item.kind == OutboxKind::Message;
        match self
            .write(move |w| settle_in_store(w, &item, result, now))
            .await
        {
            Ok(settled) => {
                if settled.changed {
                    if is_message {
                        self.emit_outbox(conversation_id);
                    } else {
                        self.emit(CoreEvent::InboxChanged);
                    }
                }
                settled.step
            }
            Err(error) => {
                // It stays `sending`: after a restart it is checked at the source.
                tracing::warn!(%error, "could not save what the connector answered");
                Step::Wait
            }
        }
    }

    /// Checks an unconfirmed item at the source before anything is sent again.
    async fn verify(self: &Arc<Self>, runtime: &Runtime, item: OutboxRecord) -> Step {
        match item.kind {
            // Losing permission cannot tell us whether a previous send arrived.
            OutboxKind::Message if !runtime.capabilities.send_messages => Step::Next,
            OutboxKind::Message => match runtime.capabilities.send_dedupe {
                // The person decides; see `Inbox::retry_send`.
                DedupeMode::None => Step::Next,
                // The source ignores a repeat with the same client id.
                DedupeMode::Native => self.deliver(runtime, item).await,
                DedupeMode::Lookup => self.look_up(runtime, item).await,
            },
            // Answering again with the same client id is harmless, and
            // marking read or archiving twice too.
            OutboxKind::Approval | OutboxKind::MarkRead | OutboxKind::Archive => {
                self.deliver(runtime, item).await
            }
        }
    }

    /// `message/lookup`: did the uncertain send arrive?
    async fn look_up(self: &Arc<Self>, runtime: &Runtime, item: OutboxRecord) -> Step {
        let Ok(sent) = decode::<MessageSendParams>(&item) else {
            return Step::Next;
        };
        let params = MessageLookupParams {
            conversation_id: sent.conversation_id,
            client_id: sent.client_id,
            body: sent.body,
            since: rfc3339(item.created_at),
        };
        let found = match timed(runtime.connector.lookup(params)).await {
            Ok(found) => found,
            Err(error) => {
                return match trouble(&error) {
                    Trouble::Transient | Trouble::Unknown => Step::Wait,
                    _ => {
                        tracing::warn!(code = error.code, "the source cannot check a send");
                        Step::Next
                    }
                };
            }
        };
        let now = self.now_ms();
        let conversation_id = item.conversation_id;
        let saved = self
            .write(move |w| {
                match w.outbox_item(&item.id)? {
                    Some(current) if current.state == OutboxStatus::Unconfirmed => {}
                    _ => return Ok(false),
                }
                if found.found {
                    if let (Some(message_id), Some(remote_id)) =
                        (item.message_id, found.remote_id.as_deref())
                    {
                        let sent_at = found
                            .sent_at
                            .as_deref()
                            .and_then(parse_millis)
                            .unwrap_or(now);
                        w.confirm_sent(message_id, remote_id, sent_at)?;
                    }
                    w.set_outbox_state(&item.id, OutboxStatus::Sent, None, now)?;
                    audit_item(w, &item, "message.sent", json!({ "checked": true }), now)?;
                    after_sent(w, &item, now)?;
                } else {
                    w.set_outbox_state(
                        &item.id,
                        OutboxStatus::Failed,
                        Some("checked at the source: it did not arrive"),
                        now,
                    )?;
                    audit_item(w, &item, "message.failed", json!({ "checked": true }), now)?;
                }
                Ok(true)
            })
            .await;
        match saved {
            Ok(changed) => {
                if changed {
                    self.emit_outbox(conversation_id);
                }
                Step::Next
            }
            Err(_) => Step::Wait,
        }
    }
}
