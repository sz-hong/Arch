//! Deterministic GM planning. Quotes are Owner-entered monthly USD cents.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const SERVICES: [&str; 5] = ["frontend", "mobile", "backend", "database", "model"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub project_id: String,
    pub head: String,
    pub previous: String,
    pub environment: String,
    pub workload: String,
    pub limit: u32,
    pub quotes: [Option<[u32; 5]>; 4],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roadmap: Option<crate::workspace::Roadmap>,
    pub request: Request,
    pub option: u8,
    pub approval: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub project_id: String,
    pub deployment: String,
    pub head: String,
    pub revision: i64,
    pub service: String,
    pub status: String,
    pub period: String,
    pub spent: u32,
}

/// Infer a starting point only. Do not forward or persist the goal text.
pub fn suggest(goal: &str, files: &[String]) -> &'static str {
    let goal = goal.to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|term| goal.contains(term));
    let word = |terms: &[&str]| {
        goal.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| terms.contains(&token))
    };
    let mobile = has(&["行動端", "手機版應用", "手機應用", "行動應用"])
        || word(&["app", "android", "ios", "expo", "mobile"])
        || files.iter().any(|f| f == "eas.json");
    let ai = has(&["模型推理", "生成式", "聊天機器人", "人工智慧", "語言模型"])
        || word(&["ai", "llm", "rag", "graphrag"]);
    let api = has(&["登入", "訂單", "資料庫", "後端", "購物車", "全端"])
        || word(&["api", "postgresql", "backend", "login", "orders"])
        || files
            .iter()
            .any(|f| matches!(f.as_str(), "backend.json" | "shop.json"));
    match (mobile, ai, api) {
        (true, true, _) => "mobile_ai",
        (true, false, _) => "mobile",
        (false, true, _) => "ai",
        (_, _, true) => "fullstack",
        _ => "site",
    }
}

struct Stack {
    name: &'static str,
    providers: [&'static str; 4],
    operations: &'static str,
    risk: &'static str,
}

const STACKS: [Stack; 4] = [
    Stack {
        name: "Render + Vercel",
        providers: [
            "Vercel",
            "Render Web Service",
            "Render Postgres",
            "OpenAI API",
        ],
        operations: "靜態前端與常駐容器分離，後端與資料庫可使用私網。",
        risk: "跨平台需設定 CORS、區域及出口費用。",
    },
    Stack {
        name: "Cloudflare + Render",
        providers: [
            "Cloudflare Pages",
            "Render Web Service",
            "Neon Postgres",
            "Cloudflare Workers AI",
        ],
        operations: "邊緣快取靜態資源，API 使用獨立容器。",
        risk: "跨雲資料庫需驗證 TLS、連線池及往返時間。",
    },
    Stack {
        name: "Google Cloud",
        providers: [
            "Google Cloud Firebase Hosting",
            "Google Cloud Run",
            "Google Cloud SQL PostgreSQL",
            "Google Cloud Vertex AI",
        ],
        operations: "容器可依請求擴縮，限制最大執行個體以保護資料庫。",
        risk: "注意冷啟動、Cloud SQL 固定費用及區域配額。",
    },
    Stack {
        name: "AWS",
        providers: [
            "AWS Amplify",
            "AWS ECS",
            "AWS RDS PostgreSQL",
            "AWS Bedrock",
        ],
        operations: "常駐容器與受管資料庫，可按負載水平擴充。",
        risk: "需規劃 VPC、負載平衡、出口費及 IAM 權限。",
    },
];

pub fn compare(r: &Request) -> Result<Value, &'static str> {
    let (api, mobile, model) = match r.workload.as_str() {
        "site" => (false, false, false),
        "fullstack" => (true, false, false),
        "ai" => (true, false, true),
        "mobile" => (true, true, false),
        "mobile_ai" => (true, true, true),
        _ => return Err("invalid_cloud"),
    };
    if !matches!(
        r.environment.as_str(),
        "development" | "staging" | "production"
    ) {
        return Err("invalid_cloud");
    }
    let mut recommended = None;
    let mut best = u64::MAX;
    let mut options = Vec::new();
    for (i, stack) in STACKS.iter().enumerate() {
        let [front, back, db, ai] = stack.providers;
        let targets = json!({"environment":r.environment,"frontend":front,"mobile":if mobile{"Expo EAS"}else{"none"},"backend":if api{back}else{"none"},"database":if api{db}else{"none"},"model":if model{ai}else{"none"}});
        let total = r.quotes[i]
            .map(|costs| crate::release::estimate(costs, &targets).ok_or("invalid_cloud"))
            .transpose()?;
        let allowed = total.is_some_and(|c| c <= r.limit as u64);
        if let Some(c) = total
            && allowed
            && c < best
        {
            best = c;
            recommended = Some(i)
        }
        let mut risks = vec![if api {
            stack.risk
        } else {
            "確認流量、快取失效與自訂網域設定。"
        }];
        if mobile {
            risks.push("Expo 需另備簽章、建置配額與商店審核。")
        }
        if model {
            risks.push("核對模型可用區域、資料留存及用量上限。")
        }
        if r.environment == "production" {
            risks.push("正式環境須獨立憑證、備份、回滾演練與 Owner 發布核准。")
        }
        options.push(json!({"name":if api{stack.name}else{front},"targets":targets,"total":total,"allowed":allowed,
            "operations":if api{stack.operations}else{"靜態 CDN，無常駐 API。"},"risks":risks}));
    }
    Ok(
        json!({"options":options,"recommended":recommended,"engineering":if api{"需要常駐 HTTP 容器及 PostgreSQL。先驗證遷移，再連接 API。"}else{"需要已建置的靜態檔案。伺服器端渲染請改選全端。"}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goal_and_code_hints() {
        assert_eq!(suggest("產品 App 內加入 AI 問答", &[]), "mobile_ai");
        assert_eq!(suggest("training application", &[]), "site");
        assert_eq!(suggest("門市網站", &["shop.json".into()]), "fullstack");
    }
    #[test]
    fn unknown_is_not_free() {
        let mut r = Request {
            project_id: "p".into(),
            head: String::new(),
            previous: String::new(),
            environment: "staging".into(),
            workload: "site".into(),
            limit: 10,
            quotes: [None, Some([11, 0, 0, 0, 0]), None, None],
        };
        assert!(compare(&r).unwrap()["recommended"].is_null());
        r.quotes[3] = Some([10, 0, 0, 0, 0]);
        assert_eq!(compare(&r).unwrap()["recommended"], 3);
        r.quotes[0] = Some([0, 0, 0, 5, 0]);
        assert!(compare(&r).is_err())
    }
}
