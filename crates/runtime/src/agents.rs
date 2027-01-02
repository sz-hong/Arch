//! What Arch offers an external agent. The role decides it, never the agent.
use crate::{context::sensitive, organization};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_TEXT: usize = 8192;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Assign {
    pub project_id: String,
    pub workspace_id: String,
    pub session_id: String,
    pub goal: String,
    pub acceptance: String,
    /// Workspaces whose submitted results the agent receives.
    pub needs: Vec<String>,
    pub reworks: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub project_id: String,
    pub workspace_id: String,
    pub text: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub access_id: String,
    pub tool: String,
    pub arguments: Value,
}

pub fn text_ok(text: &str) -> Result<(), &'static str> {
    let control = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    if text.trim().is_empty() || text.len() > MAX_TEXT || text.chars().any(control) {
        return Err("invalid_request");
    }
    if sensitive(text) {
        return Err("sensitive_input");
    }
    Ok(())
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// Required string arguments and what they mean.
    fields: &'static [(&'static str, &'static str)],
    /// Empty means every role.
    roles: &'static [&'static str],
}

const fn tool(
    name: &'static str,
    description: &'static str,
    fields: &'static [(&'static str, &'static str)],
    roles: &'static [&'static str],
) -> Tool {
    Tool {
        name,
        description,
        fields,
        roles,
    }
}

const TOOLS: &[Tool] = &[
    tool(
        "task_get",
        "取得任務目標、驗收條件、退回理由、前置工作成果與可用的 Skill。開始工作前先呼叫。",
        &[],
        &[],
    ),
    tool(
        "task_report",
        "回報進度，並取得使用者在這段期間的新指示。完成一個段落時呼叫。",
        &[("text", "完成了什麼、接下來做什麼")],
        &[],
    ),
    tool(
        "task_ask",
        "需求不清楚或需要使用者決定時提問。提問後請結束這次工作，等待回覆。",
        &[("text", "具體問題與可能的選項")],
        &[],
    ),
    tool(
        "task_submit",
        "交付成果並結束任務。之後無法再使用其他工具。",
        &[
            ("summary", "完成的內容與修改的檔案"),
            ("tests", "實際執行的測試與結果，沒有執行也要說明"),
            ("risks", "限制與尚未驗證的項目，沒有則寫「無」"),
        ],
        &[],
    ),
    tool(
        "memory_search",
        "搜尋你能讀取的公司記憶，例如既有決策與慣例。",
        &[("query", "關鍵字，最多 256 bytes")],
        &[],
    ),
    tool(
        "memory_propose",
        "提議記住一項發現，例如錯誤成因或使用者偏好。由使用者核准後才會成為記憶。",
        &[("text", "一項可獨立理解的發現，最多 1,024 bytes")],
        &[],
    ),
    tool(
        "skill_read",
        "讀取 task_get 列出的 Skill 全文。",
        &[("name", "Skill 名稱")],
        &[],
    ),
    tool(
        "history_search",
        "搜尋這個專案過去被退回的理由與已發現的問題，避免重複犯錯。",
        &[("query", "關鍵字，最多 256 bytes")],
        &["engineering", "research", "qa", "devops"],
    ),
    tool(
        "deployment_get",
        "取得使用者確認的部署目標、版本目標與驗收條件。",
        &[],
        &["engineering", "product", "qa", "devops", "finance"],
    ),
    tool(
        "cost_quote",
        "以整數計算模型費用，單位為微美元，不會呼叫模型。",
        &[],
        &["research", "product", "devops", "finance"],
    ),
];

const PRICES: [&str; 4] = [
    "input_tokens",
    "output_tokens",
    "input_micro_per_million",
    "output_micro_per_million",
];

impl Tool {
    pub fn describe(&self) -> Value {
        let (properties, required): (serde_json::Map<_, _>, Vec<_>) = if self.name == "cost_quote" {
            let number = json!({"type":"integer","minimum":0,"maximum":crate::MAX_MONEY});
            PRICES
                .iter()
                .map(|k| ((k.to_string(), number.clone()), *k))
                .unzip()
        } else {
            self.fields
                .iter()
                .map(|(k, text)| {
                    (
                        (k.to_string(), json!({"type":"string","description":text})),
                        *k,
                    )
                })
                .unzip()
        };
        json!({"name":self.name,"description":self.description,"inputSchema":{
            "type":"object","properties":properties,"required":required,"additionalProperties":false}})
    }

    /// The declared text arguments in order. Anything missing or extra is refused.
    pub fn read<'a>(&self, arguments: &'a Value) -> Result<Vec<&'a str>, &'static str> {
        let map = arguments.as_object().ok_or("invalid_request")?;
        if map.len() != self.fields.len() {
            return Err("invalid_request");
        }
        self.fields
            .iter()
            .map(|(k, _)| {
                let text = map
                    .get(*k)
                    .and_then(Value::as_str)
                    .ok_or("invalid_request")?;
                text_ok(text).map(|()| text)
            })
            .collect()
    }
}

pub fn tools(role: &str) -> impl Iterator<Item = &'static Tool> {
    let known = organization::template(role).is_ok();
    TOOLS
        .iter()
        .filter(move |t| known && (t.roles.is_empty() || t.roles.contains(&role)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_follow_the_role() {
        let names = |role| tools(role).map(|t| t.name).collect::<Vec<_>>();
        assert!(names("owner").is_empty());
        assert!(names("engineering").contains(&"history_search"));
        assert!(!names("engineering").contains(&"cost_quote"));
        assert!(names("finance").contains(&"cost_quote"));
        assert!(!names("finance").contains(&"history_search"));
        for role in organization::TEMPLATES {
            assert!(names(role.id).contains(&"task_submit"));
        }
        for tool in TOOLS {
            assert!(tool.roles.iter().all(|r| organization::template(r).is_ok()));
        }
    }

    #[test]
    fn arguments_are_exact_and_free_of_secrets() {
        let report = tools("qa").find(|t| t.name == "task_report").unwrap();
        assert_eq!(report.read(&json!({"text":"完成"})), Ok(vec!["完成"]));
        for bad in [
            json!({}),
            json!({"text":1}),
            json!({"text":" "}),
            json!({"text":"a","project_id":"b"}),
            json!({"text":"a".repeat(MAX_TEXT + 1)}),
            json!(null),
        ] {
            assert_eq!(report.read(&bad), Err("invalid_request"));
        }
        let secret = json!({"text":"Authorization: Bearer abcdefghijkl"});
        assert_eq!(report.read(&secret), Err("sensitive_input"));
    }
}
