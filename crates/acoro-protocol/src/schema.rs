// SPDX-License-Identifier: Apache-2.0

//! JSON Schema of the protocol, checked in as `schema/protocol-v1.json`.
//!
//! Regenerate the file with
//! `ACORO_UPDATE_SCHEMA=1 cargo test -p acoro-protocol --test schema`.

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value, json};

use crate::PROTOCOL_VERSION;
use crate::events::Event;
use crate::jsonrpc::{Notification, Request, Response, RpcError, codes};
use crate::manifest::Manifest;
use crate::methods::{self, Direction, Method, MethodVisitor};

struct Collector {
    generator: SchemaGenerator,
    methods: Map<String, Value>,
}

impl Collector {
    fn reference<T: JsonSchema>(&mut self) -> Value {
        self.generator.subschema_for::<T>().to_value()
    }
}

impl MethodVisitor for Collector {
    fn visit<M: Method>(&mut self) {
        let params = self.reference::<M::Params>();
        let mut entry = json!({
            "direction": match M::DIRECTION {
                Direction::CoreToConnector => "coreToConnector",
                Direction::ConnectorToCore => "connectorToCore",
            },
            "notification": M::NOTIFICATION,
            "params": params,
        });
        if !M::NOTIFICATION {
            entry["result"] = self.reference::<M::Result>();
        }
        self.methods.insert(M::NAME.to_owned(), entry);
    }
}

/// Builds the JSON Schema document of the protocol.
///
/// Every type lives under `$defs`. The custom keyword `x-acoro-methods` maps
/// each method to its direction and to the schemas of its params and result;
/// `x-acoro-error-codes` lists the error codes by name.
pub fn schema() -> Value {
    let mut collector = Collector {
        generator: SchemaSettings::draft2020_12().into_generator(),
        methods: Map::new(),
    };
    methods::visit_all(&mut collector);
    let envelope = json!({
        "request": collector.reference::<Request>(),
        "notification": collector.reference::<Notification>(),
        "response": collector.reference::<Response>(),
        "error": collector.reference::<RpcError>(),
    });
    let event = collector.reference::<Event>();
    let manifest = collector.reference::<Manifest>();
    let definitions = collector.generator.take_definitions(true);
    let error_codes: Map<String, Value> = codes::ALL
        .iter()
        .map(|(code, name)| ((*name).to_owned(), json!(code)))
        .collect();

    canonical(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Acoro connector protocol",
        "description": "JSON-RPC 2.0 messages between the Acoro core and a connector, one per line. Unknown fields are ignored.",
        "x-acoro-protocol-version": PROTOCOL_VERSION,
        "x-acoro-envelope": envelope,
        "x-acoro-event": event,
        "x-acoro-manifest": manifest,
        "x-acoro-methods": collector.methods,
        "x-acoro-error-codes": error_codes,
        "$defs": definitions,
    }))
}

/// Sorts every object's keys, so the document is the same whatever map
/// implementation `serde_json` was built with.
fn canonical(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, canonical(value)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(canonical).collect()),
        other => other,
    }
}
