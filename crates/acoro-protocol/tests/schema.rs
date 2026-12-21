// SPDX-License-Identifier: Apache-2.0

//! `schema/protocol-v1.json` matches the types.
//!
//! When the types change, regenerate the file with
//! `ACORO_UPDATE_SCHEMA=1 cargo test -p acoro-protocol --test schema`.

use std::path::Path;

use serde_json::Value;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/schema/protocol-v1.json");

#[test]
fn the_checked_in_schema_is_up_to_date() {
    let generated = acoro_protocol::schema();
    if std::env::var_os("ACORO_UPDATE_SCHEMA").is_some() {
        let text = serde_json::to_string_pretty(&generated).unwrap() + "\n";
        std::fs::write(FILE, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(Path::new(FILE)).unwrap_or_default();
    let checked_in: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    assert!(
        checked_in == generated,
        "schema/protocol-v1.json is stale. Regenerate it with \
         `ACORO_UPDATE_SCHEMA=1 cargo test -p acoro-protocol --test schema`"
    );
}

#[test]
fn the_schema_describes_every_method_and_event() {
    let schema = acoro_protocol::schema();
    let methods = schema["x-acoro-methods"].as_object().unwrap();
    for name in acoro_protocol::methods::ALL {
        let entry = &methods[*name];
        assert!(entry["params"]["$ref"].is_string(), "{name} has params");
        if entry["notification"] == Value::Bool(false) {
            assert!(entry["result"].is_object(), "{name} has a result");
        }
    }
    let event = serde_json::to_string(&schema["$defs"]["Event"]).unwrap();
    for tag in [
        "message.upsert",
        "message.delete",
        "conversation.upsert",
        "identity.upsert",
        "approval.request",
        "approval.resolved",
    ] {
        assert!(event.contains(tag), "the Event schema lists {tag}");
    }
    assert_eq!(schema["x-acoro-protocol-version"], 1);
}
