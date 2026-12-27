//! Explicit Owner delegation for the first two independent planning tasks.
use crate::{MAX_MONEY, context::sensitive};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub project_id: String,
    pub session_id: String,
    pub revision: i64,
    #[serde(deserialize_with = "crate::operations::required_cap")]
    pub cap: Option<i64>,
    pub auto_limit: i64,
    pub route_revision: i64,
    pub period: String,
    pub reason: String,
}

impl Policy {
    pub fn valid(&self) -> bool {
        self.cap.is_none_or(|n| (0..=MAX_MONEY).contains(&n))
            && (0..=self.cap.unwrap_or(0)).contains(&self.auto_limit)
            && if self.auto_limit == 0 {
                self.route_revision == 0
            } else {
                self.route_revision > 0
            }
    }
}

// Positive Owner classification is also required. This guard catches common
// mistakes but cannot infer the legal classification of arbitrary text.
pub fn low_risk(goal: &str, node: &str) -> bool {
    if !matches!(node, "market" | "research") || goal.len() > 512 {
        return false;
    }
    safe_text(goal)
}

pub fn safe_text(goal: &str) -> bool {
    if sensitive(goal) {
        return false;
    }
    let text: String = goal
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    ![
        "@",
        "://",
        "機密",
        "秘密",
        "內部",
        "個資",
        "私密",
        "密碼",
        "帳號",
        "客戶名單",
        "聯絡人",
        "電話",
        "身分證",
        "付款",
        "匯款",
        "簽約",
        "刪除",
        "部署",
        "上線",
        "發送",
        "confidential",
        "internal",
        "private",
        "secret",
        "password",
        "token",
        "apikey",
        "credential",
        "customerlist",
        "payment",
        "transfer",
        "delete",
        "deploy",
        "publish",
        "send",
    ]
    .iter()
    .any(|s| text.contains(s))
        && !text
            .as_bytes()
            .windows(7)
            .any(|w| w.iter().all(u8::is_ascii_digit))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_public_tasks_only() {
        assert!(low_risk("公開市場研究", "market"));
        assert!(low_risk("公開基準測試", "research"));
        for goal in [
            "僅限 內 部",
            "Secret",
            "test@example.org",
            "0912345678",
            "確認付款",
            "API KEY=abc",
        ] {
            assert!(!low_risk(goal, "market"));
        }
        assert!(!low_risk("公開定價", "product"));
        assert!(!low_risk(&"a".repeat(513), "research"));
    }
}
