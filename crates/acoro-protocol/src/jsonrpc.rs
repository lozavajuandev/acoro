// SPDX-License-Identifier: Apache-2.0

//! JSON-RPC 2.0 envelope: requests, notifications, responses and errors.
//!
//! A connector exchanges one JSON object per line over its standard input and
//! output. Built-in connectors skip the serialization but keep the same
//! messages and error codes.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::methods::Method;

/// Error codes used in [`RpcError::code`].
///
/// Codes from -32768 to -32000 are reserved by JSON-RPC. The first five are
/// the standard ones; the rest are Acoro's, inside the range JSON-RPC leaves
/// for implementation-defined server errors.
pub mod codes {
    /// The line is not valid JSON.
    pub const PARSE_ERROR: i64 = -32700;
    /// The JSON is not a valid JSON-RPC message.
    pub const INVALID_REQUEST: i64 = -32600;
    /// The method does not exist.
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// The parameters are missing or have the wrong shape.
    pub const INVALID_PARAMS: i64 = -32602;
    /// The receiver failed for a reason of its own.
    pub const INTERNAL_ERROR: i64 = -32603;

    /// The other side does not speak this protocol version.
    pub const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32000;
    /// The source is unreachable. Nothing was done, so the call can be
    /// repeated later without risk.
    pub const NOT_CONNECTED: i64 = -32001;
    /// The credentials expired or were revoked; the person has to sign in again.
    pub const NEEDS_REAUTH: i64 = -32002;
    /// The connector did not declare the capability this call needs.
    pub const NOT_SUPPORTED: i64 = -32003;
    /// The conversation, message or approval does not exist at the source.
    pub const NOT_FOUND: i64 = -32004;
    /// The source asked to slow down. Nothing was done.
    pub const RATE_LIMITED: i64 = -32005;
    /// The call may or may not have reached the source, for example because
    /// the connection dropped in the middle of a send.
    pub const OUTCOME_UNKNOWN: i64 = -32006;
    /// The approval expired before the answer arrived.
    pub const APPROVAL_EXPIRED: i64 = -32007;
    /// Someone already answered the approval somewhere else.
    pub const APPROVAL_ALREADY_ANSWERED: i64 = -32008;
    /// The source refused the call (too large, not allowed, malformed). It
    /// will fail again if repeated as is.
    pub const REJECTED: i64 = -32009;

    /// Every code with its stable name, for documentation and the schema.
    pub const ALL: &[(i64, &str)] = &[
        (PARSE_ERROR, "parseError"),
        (INVALID_REQUEST, "invalidRequest"),
        (METHOD_NOT_FOUND, "methodNotFound"),
        (INVALID_PARAMS, "invalidParams"),
        (INTERNAL_ERROR, "internalError"),
        (UNSUPPORTED_PROTOCOL_VERSION, "unsupportedProtocolVersion"),
        (NOT_CONNECTED, "notConnected"),
        (NEEDS_REAUTH, "needsReauth"),
        (NOT_SUPPORTED, "notSupported"),
        (NOT_FOUND, "notFound"),
        (RATE_LIMITED, "rateLimited"),
        (OUTCOME_UNKNOWN, "outcomeUnknown"),
        (APPROVAL_EXPIRED, "approvalExpired"),
        (APPROVAL_ALREADY_ANSWERED, "approvalAlreadyAnswered"),
        (REJECTED, "rejected"),
    ];
}

/// The `"jsonrpc": "2.0"` marker that every message carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Version;

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("2.0")
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let version = String::deserialize(deserializer)?;
        if version == "2.0" {
            Ok(Version)
        } else {
            Err(D::Error::custom(format!(
                "unsupported JSON-RPC version {version:?}"
            )))
        }
    }
}

impl JsonSchema for Version {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "JsonRpcVersion".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "const": "2.0" })
    }
}

/// Identifier that ties a response to its request.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RequestId {
    /// A number, which is what Acoro sends.
    Number(i64),
    /// A string, which JSON-RPC also allows.
    String(String),
}

impl From<i64> for RequestId {
    fn from(id: i64) -> Self {
        RequestId::Number(id)
    }
}

/// A call that expects a response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Request {
    /// Always `"2.0"`.
    pub jsonrpc: Version,
    /// Chosen by the caller and echoed in the response.
    pub id: RequestId,
    /// Name of the method, such as `message/send`.
    pub method: String,
    /// Parameters of the method. Their shape depends on the method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Request {
    /// Builds a request for method `M`.
    pub fn new<M: Method>(
        id: impl Into<RequestId>,
        params: &M::Params,
    ) -> Result<Request, serde_json::Error> {
        Ok(Request {
            jsonrpc: Version,
            id: id.into(),
            method: M::NAME.to_owned(),
            params: Some(serde_json::to_value(params)?),
        })
    }

    /// Reads the parameters as method `M`, checking the method name.
    pub fn params<M: Method>(&self) -> Result<M::Params, RpcError> {
        if self.method != M::NAME {
            return Err(RpcError::invalid_request(format!(
                "expected method {}, got {}",
                M::NAME,
                self.method
            )));
        }
        decode_params(self.params.clone())
    }
}

/// A call that expects no response, such as `status/changed`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Notification {
    /// Always `"2.0"`.
    pub jsonrpc: Version,
    /// Name of the method.
    pub method: String,
    /// Parameters of the method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Notification {
    /// Builds a notification for method `M`.
    pub fn new<M: Method>(params: &M::Params) -> Result<Notification, serde_json::Error> {
        Ok(Notification {
            jsonrpc: Version,
            method: M::NAME.to_owned(),
            params: Some(serde_json::to_value(params)?),
        })
    }

    /// Reads the parameters as method `M`, checking the method name.
    pub fn params<M: Method>(&self) -> Result<M::Params, RpcError> {
        if self.method != M::NAME {
            return Err(RpcError::invalid_request(format!(
                "expected method {}, got {}",
                M::NAME,
                self.method
            )));
        }
        decode_params(self.params.clone())
    }
}

fn decode_params<P: DeserializeOwned>(params: Option<Value>) -> Result<P, RpcError> {
    serde_json::from_value(params.unwrap_or(Value::Object(serde_json::Map::new())))
        .map_err(|error| RpcError::invalid_params(error.to_string()))
}

/// The answer to a [`Request`]: exactly one of `result` and `error` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Response {
    /// Always `"2.0"`.
    pub jsonrpc: Version,
    /// The id of the request, or `null` when it could not be read.
    pub id: Option<RequestId>,
    /// What the method returned, when it succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Why the method failed, when it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    /// A successful response carrying `result`.
    pub fn success(id: RequestId, result: &impl Serialize) -> Result<Response, serde_json::Error> {
        Ok(Response {
            jsonrpc: Version,
            id: Some(id),
            result: Some(serde_json::to_value(result)?),
            error: None,
        })
    }

    /// A failed response.
    pub fn failure(id: Option<RequestId>, error: RpcError) -> Response {
        Response {
            jsonrpc: Version,
            id,
            result: None,
            error: Some(error),
        }
    }

    /// Reads the outcome as the result of method `M`.
    pub fn into_result<M: Method>(self) -> Result<M::Result, RpcError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let result = self.result.ok_or_else(|| {
            RpcError::invalid_request("the response has neither result nor error")
        })?;
        serde_json::from_value(result).map_err(|error| {
            RpcError::new(codes::INVALID_PARAMS, format!("unexpected result: {error}"))
        })
    }
}

/// Error object of a failed response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{message} (code {code})")]
pub struct RpcError {
    /// One of the values in [`codes`], or another code from the sender.
    pub code: i64,
    /// Short description in English, for logs. Not shown to the person as is.
    pub message: String,
    /// Extra details, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    /// An error with `code` and `message`.
    pub fn new(code: i64, message: impl Into<String>) -> RpcError {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// The line was not JSON.
    pub fn parse_error(message: impl Into<String>) -> RpcError {
        RpcError::new(codes::PARSE_ERROR, message)
    }

    /// The JSON was not a valid message.
    pub fn invalid_request(message: impl Into<String>) -> RpcError {
        RpcError::new(codes::INVALID_REQUEST, message)
    }

    /// The method is unknown.
    pub fn method_not_found(method: &str) -> RpcError {
        RpcError::new(
            codes::METHOD_NOT_FOUND,
            format!("method not found: {method}"),
        )
    }

    /// The parameters are invalid.
    pub fn invalid_params(message: impl Into<String>) -> RpcError {
        RpcError::new(codes::INVALID_PARAMS, message)
    }

    /// The receiver failed.
    pub fn internal(message: impl Into<String>) -> RpcError {
        RpcError::new(codes::INTERNAL_ERROR, message)
    }

    /// The capability was not declared.
    pub fn not_supported(what: &str) -> RpcError {
        RpcError::new(codes::NOT_SUPPORTED, format!("not supported: {what}"))
    }

    /// The source is unreachable and nothing was done.
    pub fn not_connected() -> RpcError {
        RpcError::new(codes::NOT_CONNECTED, "the source is not connected")
    }

    /// The outcome of the call is unknown.
    pub fn outcome_unknown(message: impl Into<String>) -> RpcError {
        RpcError::new(codes::OUTCOME_UNKNOWN, message)
    }

    /// Whether this error has `code`.
    pub fn is(&self, code: i64) -> bool {
        self.code == code
    }

    /// The stable name of the code, if it is one of [`codes::ALL`].
    pub fn code_name(&self) -> Option<&'static str> {
        codes::ALL
            .iter()
            .find(|(code, _)| *code == self.code)
            .map(|(_, name)| *name)
    }
}

/// Any message read from a connector's line.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Message {
    /// A call that expects a response.
    Request(Request),
    /// A call without response.
    Notification(Notification),
    /// The answer to an earlier request.
    Response(Response),
}

impl Message {
    /// Parses one line of the protocol.
    pub fn parse(line: &str) -> Result<Message, RpcError> {
        let value: Value =
            serde_json::from_str(line).map_err(|error| RpcError::parse_error(error.to_string()))?;
        Message::from_value(value)
    }

    /// Classifies an already parsed JSON value.
    pub fn from_value(value: Value) -> Result<Message, RpcError> {
        let Some(object) = value.as_object() else {
            return Err(RpcError::invalid_request("a message must be a JSON object"));
        };
        let invalid = |error: serde_json::Error| RpcError::invalid_request(error.to_string());
        if object.contains_key("method") {
            if object.contains_key("id") {
                serde_json::from_value(value)
                    .map(Message::Request)
                    .map_err(invalid)
            } else {
                serde_json::from_value(value)
                    .map(Message::Notification)
                    .map_err(invalid)
            }
        } else if object.contains_key("result") || object.contains_key("error") {
            serde_json::from_value(value)
                .map(Message::Response)
                .map_err(invalid)
        } else {
            Err(RpcError::invalid_request(
                "a message needs a method, a result or an error",
            ))
        }
    }

    /// Serializes the message as one line, without a trailing newline.
    pub fn to_line(&self) -> String {
        // Serializing these types cannot fail: every map key is a string.
        serde_json::to_string(self).unwrap_or_default()
    }
}
