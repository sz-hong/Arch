//! Owner-selected channel. Remote peers never supply a grant or a destination.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub project_id: String,
    pub session_id: String,
    pub grant_id: String,
    pub channel: Channel,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "transport", rename_all = "snake_case", deny_unknown_fields)]
pub enum Channel {
    ClientStdio {},
    ClientHttp { port: u16 },
    ServerStdio {},
}

impl Channel {
    pub fn is_server(self) -> bool {
        matches!(self, Self::ServerStdio {})
    }
}
