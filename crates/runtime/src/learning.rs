//! Local, deterministic observations. The caller never supplies progress or scores.
use serde::{Deserialize, Serialize};

pub const WINDOW: usize = 5;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub project_id: String,
    pub session_id: String,
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Start,
    Complete,
    Cancel,
    Share,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub scope: Scope,
    pub config: String,
    pub stamp: String,
    pub action: Action,
    pub note: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub scope: Scope,
    pub seq: i64,
    pub revision: i64,
    pub verdict: String,
    pub reason: String,
}

pub fn trend(current: usize, previous: usize, samples: usize) -> &'static str {
    if samples < WINDOW * 2 {
        "insufficient"
    } else if previous >= current + 2 {
        "decline"
    } else if current >= previous + 2 {
        "growth"
    } else {
        "stable"
    }
}

pub fn practice(role: &str, causes: &[&str]) -> String {
    let (_, focus) = crate::performance::policy(role);
    let step = if causes.contains(&"skill") {
        "核對 Skill 版本與操作步驟，使用失敗案例做隔離練習。"
    } else if causes.contains(&"knowledge") {
        "核對授權知識來源，整理反例並請同部門複核。"
    } else {
        "逐步重現退回原因，建立交付前檢查表。"
    };
    format!("{step}{focus}追蹤同配置後續五件實務複核，至少四件通過再結案。")
}

pub fn proficiency(decided: i64, passed: i64) -> &'static str {
    if decided < WINDOW as i64 {
        "insufficient"
    } else if passed >= 4 {
        "consistent"
    } else {
        "practice"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_complete_windows_and_two_changed_results() {
        assert_eq!(trend(1, 5, 9), "insufficient");
        assert_eq!(trend(3, 5, 10), "decline");
        assert_eq!(trend(4, 5, 10), "stable");
        assert_eq!(trend(4, 2, 15), "growth");
    }
    #[test]
    fn skill_requires_reviewed_outcomes() {
        assert_eq!(proficiency(4, 4), "insufficient");
        assert_eq!(proficiency(5, 3), "practice");
        assert_eq!(proficiency(5, 4), "consistent");
        assert!(practice("engineering", &["skill"]).contains("建置"));
    }
}
