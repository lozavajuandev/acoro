// SPDX-License-Identifier: GPL-3.0-or-later

//! The fictional sources misbehave on purpose: repeated and reordered
//! events, connections that drop in the middle of a send, answers that get
//! lost, the app dying while a call is open, and approvals that expire or
//! are answered somewhere else.

mod common;

use std::time::Duration;

use acoro_connector_fake::{FakeAccount, FakeCall, Faults, SendFault, ids, register_all};
use acoro_core::{ApprovalStatus, ConnectionStatus, Decision, OutboxState};
use acoro_store::{OutboxKind, OutboxStatus};
use common::{Harness, eventually, row, summary};
use jiff::SignedDuration;

fn sends(harness: &Harness, account: FakeAccount) -> usize {
    harness
        .calls(|call| matches!(call, FakeCall::Send { account: a, .. } if *a == account))
        .len()
}

fn lookups(harness: &Harness) -> usize {
    harness
        .calls(|call| matches!(call, FakeCall::Lookup { .. }))
        .len()
}

fn answers(harness: &Harness) -> Vec<(String, String)> {
    harness
        .calls(|call| matches!(call, FakeCall::RespondApproval { .. }))
        .into_iter()
        .filter_map(|call| match call {
            FakeCall::RespondApproval { params, .. } => {
                Some((params.approval_id, params.client_id))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_and_reordered_events_change_nothing() {
    let clean = summary(&Harness::start().await.snapshot().await);
    for seed in 1..=6 {
        let batch_size = 2 + usize::try_from(seed % 4).unwrap_or_default();
        let messy = Harness::start_seeded(seed, |world| {
            world.set_faults(Faults {
                batch_size,
                duplicates: true,
                reorder: true,
            });
        })
        .await;
        assert_eq!(
            summary(&messy.snapshot().await),
            clean,
            "seed {seed}, batches of {batch_size}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connection_cut_before_delivery_waits_and_sends_once() {
    let harness = Harness::start().await;
    let laura = harness.id_of("Laura Méndez").await;
    harness
        .world
        .fail_next(FakeAccount::Mattermost, SendFault::CutBeforeDelivery);
    let reply = harness
        .inbox
        .reply(&laura, "Ya la vi, me gusta mucho.")
        .await
        .expect("the reply is queued");

    eventually(
        "the account to go offline with the reply queued",
        async || {
            let snapshot = harness.snapshot().await;
            let offline = snapshot.sources.iter().any(|line| {
                line.account_id == FakeAccount::Mattermost.id()
                    && line.status == ConnectionStatus::Offline
            });
            let queued = harness.outbox_state(&reply.id).await == Some(OutboxState::Queued);
            (offline && queued).then_some(())
        },
    )
    .await;
    assert!(harness.world.sent(FakeAccount::Mattermost).is_empty());

    harness.world.set_online(FakeAccount::Mattermost, true);
    harness.wait_outbox(&reply.id, OutboxState::Sent).await;
    assert_eq!(harness.world.sent(FakeAccount::Mattermost).len(), 1);
    assert_eq!(
        harness.world.sent(FakeAccount::Mattermost)[0].text,
        "Ya la vi, me gusta mucho."
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connection_cut_after_delivery_is_checked_not_sent_again() {
    let harness = Harness::start().await;
    let andres = harness.id_of("Andrés Ruiz").await;
    harness.world.hold_sync(FakeAccount::Mail, true);
    harness
        .world
        .fail_next(FakeAccount::Mail, SendFault::CutAfterDelivery);
    let reply = harness
        .inbox
        .reply(&andres, "Perfecto, firmamos el lunes.")
        .await
        .expect("the reply is queued");

    // It arrived, but the app cannot know: unconfirmed, and nothing is sent
    // again while the source cannot be asked.
    harness
        .wait_outbox(&reply.id, OutboxState::Unconfirmed)
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(sends(&harness, FakeAccount::Mail), 1);
    assert_eq!(
        harness.outbox_state(&reply.id).await,
        Some(OutboxState::Unconfirmed)
    );

    // Back online, the check finds it.
    harness.world.set_online(FakeAccount::Mail, true);
    harness.wait_outbox(&reply.id, OutboxState::Sent).await;
    assert_eq!(sends(&harness, FakeAccount::Mail), 1);
    assert!(lookups(&harness) >= 1);
    assert_eq!(harness.world.sent(FakeAccount::Mail).len(), 1);

    harness.world.hold_sync(FakeAccount::Mail, false);
    harness.caught_up().await;
    assert_eq!(
        harness.mine(&andres).await,
        vec!["Perfecto, firmamos el lunes."]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_crash_in_the_middle_of_a_send_is_checked_after_the_restart() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let andres = row(&snapshot, "Andrés Ruiz").id.clone();
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let codex = row(&snapshot, "Codex").id.clone();
    // The sources accept the messages and the calls never return; their
    // echoes are held back.
    for account in [
        FakeAccount::Mail,
        FakeAccount::Mattermost,
        FakeAccount::Agents,
    ] {
        harness.world.hold_sync(account, true);
        harness.world.fail_next(account, SendFault::Hang);
    }
    let mail = harness
        .inbox
        .reply(&andres, "Firmo el lunes a primera hora.")
        .await
        .expect("queued");
    let channel = harness
        .inbox
        .reply(&laura, "Ya la revisé.")
        .await
        .expect("queued");
    let session = harness
        .inbox
        .reply(&codex, "Sí, abre el PR.")
        .await
        .expect("queued");
    eventually("the three sources to receive them", async || {
        [
            FakeAccount::Mail,
            FakeAccount::Mattermost,
            FakeAccount::Agents,
        ]
        .into_iter()
        .all(|account| harness.world.sent(account).len() == 1)
        .then_some(())
    })
    .await;

    // The app dies with the three calls open: on disk they are `sending`.
    let harness = harness.restart().await;
    let states: Vec<OutboxStatus> = harness
        .outbox()
        .into_iter()
        .filter(|item| item.kind == OutboxKind::Message)
        .map(|item| item.state)
        .collect();
    assert_eq!(states, vec![OutboxStatus::Sending; 3]);

    register_all(&harness.inbox, &harness.world)
        .await
        .expect("the accounts start again");
    // Mail asks the source; Mattermost sends again with the same id, which
    // the source ignores.
    harness.wait_outbox(&mail.id, OutboxState::Sent).await;
    harness.wait_outbox(&channel.id, OutboxState::Sent).await;
    assert_eq!(sends(&harness, FakeAccount::Mail), 1);
    assert_eq!(lookups(&harness), 1);
    assert_eq!(sends(&harness, FakeAccount::Mattermost), 2);
    // Agents cannot be asked: the person decides.
    harness
        .wait_outbox(&session.id, OutboxState::Unconfirmed)
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(sends(&harness, FakeAccount::Agents), 1);

    for account in FakeAccount::ALL {
        assert!(harness.world.sent(account).len() <= 1, "{account:?}");
        harness.world.hold_sync(account, false);
    }
    harness.caught_up().await;
    assert_eq!(
        harness.mine(&andres).await,
        vec!["Firmo el lunes a primera hora."]
    );
    assert_eq!(harness.mine(&laura).await, vec!["Ya la revisé."]);
    let audit = harness.audit_actions();
    assert_eq!(
        audit
            .iter()
            .filter(|action| *action == "message.send")
            .count(),
        3
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn approvals_that_expired_or_were_answered_elsewhere_cannot_be_approved() {
    let harness = Harness::start().await;
    let pending = async |command: &str| {
        let snapshot = harness.snapshot().await;
        let approval = row(&snapshot, "Claude Code")
            .approval
            .clone()
            .expect("an approval");
        assert_eq!(approval.command, command);
        assert_eq!(approval.status, ApprovalStatus::Pending);
        approval.id
    };

    // The first request is approved once.
    let push = pending("git push origin arreglo-cobro-duplicado").await;
    let approved = harness
        .inbox
        .respond_approval(&push, Decision::Once)
        .await
        .expect("answered");
    assert_eq!(approved.status, ApprovalStatus::Approved);
    assert!(approved.answered_at.is_some());
    // Answering again changes nothing and sends nothing.
    let again = harness
        .inbox
        .respond_approval(&push, Decision::Reject)
        .await
        .expect("refused");
    assert_eq!(again.status, ApprovalStatus::Approved);
    assert_eq!(answers(&harness).len(), 1);

    // Expired by the clock: refused before anything leaves.
    harness.world.request_approval(
        "ag-ap-deploy",
        "npm run deploy",
        Some(SignedDuration::from_mins(1)),
    );
    harness.caught_up().await;
    let deploy = pending("npm run deploy").await;
    harness.clock.advance(SignedDuration::from_mins(2));
    let late = harness
        .inbox
        .respond_approval(&deploy, Decision::Once)
        .await
        .expect("refused");
    assert_eq!(late.status, ApprovalStatus::Expired);
    assert_eq!(answers(&harness).len(), 1);

    // Answered in the terminal, and the agent said so.
    harness
        .world
        .request_approval("ag-ap-clean", "rm -rf dist", None);
    harness.caught_up().await;
    let clean = pending("rm -rf dist").await;
    harness.world.answer_elsewhere("ag-ap-clean", true);
    harness.caught_up().await;
    let elsewhere = harness
        .inbox
        .respond_approval(&clean, Decision::Once)
        .await
        .expect("refused");
    assert_eq!(elsewhere.status, ApprovalStatus::AnsweredElsewhere);
    assert_eq!(answers(&harness).len(), 1);

    // The agent withdrew it without saying so: the source refuses the
    // answer, and the inbox shows why.
    harness
        .world
        .request_approval("ag-ap-force", "git push --force", None);
    harness.caught_up().await;
    let force = pending("git push --force").await;
    harness.world.expire_approval("ag-ap-force", false);
    let refused = harness
        .inbox
        .respond_approval(&force, Decision::Once)
        .await
        .expect("answered");
    assert_eq!(refused.status, ApprovalStatus::Expired);

    // Answered in the terminal without telling the app.
    harness
        .world
        .request_approval("ag-ap-release", "make release", None);
    harness.caught_up().await;
    let release = pending("make release").await;
    harness.world.answer_elsewhere("ag-ap-release", false);
    let refused = harness
        .inbox
        .respond_approval(&release, Decision::Reject)
        .await
        .expect("answered");
    assert_eq!(refused.status, ApprovalStatus::AnsweredElsewhere);
    assert_eq!(answers(&harness).len(), 3);

    let audit = harness.audit_actions();
    assert_eq!(
        audit
            .iter()
            .filter(|action| *action == "approval.approve")
            .count(),
        2
    );
    assert_eq!(
        audit
            .iter()
            .filter(|action| *action == "approval.refused")
            .count(),
        3
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_answer_to_an_approval_goes_again_with_the_same_id() {
    let harness = Harness::start().await;
    harness.world.hold_sync(FakeAccount::Agents, true);
    harness
        .world
        .fail_next(FakeAccount::Agents, SendFault::LostResult);
    let approval = row(&harness.snapshot().await, "Claude Code")
        .approval
        .clone()
        .expect("the agent asks");
    harness
        .inbox
        .respond_approval(&approval.id, Decision::Once)
        .await
        .expect("answered");

    let sent = eventually("the answer to go again", async || {
        let answers = answers(&harness);
        (answers.len() >= 2).then_some(answers)
    })
    .await;
    assert_eq!(sent[0], sent[1]);
    assert_eq!(sent[0].0, ids::PUSH);
    eventually("the answer to settle", async || {
        harness
            .outbox()
            .iter()
            .any(|item| item.kind == OutboxKind::Approval && item.state == OutboxStatus::Sent)
            .then_some(())
    })
    .await;
    harness.world.hold_sync(FakeAccount::Agents, false);
    harness.caught_up().await;
    let snapshot = harness.snapshot().await;
    let shown = row(&snapshot, "Claude Code")
        .approval
        .clone()
        .expect("the answered approval");
    assert_eq!(shown.status, ApprovalStatus::Approved);
}

#[tokio::test]
async fn reconnecting_read_only_blocks_queued_replies_and_retries() {
    let harness = Harness::start().await.restart().await;
    let account = FakeAccount::Mattermost;
    let snapshot = harness.snapshot().await;
    let row = snapshot
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.account_id == account.id())
        .expect("a fictional channel");
    let reply = harness.inbox.reply(&row.id, "Offline draft").await.unwrap();
    assert_eq!(reply.outbox, Some(OutboxState::Queued));
    // The new connector would return a transient error if send were called.
    harness
        .inbox
        .register_account(
            account.spec(),
            std::sync::Arc::new(common::ManualConnector::default()),
        )
        .await
        .unwrap();
    harness.wait_outbox(&reply.id, OutboxState::Failed).await;
    assert_eq!(
        harness
            .inbox
            .retry_send(&reply.id)
            .await
            .unwrap_err()
            .to_string(),
        "read_only"
    );
    assert_eq!(
        harness.outbox_state(&reply.id).await,
        Some(OutboxState::Failed)
    );
}
