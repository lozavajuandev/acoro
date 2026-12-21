// SPDX-License-Identifier: GPL-3.0-or-later

//! Errors of the inbox service.

use acoro_protocol::RpcError;
use acoro_store::StoreError;
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// Why an inbox operation failed.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The conversation, message, approval or account does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// The input is not valid, such as an empty reply or a past time.
    #[error("{0}")]
    Invalid(String),
    /// A connector refused to start.
    #[error("the connector of {account} failed: {error}")]
    Connector {
        /// The account.
        account: String,
        /// What the connector said.
        #[source]
        error: RpcError,
    },
    /// The inbox stopped while working.
    #[error("the inbox stopped")]
    Closed,
}

impl CoreError {
    /// A short stable code for the views: `store`, `notFound`, `invalid`,
    /// `connector` or `closed`.
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::Store(_) => "store",
            CoreError::NotFound(_) => "notFound",
            CoreError::Invalid(_) => "invalid",
            CoreError::Connector { .. } => "connector",
            CoreError::Closed => "closed",
        }
    }
}

/// Serializes as `{"code": ..., "message": ...}`, so it can cross to the views.
impl Serialize for CoreError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut error = serializer.serialize_struct("CoreError", 2)?;
        error.serialize_field("code", self.code())?;
        error.serialize_field("message", &self.to_string())?;
        error.end()
    }
}

/// Result of the inbox service.
pub type Result<T, E = CoreError> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_cross_to_the_views_with_a_code() {
        let error = CoreError::NotFound("conversation 7".into());
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            serde_json::json!({"code": "notFound", "message": "not found: conversation 7"})
        );
    }
}
