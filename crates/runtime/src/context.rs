//! Deterministic single-turn context policy. No model or external tokenizer.
use serde::{Deserialize, Serialize};

pub const SNAPSHOT_BYTES: usize = 256 * 1024;
pub const HISTORY_BYTES: usize = 512 * 1024;
pub const MAX_TURNS: usize = 32;
pub const REMOTE_MARGIN: usize = 256;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Policy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::agent::Plan>,
    // Set by Core only, never accepted from run.start or run.estimate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub benchmark: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub memory_ids: Vec<String>,
    pub window_tokens: Option<u32>,
    pub history_turns: Option<u8>,
    pub local_only: bool,
    pub skill_binding_id: Option<String>,
    pub mcp_client_id: Option<String>,
}

impl Policy {
    pub fn attached(&self) -> bool {
        !self.memory_ids.is_empty()
            || self.skill_binding_id.is_some()
            || self.mcp_client_id.is_some()
    }
    pub fn validate(&self, remote: bool, maximum: usize) -> Result<usize, &'static str> {
        let window = self.window_tokens.map_or(maximum, |n| n as usize);
        if !(1..=maximum).contains(&window)
            || self.memory_ids.len() > 4
            || self.memory_ids.iter().enumerate().any(|(i, id)| {
                !crate::profile::identifier(id, 128) || self.memory_ids[..i].contains(id)
            })
            || self.history_turns.is_some_and(|n| n as usize > MAX_TURNS)
            || [&self.skill_binding_id, &self.mcp_client_id]
                .into_iter()
                .flatten()
                .any(|v| !crate::profile::identifier(v, 128))
        {
            return Err("invalid_request");
        }
        if !remote && self.agent.is_some() {
            return Err("invalid_request");
        }
        if remote && (self.local_only || self.attached()) {
            return Err("context_denied");
        }
        Ok(window)
    }
}

#[derive(Clone, Copy)]
pub struct Budget {
    pub window: usize,
    pub output: usize,
    // Serialized provider envelope excluding the serialized messages array.
    pub framing: usize,
    pub margin: usize,
}
impl Budget {
    pub fn fits(self, bytes: usize, scalars: usize) -> bool {
        let input = if self.margin == 0 { scalars } else { bytes };
        bytes + self.output * 4 <= SNAPSHOT_BYTES
            && input + self.framing + self.margin + self.output <= self.window
    }
}

// Catch common accidental disclosures. Scope checks and explicit approval
// are still required even when these markers are absent.
pub fn sensitive(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let compact: String = lower
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
        .collect();
    [
        "-----beginprivatekey",
        "-----beginrsaprivatekey",
        "-----beginopensshprivatekey",
        "-----beginecprivatekey",
        "authorization:bearer",
        "authorization:basic",
        "sk-proj-",
        "github_pat_",
        "ghp_",
        "api_key=",
        "api_key:",
        "apikey=",
        "apikey:",
        "api-key=",
        "api-key:",
        "access_token=",
        "access_token:",
        "password=",
        "password:",
        "client_secret=",
        "client_secret:",
    ]
    .iter()
    .any(|s| compact.contains(s))
        || lower
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
            .any(|word| word.starts_with("sk-") && word.len() >= 20)
}

/// Only collapse runs of identical complete lines. Keep the last line ending
/// intact and decline a replacement that would increase the byte count.
pub fn fold(text: &str) -> String {
    let mut lines = text.split_inclusive('\n').peekable();
    let mut out = String::new();
    while let Some(line) = lines.next() {
        let mut n = 0;
        while lines.peek() == Some(&line) {
            lines.next();
            n += 1;
        }
        out.push_str(line);
        if n > 0 {
            let note = format!("[Arch: {n} identical lines omitted]\n");
            if note.len() < line.len() * n {
                out.push_str(&note);
            } else {
                for _ in 0..n {
                    out.push_str(line);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_and_byte_caps_are_independent() {
        let b = Budget {
            window: 8192,
            output: 1024,
            framing: 128,
            margin: 256,
        };
        assert!(b.fits(6784, 2000));
        assert!(!b.fits(6785, 2000));
        let local = Budget {
            window: SNAPSHOT_BYTES,
            output: 1,
            framing: 0,
            margin: 0,
        };
        assert!(local.fits(SNAPSHOT_BYTES - 4, 65535));
        assert!(!local.fits(SNAPSHOT_BYTES - 3, 65535));
    }
    #[test]
    fn exact_lines_only() {
        assert_eq!(fold("a\na\nb"), "a\na\nb");
        let s = "失敗 🍵\n".repeat(20) + "保留";
        assert_eq!(
            fold(&s),
            "失敗 🍵\n[Arch: 19 identical lines omitted]\n保留"
        );
    }
    #[test]
    fn credentials_and_private_sources() {
        for s in [
            "API_KEY = secret",
            r#"{"password": "test"}"#,
            "Authorization: Bearer abc",
        ] {
            assert!(sensitive(s));
        }
        assert!(!sensitive("請說明 API key 的功能"));
        let policy = Policy {
            local_only: true,
            ..Default::default()
        };
        assert_eq!(policy.validate(true, 8192), Err("context_denied"));
    }
}
