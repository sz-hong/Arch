//! Owner mandates. The client never supplies candidates, findings or verdicts
//! for the independent oversight check.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub revision: i64,
    pub goal: String,
    pub reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Strategy {
    pub project_id: String,
    pub revision: i64,
    pub goal_revision: i64,
    pub objective: String,
    pub interval_hours: i32,
    pub auto_balance: bool,
    pub reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub project_id: String,
    pub report_id: i64,
    pub approve: bool,
    pub reason: String,
}

pub fn valid_schedule(hours: i32, auto_balance: bool) -> bool {
    matches!(hours, 1 | 6 | 24) || (hours == 0 && !auto_balance)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_reports_never_delegate() {
        assert!(valid_schedule(0, false));
        assert!(!valid_schedule(0, true));
        assert!(!valid_schedule(-1, true));
        assert!(!valid_schedule(2, false));
        for h in [1, 6, 24] {
            assert!(valid_schedule(h, true));
            assert!(valid_schedule(h, false));
        }
    }
}
