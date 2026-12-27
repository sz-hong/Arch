//! Owner-only controls. Subjects, roles, policy and effects are resolved by Core.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    pub before_seq: Option<i64>,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
    pub department_id: Option<String>,
    pub profile_id: Option<String>,
    pub scope: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Directive {
    pub revision: i64,
    pub reason: String,
    pub action: Action,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Request { seq: i64 },
    Respond { seq: i64 },
    Close { seq: i64 },
    Hold { run_id: String },
    Release { run_id: String },
    Stop { run_id: String },
    Freeze { agent_id: String },
    Restore { agent_id: String },
    Enable {},
    Disable {},
}
