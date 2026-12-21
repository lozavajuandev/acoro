// SPDX-License-Identifier: Apache-2.0

//! The manifest a connector ships with, shown to the person before installing it.
//!
//! ```toml
//! id       = "org.ejemplo.zulip"
//! name     = "Zulip"
//! version  = "0.1.0"
//! protocol = 1
//! command  = ["acoro-zulip"]
//! auth     = ["token"]
//! network  = ["{server_url}"]
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::PROTOCOL_VERSION;

/// How a connector signs in to its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AuthMethod {
    /// A personal access token.
    Token,
    /// OAuth in the browser.
    Oauth,
    /// A QR code scanned from a phone.
    Qr,
    /// A code typed on another device.
    Code,
    /// A form with fields, such as server, user and password.
    Form,
    /// A method this version does not know.
    #[serde(other)]
    Other,
}

/// Connector manifest, written in TOML.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Reverse domain name that identifies the connector, such as `org.ejemplo.zulip`.
    pub id: String,
    /// Name shown to the person.
    pub name: String,
    /// Version of the connector (SemVer).
    pub version: String,
    /// Protocol version the connector speaks.
    pub protocol: u32,
    /// Program and arguments that start the connector.
    pub command: Vec<String>,
    /// Ways to sign in that the connector offers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auth: Vec<AuthMethod>,
    /// Hosts the connector connects to. `{name}` stands for a value the person
    /// enters, such as `{server_url}`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<String>,
    /// One sentence about the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Who maintains the connector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Where its code and documentation live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// SPDX license expression of the connector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

/// Why a manifest was refused.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// The text is not valid TOML or misses a field.
    #[error("invalid manifest: {0}")]
    Parse(#[from] toml::de::Error),
    /// The manifest could not be written as TOML.
    #[error("could not write the manifest: {0}")]
    Write(#[from] toml::ser::Error),
    /// A field has a value the app cannot use.
    #[error("invalid manifest field `{field}`: {reason}")]
    Invalid {
        /// Name of the field.
        field: &'static str,
        /// What is wrong with it.
        reason: String,
    },
    /// The connector speaks a protocol version this app does not.
    #[error("the connector speaks protocol {found}, this app speaks {supported}")]
    UnsupportedProtocol {
        /// Version in the manifest.
        found: u32,
        /// Version of this app.
        supported: u32,
    },
}

impl Manifest {
    /// Parses and checks a manifest. Unknown keys are ignored.
    pub fn from_toml(text: &str) -> Result<Manifest, ManifestError> {
        let manifest: Manifest = toml::from_str(text)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Writes the manifest as TOML.
    pub fn to_toml(&self) -> Result<String, ManifestError> {
        Ok(toml::to_string(self)?)
    }

    /// Checks the fields the app relies on.
    pub fn validate(&self) -> Result<(), ManifestError> {
        let id_ok = self.id.split('.').count() >= 2
            && self.id.split('.').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            });
        if !id_ok {
            return Err(ManifestError::Invalid {
                field: "id",
                reason: "use a reverse domain name such as org.example.source".into(),
            });
        }
        if self.name.trim().is_empty() {
            return Err(ManifestError::Invalid {
                field: "name",
                reason: "it is empty".into(),
            });
        }
        if self.version.trim().is_empty() {
            return Err(ManifestError::Invalid {
                field: "version",
                reason: "it is empty".into(),
            });
        }
        if self
            .command
            .first()
            .is_none_or(|program| program.trim().is_empty())
        {
            return Err(ManifestError::Invalid {
                field: "command",
                reason: "it needs at least the program to run".into(),
            });
        }
        if self.protocol != PROTOCOL_VERSION {
            return Err(ManifestError::UnsupportedProtocol {
                found: self.protocol,
                supported: PROTOCOL_VERSION,
            });
        }
        Ok(())
    }
}
