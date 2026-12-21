// SPDX-License-Identifier: Apache-2.0

//! The examples of section 7 of `docs/plan.md` parse and round-trip.

use acoro_protocol::methods::{MessageSend, SyncEvents};
use acoro_protocol::{
    Body, BodyFormat, Event, Manifest, Message, Method, Request, RequestId, codes,
};
use serde_json::Value;

const PLAN: &str = include_str!("../../../docs/plan.md");

/// The JSON values of the `jsonc` block in section 7, without comments.
fn section_7_examples() -> Vec<Value> {
    let section = PLAN
        .split("## 7. Protocolo de conectores")
        .nth(1)
        .expect("plan.md has section 7");
    let block = section
        .split("```jsonc")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("section 7 has a jsonc block");
    let json: String = block
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::Deserializer::from_str(&json)
        .into_iter::<Value>()
        .collect::<Result<_, _>>()
        .expect("the examples are valid JSON once comments are removed")
}

/// The TOML block of section 7.
fn section_7_manifest() -> String {
    let section = PLAN.split("## 7. Protocolo de conectores").nth(1).unwrap();
    section
        .split("```toml")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("section 7 has a toml block")
        .to_owned()
}

/// Parses `value` as a request of method `M`, then serializes it again.
fn round_trip<M: Method>(value: &Value) -> (Request, M::Params) {
    let line = serde_json::to_string(value).unwrap();
    let Message::Request(request) = Message::parse(&line).unwrap() else {
        panic!("{line} is not a request");
    };
    let params: M::Params = request.params::<M>().unwrap();

    // Typed params serialize back to exactly the same JSON: nothing is lost
    // and nothing is added.
    let again = serde_json::to_value(&params).unwrap();
    assert_eq!(Some(&again), request.params.as_ref());
    let rebuilt = Request::new::<M>(request.id.clone(), &params).unwrap();
    assert_eq!(&serde_json::to_value(&rebuilt).unwrap(), value);
    (request, params)
}

#[test]
fn both_examples_of_section_7_parse_and_round_trip() {
    let examples = section_7_examples();
    assert_eq!(examples.len(), 2, "section 7 shows two messages");

    let (request, events) = round_trip::<SyncEvents>(&examples[0]);
    assert_eq!(request.id, RequestId::Number(41));
    assert_eq!(events.cursor, "1797607200123");
    assert_eq!(events.events.len(), 1);
    let Event::MessageUpsert(message) = &events.events[0] else {
        panic!("the example carries a message.upsert");
    };
    assert_eq!(message.conversation_id, "c_81");
    assert_eq!(message.remote_id, "m_9001");
    assert_eq!(message.author, "u_12");
    assert_eq!(message.sent_at, "2026-12-18T15:20:00Z");
    assert!(message.mentions_me);
    assert_eq!(message.body.format, BodyFormat::Markdown);
    assert_eq!(
        message.body.text,
        "¿Puedes revisar la propuesta antes de las 4?"
    );

    let (request, send) = round_trip::<MessageSend>(&examples[1]);
    assert_eq!(request.id, RequestId::Number(42));
    assert_eq!(send.conversation_id, "c_81");
    assert_eq!(send.client_id, "b7e1c2");
    assert_eq!(send.reply_to.as_deref(), Some("m_9001"));
    assert_eq!(send.body, Body::markdown("Listo, la reviso ya."));
}

#[test]
fn the_manifest_of_section_7_parses_and_round_trips() {
    let manifest = Manifest::from_toml(&section_7_manifest()).unwrap();
    assert_eq!(manifest.id, "org.ejemplo.zulip");
    assert_eq!(manifest.name, "Zulip");
    assert_eq!(manifest.protocol, 1);
    assert_eq!(manifest.command, ["acoro-zulip"]);
    assert_eq!(manifest.network, ["{server_url}"]);
    let again = Manifest::from_toml(&manifest.to_toml().unwrap()).unwrap();
    assert_eq!(again, manifest);
}

#[test]
fn a_manifest_for_another_protocol_version_is_refused() {
    let text = section_7_manifest().replace("protocol = 1", "protocol = 2");
    let error = Manifest::from_toml(&text).unwrap_err();
    assert!(error.to_string().contains("protocol 2"), "{error}");
}

#[test]
fn a_response_error_keeps_its_code() {
    let line = r#"{"jsonrpc":"2.0","id":42,"error":{"code":-32006,"message":"connection lost"}}"#;
    let Message::Response(response) = Message::parse(line).unwrap() else {
        panic!("not a response");
    };
    let error = response.into_result::<MessageSend>().unwrap_err();
    assert!(error.is(codes::OUTCOME_UNKNOWN));
    assert_eq!(error.code_name(), Some("outcomeUnknown"));
}

#[test]
fn a_wrong_jsonrpc_version_is_refused() {
    let line = r#"{"jsonrpc":"1.0","id":1,"method":"initialize"}"#;
    let error = Message::parse(line).unwrap_err();
    assert!(error.is(codes::INVALID_REQUEST));
    let error = Message::parse("not json").unwrap_err();
    assert!(error.is(codes::PARSE_ERROR));
}
