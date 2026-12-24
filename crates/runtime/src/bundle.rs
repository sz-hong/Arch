//! An Owner-approved change set, bound to one managed workspace revision.
use crate::product::Link;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub task_id: String,
    pub review_hash: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub path: String,
    pub original: Option<String>,
    pub content: String,
    #[serde(default)]
    pub remove: bool,
    pub proposal: Option<Proposal>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectBuild {
    pub project_id: String,
    pub head: String,
    pub changes: Vec<Change>,
    pub plan: Option<Link>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunProject {
    pub project_id: String,
    pub head: String,
    pub report_id: String,
    pub input: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    pub project_id: String,
    pub head: String,
    pub target: String,
}

pub fn stacks(files: &[String]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for (label, names, suffixes) in [
        (
            "Python",
            &["pyproject.toml", "requirements.txt"][..],
            &[".py"][..],
        ),
        ("Node.js", &["package.json"], &[]),
        ("TypeScript", &["tsconfig.json"], &[".ts", ".tsx"]),
        ("JavaScript", &[], &[".js", ".jsx", ".mjs"]),
        ("Rust", &["Cargo.toml"], &[".rs"]),
        ("Go", &["go.mod"], &[".go"]),
        ("Web", &[], &[".html", ".css"]),
    ] {
        if files.iter().any(|p| {
            names.contains(&p.rsplit('/').next().unwrap_or_default())
                || suffixes.iter().any(|s| p.ends_with(s))
        }) {
            found.push(label);
        }
    }
    found
}

#[test]
fn stack_signals_are_deduplicated() {
    let files = [
        "a.py",
        "lib/b.py",
        "x/package.json",
        "web/index.ts",
        "index.html",
        "rust.rs.txt",
    ]
    .map(String::from);
    assert_eq!(stacks(&files), ["Python", "Node.js", "TypeScript", "Web"]);
}
