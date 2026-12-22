// SPDX-License-Identifier: Apache-2.0

//! Unknown fields, events and values are ignored, never refused.

use acoro_protocol::methods::{self, Initialize, StatusChanged, SyncEvents};
use acoro_protocol::{
    AgentState, BodyFormat, Capabilities, ConnectionStatus, ConversationKind, DedupeMode,
    DoneAction, Event, InitializeResult, Message, Notification, StatusChangedParams,
};
use serde_json::json;

#[test]
fn unknown_fields_are_ignored_everywhere() {
    let line = json!({
        "jsonrpc": "2.0", "id": 7, "method": "sync/events", "futureEnvelopeField": true,
        "params": {
            "cursor": "9", "futureParamsField": [1, 2],
            "events": [{
                "type": "message.upsert", "conversationId": "c", "remoteId": "m", "author": "u",
                "sentAt": "2026-12-18T15:20:00Z", "body": {"format": "plain", "text": "hola", "lang": "es"},
                "reactions": {"👍": 2}
            }]
        }
    })
    .to_string();
    let Message::Request(request) = Message::parse(&line).unwrap() else {
        panic!("not a request");
    };
    let params = request.params::<SyncEvents>().unwrap();
    assert!(matches!(params.events[0], Event::MessageUpsert(_)));
}

#[test]
fn an_unknown_event_type_is_skipped_not_refused() {
    let params = json!({
        "cursor": "10",
        "events": [
            {"type": "reaction.upsert", "conversationId": "c", "emoji": "👍"},
            {"type": "message.delete", "conversationId": "c", "remoteId": "m"}
        ]
    });
    let params: acoro_protocol::SyncEventsParams = serde_json::from_value(params).unwrap();
    assert_eq!(params.events[0], Event::Unknown);
    assert!(matches!(params.events[1], Event::MessageDelete(_)));
}

#[test]
fn unknown_enum_values_fall_back_to_the_careful_choice() {
    let capabilities: Capabilities = serde_json::from_value(json!({
        "approvals": true, "sendDedupe": "quantum", "doneAction": "shred", "teleport": true
    }))
    .unwrap();
    assert!(capabilities.approvals);
    assert_eq!(capabilities.send_dedupe, DedupeMode::None);
    assert_eq!(capabilities.done_action, DoneAction::None);

    let status: ConnectionStatus = serde_json::from_value(json!("sleeping")).unwrap();
    assert_eq!(status, ConnectionStatus::Offline);
    let kind: ConversationKind = serde_json::from_value(json!("forum")).unwrap();
    assert_eq!(kind, ConversationKind::Other);
    let format: BodyFormat = serde_json::from_value(json!("rtf")).unwrap();
    assert_eq!(format, BodyFormat::Plain);
    let state: AgentState = serde_json::from_value(json!("thinking")).unwrap();
    assert_eq!(state, AgentState::Working);

    // Known values still read as themselves.
    let mode: DedupeMode = serde_json::from_value(json!("lookup")).unwrap();
    assert_eq!(mode, DedupeMode::Lookup);
    let status: ConnectionStatus = serde_json::from_value(json!("needsReauth")).unwrap();
    assert_eq!(status, ConnectionStatus::NeedsReauth);
}

#[test]
fn missing_capabilities_default_to_nothing() {
    let result: InitializeResult = serde_json::from_value(json!({
        "protocolVersion": 1,
        "connector": {"id": "org.ejemplo.prueba", "name": "Prueba", "version": "0.1.0"}
    }))
    .unwrap();
    assert_eq!(result.capabilities, Capabilities::default());
    assert!(!result.capabilities.send_messages);
    assert_eq!(result.capabilities.send_dedupe, DedupeMode::None);
}

#[test]
fn status_changed_is_a_notification() {
    let notification = Notification::new::<StatusChanged>(&StatusChangedParams {
        status: ConnectionStatus::Reconnecting,
        message: None,
        retry_at: None,
    })
    .unwrap();
    let line = Message::Notification(notification).to_line();
    assert_eq!(
        line,
        r#"{"jsonrpc":"2.0","method":"status/changed","params":{"status":"reconnecting"}}"#
    );
    let Message::Notification(parsed) = Message::parse(&line).unwrap() else {
        panic!("not a notification");
    };
    assert_eq!(
        parsed.params::<StatusChanged>().unwrap().status,
        ConnectionStatus::Reconnecting
    );
}

#[test]
fn reading_params_checks_the_method_name() {
    let line = r#"{"jsonrpc":"2.0","id":1,"method":"sync/start","params":{}}"#;
    let Message::Request(request) = Message::parse(line).unwrap() else {
        panic!("not a request");
    };
    assert!(request.params::<Initialize>().is_err());
}

#[test]
fn every_method_of_the_plan_has_a_name() {
    for name in [
        "initialize",
        "auth/start",
        "auth/submit",
        "sync/start",
        "conversation/backfill",
        "message/send",
        "message/edit",
        "message/delete",
        "message/react",
        "conversation/markRead",
        "conversation/archive",
        "conversation/mute",
        "attachment/fetch",
        "contacts/search",
        "approval/respond",
        "sync/events",
        "status/changed",
        "secret/get",
        "secret/set",
    ] {
        assert!(methods::ALL.contains(&name), "missing {name}");
    }
    // Added to the plan's table: needed by `sendDedupe: lookup`.
    assert!(methods::ALL.contains(&"message/lookup"));
}
