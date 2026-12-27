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

/// Owner selects a generated, pinned proposal. No free-form code or target identity.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub project_id: String,
    pub study_id: String,
    pub revision: i64,
    pub generation: i64,
    pub mode: String,
    pub budget_usd_micro: i64,
}

/// Observations only. Neither a performance verdict nor permission to spend.
pub fn signals(samples: i64, mismatches: i64, returns: i64, cost: i64) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    if returns >= 2 || mismatches >= 2 {
        reasons.push("quality");
    }
    if cost >= 10_000 {
        reasons.push("cost");
    }
    if samples >= 3 {
        reasons.push("repeat");
    }
    reasons
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_quality_cost_and_repetition() {
        assert!(signals(2, 1, 1, 9999).is_empty());
        assert_eq!(signals(3, 2, 0, 10000), ["quality", "cost", "repeat"]);
        assert_eq!(signals(0, 0, 2, 0), ["quality"]);
    }
}
