//! Ports are owned by the application, implemented in adapters.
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
            Self::ProjectCreate { .. } => Some("project.created"),
            Self::ProjectArchive { .. } => Some("project.archived"),
            Self::SessionCreate { .. } => Some("session.created"),
            _ => None,
        }
    }
}
