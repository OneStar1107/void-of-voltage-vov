use std::path::PathBuf;

/// Every failure the data layer can produce. IO and parse errors always say
/// which file failed; user-facing messages are built from i18n at the edge.
#[derive(Debug, thiserror::Error)]
pub enum VovError {
    #[error("cannot read {file}: {source}")]
    ReadFile {
        file: String,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot parse {file}: {source}")]
    ParseFile {
        file: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("invalid data contract: {0}")]
    InvalidData(String),

    #[error("i18n: {0}")]
    I18n(String),

    #[error("state file {path}: {source}")]
    StateIo {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("state file {path}: {source}")]
    StateParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("state file {path}: {reason}")]
    StateInvalid { path: PathBuf, reason: String },

    #[error("device schema: {0}")]
    Schema(String),

    #[error("device not found: {0}")]
    DeviceNotFound(String),

    #[error("invalid preference {key}: {reason}")]
    InvalidPref { key: String, reason: String },

    #[error("invalid wizard patch: {0}")]
    InvalidWizard(String),

    #[error("invalid device name")]
    InvalidName,

    #[error("device reading is not available in M1 (protocol layer lands in M6)")]
    ReadUnavailable,

    #[error("invalid notification kind: {0}")]
    InvalidNotification(String),

    #[error("serialization failed: {0}")]
    Serialize(String),
}
