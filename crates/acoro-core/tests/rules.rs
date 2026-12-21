// SPDX-License-Identifier: GPL-3.0-or-later

//! One test per rule of section 8 of the plan.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use acoro_connector_fake::{
    FakeAccount, FakeCall, Faults, SendFault, conversation, ids, incoming, register_all,
};
use acoro_core::{Decision, GroupKind, Lamp, ManualClock, OutboxState};
use acoro_protocol::{ApprovalDecision, ConversationKind, Event, SyncEventsParams, codes};
use acoro_store::{OutboxKind, OutboxStatus, Store};
use common::{
    Harness, KEY, ManualConnector, Place, by_id, eventually, friday, manual_spec, open, place, row,
    summary,
};

fn calls_of(harness: &Harness, wanted: impl Fn(&FakeCall) -> bool) -> Vec<FakeCall> {
    harness.calls(wanted)
}

async fn outbox_state(harness: &Harness, message_id: &str) -> Option<OutboxState> {
    harness.outbox_state(message_id).await
}

/// Rule 1: a batch from `sync/events` and its cursor are saved in one
/// transaction, and the batch is acknowledged only after it commits.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_1_a_batch_and_its_cursor_are_saved_together_before_the_ack() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let path = dir.path().join("acoro.db");
    let clock = Arc::new(ManualClock::new(friday()));
    let inbox = open(&path, &clock).await;
    let connector = Arc::new(ManualConnector::default());
    inbox
        .register_account(manual_spec(), connector.clone())
        .await
        .expect("the account starts");
    assert_eq!(connector.cursors(), vec![None]);
    let link = connector.link();

    let chat = Event::ConversationUpsert(conversation(
        "m-c-1",
        ConversationKind::Direct,
        "Inés Prado",
    ));
    let first = Event::MessageUpsert(incoming(
        "m-c-1",
        "m-1",
        "m-u-ines",
        "Inés Prado",
        friday(),
        "¿Vienes mañana al ensayo?",
    ));
    let ack = link
        .sync_events(SyncEventsParams {
            cursor: "c1".into(),
            events: vec![chat, first],
        })
        .await
        .expect("the batch is saved");
    assert_eq!(ack.cursor, "c1");

    // When the acknowledgement arrives, batch and cursor are on disk.
    let saved = |path: &std::path::Path| {
        let store = Store::open(path, &KEY).expect("the database opens");
        let reader = store.reader();
        let account = reader
            .account(common::MANUAL)
            .expect("the account reads")
            .expect("the account exists");
        (
            reader.cursor(account.key).expect("the cursor reads"),
            reader.message_count().expect("messages count"),
        )
    };
    assert_eq!(saved(&path), (Some("c1".to_owned()), 1));

    // One bad event refuses the whole batch: nothing of it is saved, and
    // neither is its cursor.
    let second = Event::MessageUpsert(incoming(
        "m-c-1",
        "m-2",
        "m-u-ines",
        "Inés Prado",
        friday(),
        "Empieza a las 6.",
    ));
    let mut broken = incoming("m-c-1", "m-3", "m-u-ines", "Inés Prado", friday(), "?");
    broken.sent_at = "ayer por la tarde".into();
    let refused = link
        .sync_events(SyncEventsParams {
            cursor: "c2".into(),
            events: vec![second, Event::MessageUpsert(broken)],
        })
        .await
        .expect_err("the batch is refused");
    assert_eq!(refused.code, codes::INVALID_PARAMS);
    assert_eq!(saved(&path), (Some("c1".to_owned()), 1));

    // After a restart, the account syncs from the saved cursor, and the old
    // link no longer reaches the inbox.
    drop(inbox);
    eventually("the old link to close", async || {
        link.is_closed().then_some(())
    })
    .await;
    let inbox = open(&path, &clock).await;
    let again = Arc::new(ManualConnector::default());
    inbox
        .register_account(manual_spec(), again.clone())
        .await
        .expect("the account starts again");
    assert_eq!(again.cursors(), vec![Some("c1".to_owned())]);
    assert!(
        link.sync_events(SyncEventsParams {
            cursor: "c9".into(),
            events: Vec::new(),
        })
        .await
        .is_err()
    );
    assert_eq!(saved(&path), (Some("c1".to_owned()), 1));
}

/// Rule 2: a remote message exists once per account; receiving it again
/// changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_2_a_remote_message_exists_once_per_account() {
    let clean = Harness::start().await;
    let messy = Harness::start_with(|world| {
        world.set_faults(Faults {
            batch_size: 3,
            duplicates: true,
            reorder: true,
        });
    })
    .await;
    let count = |harness: &Harness| {
        harness
            .store()
            .reader()
            .message_count()
            .expect("messages count")
    };
    assert_eq!(count(&messy), count(&clean));
    assert_eq!(
        summary(&messy.snapshot().await),
        summary(&clean.snapshot().await)
    );

    // The whole history again, as from a source that lost its place.
    for account in FakeAccount::ALL {
        messy.world.forget_cursor(account);
    }
    register_all(&messy.inbox, &messy.world)
        .await
        .expect("the accounts start again");
    messy.caught_up().await;
    assert_eq!(count(&messy), count(&clean));
    assert_eq!(
        summary(&messy.snapshot().await),
        summary(&clean.snapshot().await)
    );

    // The same remote id in another account is another message.
    messy.world.inject(
        FakeAccount::Whatsapp,
        Event::MessageUpsert(incoming(
            ids::CAMILA,
            "mm-p-1",
            ids::CAMILA_TORRES,
            "Camila Torres",
            friday(),
            "¿Te llegó la foto?",
        )),
    );
    messy.caught_up().await;
    assert_eq!(count(&messy), count(&clean) + 1);
}

/// A call to a source, and the states of the outbox items of its kind at
/// that moment.
type Seen = (OutboxKind, Vec<OutboxStatus>);

/// Rule 3: nothing goes to the network before it is in the outbox.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_3_nothing_goes_to_the_network_before_it_is_in_the_outbox() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let camila = row(&snapshot, "Camila Torres").id.clone();
    let approval = row(&snapshot, "Claude Code")
        .approval
        .clone()
        .expect("the agent asks");

    // At every call, look at the outbox with a connection of its own.
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let (path, record) = (harness.path.clone(), Arc::clone(&seen));
    harness.world.on_call(move |call| {
        let kind = match call {
            FakeCall::Send { .. } => OutboxKind::Message,
            FakeCall::MarkRead { .. } => OutboxKind::MarkRead,
            FakeCall::RespondApproval { .. } => OutboxKind::Approval,
            FakeCall::Archive { .. } => OutboxKind::Archive,
            _ => return,
        };
        let store = Store::open(&path, &KEY).expect("the database opens");
        let states = store
            .reader()
            .outbox_all()
            .expect("the outbox reads")
            .into_iter()
            .filter(|item| item.kind == kind)
            .map(|item| item.state)
            .collect();
        record.lock().expect("the lock").push((kind, states));
    });

    let reply = harness
        .inbox
        .reply(&laura, "La reviso antes de las 4.")
        .await
        .expect("the reply is queued");
    assert_eq!(reply.outbox, Some(OutboxState::Queued));
    harness
        .inbox
        .respond_approval(&approval.id, Decision::Once)
        .await
        .expect("the answer is queued");
    harness
        .inbox
        .conversation(&camila)
        .await
        .expect("the conversation opens");

    let seen = eventually("the three calls", async || {
        let seen = seen.lock().expect("the lock").clone();
        (seen.len() >= 3).then_some(seen)
    })
    .await;
    // Each call found its item saved as `sending`, and nothing else of its kind.
    for (kind, states) in &seen {
        assert_eq!(states, &vec![OutboxStatus::Sending], "{kind:?}");
    }
    let kinds: Vec<OutboxKind> = seen.iter().map(|(kind, _)| *kind).collect();
    for kind in [
        OutboxKind::Message,
        OutboxKind::Approval,
        OutboxKind::MarkRead,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} reached the source");
    }
    assert_eq!(harness.world.sent(FakeAccount::Mattermost).len(), 1);
}

/// Rule 4: an uncertain send is checked at the source before a retry is
/// offered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_4_an_uncertain_send_is_checked_before_a_retry() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let andres = row(&snapshot, "Andrés Ruiz").id.clone();
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let codex = row(&snapshot, "Codex").id.clone();
    // The echoes of the sources are held back, so only the check can settle
    // a send.
    for account in FakeAccount::ALL {
        harness.world.hold_sync(account, true);
    }
    let sends = |account: FakeAccount| {
        calls_of(
            &harness,
            |call| matches!(call, FakeCall::Send { account: a, .. } if *a == account),
        )
        .len()
    };
    let lookups = || calls_of(&harness, |call| matches!(call, FakeCall::Lookup { .. })).len();

    // Mail can look the message up: the answer was lost, but it arrived.
    harness
        .world
        .fail_next(FakeAccount::Mail, SendFault::LostResult);
    let arrived = harness
        .inbox
        .reply(&andres, "Recibido, lo leo hoy.")
        .await
        .expect("the reply is queued");
    eventually("the lost answer to be checked", async || {
        (outbox_state(&harness, &arrived.id).await == Some(OutboxState::Sent)).then_some(())
    })
    .await;
    assert_eq!((sends(FakeAccount::Mail), lookups()), (1, 1));
    assert_eq!(harness.world.sent(FakeAccount::Mail).len(), 1);

    // The request was lost: after the check it is failed, and it goes again
    // only when the person retries.
    harness
        .world
        .fail_next(FakeAccount::Mail, SendFault::LostRequest);
    let lost = harness
        .inbox
        .reply(&andres, "¿Me confirmas la fecha de la firma?")
        .await
        .expect("the reply is queued");
    eventually("the lost request to be checked", async || {
        (outbox_state(&harness, &lost.id).await == Some(OutboxState::Failed)).then_some(())
    })
    .await;
    assert_eq!((sends(FakeAccount::Mail), lookups()), (2, 2));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sends(FakeAccount::Mail), 2, "no retry without the person");
    harness
        .inbox
        .retry_send(&lost.id)
        .await
        .expect("the person retries");
    eventually("the retry", async || {
        (outbox_state(&harness, &lost.id).await == Some(OutboxState::Sent)).then_some(())
    })
    .await;
    assert_eq!(harness.world.sent(FakeAccount::Mail).len(), 2);

    // Mattermost ignores a repeat with the same client id: it is sent again
    // and the source keeps one.
    harness
        .world
        .fail_next(FakeAccount::Mattermost, SendFault::LostResult);
    let repeated = harness
        .inbox
        .reply(&laura, "Voy.")
        .await
        .expect("the reply is queued");
    eventually("the repeat with the same id", async || {
        (outbox_state(&harness, &repeated.id).await == Some(OutboxState::Sent)).then_some(())
    })
    .await;
    let client_ids: Vec<String> = calls_of(&harness, |call| {
        matches!(
            call,
            FakeCall::Send {
                account: FakeAccount::Mattermost,
                ..
            }
        )
    })
    .into_iter()
    .filter_map(|call| match call {
        FakeCall::Send { params, .. } => Some(params.client_id),
        _ => None,
    })
    .collect();
    assert_eq!(client_ids.len(), 2);
    assert_eq!(client_ids[0], client_ids[1]);
    assert_eq!(harness.world.sent(FakeAccount::Mattermost).len(), 1);

    // Agents cannot check: it stays unconfirmed until the person decides.
    harness
        .world
        .fail_next(FakeAccount::Agents, SendFault::LostResult);
    let unsure = harness
        .inbox
        .reply(&codex, "Sí, ábrelo.")
        .await
        .expect("the reply is queued");
    eventually("the send to stay unconfirmed", async || {
        (outbox_state(&harness, &unsure.id).await == Some(OutboxState::Unconfirmed)).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sends(FakeAccount::Agents), 1);
    assert_eq!(
        outbox_state(&harness, &unsure.id).await,
        Some(OutboxState::Unconfirmed)
    );
    harness
        .inbox
        .retry_send(&unsure.id)
        .await
        .expect("the person retries");
    eventually("the retry", async || {
        (outbox_state(&harness, &unsure.id).await == Some(OutboxState::Sent)).then_some(())
    })
    .await;
    assert_eq!(sends(FakeAccount::Agents), 2);

    // The echoes arrive at last and nothing shows twice.
    for account in FakeAccount::ALL {
        harness.world.hold_sync(account, false);
    }
    harness.caught_up().await;
    let mine = |detail: &acoro_core::ConversationDetail| {
        detail
            .messages
            .iter()
            .filter(|message| message.from_me)
            .count()
    };
    let detail = harness.inbox.conversation(&andres).await.expect("mail");
    assert_eq!(mine(&detail), 2);
    let detail = harness.inbox.conversation(&laura).await.expect("channel");
    assert_eq!(mine(&detail), 1);
}

/// Rule 5: *Done* and snooze work offline; their effect at the source goes
/// through the outbox.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_5_done_and_snooze_work_offline() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let andres = row(&snapshot, "Andrés Ruiz").id.clone();
    let valentina = row(&snapshot, "Valentina Ortiz").id.clone();
    harness.world.set_online(FakeAccount::Mail, false);
    eventually("mail to go offline", async || {
        let snapshot = harness.snapshot().await;
        snapshot
            .sources
            .iter()
            .any(|line| {
                line.account_id == FakeAccount::Mail.id()
                    && line.status == acoro_core::ConnectionStatus::Offline
            })
            .then_some(())
    })
    .await;

    harness.inbox.done(&andres).await.expect("done offline");
    harness
        .inbox
        .snooze(&valentina, "2026-12-21T09:00:00-05:00")
        .await
        .expect("snoozed offline");
    let snapshot = harness.snapshot().await;
    assert_eq!(place(&snapshot, &andres), Some(Place::Done));
    assert_eq!(place(&snapshot, &valentina), Some(Place::Held));
    assert_eq!(by_id(&snapshot, &valentina).lamp, Lamp::Hold);

    // Archiving waits in the outbox; snoozing has nothing to do at the source.
    let outbox = harness.outbox();
    assert_eq!(outbox.len(), 1);
    assert_eq!(outbox[0].kind, OutboxKind::Archive);
    assert_ne!(outbox[0].state, OutboxStatus::Sent);

    harness.world.set_online(FakeAccount::Mail, true);
    eventually("the archive to reach the source", async || {
        let outbox = harness.outbox();
        (outbox[0].state == OutboxStatus::Sent).then_some(())
    })
    .await;
    let archived = calls_of(&harness, |call| {
        matches!(call, FakeCall::Archive { params, .. }
            if params.conversation_id == ids::CONTRATO && params.archived)
    });
    assert!(!archived.is_empty());
    // The source's echo of the archive keeps it done.
    harness.caught_up().await;
    assert_eq!(place(&harness.snapshot().await, &andres), Some(Place::Done));
}

/// Rule 6: a new message reopens its conversation, unless it is muted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_6_a_new_message_reopens_unless_muted() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let camila = row(&snapshot, "Camila Torres").id.clone();
    let familia = row(&snapshot, "Familia").id.clone();
    harness.inbox.done(&camila).await.expect("done");
    harness.inbox.done(&familia).await.expect("done");

    // Old messages that arrive again do not reopen anything.
    harness.world.forget_cursor(FakeAccount::Whatsapp);
    harness
        .inbox
        .register_account(
            FakeAccount::Whatsapp.spec(),
            harness.world.connector(FakeAccount::Whatsapp),
        )
        .await
        .expect("the account starts again");
    harness.caught_up().await;
    let snapshot = harness.snapshot().await;
    assert_eq!(place(&snapshot, &camila), Some(Place::Done));
    assert_eq!(place(&snapshot, &familia), Some(Place::Done));

    // A new one does.
    harness.world.new_message(
        FakeAccount::Whatsapp,
        ids::CAMILA,
        ids::CAMILA_TORRES,
        "Camila Torres",
        "¿Sigue en pie lo de las 7?",
    );
    // Unless the conversation is muted.
    harness
        .world
        .update_conversation(FakeAccount::Whatsapp, ids::FAMILIA, |group| {
            group.muted = Some(true);
        });
    harness.world.new_message(
        FakeAccount::Whatsapp,
        ids::FAMILIA,
        ids::MARTA,
        "Marta",
        "Ya llegaron las fotos.",
    );
    harness.caught_up().await;
    let snapshot = harness.snapshot().await;
    assert_eq!(
        place(&snapshot, &camila),
        Some(Place::In(GroupKind::NeedsYou))
    );
    assert_eq!(by_id(&snapshot, &camila).lamp, Lamp::On);
    assert_eq!(place(&snapshot, &familia), Some(Place::Done));
}

/// Rule 7: nothing is marked read at the source without an action of the
/// person: opening the conversation or marking it done.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_7_nothing_is_marked_read_without_the_person() {
    let harness = Harness::start().await;
    let marks = || {
        calls_of(&harness, |call| matches!(call, FakeCall::MarkRead { .. }))
            .into_iter()
            .filter_map(|call| match call {
                FakeCall::MarkRead { params, .. } => Some(params.conversation_id),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    // Syncing, looking at the inbox, searching, reading one message and
    // new messages mark nothing.
    let snapshot = harness.snapshot().await;
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let codex = row(&snapshot, "Codex").id.clone();
    let hits = harness.inbox.search("propuesta", 10).await.expect("search");
    assert!(!hits.is_empty());
    harness
        .inbox
        .message(&hits[0].message_id)
        .await
        .expect("one message");
    harness.world.new_message(
        FakeAccount::Mattermost,
        ids::DISENO,
        ids::LAURA,
        "Laura Méndez",
        "¿Alcanzaste a verla?",
    );
    harness.caught_up().await;
    harness.inbox.housekeeping().await.expect("housekeeping");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(marks().is_empty());
    assert_eq!(by_id(&harness.snapshot().await, &laura).unread, 3);

    // Opening the conversation does.
    harness
        .inbox
        .conversation(&laura)
        .await
        .expect("the conversation opens");
    eventually("the mark when opening", async || {
        (marks() == vec![ids::DISENO.to_owned()]).then_some(())
    })
    .await;
    assert_eq!(by_id(&harness.snapshot().await, &laura).unread, 0);

    // So does *Done*, where Done means that at the source, for what came
    // after.
    harness.world.new_message(
        FakeAccount::Mattermost,
        ids::DISENO,
        ids::LAURA,
        "Laura Méndez",
        "Ya la ajusté.",
    );
    harness.caught_up().await;
    harness.inbox.done(&laura).await.expect("done");
    eventually("the mark when done", async || {
        (marks().len() == 2).then_some(())
    })
    .await;

    // Agents have nothing to mark: Done stays in the inbox.
    harness.inbox.done(&codex).await.expect("done");
    harness
        .inbox
        .conversation(&codex)
        .await
        .expect("the session opens");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(marks().len(), 2);
}

/// Rule 8: every send and every approval comes from an action of the
/// person and is logged.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rule_8_sends_and_approvals_come_from_the_person_and_are_logged() {
    let harness = Harness::start().await;
    let leaves = || {
        calls_of(&harness, |call| {
            matches!(
                call,
                FakeCall::Send { .. } | FakeCall::RespondApproval { .. }
            )
        })
    };

    // Nothing leaves by itself: syncing, looking and housekeeping send nothing.
    let snapshot = harness.snapshot().await;
    harness.inbox.housekeeping().await.expect("housekeeping");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(leaves().is_empty());
    assert!(harness.audit_actions().is_empty());

    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let approval = row(&snapshot, "Claude Code")
        .approval
        .clone()
        .expect("the agent asks");
    let reply = harness
        .inbox
        .reply(&laura, "La reviso antes de las 4.")
        .await
        .expect("the reply is queued");
    let answered = harness
        .inbox
        .respond_approval(&approval.id, Decision::Once)
        .await
        .expect("the answer is queued");
    assert_eq!(answered.status, acoro_core::ApprovalStatus::Approved);
    eventually("the reply to arrive", async || {
        (outbox_state(&harness, &reply.id).await == Some(OutboxState::Sent)).then_some(())
    })
    .await;

    let leaves = leaves();
    assert_eq!(leaves.len(), 2);
    assert!(leaves.iter().any(|call| matches!(call,
        FakeCall::RespondApproval { params, .. }
            if params.approval_id == ids::PUSH && params.decision == ApprovalDecision::Once)));

    let log = harness
        .store()
        .reader()
        .audit_log()
        .expect("the audit log reads");
    let send = log
        .iter()
        .find(|entry| entry.action == "message.send")
        .expect("the send is logged");
    assert_eq!(
        send.account_id.as_deref(),
        Some(FakeAccount::Mattermost.id())
    );
    let approve = log
        .iter()
        .find(|entry| entry.action == "approval.approve")
        .expect("the approval is logged");
    let detail = approve.detail.as_deref().unwrap_or_default();
    assert!(detail.contains("git push origin arreglo-cobro-duplicado"));
    assert!(detail.contains("~/proyectos/tienda-web"));
}
