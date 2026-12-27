//! Owner operations address a service of the approved deployment, never an arbitrary URL.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub project_id: String,
    pub deployment: String,
    pub head: String,
    pub service: String,
    pub revision: i64,
    pub mode: String,
    pub account: String,
    pub action: String,
    pub image: String,
}

pub fn identifier(s: &str, prefix: &str) -> bool {
    s.len() <= 80
        && s.strip_prefix(prefix).is_some_and(|tail| {
            !tail.is_empty()
                && tail
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

pub fn account(provider: &str, value: &str) -> bool {
    match provider {
        "render" => identifier(value, "tea-") || identifier(value, "usr-"),
        "cloudflare" => value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        "vercel" => identifier(value, "team_"),
        _ => false,
    }
}

pub fn repository(image: &str) -> Option<&str> {
    let (path, hash) = image.split_once("@sha256:")?;
    let repo = path.strip_prefix("docker.io/")?;
    (image.len() <= 256
        && hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && repo.split('/').count() == 2
        && repo.split('/').all(|s| {
            !s.is_empty()
                && s.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')
                })
        }))
    .then_some(path)
}
