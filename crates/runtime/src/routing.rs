//! Local, deterministic model selection for paid work-plan nodes.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub profile_id: String,
    pub tier: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub project_id: String,
    pub session_id: String,
    pub revision: i64,
    pub mode: String,
    pub candidates: Vec<Candidate>,
    pub reason: String,
}

impl Policy {
    pub fn valid(&self) -> bool {
        let n = self.candidates.len();
        let valid_count = match self.mode.as_str() {
            "fixed" => n == 0,
            "locked" => n == 1,
            "economy" | "quality" => (1..=6).contains(&n),
            _ => false,
        };
        valid_count
            && self.candidates.iter().enumerate().all(|(i, c)| {
                (1..=2).contains(&c.tier)
                    && !self.candidates[..i]
                        .iter()
                        .any(|other| other.profile_id == c.profile_id)
            })
    }
}

pub fn tier(node: &str, inputs: usize, bytes: usize, returned: bool) -> i32 {
    if node == "qa" || inputs >= 2 || bytes >= 4096 || returned {
        2
    } else {
        1
    }
}

pub fn quality(passed: i64, reviewed: i64) -> i64 {
    if reviewed < 3 {
        500
    } else {
        (passed + 1) * 1000 / (reviewed + 2)
    }
}

// The input order breaks ties. Unknown latency ranks last.
pub fn rank(mode: &str, cost: i64, score: i64, ms: Option<i64>) -> (i64, i64, i64) {
    let latency = ms.unwrap_or(i64::MAX);
    if mode == "quality" {
        (-score, cost, latency)
    } else {
        (cost, -score, latency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn difficulty_and_prior() {
        assert_eq!(tier("market", 1, 4095, false), 1);
        assert_eq!(tier("market", 1, 4096, false), 2);
        assert_eq!(tier("qa", 0, 1, false), 2);
        assert_eq!(tier("product", 2, 1, false), 2);
        assert_eq!(tier("market", 0, 1, true), 2);
        assert_eq!(quality(0, 2), 500);
        assert_eq!(quality(3, 3), 800);
        assert!(rank("quality", 100, 800, None) < rank("quality", 1, 500, Some(10)));
        assert!(rank("economy", 100, 800, None) > rank("economy", 1, 500, Some(10)));
        assert!(rank("economy", 1, 500, Some(5)) < rank("economy", 1, 500, None));
    }
}
