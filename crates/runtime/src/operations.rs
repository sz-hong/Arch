//! Owner policy for existing projects. No authority to create projects, change
//! model grants, certify a deliverable or authorize a paid request.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub project_id: String,
    pub revision: i64,
    pub priority: i32,
    pub suspended: bool,
    // A missing field must not silently remove an existing limit.
    #[serde(deserialize_with = "required_cap")]
    pub cap: Option<i64>,
    pub reason: String,
}

pub(crate) fn required_cap<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<i64>, D::Error> {
    Option::deserialize(d)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub project_id: String,
    pub plan_id: String,
    pub revision: i32,
    pub node: String,
    pub session_id: String,
    pub reason: String,
}

pub fn fits(cap: Option<i64>, spent: i64, held: i64, new: i64) -> bool {
    cap.is_none_or(|v| i128::from(spent) + i128::from(held) + i128::from(new) <= i128::from(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn committed_cost_is_not_spendable_again() {
        assert!(fits(Some(30), 10, 10, 10));
        assert!(!fits(Some(30), 10, 11, 10));
        assert!(!fits(Some(i64::MAX), i64::MAX, 1, 0));
        assert!(fits(None, 0, 0, 42));
    }
}
