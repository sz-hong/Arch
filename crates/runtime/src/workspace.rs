//! Managed text workspaces. Model output is data for one preselected range.
use crate::{context::sensitive, tools::relative_path};
use serde::{Deserialize, Serialize};

pub const MAX_FILE: usize = 32768;
pub const MAX_FILES: usize = 128;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Roadmap {
    pub major: u16,
    pub priority: String,
    pub acceptance: String,
    pub next_goal: String,
}

impl Roadmap {
    pub fn valid(&self, previous: Option<u64>) -> bool {
        let major = u64::from(self.major);
        (1..=999).contains(&major)
            && previous.is_none_or(|n| major == n || major == n + 1)
            && [&self.priority, &self.acceptance, &self.next_goal]
                .iter()
                .all(|s| {
                    (1..=512).contains(&s.len())
                        && s.trim() == **s
                        && !s.chars().any(char::is_control)
                        && !sensitive(s)
                })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deployment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roadmap: Option<Roadmap>,
    pub project_id: String,
    pub head: String,
    pub previous: String,
    pub targets: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<crate::release::Budget>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    pub project_id: String,
    pub head: String,
    pub path: String,
    pub content: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub project_id: String,
    pub session_id: String,
    pub path: String,
    pub head: String,
    pub start: u32,
    pub end: u32,
    pub instruction: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub project_id: String,
    pub task_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Integration {
    pub project_id: String,
    pub task_id: String,
    pub review_hash: String,
    pub content: String,
}

pub fn path_ok(path: &str) -> bool {
    relative_path(path)
        && path.len() <= 240
        && path.split('/').count() <= 12
        && path.split('/').all(|p| {
            !p.starts_with(['.', '-'])
                && p.trim() == p
                && p.chars().all(|c| c.is_alphanumeric() || "_-. ".contains(c))
        })
}

pub fn text_ok(text: &str) -> Result<(), &'static str> {
    if text.len() > MAX_FILE
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n'))
    {
        return Err("invalid_text");
    }
    if sensitive(text) {
        return Err("sensitive_input");
    }
    Ok(())
}

pub fn selection(text: &str, start: u32, end: u32) -> Result<&str, &'static str> {
    text.get(start as usize..end as usize)
        .filter(|part| !part.is_empty())
        .ok_or("invalid_selection")
}

pub fn resolved(text: &str) -> bool {
    !text.lines().any(|l| {
        ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
            .iter()
            .any(|s| l.starts_with(s))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_and_utf8_ranges() {
        assert!(path_ok("src/註冊 form.tsx"));
        for p in [
            "",
            "/tmp/a",
            "src/../a",
            "x/.git/config",
            "-x",
            "a\\b",
            "./a",
            "a:ref",
            ".env",
            "a//c",
            "x\ny",
            "dir/.gitattributes",
        ] {
            assert!(!path_ok(p));
        }
        assert_eq!(selection("a茶b", 1, 4), Ok("茶"));
        for (a, b) in [(0, 0), (1, 3), (3, 1), (0, 9)] {
            assert!(selection("a茶b", a, b).is_err());
        }
        assert!(!resolved("foo\n<<<<<<< Owner\nbar"));
        assert!(text_ok("bad\r\n").is_err());
        assert!(text_ok("\tline\n").is_ok());
        assert!(text_ok("api_key: test").is_err());
    }
}
