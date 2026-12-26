//! Owner requests contain references and estimates only, never credentials.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub costs: [u32; 5],
    pub limit: u32,
}
pub fn estimate(costs: [u32; 5], targets: &serde_json::Value) -> Option<u64> {
    ["frontend", "mobile", "backend", "database", "model"]
        .iter()
        .zip(costs)
        .all(|(k, c)| targets[k] != "none" || c == 0)
        .then(|| costs.into_iter().map(u64::from).sum())
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub project_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plan_id: String,
    pub head: String,
    pub source: String,
    pub provider: String,
    pub repository: String,
    pub vercel: String,
    pub files: Vec<String>,
    /// Monthly USD cents, ordered frontend, mobile, backend, database, model.
    pub costs: [u32; 5],
    pub limit: u32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub project_id: String,
    pub revision: i64,
    pub action: String,
    pub confirmation: String,
}

pub fn destination(provider: &str, target: &str) -> bool {
    let slug = |s: &str| {
        (1..=100).contains(&s.len())
            && !s.starts_with('.')
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    };
    match provider {
        "github" | "gitlab" => target
            .split_once('/')
            .is_some_and(|(owner, repo)| slug(owner) && slug(repo)),
        "vercel" => target.strip_prefix("prj_").is_some_and(|s| {
            (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
        }),
        _ => false,
    }
}
