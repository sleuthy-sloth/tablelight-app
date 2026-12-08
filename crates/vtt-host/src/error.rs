//! Errors from the host layer. Rendered by the UI as human sentences —
//! `vtt doctor` reports them like a compiler, not a stack trace.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum HostError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("watcher: {0}")]
    Notify(#[from] notify_debouncer_full::notify::Error),

    #[error("event rejected: {0}")]
    Apply(#[from] vtt_core::ApplyError),

    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{path}: {why}")]
    Invalid { path: String, why: String },

    #[error("session journal is corrupt near seq {seq}: {why}")]
    CorruptJournal { seq: u64, why: String },
}

pub type Result<T> = std::result::Result<T, HostError>;
