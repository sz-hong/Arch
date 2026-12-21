//! Owner actions never supply a score, implementation, reviewer or new project.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub project_id: String,
    pub before: Option<i64>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Adopt,
    Dismiss,
    Retire,
    Retry,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub project_id: String,
    pub study_id: String,
    pub revision: i64,
    pub action: Action,
    pub reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Invocation {
    pub project_id: String,
    pub session_id: String,
    pub study_id: String,
    pub revision: i64,
    pub input: String,
}
