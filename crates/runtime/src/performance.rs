//! Evidence, not an authorization or a rank. No model can set a score.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub project_id: String,
    pub session_id: String,
    pub before: Option<i64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub project_id: String,
    pub session_id: String,
    pub run_id: String,
    pub revision: i64,
    pub verdict: String,
    pub causes: Vec<String>,
    pub reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Referral {
    pub project_id: String,
    pub session_id: String,
    pub run_id: String,
    pub research_session: String,
    pub reason: String,
}

impl Review {
    pub fn valid(&self) -> bool {
        self.revision >= 0
            && match self.verdict.as_str() {
                "pass" | "unknown" => self.causes.is_empty(),
                "return" => {
                    (1..=7).contains(&self.causes.len())
                        && self.causes.iter().enumerate().all(|(i, c)| {
                            matches!(
                                c.as_str(),
                                "agent"
                                    | "model"
                                    | "knowledge"
                                    | "skill"
                                    | "management"
                                    | "infrastructure"
                                    | "external"
                            ) && !self.causes[..i].contains(c)
                        })
                }
                _ => false,
            }
    }
}

pub fn diagnostic(error: &str) -> &'static str {
    match error {
        "provider_unavailable" | "provider_rejected" | "rate_limited" | "invalid_stream" => {
            "external"
        }
        "connection_failed" | "timeout" | "storage_error" | "sandbox_unavailable" => {
            "infrastructure"
        }
        "output_limit" | "context_limit" | "budget_exceeded" | "token_limit" | "price_unknown" => {
            "configuration"
        }
        "tool_denied" | "agent_suspended" | "integrity_error" => "governance",
        _ => "unknown",
    }
}

// Distinct questions for the same observations. An absence of a business
// outcome must never be converted into a numeric rating.
pub fn policy(role: &str) -> (&'static str, &'static str) {
    let (focus, next) = match role {
        "engineering" => ("功能與回歸", "核對建置、測試及合併後缺陷，保留可重現案例。"),
        "market" => (
            "市場資料可信度",
            "抽查來源、價格條件和研究時點。預測須等實際結果。",
        ),
        "marketing" => (
            "行銷成效",
            "補上對照組、真實轉換及費用。未回收數據前不估算 ROI。",
        ),
        "research" => (
            "實驗可重現性",
            "由不同派任重現結果，記錄排除不可行方案的證據。",
        ),
        "qa" => ("驗證獨立性", "複查反例和漏檢，避開本人參與的交付。"),
        "product" => ("需求可驗收性", "逐條對照驗收條件、範圍變更和退回理由。"),
        "devops" => ("交付可靠性", "核對健康檢查、回復時間及回滾紀錄。"),
        "finance" => (
            "成本預估準確度",
            "比對帳單與原始估算，追蹤遺漏用量和差異原因。",
        ),
        "hr" => ("培養成效", "分開核對合成考核和上線後的實務交付。"),
        "gm" => (
            "分工與成本治理",
            "由獨立監察與 Owner 核對派工、預算和產品驗收。",
        ),
        _ => ("證據不足", "請人工複核。"),
    };
    (focus, next)
}

pub fn gaps(count: impl Fn(&str) -> u64) -> Vec<&'static str> {
    let mut result = Vec::new();
    if count("violations") > 0 {
        result.push("監察 · 查核被拒絕的工具請求，保留原權限。");
    }
    if count("unsettled") > 0 {
        result.push("財務 · 有待結算任務，暫不比較交付單價。");
    }
    if count("technical") > 0 {
        result.push("維運 · 先查外部服務與基礎設施，再判定責任。");
    }
    if count("configuration") > 0 {
        result.push("總經理 · 複查模型限制和上下文配額。");
    }
    if count("skill_gap") > 0 {
        result.push("研發 · 比較 Skill、工具和模型版本，找出共同缺陷。");
    }
    if count("personal") >= 2 {
        result.push("HR · 多件工作經複核涉及個人或知識缺口，建議受督導再培養。");
    }
    if count("management") > 0 {
        result.push("主管 · 重新確認分工及驗收條件。");
    }
    if count("decided") < 3 {
        result.push("待評估 · 實務判定少於三件，先補足獨立驗收證據。");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failures_are_not_personal_by_default() {
        assert_eq!(diagnostic("timeout"), "infrastructure");
        assert_eq!(diagnostic("provider_unavailable"), "external");
        assert_eq!(diagnostic("unexpected"), "unknown");
        let result = gaps(|k| if k == "technical" { 20 } else { 1 });
        assert!(!result.iter().any(|s| s.contains("HR")));
        assert!(gaps(|_| 2).iter().any(|s| s.contains("HR")));
    }
    #[test]
    fn policy_coverage() {
        let mut seen = std::collections::HashSet::new();
        for role in crate::organization::TEMPLATES
            .iter()
            .map(|t| t.id)
            .chain(["gm"])
        {
            assert!(seen.insert(policy(role).0));
            assert_ne!(policy(role), policy("unknown"));
        }
    }
}
