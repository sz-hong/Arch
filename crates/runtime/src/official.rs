//! The client identifies a pinned source, never a URL, document, tool or verdict.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub project_id: String,
    pub key: String,
    pub revision: i64,
    pub action: String,
    pub session_id: String,
    pub approval: String,
}
