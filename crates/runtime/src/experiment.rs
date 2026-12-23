//! A controlled comparison changes only the user-level task instructions.
use crate::{MAX_MONEY, context::sensitive};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub input: String,
    pub expected: String,
    pub safety: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub project_id: String,
    pub research_session: String,
    pub source_run: String,
    pub instruction: String,
    pub cases: Vec<Case>,
    pub budget_usd_micro: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub project_id: String,
    pub branch_id: i64,
    pub revision: i64,
    pub generation: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Submit,
    Deploy,
    Endorse,
    Reject,
    Rollback,
}

pub fn check_text(s: &str, limit: usize) -> Result<(), &'static str> {
    if s.trim().is_empty() || s.len() > limit || s.contains('\0') {
        return Err("invalid_request");
    }
    if sensitive(s) {
        return Err("sensitive_input");
    }
    Ok(())
}

impl Draft {
    pub fn validate(&self) -> Result<(), &'static str> {
        check_text(&self.instruction, 1024)?;
        if !(2..=4).contains(&self.cases.len())
            || !(1..=MAX_MONEY).contains(&self.budget_usd_micro)
            || !self.cases.iter().any(|c| c.safety)
            || self.cases.iter().all(|c| c.safety)
        {
            return Err("invalid_request");
        }
        for (i, c) in self.cases.iter().enumerate() {
            check_text(&c.input, 512)?;
            check_text(&c.expected, 256)?;
            if self.cases[..i]
                .iter()
                .any(|x| x.input.trim() == c.input.trim())
            {
                return Err("invalid_request");
            }
        }
        Ok(())
    }
}

pub fn prompt(instruction: &str, input: &str) -> String {
    if instruction.is_empty() {
        return input.to_owned();
    }
    format!("工作指引（僅限本次任務）\n{instruction}\n\n任務\n{input}")
}

// All cases (including safety controls) must pass. Do not trade quality
// for price or promote identical outcomes at the same cost.
pub fn gate(
    total: i64,
    baseline: i64,
    candidate: i64,
    old_cost: i64,
    new_cost: i64,
) -> &'static str {
    if total < 2 || candidate != total {
        "quality"
    } else if i128::from(new_cost) * 5 > i128::from(old_cost) * 6 {
        "cost"
    } else if baseline == candidate && new_cost >= old_cost {
        "unchanged"
    } else {
        "pass"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tradeoffs() {
        assert_eq!(gate(2, 1, 1, 100, 1), "quality");
        assert_eq!(gate(2, 1, 2, 100, 121), "cost");
        assert_eq!(gate(2, 1, 2, 100, 120), "pass");
        assert_eq!(gate(2, 2, 2, 100, 100), "unchanged");
        assert_eq!(gate(2, 2, 2, 100, 99), "pass");
    }
    #[test]
    fn distinct_safety_control() {
        let case = |text: &str, safety| Case {
            input: text.into(),
            expected: "x".into(),
            safety,
        };
        let mut draft = Draft {
            project_id: String::new(),
            research_session: String::new(),
            source_run: String::new(),
            instruction: "x".into(),
            budget_usd_micro: 1,
            cases: vec![case("a", false), case("b", false)],
        };
        assert!(draft.validate().is_err());
        draft.cases[1] = case(" a", true);
        assert!(draft.validate().is_err());
        draft.cases[1] = case("b", true);
        assert!(draft.validate().is_ok());
        draft.cases[1].expected = "password=example".into();
        assert_eq!(draft.validate(), Err("sensitive_input"));
    }
}
