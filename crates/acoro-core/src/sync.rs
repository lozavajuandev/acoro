// SPDX-License-Identifier: GPL-3.0-or-later

//! Saving a `sync/events` batch.
//!
//! [`apply_batch`] runs inside the store transaction that also saves the
//! cursor (rule 1). Receiving an event again changes nothing (rule 2), and a
//! new message from someone else reopens its conversation unless it is muted
//! (rule 6).

use acoro_protocol::{
    AgentState, ApprovalOutcome, ApprovalRequest, ApprovalResolved, BodyFormat, ConversationKind,
    ConversationUpsert, Event, IdentityUpsert, MessageDelete, MessageUpsert,
};
use acoro_store::{
    ApprovalStatus, ConversationRecord, IdentityUpdate, NewApproval, NewConversation, NewMessage,
    OutboxKind, OutboxStatus, StoreError, TriageStatus, UpsertOutcome, Writer,
};

use crate::clean;
use crate::outbox::after_sent;
use crate::time::parse_millis;

/// Why a batch was not saved.
#[derive(Debug)]
pub(crate) enum ApplyError {
    /// The batch is not valid; the connector gets `invalid params`.
    Invalid(String),
    /// The database failed.
    Store(StoreError),
}

impl From<StoreError> for ApplyError {
    fn from(error: StoreError) -> ApplyError {
        ApplyError::Store(error)
    }
}

/// What a saved batch changed.
#[derive(Debug, Default)]
pub(crate) struct Applied {
    /// Something the inbox shows changed.
    pub(crate) inbox: bool,
    /// Conversations whose message sent from the app was confirmed by the
    /// source's echo.
    pub(crate) outbox: Vec<i64>,
}

type Step<T = ()> = Result<T, ApplyError>;

/// Saves every event of a batch. The caller saves the cursor in the same
/// transaction.
pub(crate) fn apply_batch(
    w: &Writer<'_>,
    account_key: i64,
    events: &[Event],
    now: i64,
) -> Result<Applied, ApplyError> {
    let mut applied = Applied::default();
    for (index, event) in events.iter().enumerate() {
        let result = match event {
            Event::IdentityUpsert(event) => identity(w, account_key, event, now, &mut applied),
            Event::ConversationUpsert(event) => {
                conversation(w, account_key, event, now, &mut applied)
            }
            Event::MessageUpsert(event) => message(w, account_key, event, now, &mut applied),
            Event::MessageDelete(event) => delete(w, account_key, event, now, &mut applied),
            Event::ApprovalRequest(event) => {
                approval_request(w, account_key, event, now, &mut applied)
            }
            Event::ApprovalResolved(event) => {
                approval_resolved(w, account_key, event, now, &mut applied)
            }
            Event::Unknown => Ok(()),
        };
        result.map_err(|error| match error {
            ApplyError::Invalid(reason) => ApplyError::Invalid(format!("event {index}: {reason}")),
            other => other,
        })?;
    }
    Ok(applied)
}

/// Name of a conversation kind, as stored.
pub(crate) fn kind_name(kind: ConversationKind) -> &'static str {
    match kind {
        ConversationKind::Direct => "direct",
        ConversationKind::Group => "group",
        ConversationKind::Channel => "channel",
        ConversationKind::Thread => "thread",
        ConversationKind::Mail => "mail",
        ConversationKind::AgentSession => "agentSession",
        ConversationKind::ModelChat => "modelChat",
        ConversationKind::Other => "other",
    }
}

fn agent_state_name(state: AgentState) -> &'static str {
    match state {
        AgentState::Waiting => "waiting",
        AgentState::Ended => "ended",
        AgentState::Working => "working",
    }
}

/// Name of a body format, as stored.
pub(crate) fn format_name(format: BodyFormat) -> &'static str {
    match format {
        BodyFormat::Markdown => "markdown",
        BodyFormat::Html => "html",
        BodyFormat::Plain => "plain",
    }
}

fn millis(text: &str, field: &str) -> Step<i64> {
    parse_millis(text)
        .ok_or_else(|| ApplyError::Invalid(format!("{field} is not an RFC 3339 time: {text:?}")))
}

fn optional_millis(text: Option<&str>, field: &str) -> Step<Option<i64>> {
    text.map(|text| millis(text, field)).transpose()
}

fn identity(
    w: &Writer<'_>,
    account_key: i64,
    event: &IdentityUpsert,
    now: i64,
    applied: &mut Applied,
) -> Step {
    w.upsert_identity(
        account_key,
        &IdentityUpdate {
            remote_id: &event.identity_id,
            display_name: Some(&clean::name(&event.name)),
            address: event.address.as_deref(),
            contact: event.contact,
            is_me: event.is_me,
        },
        now,
    )?;
    applied.inbox = true;
    Ok(())
}

fn conversation(
    w: &Writer<'_>,
    account_key: i64,
    event: &ConversationUpsert,
    now: i64,
    applied: &mut Applied,
) -> Step {
    let read_up_to = optional_millis(event.read_up_to.as_deref(), "readUpTo")?;
    let counterpart_id = match &event.counterpart {
        Some(remote_id) => Some(
            w.upsert_identity(
                account_key,
                &IdentityUpdate {
                    remote_id,
                    ..IdentityUpdate::default()
                },
                now,
            )?
            .id,
        ),
        None => None,
    };
    let title = clean::name(&event.title);
    let kind = kind_name(event.kind);
    let agent_state = event.agent_state.map(agent_state_name);

    let Some(mut existing) = w.conversation_by_remote(account_key, &event.conversation_id)? else {
        w.insert_conversation(
            &NewConversation {
                account_key,
                remote_id: &event.conversation_id,
                kind,
                title: &title,
                folder: event.folder.as_deref(),
                counterpart_id,
                muted: event.muted.unwrap_or(false),
                following: event.following.unwrap_or(false),
                agent_state,
                archived: event.archived,
                placeholder: false,
                read_up_to,
                state: if event.archived == Some(true) {
                    TriageStatus::Done
                } else {
                    TriageStatus::Open
                },
            },
            now,
        )?;
        applied.inbox = true;
        return Ok(());
    };

    let was_archived = existing.archived == Some(true);
    existing.kind = kind.to_owned();
    existing.title = title;
    if event.folder.is_some() {
        existing.folder.clone_from(&event.folder);
    }
    if counterpart_id.is_some() {
        existing.counterpart_id = counterpart_id;
    }
    if let Some(muted) = event.muted {
        existing.muted = muted;
    }
    if let Some(following) = event.following {
        existing.following = following;
    }
    // The end of a turn is news even when its last message was already here,
    // or was written just before the person closed the conversation.
    let turn_ended = existing.agent_state.as_deref() == Some("working")
        && agent_state == Some("waiting")
        && event.archived != Some(true);
    if let Some(state) = agent_state {
        existing.agent_state = Some(state.to_owned());
    }
    if event.archived.is_some() {
        existing.archived = event.archived;
    }
    if let Some(read) = read_up_to {
        existing.read_up_to = Some(existing.read_up_to.map_or(read, |old| old.max(read)));
    }
    existing.placeholder = false;
    w.update_conversation(&existing, now)?;

    // Archiving or unarchiving at the source moves the conversation too.
    let triage = w.triage(existing.id)?;
    match event.archived {
        Some(true) if !was_archived && triage.state != TriageStatus::Done => {
            w.set_triage_from_source(existing.id, TriageStatus::Done, now)?;
        }
        Some(false) if was_archived && triage.state == TriageStatus::Done => {
            w.set_triage_from_source(existing.id, TriageStatus::Open, now)?;
        }
        _ => {}
    }
    if turn_ended {
        reopen(w, &existing, now)?;
    }
    applied.inbox = true;
    Ok(())
}

/// The conversation with `remote_id`, or a placeholder until the source
/// describes it (events can arrive out of order).
fn conversation_or_placeholder(
    w: &Writer<'_>,
    account_key: i64,
    remote_id: &str,
    title: Option<&str>,
    kind: &str,
    now: i64,
) -> Step<ConversationRecord> {
    if let Some(found) = w.conversation_by_remote(account_key, remote_id)? {
        return Ok(found);
    }
    Ok(w.insert_conversation(
        &NewConversation {
            account_key,
            remote_id,
            kind,
            title: title.unwrap_or(remote_id),
            folder: None,
            counterpart_id: None,
            muted: false,
            following: false,
            agent_state: None,
            archived: None,
            placeholder: true,
            read_up_to: None,
            state: TriageStatus::Open,
        },
        now,
    )?)
}

/// Reopens a closed or snoozed conversation, unless it is muted (rule 6).
fn reopen(w: &Writer<'_>, conversation: &ConversationRecord, now: i64) -> Step<bool> {
    if conversation.muted {
        return Ok(false);
    }
    if w.triage(conversation.id)?.state == TriageStatus::Open {
        return Ok(false);
    }
    w.set_triage_from_source(conversation.id, TriageStatus::Open, now)?;
    Ok(true)
}

fn message(
    w: &Writer<'_>,
    account_key: i64,
    event: &MessageUpsert,
    now: i64,
    applied: &mut Applied,
) -> Step {
    let sent_at = clean::time(millis(&event.sent_at, "sentAt")?, now);
    let edited_at = optional_millis(event.edited_at.as_deref(), "editedAt")?
        .map(|edited_at| clean::time(edited_at, now));
    let author_name = event.author_name.as_deref().map(clean::name);
    let text = clean::body(&event.body.text);
    let conversation = conversation_or_placeholder(
        w,
        account_key,
        &event.conversation_id,
        author_name.as_deref(),
        "other",
        now,
    )?;
    let author = w.upsert_identity(
        account_key,
        &IdentityUpdate {
            remote_id: &event.author,
            display_name: author_name.as_deref(),
            is_me: event.from_me.then_some(true),
            ..IdentityUpdate::default()
        },
        now,
    )?;
    let triage = w.triage(conversation.id)?;
    let newest_incoming = w.newest_incoming_at(conversation.id)?;

    let outcome = w.upsert_message(&NewMessage {
        account_key,
        conversation_id: conversation.id,
        remote_id: Some(&event.remote_id),
        client_id: event.client_id.as_deref(),
        author_id: Some(author.id),
        author_name: author_name.as_deref().unwrap_or(&author.display_name),
        from_me: event.from_me,
        sent_at,
        body_format: format_name(event.body.format),
        body: &text,
        mentions_me: event.mentions_me,
        to_me: event.to_me,
        recipient_count: event.recipient_count,
        bulk: event.bulk,
        reply_to: event.reply_to.as_deref(),
        edited_at,
    })?;

    match outcome {
        UpsertOutcome::Inserted(id) => {
            for attachment in &event.attachments {
                w.add_attachment(
                    id,
                    &attachment.id,
                    &attachment.name,
                    attachment.mime_type.as_deref(),
                    attachment.size,
                )?;
            }
            if event.from_me {
                // The person wrote from another place: they know these people now.
                for remote_id in &event.to {
                    let to = w.upsert_identity(
                        account_key,
                        &IdentityUpdate {
                            remote_id,
                            ..IdentityUpdate::default()
                        },
                        now,
                    )?;
                    w.mark_written_to(to.id, sent_at)?;
                }
                if let Some(counterpart) = conversation.counterpart_id {
                    w.mark_written_to(counterpart, sent_at)?;
                }
            } else {
                // New means newer than what the conversation had, so history
                // that arrives late does not reopen anything.
                let is_new = match newest_incoming {
                    Some(previous) => sent_at > previous,
                    None => sent_at > triage.changed_at,
                };
                // While an agent works it leaves notes. The end of its turn is what calls the person.
                let note = conversation.kind == "agentSession"
                    && conversation.agent_state.as_deref() == Some("working");
                if is_new && !note {
                    reopen(w, &conversation, now)?;
                }
            }
            applied.inbox = true;
        }
        UpsertOutcome::Edited(_) => applied.inbox = true,
        UpsertOutcome::Unchanged(id) => {
            // The echo of a message sent from the app proves it arrived.
            if let Some(client_id) = &event.client_id
                && let Some(item) = w.outbox_item(client_id)?
                && item.kind == OutboxKind::Message
                && item.message_id == Some(id)
                && item.state != OutboxStatus::Sent
            {
                w.confirm_sent(id, &event.remote_id, sent_at)?;
                w.set_outbox_state(&item.id, OutboxStatus::Sent, None, now)?;
                after_sent(w, &item, now)?;
                applied.outbox.push(conversation.id);
                applied.inbox = true;
            }
        }
    }
    Ok(())
}

fn delete(
    w: &Writer<'_>,
    account_key: i64,
    event: &MessageDelete,
    now: i64,
    applied: &mut Applied,
) -> Step {
    let conversation =
        conversation_or_placeholder(w, account_key, &event.conversation_id, None, "other", now)?;
    if w.delete_message(account_key, conversation.id, &event.remote_id)? {
        applied.inbox = true;
    }
    Ok(())
}

fn approval_request(
    w: &Writer<'_>,
    account_key: i64,
    event: &ApprovalRequest,
    now: i64,
    applied: &mut Applied,
) -> Step {
    let requested_at = millis(&event.requested_at, "requestedAt")?;
    let expires_at = optional_millis(event.expires_at.as_deref(), "expiresAt")?;
    // The command stays exactly as it would run. The views point out what it hides.
    let agent = clean::name(&event.agent);
    let conversation = conversation_or_placeholder(
        w,
        account_key,
        &event.conversation_id,
        Some(&agent),
        "agentSession",
        now,
    )?;
    let (approval, inserted) = w.insert_approval(&NewApproval {
        account_key,
        conversation_id: conversation.id,
        remote_id: &event.approval_id,
        agent: &agent,
        command: &event.command,
        cwd: &event.cwd,
        description: event.description.as_deref(),
        requested_at,
        expires_at,
    })?;
    if inserted {
        if approval.expires_at.is_none_or(|at| at > now) {
            reopen(w, &conversation, now)?;
        }
        applied.inbox = true;
    }
    Ok(())
}

fn approval_resolved(
    w: &Writer<'_>,
    account_key: i64,
    event: &ApprovalResolved,
    now: i64,
    applied: &mut Applied,
) -> Step {
    let resolved_at = optional_millis(event.resolved_at.as_deref(), "resolvedAt")?.unwrap_or(now);
    let Some(approval) = w.approval_by_remote(account_key, &event.approval_id)? else {
        return Ok(());
    };
    let answered = matches!(
        event.outcome,
        ApprovalOutcome::Approved | ApprovalOutcome::Rejected
    );
    let next = match approval.status {
        ApprovalStatus::Pending => Some(if answered {
            ApprovalStatus::AnsweredElsewhere
        } else {
            ApprovalStatus::Expired
        }),
        ApprovalStatus::Approved | ApprovalStatus::Rejected => {
            // The person answered from the app. Unless that answer reached
            // the source, someone answered first somewhere else, or it expired.
            let ours = if approval.status == ApprovalStatus::Approved {
                ApprovalOutcome::Approved
            } else {
                ApprovalOutcome::Rejected
            };
            let items: Vec<_> = w
                .outbox_for_conversation(approval.conversation_id)?
                .into_iter()
                .filter(|item| item.approval_id == Some(approval.id))
                .collect();
            let delivered = items.iter().any(|item| item.state == OutboxStatus::Sent);
            let in_flight = items.iter().any(|item| {
                matches!(
                    item.state,
                    OutboxStatus::Sending | OutboxStatus::Unconfirmed
                )
            });
            if delivered || (event.outcome == ours && in_flight) {
                None
            } else {
                for item in items
                    .iter()
                    .filter(|item| item.state == OutboxStatus::Queued)
                {
                    w.cancel_queued(&item.id)?;
                }
                Some(if answered {
                    ApprovalStatus::AnsweredElsewhere
                } else {
                    ApprovalStatus::Expired
                })
            }
        }
        ApprovalStatus::Expired | ApprovalStatus::AnsweredElsewhere => None,
    };
    if let Some(status) = next {
        w.set_approval_status(approval.id, status, resolved_at)?;
        applied.inbox = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use acoro_protocol::{AttachmentInfo, Body};
    use acoro_store::{NewAccount, Store};

    const NOON: i64 = 1_797_595_200_000; // 2026-12-18T12:00:00Z

    fn store() -> (Store, i64) {
        let mut store = Store::open_in_memory().unwrap();
        let key = store
            .write(|w| {
                w.upsert_account(&NewAccount {
                    id: "cuenta",
                    connector: "org.acoro.prueba",
                    source: "mattermost",
                    name: "Prueba",
                })
                .map(|account| account.key)
            })
            .unwrap();
        (store, key)
    }

    fn at(minutes: i64) -> String {
        crate::time::rfc3339(NOON + minutes * 60_000)
    }

    fn message(conversation: &str, remote: &str, minutes: i64, text: &str) -> Event {
        Event::MessageUpsert(MessageUpsert {
            conversation_id: conversation.into(),
            remote_id: remote.into(),
            author: "u_laura".into(),
            author_name: Some("Laura Méndez".into()),
            from_me: false,
            sent_at: at(minutes),
            body: Body::plain(text),
            mentions_me: false,
            to_me: false,
            recipient_count: None,
            bulk: false,
            to: Vec::new(),
            reply_to: None,
            edited_at: None,
            client_id: None,
            attachments: Vec::new(),
        })
    }

    fn channel(conversation: &str, title: &str) -> Event {
        Event::ConversationUpsert(ConversationUpsert {
            conversation_id: conversation.into(),
            kind: ConversationKind::Channel,
            title: title.into(),
            folder: None,
            counterpart: None,
            muted: None,
            following: None,
            archived: None,
            agent_state: None,
            read_up_to: None,
        })
    }

    fn apply(
        store: &mut Store,
        key: i64,
        events: Vec<Event>,
        now: i64,
    ) -> Result<Applied, ApplyError> {
        store.write(|w| apply_batch(w, key, &events, now))
    }

    fn state(store: &Store, key: i64, remote: &str) -> TriageStatus {
        let conversation = store
            .reader()
            .conversation_by_remote(key, remote)
            .unwrap()
            .unwrap();
        store.reader().triage(conversation.id).unwrap().state
    }

    #[test]
    fn a_message_from_the_future_does_not_silence_the_next_one() {
        let (mut store, key) = store();
        let year = 60 * 24 * 365;
        apply(
            &mut store,
            key,
            vec![message("c", "m1", year, "Trampa")],
            NOON,
        )
        .unwrap();
        let id = store
            .reader()
            .conversation_by_remote(key, "c")
            .unwrap()
            .unwrap()
            .id;
        assert_eq!(store.reader().newest_incoming_at(id).unwrap(), Some(NOON));
        store
            .write(|w| w.set_triage(id, TriageStatus::Done, None, NOON))
            .unwrap();
        let later = NOON + 60_000;
        apply(&mut store, key, vec![message("c", "m2", 1, "Real")], later).unwrap();
        assert_eq!(state(&store, key, "c"), TriageStatus::Open);
    }

    #[test]
    fn a_message_before_its_conversation_waits_in_a_placeholder() {
        let (mut store, key) = store();
        apply(
            &mut store,
            key,
            vec![message("c_diseno", "m1", 0, "Hola")],
            NOON,
        )
        .unwrap();
        let placeholder = store
            .reader()
            .conversation_by_remote(key, "c_diseno")
            .unwrap()
            .unwrap();
        assert!(placeholder.placeholder);
        assert_eq!(placeholder.kind, "other");

        apply(&mut store, key, vec![channel("c_diseno", "Diseño")], NOON).unwrap();
        let described = store
            .reader()
            .conversation(placeholder.id)
            .unwrap()
            .unwrap();
        assert!(!described.placeholder);
        assert_eq!(described.kind, "channel");
        assert_eq!(described.title, "Diseño");
        assert_eq!(store.reader().message_count().unwrap(), 1);
    }

    #[test]
    fn an_invalid_time_refuses_the_whole_batch() {
        let (mut store, key) = store();
        let mut bad = message("c_diseno", "m2", 1, "Mal");
        if let Event::MessageUpsert(event) = &mut bad {
            event.sent_at = "ayer".into();
        }
        let result = apply(
            &mut store,
            key,
            vec![
                channel("c_diseno", "Diseño"),
                message("c_diseno", "m1", 0, "Bien"),
                bad,
            ],
            NOON,
        );
        match result {
            Err(ApplyError::Invalid(reason)) => assert!(reason.starts_with("event 2:"), "{reason}"),
            other => panic!("expected an invalid batch, got {other:?}"),
        }
        assert_eq!(store.reader().message_count().unwrap(), 0);
        assert!(
            store
                .reader()
                .conversation_by_remote(key, "c_diseno")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn only_news_reopens_a_closed_conversation() {
        let (mut store, key) = store();
        apply(
            &mut store,
            key,
            vec![
                channel("c_diseno", "Diseño"),
                message("c_diseno", "m2", 10, "Segundo"),
            ],
            NOON + 10 * 60_000,
        )
        .unwrap();
        let id = store
            .reader()
            .conversation_by_remote(key, "c_diseno")
            .unwrap()
            .unwrap()
            .id;
        let later = NOON + 30 * 60_000;
        store
            .write(|w| w.set_triage(id, TriageStatus::Done, None, later))
            .unwrap();

        // The same message again, and older history, change nothing.
        apply(
            &mut store,
            key,
            vec![
                message("c_diseno", "m2", 10, "Segundo"),
                message("c_diseno", "m1", 5, "Primero"),
            ],
            later,
        )
        .unwrap();
        assert_eq!(state(&store, key, "c_diseno"), TriageStatus::Done);

        // A message sent before the person closed it, but newer than what the
        // conversation had, arrived late: the person has not seen it.
        apply(
            &mut store,
            key,
            vec![message("c_diseno", "m3", 20, "Tercero")],
            later,
        )
        .unwrap();
        assert_eq!(state(&store, key, "c_diseno"), TriageStatus::Open);
    }

    #[test]
    fn a_muted_conversation_stays_closed() {
        let (mut store, key) = store();
        let mut muted = channel("c_general", "General");
        if let Event::ConversationUpsert(event) = &mut muted {
            event.muted = Some(true);
        }
        apply(
            &mut store,
            key,
            vec![muted, message("c_general", "m1", 0, "Hola")],
            NOON,
        )
        .unwrap();
        let id = store
            .reader()
            .conversation_by_remote(key, "c_general")
            .unwrap()
            .unwrap()
            .id;
        store
            .write(|w| w.set_triage(id, TriageStatus::Done, None, NOON + 60_000))
            .unwrap();
        apply(
            &mut store,
            key,
            vec![message("c_general", "m2", 5, "Otra cosa")],
            NOON,
        )
        .unwrap();
        assert_eq!(state(&store, key, "c_general"), TriageStatus::Done);
    }

    #[test]
    fn the_end_of_a_turn_brings_an_agent_back_unless_muted() {
        for muted in [false, true] {
            let (mut store, key) = store();
            let session = |agent_state| {
                Event::ConversationUpsert(ConversationUpsert {
                    conversation_id: "s".into(),
                    kind: ConversationKind::AgentSession,
                    title: "tienda-web".into(),
                    folder: None,
                    counterpart: None,
                    muted: Some(muted),
                    following: None,
                    archived: None,
                    agent_state: Some(agent_state),
                    read_up_to: None,
                })
            };
            let mut tell = |events| {
                apply(&mut store, key, events, NOON).unwrap();
            };
            tell(vec![session(AgentState::Working)]);
            let id = store
                .reader()
                .conversation_by_remote(key, "s")
                .unwrap()
                .unwrap()
                .id;
            store
                .write(|w| w.set_triage(id, TriageStatus::Done, None, NOON))
                .unwrap();
            // Still working, even if it says how it goes.
            let note = message("s", "m0", 1, "Voy por la mitad");
            let works = vec![session(AgentState::Working), note];
            apply(&mut store, key, works, NOON).unwrap();
            assert_eq!(state(&store, key, "s"), TriageStatus::Done);
            // Its answer was written before the person closed the line.
            let answer = message("s", "m1", -1, "Listo");
            let ended = vec![session(AgentState::Waiting), answer];
            apply(&mut store, key, ended, NOON).unwrap();
            let expected = if muted {
                TriageStatus::Done
            } else {
                TriageStatus::Open
            };
            assert_eq!(state(&store, key, "s"), expected);
        }
    }

    #[test]
    fn archiving_at_the_source_closes_and_unarchiving_reopens() {
        let (mut store, key) = store();
        let mut mail = channel("t_1", "Contrato de arriendo");
        if let Event::ConversationUpsert(event) = &mut mail {
            event.kind = ConversationKind::Mail;
        }
        apply(
            &mut store,
            key,
            vec![mail.clone(), message("t_1", "m1", 0, "Hola")],
            NOON,
        )
        .unwrap();
        let mut archived = mail.clone();
        if let Event::ConversationUpsert(event) = &mut archived {
            event.archived = Some(true);
        }
        apply(&mut store, key, vec![archived], NOON).unwrap();
        assert_eq!(state(&store, key, "t_1"), TriageStatus::Done);
        let mut back = mail;
        if let Event::ConversationUpsert(event) = &mut back {
            event.archived = Some(false);
        }
        apply(&mut store, key, vec![back], NOON).unwrap();
        assert_eq!(state(&store, key, "t_1"), TriageStatus::Open);
    }

    #[test]
    fn attachments_are_kept_once() {
        let (mut store, key) = store();
        let mut with_file = message("t_1", "m1", 0, "Te adjunto el contrato.");
        if let Event::MessageUpsert(event) = &mut with_file {
            event.attachments = vec![AttachmentInfo {
                id: "a1".into(),
                name: "contrato-v3.pdf".into(),
                mime_type: Some("application/pdf".into()),
                size: Some(248_000),
            }];
        }
        apply(&mut store, key, vec![with_file.clone(), with_file], NOON).unwrap();
        let message = store
            .reader()
            .message_by_remote(key, "m1")
            .unwrap()
            .unwrap();
        let files = store.reader().attachments(message.id).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, Some(248_000));
    }
}
