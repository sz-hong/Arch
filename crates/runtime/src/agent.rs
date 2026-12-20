//! Bounded, owner-approved model turns. Tools never choose their own scope.
use crate::{
    MAX_MONEY,
    profile::{Limits, identifier},
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub grant_id: String,
    pub allow_quote_result: bool,
    pub max_steps: u8,
    pub max_total_tokens: i64,
    pub max_cost_usd_micro: i64,
    pub timeout_seconds: u32,
}

impl Plan {
    pub fn reservation(&self, limits: &Limits, output: i64) -> Result<i64, &'static str> {
        if !identifier(&self.grant_id, 128)
            || !(2..=6).contains(&self.max_steps)
            || !(1..=300).contains(&self.timeout_seconds)
            || !(1..=MAX_MONEY).contains(&self.max_cost_usd_micro)
            || !(1..=1_000_000_000).contains(&self.max_total_tokens)
        {
            return Err("invalid_request");
        }
        if !self.allow_quote_result {
            return Err("approval_required");
        }
        let per_call = limits.reserve(output).ok_or("price_unknown")?;
        let total = per_call
            .checked_mul(self.max_steps.into())
            .ok_or("price_unknown")?;
        if total > self.max_cost_usd_micro {
            return Err("budget_exceeded");
        }
        self.check_next(limits, output, 0, 0, 0)?;
        Ok(total)
    }

    pub fn check_next(
        &self,
        limits: &Limits,
        output: i64,
        completed: u8,
        tokens: i64,
        spent: i64,
    ) -> Result<(), &'static str> {
        if completed >= self.max_steps {
            return Err("step_limit");
        }
        if self.max_total_tokens - tokens < limits.context_tokens + output {
            return Err("token_limit");
        }
        if self.max_cost_usd_micro - spent < limits.reserve(output).ok_or("price_unknown")? {
            return Err("budget_exceeded");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_whole_run_and_stop_before_a_turn_that_may_exceed_limits() {
        let limits = Limits {
            context_tokens: 8192,
            max_output_tokens: 32,
            input_micro_per_million: 1_000_000,
            output_micro_per_million: 2_000_000,
            price_version: "test".into(),
        };
        let mut plan = Plan {
            grant_id: "g".into(),
            allow_quote_result: true,
            max_steps: 3,
            max_total_tokens: 8300,
            max_cost_usd_micro: 24768,
            timeout_seconds: 15,
        };
        assert_eq!(plan.reservation(&limits, 32), Ok(24768));
        assert_eq!(plan.check_next(&limits, 32, 1, 76, 100), Ok(()));
        assert_eq!(plan.check_next(&limits, 32, 1, 77, 100), Err("token_limit"));
        assert_eq!(plan.check_next(&limits, 32, 3, 50, 100), Err("step_limit"));
        plan.max_cost_usd_micro -= 1;
        assert_eq!(plan.reservation(&limits, 32), Err("budget_exceeded"));
    }
}
