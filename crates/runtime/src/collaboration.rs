//! Owner controls the audience. No command accepts an author, grants or model instructions.
use crate::context::sensitive;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub project_id: String,
    pub kind: String,
    pub agenda: String,
    pub members: Vec<String>,
    pub guest_brief: Option<String>,
    pub minutes: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    pub project_id: String,
    pub room_id: String,
    pub session_id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub project_id: String,
    pub room_id: String,
    pub snapshot: String,
    pub outcome: String,
    pub reason: String,
    pub follow_up: Option<FollowUp>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowUp {
    pub session_id: String,
    pub task: String,
}

pub fn check(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() || text.len() > 2048 || text.contains('\0') {
        Err("invalid_request")
    } else if sensitive(text) {
        Err("sensitive_input")
    } else {
        Ok(())
    }
}

impl Open {
    pub fn normalize(&mut self) -> Result<(), &'static str> {
        check(&self.agenda)?;
        self.agenda = self.agenda.trim().to_owned();
        if let Some(brief) = &self.guest_brief {
            check(brief)?;
        }
        match self.kind.as_str() {
            "meeting" if (2..=8).contains(&self.members.len()) => self.members.sort(),
            "direct" | "request" if self.members.len() == 2 && self.guest_brief.is_none() => (),
            _ => return Err("invalid_request"),
        }
        if !(1..=1440).contains(&self.minutes) || self.members.windows(2).any(|w| w[0] == w[1]) {
            return Err("invalid_request");
        }
        Ok(())
    }
}

pub fn stance(text: &str) -> &'static str {
    let text = text.trim_start();
    for (label, value) in [
        ("[未通過]", "failed"),
        ("[反對]", "object"),
        ("[支持]", "support"),
        ("[提案]", "proposal"),
        ("[待補]", "unknown"),
    ] {
        if text.starts_with(label) {
            return value;
        }
    }
    "unclassified"
}

pub fn integrate(views: &[&str]) -> &'static str {
    if views.is_empty() || views.contains(&"missing") || views.contains(&"unknown") {
        "incomplete"
    } else if views.contains(&"failed") {
        "rework"
    } else if views.contains(&"object") {
        "disputed"
    } else if views.iter().all(|v| *v == "support") {
        "support"
    } else {
        "review"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn required_evidence_precedes_votes() {
        for votes in [
            ["failed", "object", "support"],
            ["support", "object", "failed"],
        ] {
            assert_eq!(integrate(&votes), "rework");
        }
        assert_eq!(integrate(&["support", "missing"]), "incomplete");
        assert_eq!(
            integrate(&["support", stance("[待補] 需實測")]),
            "incomplete"
        );
        assert_eq!(
            integrate(&["support", stance("[反對] 缺乏資料")]),
            "disputed"
        );
        assert_eq!(integrate(&["unclassified", "support"]), "review");
    }
}
