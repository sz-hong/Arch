//! MCP stdio never forwards a caller-supplied IPC envelope, id or scope.
use arch_adapters::mcp::{self, LIMIT, NAME};
use arch_protocol::parse_command;
use arch_runtime::tools::Args;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

fn line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut data = Vec::new();
    if input.take(LIMIT as u64 + 1).read_until(b'\n', &mut data)? == 0 {
        return Ok(None);
    }
    if data.len() > LIMIT || !data.ends_with(b"\n") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(data))
}

fn arguments(params: &Value) -> Option<Args> {
    if params["name"] != NAME
        || !params["arguments"].is_object()
        || !params
            .as_object()?
            .keys()
            .all(|key| matches!(key.as_str(), "arguments" | "name" | "_meta"))
    {
        return None;
    }
    let args = serde_json::from_value(params["arguments"].clone()).ok()?;
    mcp::price(&args).ok()?;
    Some(args)
}

// Called only after isolation. Both modes speak the same four-step profile.
// HTTP mode consumes an extra length-prefixed untrusted body per response.
pub fn worker(verify: bool) -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    if verify {
        out.write_all(&[1])?;
        out.flush()?;
    }
    // Only the last request contains variable data.
    let placeholder = Args::Quote {
        input_tokens: 0,
        output_tokens: 0,
        input_micro_per_million: 0,
        output_micro_per_million: 0,
    };
    let invalid = io::ErrorKind::InvalidData;
    for (step, (request, mut reply)) in mcp::exchange(&placeholder).unwrap().into_iter().enumerate()
    {
        let message = parse_command(&line(&mut input)?.ok_or(invalid)?)?;
        if step == 3 {
            let args = arguments(&message["params"]).ok_or(invalid)?;
            let (expected, response) = mcp::exchange(&args)
                .map_err(|_| invalid)?
                .into_iter()
                .last()
                .unwrap();
            if message != expected {
                return Err(invalid.into());
            }
            reply = response;
        } else if message != request {
            return Err(invalid.into());
        }
        if let Some(reply) = reply {
            if verify {
                let mut len = [0; 4];
                input.read_exact(&mut len)?;
                let size = u32::from_be_bytes(len) as usize;
                if !(1..=LIMIT).contains(&size) {
                    return Err(invalid.into());
                }
                let mut data = vec![0; size];
                input.read_exact(&mut data)?;
                if parse_command(&data)? != reply {
                    return Err(invalid.into());
                }
            }
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

async fn ipc(method: &str, params: Value) -> Result<Value, &'static str> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "unavailable")?;
    let id = u128::from_le_bytes(bytes);
    let req = json!({"v":1,"id":format!("mcp-{id:032x}"),"method":method,"params":params});
    let dir = arch_ipc::directory().map_err(|_| "unavailable")?;
    let reply = arch_ipc::request(&dir, &req)
        .await
        .map_err(|_| "unavailable")?;
    if let Some(result) = reply.get("result") {
        return Ok(result.clone());
    }
    Err(match reply["error"]["code"].as_str() {
        Some("busy") => "busy",
        Some("paused") => "paused",
        _ => "mcp_denied",
    })
}

async fn scope(binding: &str) -> Result<Value, &'static str> {
    let info = ipc("mcp.describe", json!({"mcp_id":binding})).await?;
    if info["channel"]["transport"] != "server_stdio" || info["interface_sha256"] != mcp::digest() {
        return Err("mcp_denied");
    }
    Ok(info)
}

async fn call(info: &Value, args: Args) -> Result<Value, &'static str> {
    let result = ipc(
        "tool.invoke",
        json!({"project_id":info["project_id"],"session_id":info["session_id"],
        "grant_id":info["grant_id"],"mcp_server_id":info["mcp_id"],"capability":NAME,
        "version":info["version"],"args":args}),
    )
    .await?;
    Ok(mcp::result(
        result["quoted_usd_micro"].as_i64().ok_or("unavailable")?,
    ))
}

#[derive(PartialEq)]
enum State {
    New,
    Initializing,
    Ready,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

async fn respond(info: &Value, state: &mut State, bytes: &[u8]) -> Option<Value> {
    let binding = info["mcp_id"].as_str()?;
    let Ok(msg) = parse_command(bytes) else {
        return Some(error(&Value::Null, -32700, "Parse error"));
    };
    let invalid = || Some(error(&Value::Null, -32600, "Invalid Request"));
    let Some(method) = msg["method"].as_str() else {
        return invalid();
    };
    if msg["jsonrpc"] != "2.0" || msg.get("result").is_some() || msg.get("error").is_some() {
        return invalid();
    }
    let params = &msg["params"];
    let valid_params = msg.get("params").is_none() || params.is_object();
    let Some(id) = msg.get("id") else {
        if method == "notifications/initialized" && valid_params && *state == State::Initializing {
            *state = State::Ready;
        }
        return None;
    };
    if !(id.is_i64() || id.as_str().is_some_and(|s| s.len() <= 128)) {
        return invalid();
    }
    let bad = || Some(error(id, -32602, "Invalid params"));
    if !valid_params {
        return bad();
    }
    let result = match method {
        "ping" => json!({}),
        "initialize" if *state == State::New => {
            if !params["protocolVersion"].is_string()
                || !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return bad();
            }
            *state = State::Initializing;
            mcp::initialize()
        }
        _ if *state != State::Ready => return Some(error(id, -32002, "Not initialized")),
        "tools/list" => {
            if params.get("cursor").is_some() {
                return bad();
            }
            match scope(binding).await {
                Ok(info) => json!({"tools":[info["tool"]]}),
                Err(_) => json!({"tools":[]}),
            }
        }
        "tools/call" => {
            let Some(args) = arguments(params) else {
                return bad();
            };
            match call(info, args).await {
                Ok(result) => result,
                Err(code) => json!({"isError":true,"content":[{"type":"text","text":code}]}),
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub async fn serve(binding: String) -> io::Result<()> {
    // Keep only routing metadata. Core checks live authorization on every
    // invocation, including denied attempts from an already open pipe.
    let info = scope(&binding).await.map_err(io::Error::other)?;
    let mut state = State::New;
    while let Some(data) = line(&mut io::stdin().lock())? {
        if let Some(reply) = respond(&info, &mut state, &data).await {
            let mut output = io::stdout().lock();
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_a_complete_handshake_enables_requests() {
        let info = json!({"mcp_id":"test"});
        let mut state = State::New;
        let initialized = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(respond(&info, &mut state, initialized).await.is_none());
        assert!(state == State::New);
        for malformed in [
            r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
        ] {
            assert!(
                respond(&info, &mut state, malformed.as_bytes())
                    .await
                    .unwrap()["error"]
                    .is_object()
            );
            assert!(state == State::New);
        }
        let init = json!({"jsonrpc":"2.0","id":"test","method":"initialize",
            "params":{"capabilities":{},"clientInfo":{"name":"test","version":"1"},"protocolVersion":mcp::VERSION}});
        let reply = respond(&info, &mut state, init.to_string().as_bytes())
            .await
            .unwrap();
        assert_eq!(reply["result"], mcp::initialize());
        assert!(state == State::Initializing);
        assert!(respond(&info, &mut state, initialized).await.is_none());
        assert!(state == State::Ready);
        let denied = br#"{"jsonrpc":"2.0","id":3,"method":"tool.grant"}"#;
        assert_eq!(
            respond(&info, &mut state, denied).await.unwrap()["error"]["code"],
            -32601
        );
    }

    #[test]
    fn reject_truncated_or_oversized_lines() {
        assert!(line(&mut &b"{}"[..]).is_err());
        let mut data = vec![b' '; LIMIT];
        data.push(b'\n');
        assert!(line(&mut data.as_slice()).is_err());
        assert!(line(&mut &data[1..]).unwrap().is_some());
    }
}
