//! Arch Protocol v1. Transport authentication belongs to the host.
mod command;
pub use command::parse_command;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const VERSION: u32 = 1;
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u32,
    pub id: String,
    pub method: String,
    pub params: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Versions {
    versions: Vec<u32>,
}

#[derive(Debug, Serialize)]
pub struct Reply {
    v: u32,
    id: String,
    #[serde(flatten)]
    body: Body,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Body {
    Result {
        version: u32,
        core_version: String,
        capabilities: Vec<String>,
        paused: bool,
    },
    Error {
        code: &'static str,
        message: &'static str,
        retryable: bool,
    },
}

pub fn hello(json: &[u8], core_version: &str, paused: bool) -> io::Result<Reply> {
    let req: Request = serde_json::from_value(parse_command(json)?)?;
    let invalid = || Body::Error {
        code: "invalid_request",
        message: "Invalid hello request",
        retryable: false,
    };
    let unsupported = || Body::Error {
        code: "unsupported_version",
        message: "No compatible version",
        retryable: false,
    };
    let body = if req.v != VERSION {
        unsupported()
    } else if req.method != "system.hello" || !req.params.is_object() {
        invalid()
    } else {
        match serde_json::from_value::<Versions>(req.params) {
            Err(_) => invalid(),
            Ok(p) if !p.versions.contains(&VERSION) => unsupported(),
            Ok(_) => Body::Result {
                version: VERSION,
                core_version: core_version.into(),
                capabilities: vec![],
                paused,
            },
        }
    };
    Ok(Reply {
        v: VERSION,
        id: req.id,
        body,
    })
}

pub fn read_frame(mut input: impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let len = u32::from_be_bytes(size) as usize;
    if !(1..=MAX_FRAME).contains(&len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid frame size",
        ));
    }
    let mut data = vec![0; len];
    input.read_exact(&mut data)?;
    Ok(data)
}

pub fn write_frame(mut output: impl Write, reply: &Reply) -> io::Result<()> {
    let data = serde_json::to_vec(reply)?;
    if data.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "response too large",
        ));
    }
    output.write_all(&(data.len() as u32).to_be_bytes())?;
    output.write_all(&data)
}

impl Reply {
    pub fn is_success(&self) -> bool {
        matches!(self.body, Body::Result { .. })
    }
}
