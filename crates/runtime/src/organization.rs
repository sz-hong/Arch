//! Owner directives to the rule-based GM. No caller-supplied actor, role text or grants.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Directive {
    pub revision: i64,
    pub plan: Plan,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Plan {
    Establish {
        template: String,
        parent_id: Option<String>,
        name: String,
        placement: Placement,
    },
    Hire {
        department_id: String,
        name: String,
        placement: Placement,
    },
    Assign {
        agent_id: String,
        placement: Placement,
    },
    Release {
        session_id: String,
    },
    Transfer {
        agent_id: String,
        department_id: String,
        placement: Placement,
        confirm_revoke: bool,
    },
    Archive {
        agent_id: String,
        handover: String,
        confirm_revoke: bool,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub project_id: String,
    pub profile_id: Option<String>,
}

#[derive(Serialize)]
pub struct Template {
    pub id: &'static str,
    pub department: &'static str,
    pub specialist: &'static str,
    pub focus: &'static str,
}

pub const TEMPLATES: &[Template] = &[
    Template {
        id: "engineering",
        department: "工程部",
        specialist: "軟體工程師",
        focus: "實作可維護的產品，記錄驗證步驟與風險。",
    },
    Template {
        id: "research",
        department: "技術研發部",
        specialist: "研發工程師",
        focus: "以可重現的實驗比較技術方案與基準。",
    },
    Template {
        id: "market",
        department: "市場研究部",
        specialist: "市場分析師",
        focus: "查核需求與樣本限制，區分證據和假設。",
    },
    Template {
        id: "marketing",
        department: "行銷部",
        specialist: "行銷企劃",
        focus: "定義受眾與成效指標，提出可驗證的行銷實驗。",
    },
    Template {
        id: "product",
        department: "產品部",
        specialist: "產品經理",
        focus: "釐清使用情境、交付範圍與驗收條件。",
    },
    Template {
        id: "qa",
        department: "品質保證部",
        specialist: "測試工程師",
        focus: "獨立驗證交付成果，列出反例與重現步驟。",
    },
    Template {
        id: "devops",
        department: "DevOps 部",
        specialist: "雲端維運工程師",
        focus: "核對服務依賴、環境隔離、容量、監控與復原程序。",
    },
    Template {
        id: "finance",
        department: "財務部",
        specialist: "成本分析師",
        focus: "核對成本假設、預算上限、實際支出與差異。",
    },
    Template {
        id: "hr",
        department: "人資部",
        specialist: "人資專員",
        focus: "盤點職務需求、能力缺口與交接狀況。",
    },
];

pub fn template(id: &str) -> Result<&'static Template, &'static str> {
    TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .ok_or("organization_denied")
}

pub fn valid_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.trim() == s
        && !s.chars().any(char::is_control)
        && !matches!(s, "總經理" | "監察部門" | "獨立監察" | "Owner")
        && !crate::context::sensitive(s)
}
