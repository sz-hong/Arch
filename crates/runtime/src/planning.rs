//! Fixed, versioned workflows. Model output cannot add jobs or change dependencies.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub project_id: String,
    pub goal: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deliverable: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site_title: String,
    // Preserve pre-v17 plan.create receipt hashes when no consent was given.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub public_goal: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub team_review: bool,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub project_id: String,
    pub plan_id: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub project_id: String,
    pub plan_id: String,
    pub revision: i32,
    pub action: Action,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Authorize {
        node: String,
        approval: String,
    },
    Verify {
        node: String,
    },
    Rework {
        node: String,
        reason: String,
        replace: bool,
    },
    Accept {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        approval: String,
    },
    Cancel {},
}
#[derive(Serialize, Clone)]
pub struct Step {
    pub key: &'static str,
    pub title: &'static str,
    pub brief: &'static str,
    pub needs: &'static [&'static str],
}
fn step(
    key: &'static str,
    title: &'static str,
    brief: &'static str,
    needs: &'static [&'static str],
) -> Step {
    Step {
        key,
        title,
        brief,
        needs,
    }
}
pub fn workflow(goal: &str) -> Result<(&'static str, Vec<Step>), &'static str> {
    if goal.trim().is_empty() || goal.len() > 1024 || goal.contains('\0') {
        return Err("invalid_request");
    }
    if crate::context::sensitive(goal) {
        return Err("sensitive_input");
    }
    let text = goal.to_lowercase();
    let matches = |words: &[&str]| words.iter().any(|word| text.contains(word));
    let launch = matches(&["上市", "行銷", "推廣", "marketing", "launch", "廣告"]);
    let pricing = matches(&["訂閱", "定價", "報價", "pricing", "subscription"]);
    let research = matches(&["實驗", "可行性", "研究", "research", "benchmark"]);
    let mut steps = vec![
        step(
            "market",
            if pricing {
                "競品與計價週期"
            } else {
                "使用者與需求"
            },
            "列出目標客群、痛點與可驗證的訪談問題。競品數據需附來源，無資料時標示未知。",
            &[],
        ),
        step(
            "research",
            if pricing {
                "成本估算"
            } else {
                "技術可行性"
            },
            "提出可重現的基準實驗、資源需求與失敗條件。區分假設和實測。",
            &[],
        ),
        step(
            "product",
            if pricing {
                "定價與方案限制"
            } else {
                "產品範圍與驗收條件"
            },
            "根據需求與成本訂出最小範圍、取捨和可量測的驗收條件。",
            &["market", "research"],
        ),
    ];
    let template = if launch {
        steps.push(step(
            "marketing",
            "行銷實驗設計",
            "擬定訊息、對照組、轉換率分母與停止條件，僅提交計畫。",
            &["product"],
        ));
        "launch.v1"
    } else if pricing {
        steps.push(step(
            "engineering",
            "費用試算設計",
            "設計成本試算公式、輸入驗證與邊界案例，保留原幣別和計價週期。",
            &["research"],
        ));
        "pricing.v1"
    } else {
        steps.push(step(
            "engineering",
            if research {
                "原型與對照實驗"
            } else {
                "實作與風險清單"
            },
            "列出實作步驟、資料邊界、失敗回復方式與可重現的測試。",
            &["product"],
        ));
        if research {
            "research.v1"
        } else {
            "product.v1"
        }
    };
    let needs: &'static [&'static str] = if launch {
        &["product", "marketing"]
    } else {
        &["product", "engineering"]
    };
    steps.push(step(
        "qa",
        "獨立交叉驗證",
        "逐項核對上游證據、反例及缺漏。沒有實測就標示待驗，列出交付風險。",
        needs,
    ));
    if !valid(&steps) {
        return Err("invalid_plan");
    }
    Ok((template, steps))
}

// Templates must already be topologically ordered, with exactly one QA sink.
fn valid(steps: &[Step]) -> bool {
    let mut seen = HashSet::new();
    let mut used = HashSet::new();
    for s in steps {
        let mut inputs = HashSet::new();
        if crate::organization::template(s.key).is_err()
            || s.needs
                .iter()
                .any(|&k| !seen.contains(k) || !inputs.insert(k))
            || !seen.insert(s.key)
        {
            return false;
        }
        used.extend(inputs);
    }
    steps.last().is_some_and(|s| s.key == "qa") && used.len() + 1 == steps.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workflows_and_invalid_edges() {
        for (goal, name) in [
            ("訂閱", "pricing"),
            ("行銷", "launch"),
            ("基準研究", "research"),
            ("登入", "product"),
        ] {
            let (id, mut steps) = workflow(goal).unwrap();
            assert!(id.starts_with(name) && valid(&steps));
            for needs in [
                &["market", "market"][..],
                &["qa"],
                &["product"],
                &["unknown"],
            ] {
                steps[2].needs = needs;
                assert!(!valid(&steps));
            }
            steps[2] = steps[0].clone();
            assert!(!valid(&steps));
        }
        assert!(workflow("api_key: synthetic").is_err());
    }
}
