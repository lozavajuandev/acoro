// SPDX-License-Identifier: GPL-3.0-or-later

//! What the person sees and does: the workday of the mockup, replies,
//! *Done*, snooze, the moment of the day, closing the day, search and
//! rules.

mod common;

use acoro_connector_fake::{FakeAccount, FakeCall, ids};
use acoro_core::{
    ConnectionStatus, CoreError, CoreEvent, GroupKind, Lamp, Moment, OutboxState, Reason, RuleBy,
    SourceKind, TriageState,
};
use common::{Harness, Place, at, by_id, eventually, group, place, row, titles};
use jiff::SignedDuration;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_workday_is_placed_as_in_the_mockup() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    assert_eq!(snapshot.moment, Moment::Work);
    assert_eq!(
        titles(&snapshot, GroupKind::NeedsYou),
        ["Laura Méndez", "Andrés Ruiz", "Camila Torres"]
    );
    assert_eq!(
        titles(&snapshot, GroupKind::Agents),
        ["Claude Code", "Codex"]
    );
    assert_eq!(
        titles(&snapshot, GroupKind::Rest),
        [
            "Valentina Ortiz",
            "Sofía Ramírez",
            "Familia",
            "Revista Brújula"
        ]
    );
    assert_eq!(snapshot.waiting, 5);
    assert!(snapshot.held.is_empty());
    // The archived thread never was in the inbox.
    assert!(snapshot.done.is_empty());

    let expected = [
        ("Laura Méndez", Reason::Mention, Some("Diseño"), Lamp::On),
        (
            "Andrés Ruiz",
            Reason::MailToYou,
            Some("Contrato de arriendo"),
            Lamp::On,
        ),
        ("Camila Torres", Reason::DirectMessage, None, Lamp::On),
        (
            "Claude Code",
            Reason::ApprovalPending,
            Some("tienda-web"),
            Lamp::On,
        ),
        ("Codex", Reason::AgentWaiting, Some("api-pedidos"), Lamp::On),
        (
            "Valentina Ortiz",
            Reason::NewPerson,
            Some("Consulta sobre el taller"),
            Lamp::Off,
        ),
        (
            "Sofía Ramírez",
            Reason::ChannelNoMention,
            Some("Anuncios"),
            Lamp::Off,
        ),
        ("Familia", Reason::Group, None, Lamp::Off),
        (
            "Revista Brújula",
            Reason::Newsletter,
            Some("Lo mejor de la semana"),
            Lamp::Off,
        ),
    ];
    for (title, reason, channel, lamp) in expected {
        let shown = row(&snapshot, title);
        assert_eq!(shown.reason, reason, "{title}");
        assert_eq!(shown.channel.as_deref(), channel, "{title}");
        assert_eq!(shown.lamp, lamp, "{title}");
        assert_eq!(shown.state, TriageState::Open, "{title}");
    }
    assert!(row(&snapshot, "Valentina Ortiz").is_new);

    let camila = row(&snapshot, "Camila Torres");
    assert_eq!(camila.preview, "¿Nos vemos a las 7?");
    assert_eq!(camila.unread, 2);
    assert_eq!(camila.source, SourceKind::Whatsapp);
    assert_eq!(at(&camila.last_at), at("2026-12-18T14:21:00-05:00"));

    let claude = row(&snapshot, "Claude Code");
    let approval = claude.approval.as_ref().expect("the agent asks");
    assert_eq!(approval.command, "git push origin arreglo-cobro-duplicado");
    assert_eq!(approval.cwd, "~/proyectos/tienda-web");
    assert_eq!(approval.agent, "Claude Code");

    let lines: Vec<(&str, ConnectionStatus, u32, bool)> = snapshot
        .sources
        .iter()
        .map(|line| (line.account_id.as_str(), line.status, line.open, line.lit))
        .collect();
    assert_eq!(
        lines,
        [
            ("fake-mattermost", ConnectionStatus::Connected, 1, true),
            ("fake-mail", ConnectionStatus::Connected, 1, true),
            ("fake-whatsapp", ConnectionStatus::Connected, 1, true),
            ("fake-agents", ConnectionStatus::Connected, 2, true),
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_waits_in_the_outbox_and_closes_the_conversation_once_sent() {
    let harness = Harness::start().await;
    let camila = harness.id_of("Camila Torres").await;
    let mut events = harness.inbox.subscribe();

    let empty = harness.inbox.reply(&camila, "   ").await;
    assert!(matches!(empty, Err(CoreError::Invalid(_))));
    assert!(
        harness
            .world
            .calls()
            .iter()
            .all(|call| !matches!(call, FakeCall::Send { .. }))
    );

    let reply = harness
        .inbox
        .reply(&camila, "  Sí, a las 7 en punto.  ")
        .await
        .expect("the reply is queued");
    assert_eq!(reply.text, "Sí, a las 7 en punto.");
    assert!(reply.from_me);
    assert_eq!(reply.outbox, Some(OutboxState::Queued));
    harness.wait_outbox(&reply.id, OutboxState::Sent).await;

    let sent = harness.world.sent(FakeAccount::Whatsapp);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].conversation_id, ids::CAMILA);
    assert_eq!(sent[0].text, "Sí, a las 7 en punto.");
    let reply_to = harness
        .calls(|call| matches!(call, FakeCall::Send { .. }))
        .into_iter()
        .find_map(|call| match call {
            FakeCall::Send { params, .. } => params.reply_to,
            _ => None,
        });
    assert_eq!(reply_to.as_deref(), Some("wa-m-2"));

    // An answered conversation no longer needs the person.
    let snapshot = harness.snapshot().await;
    assert_eq!(place(&snapshot, &camila), Some(Place::Done));
    assert!(by_id(&snapshot, &camila).last_from_me);
    let mut outbox_changed = false;
    while let Ok(event) = events.try_recv() {
        outbox_changed |= event
            == CoreEvent::OutboxChanged {
                conversation_id: camila.clone(),
            };
    }
    assert!(outbox_changed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn done_snooze_and_reopen_follow_the_person() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    let sofia = row(&snapshot, "Sofía Ramírez").id.clone();

    harness.inbox.done(&sofia).await.expect("done");
    harness
        .inbox
        .done(&sofia)
        .await
        .expect("done twice is fine");
    let snapshot = harness.snapshot().await;
    assert_eq!(place(&snapshot, &sofia), Some(Place::Done));
    assert_eq!(by_id(&snapshot, &sofia).lamp, Lamp::Off);
    harness.inbox.reopen(&sofia).await.expect("reopened");
    assert_eq!(
        place(&harness.snapshot().await, &sofia),
        Some(Place::In(GroupKind::Rest))
    );

    // Snoozed until Monday: it waits apart and comes back on time.
    let past = harness
        .inbox
        .snooze(&laura, "2026-12-18T09:00:00-05:00")
        .await;
    assert!(matches!(past, Err(CoreError::Invalid(_))));
    harness
        .inbox
        .snooze(&laura, "2026-12-21T09:00:00-05:00")
        .await
        .expect("snoozed");
    let snapshot = harness.snapshot().await;
    assert_eq!(place(&snapshot, &laura), Some(Place::Held));
    let held = by_id(&snapshot, &laura);
    assert_eq!(held.lamp, Lamp::Hold);
    assert_eq!(held.state, TriageState::Snoozed);
    assert_eq!(
        held.snoozed_until.as_deref().map(at),
        Some(at("2026-12-21T09:00:00-05:00"))
    );
    assert_eq!(snapshot.waiting, 4);

    harness.clock.set(at("2026-12-21T09:01:00-05:00"));
    assert!(harness.inbox.housekeeping().await.expect("housekeeping"));
    assert_eq!(
        place(&harness.snapshot().await, &laura),
        Some(Place::In(GroupKind::NeedsYou))
    );

    let missing = harness.inbox.done("999999").await;
    assert!(matches!(missing, Err(CoreError::NotFound(_))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_moment_follows_the_clock_and_can_be_forced() {
    let harness = Harness::start().await;
    let inbox = &harness.inbox;
    let moments = [
        ("2026-12-18T15:24:00-05:00", Moment::Work),
        ("2026-12-18T17:29:00-05:00", Moment::Work),
        ("2026-12-18T17:30:00-05:00", Moment::Close),
        ("2026-12-18T19:00:00-05:00", Moment::Rest),
        ("2026-12-19T11:00:00-05:00", Moment::Rest),
        ("2026-12-21T07:59:00-05:00", Moment::Rest),
        ("2026-12-21T08:00:00-05:00", Moment::Work),
    ];
    for (time, moment) in moments {
        harness.clock.set(at(time));
        assert_eq!(inbox.moment(), moment, "{time}");
    }
    assert_eq!(harness.snapshot().await.moment, Moment::Work);

    inbox
        .set_moment_override(Some(Moment::Rest))
        .await
        .expect("forced");
    assert_eq!(inbox.moment(), Moment::Rest);
    assert_eq!(harness.snapshot().await.moment, Moment::Rest);
    inbox.set_moment_override(None).await.expect("released");
    assert_eq!(inbox.moment(), Moment::Work);

    // Housekeeping tells the views when the moment moves.
    harness.clock.set(at("2026-12-21T17:31:00-05:00"));
    assert!(inbox.housekeeping().await.expect("housekeeping"));
    assert!(!inbox.housekeeping().await.expect("housekeeping"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_the_day_moves_what_is_left_to_monday_and_can_be_undone() {
    let harness = Harness::start().await;
    harness.clock.set(at("2026-12-18T17:45:00-05:00"));
    assert_eq!(harness.inbox.moment(), Moment::Close);

    let deferred = harness
        .inbox
        .defer_rest_of_day()
        .await
        .expect("the day closes");
    // What needs the person and the agent that waits move; the request of
    // the other agent and the rest stay.
    assert_eq!(deferred.count, 4);
    assert_eq!(at(&deferred.until), at("2026-12-21T09:00:00-05:00"));
    let snapshot = harness.snapshot().await;
    assert!(group(&snapshot, GroupKind::NeedsYou).is_empty());
    assert_eq!(titles(&snapshot, GroupKind::Agents), ["Claude Code"]);
    assert_eq!(group(&snapshot, GroupKind::Rest).len(), 4);
    assert_eq!(snapshot.held.len(), 4);

    // What the person changed afterwards stays as they left it.
    let codex = row(&snapshot, "Codex").id.clone();
    harness.inbox.done(&codex).await.expect("done");
    harness
        .inbox
        .undo_defer(&deferred.undo)
        .await
        .expect("undone");
    let snapshot = harness.snapshot().await;
    assert_eq!(
        titles(&snapshot, GroupKind::NeedsYou),
        ["Laura Méndez", "Andrés Ruiz", "Camila Torres"]
    );
    assert_eq!(place(&snapshot, &codex), Some(Place::Done));
    assert!(snapshot.held.is_empty());

    // A used token does nothing, even after the person snoozes again.
    let laura = row(&snapshot, "Laura Méndez").id.clone();
    harness
        .inbox
        .snooze(&laura, &deferred.until)
        .await
        .expect("snoozed");
    harness
        .inbox
        .undo_defer(&deferred.undo)
        .await
        .expect("nothing to undo");
    assert_eq!(place(&harness.snapshot().await, &laura), Some(Place::Held));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_ignores_accents_and_case_and_finds_prefixes() {
    let harness = Harness::start().await;
    let search = async |query: &str| {
        harness
            .inbox
            .search(query, 20)
            .await
            .expect("search")
            .into_iter()
            .map(|hit| hit.title)
            .collect::<Vec<_>>()
    };
    // Hits carry the title of their conversation.
    assert_eq!(search("reserve").await, ["Camila Torres"]);
    assert_eq!(search("PROPUES").await, ["Diseño", "Diseño"]);
    assert_eq!(search("brujula").await, ["Lo mejor de la semana"]);
    let mut agents = search("pruebas pasan").await;
    agents.sort();
    assert_eq!(
        agents,
        ["Arreglar el cobro duplicado", "Paginar la lista de pedidos"]
    );
    assert_eq!(search("cupos taller").await, ["Consulta sobre el taller"]);
    assert!(search("   ").await.is_empty());
    assert!(search("zanahoria").await.is_empty());

    let hits = harness.inbox.search("adjunto", 20).await.expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].source, SourceKind::Mail);
    assert!(hits[0].snippet.contains("adjunto"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_a_conversation_shows_its_messages_and_marks_it_read() {
    let harness = Harness::start().await;
    let andres = harness.id_of("Andrés Ruiz").await;
    let detail = harness
        .inbox
        .conversation(&andres)
        .await
        .expect("the conversation opens");
    assert_eq!(detail.topic, "Contrato de arriendo");
    assert_eq!(detail.messages.len(), 1);
    let message = &detail.messages[0];
    assert_eq!(message.author, "Andrés Ruiz");
    assert!(!message.from_me);
    assert_eq!(message.attachments.len(), 1);
    assert_eq!(message.attachments[0].name, "contrato-v3.pdf");
    assert_eq!(
        message.attachments[0].mime_type.as_deref(),
        Some("application/pdf")
    );
    assert_eq!(message.attachments[0].size, Some(248_000));
    assert_eq!(by_id(&harness.snapshot().await, &andres).unread, 0);

    // Reading one message is not opening the conversation.
    let camila = harness.id_of("Camila Torres").await;
    let hits = harness.inbox.search("mesa", 5).await.expect("search");
    let one = harness
        .inbox
        .message(&hits[0].message_id)
        .await
        .expect("one message");
    assert_eq!(one.text, "Ya reservé la mesa.");
    assert_eq!(by_id(&harness.snapshot().await, &camila).unread, 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rule_moves_a_conversation_to_another_group() {
    let harness = Harness::start().await;
    let familia = harness.id_of("Familia").await;
    let brujula = harness.id_of("Revista Brújula").await;
    harness
        .inbox
        .add_rule(&familia, RuleBy::Channel, GroupKind::NeedsYou)
        .await
        .expect("the rule is saved");
    harness
        .inbox
        .add_rule(&brujula, RuleBy::Domain, GroupKind::NeedsYou)
        .await
        .expect("the rule is saved");
    let snapshot = harness.snapshot().await;
    for id in [&familia, &brujula] {
        assert_eq!(place(&snapshot, id), Some(Place::In(GroupKind::NeedsYou)));
        assert_eq!(by_id(&snapshot, id).reason, Reason::Rule);
    }
    // Approvals stay with the agents whatever the rules say.
    let claude = harness.id_of("Claude Code").await;
    harness
        .inbox
        .add_rule(&claude, RuleBy::Channel, GroupKind::Rest)
        .await
        .expect("the rule is saved");
    assert_eq!(
        place(&harness.snapshot().await, &claude),
        Some(Place::In(GroupKind::Agents))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sources_report_their_connection() {
    let harness = Harness::start().await;
    let mut events = harness.inbox.subscribe();
    harness.world.set_online(FakeAccount::Whatsapp, false);
    let status = async |wanted: ConnectionStatus| {
        eventually(&format!("WhatsApp to be {wanted:?}"), async || {
            harness
                .snapshot()
                .await
                .sources
                .iter()
                .any(|line| line.account_id == FakeAccount::Whatsapp.id() && line.status == wanted)
                .then_some(())
        })
        .await;
    };
    status(ConnectionStatus::Offline).await;
    harness.world.set_online(FakeAccount::Whatsapp, true);
    status(ConnectionStatus::Connected).await;

    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let CoreEvent::SourceStatus { account_id, status } = event {
            seen.push((account_id, status));
        }
    }
    assert!(seen.contains(&(
        FakeAccount::Whatsapp.id().to_owned(),
        ConnectionStatus::Offline
    )));
    assert!(seen.contains(&(
        FakeAccount::Whatsapp.id().to_owned(),
        ConnectionStatus::Connected
    )));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_views_receive_camel_case_json() {
    let harness = Harness::start().await;
    let snapshot = harness.snapshot().await;
    let json = serde_json::to_value(&snapshot).expect("json");
    assert_eq!(json["moment"], "work");
    assert_eq!(json["groups"][0]["kind"], "needsYou");
    let first = &json["groups"][0]["rows"][0];
    assert_eq!(first["reason"], "mention");
    assert_eq!(first["lamp"], "on");
    assert!(first["lastAt"].is_string());
    assert!(first["accountId"].is_string());
    let claude = &json["groups"][1]["rows"][0];
    assert_eq!(claude["approval"]["status"], "pending");
    assert_eq!(json["sources"][3]["status"], "connected");
    let event = serde_json::to_value(CoreEvent::OutboxChanged {
        conversation_id: "7".into(),
    })
    .expect("json");
    assert_eq!(
        event,
        serde_json::json!({ "type": "outboxChanged", "conversationId": "7" })
    );
    let error = serde_json::to_value(CoreError::NotFound("conversation 7".into())).expect("json");
    assert_eq!(error["code"], "notFound");
    // The clock moved on: nothing else of the test depends on it.
    harness.clock.advance(SignedDuration::from_mins(1));
}
