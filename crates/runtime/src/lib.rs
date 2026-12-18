//! Ports are owned by the application, implemented in adapters.
pub mod scheduler;
pub use arch_domain::ServiceState;

pub trait ServiceControl {
    fn state(&self) -> ServiceState;
}

pub fn is_paused(control: &impl ServiceControl) -> bool {
    control.state() == ServiceState::Paused
}

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(tag = "method", content = "params", deny_unknown_fields)]
pub enum Operation {
    #[serde(rename = "mock.status")]
    Control {},
    #[serde(rename = "system.resume")]
    Resume { reason: String },
    #[serde(rename = "system.pause")]
    Pause { reason: String },
    #[serde(rename = "limits.set")]
    Limits {
        period: String,
        limit_usd_micro: u64,
        max_active: u8,
    },
    #[serde(rename = "run.start")]
    Start {
        project_id: String,
        session_id: String,
        profile_id: String,
        prompt: String,
        max_output_tokens: u32,
    },
    #[serde(rename = "run.cancel")]
    Cancel { project_id: String, run_id: String },
    #[serde(rename = "run.get")]
    Get { project_id: String, run_id: String },
    #[serde(rename = "run.read")]
    Read {
        project_id: String,
        run_id: String,
        field: String,
        offset: usize,
    },
    #[serde(rename = "run.list")]
    Runs {
        project_id: String,
        session_id: String,
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "events.subscribe")]
    Subscribe {
        project_id: String,
        run_id: String,
        after_seq: u64,
    },
    #[serde(rename = "project.create")]
    ProjectCreate { name: String },
    #[serde(rename = "project.archive")]
    ProjectArchive { project_id: String },
    #[serde(rename = "project.list")]
    ProjectList {
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "session.create")]
    SessionCreate { project_id: String },
    #[serde(rename = "session.get")]
    SessionGet {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "session.list")]
    SessionList {
        project_id: String,
        cursor: Option<String>,
        limit: Option<u16>,
    },
}

impl Operation {
    pub fn event(&self) -> Option<&'static str> {
        match self {
            Self::Start { .. } => Some("run.accepted"),
            Self::Cancel { .. } => Some("run.cancel_requested"),
            Self::Resume { .. } => Some("system.resumed"),
            Self::Pause { .. } => Some("system.paused"),
            Self::Limits { .. } => Some("limits.changed"),
            Self::ProjectCreate { .. } => Some("project.created"),
            Self::ProjectArchive { .. } => Some("project.archived"),
            Self::SessionCreate { .. } => Some("session.created"),
            _ => None,
        }
    }
}

/// One Unicode scalar is one simulated token. The wire deliberately splits UTF-8.
pub struct MockStream {
    text: String,
    offset: usize,
    limited: bool,
}

impl MockStream {
    pub fn new(prompt: &str, limit: usize) -> Self {
        let mut text = format!("Mock · {prompt}");
        let limited = if let Some((end, _)) = text.char_indices().nth(limit) {
            text.truncate(end);
            true
        } else {
            false
        };
        Self {
            text,
            offset: 0,
            limited,
        }
    }
    pub fn limited(&self) -> bool {
        self.limited
    }
}

impl Iterator for MockStream {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        if self.offset == self.text.len() {
            return None;
        }
        let width = match self.offset {
            0 => 1,
            1..=7 => 7,
            _ => 257,
        };
        let mut end = (self.offset + width).min(self.text.len());
        // Carry an incomplete character into the next chunk.
        while !self.text.is_char_boundary(end) {
            end -= 1
        }
        let part = self.text[self.offset..end].to_owned();
        self.offset = end;
        Some(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_utf8_and_token_limit() {
        let text = "🍵測試".repeat(300);
        let mut stream = MockStream::new(&text, 1000);
        assert_eq!(
            stream.by_ref().collect::<String>(),
            format!("Mock · {text}")
        );
        assert!(!stream.limited());
        let short = MockStream::new(&text, 8);
        assert!(short.limited());
        assert_eq!(short.collect::<String>(), "Mock · 🍵");
    }
}
