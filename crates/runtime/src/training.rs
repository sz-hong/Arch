//! The Owner may publish a course and grant a particular passed assessment.
//! Scores, reviewer and the actual lesson are always derived by Core.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub project_id: String,
    pub study_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Publish,
    Withdraw,
    Grant,
    Revoke,
    Retry,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub project_id: String,
    pub study_id: String,
    pub revision: i64,
    pub department_id: String,
    pub course: i64,
    pub session_id: Option<String>,
    pub progress: Option<i64>,
    pub action: Action,
    pub reason: String,
}
