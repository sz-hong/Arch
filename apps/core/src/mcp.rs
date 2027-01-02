//! MCP stdio never forwards a caller-supplied IPC envelope, id or scope.
use arch_adapters::mcp::{self, LIMIT, NAME};
use arch_protocol::parse_command;
use arch_runtime::tools::Args;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

fn line(input: &mut impl BufRead, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let mut data = Vec::new();
    if input.take(limit as u64 + 1).read_until(b'\n', &mut data)? == 0 {
        return Ok(None);
    }
    if data.len() > limit || !data.ends_with(b"\n") {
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
        let message = parse_command(&line(&mut input, LIMIT)?.ok_or(invalid)?)?;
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

/// Returns the result of Core or its error code.
async fn request(method: &str, params: Value) -> Result<Value, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "unavailable")?;
    let id = u128::from_le_bytes(bytes);
    let req = json!({"v":1,"id":format!("mcp-{id:032x}"),"method":method,"params":params});
    let dir = arch_ipc::directory().map_err(|_| "unavailable")?;
    let mut reply = arch_ipc::request(&dir, &req)
        .await
        .map_err(|_| "unavailable")?;
    match reply.get_mut("result") {
        Some(result) => Ok(result.take()),
        None => Err(reply["error"]["code"]
            .as_str()
            .unwrap_or("unavailable")
            .to_owned()),
    }
}

async fn ipc(method: &str, params: Value) -> Result<Value, &'static str> {
    request(method, params)
        .await
        .map_err(|code| match code.as_str() {
            "unavailable" => "unavailable",
            "busy" => "busy",
            "paused" => "paused",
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

/// Who is on the other end of the pipe.
enum Peer {
    /// Routing metadata of a registered quote binding.
    Quote(Value),
    /// The access ID of one job attempt.
    Agent(String),
}

/// Agents read this before their first call.
const INSTRUCTIONS: &str = "你是 Arch 公司的員工，正在獨立工作區中完成一項任務。\
    先呼叫 task_get 取得目標、驗收條件與可用的 Skill，再用 skill_read 讀取相關的 Skill。\
    工作期間以 task_report 回報進度並取得使用者的新指示。需要使用者決定時呼叫 task_ask，然後結束這次工作。\
    完成並執行測試後呼叫 task_submit。只修改目前的工作區，如實回報沒有完成或沒有驗證的部分。";

fn explain(code: &str) -> String {
    let text = match code {
        "agent_denied" => "這項任務已結束、已交付或派任已失效，無法再使用工具。請結束工作。",
        "paused" => "使用者已暫停公司。請結束工作，等待恢復。",
        "invalid_request" => "參數不完整、過長或格式不符。請依工具說明修正。",
        "sensitive_input" => "內容疑似包含金鑰或密碼。請移除後再試。",
        "skill_denied" => "你的職位沒有這項 Skill。請使用 task_get 列出的名稱。",
        "note_limit" => "這項任務的紀錄已達上限。請交付目前的成果。",
        _ => "Arch 暫時無法處理，請稍後再試一次。",
    };
    format!("{code}: {text}")
}

async fn work(access: &str, params: &Value) -> Option<Value> {
    let known = params
        .as_object()?
        .keys()
        .all(|k| matches!(k.as_str(), "arguments" | "name" | "_meta"));
    let tool = params["name"].as_str()?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(value) => value.clone(),
    };
    if !known || !arguments.is_object() {
        return None;
    }
    let call = json!({"access_id":access,"tool":tool,"arguments":arguments});
    let (failed, text) = match request("agent.call", call).await {
        Ok(result) => (false, result.to_string()),
        Err(code) => (true, explain(&code)),
    };
    Some(json!({"isError":failed,"content":[{"type":"text","text":text}]}))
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

async fn respond(peer: &Peer, state: &mut State, bytes: &[u8]) -> Option<Value> {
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
            let mut hello = mcp::initialize();
            if let Peer::Agent(_) = peer {
                hello["serverInfo"] = json!({"name":"arch","version":env!("CARGO_PKG_VERSION")});
                hello["instructions"] = json!(INSTRUCTIONS);
            }
            hello
        }
        _ if *state != State::Ready => return Some(error(id, -32002, "Not initialized")),
        "tools/list" => {
            if params.get("cursor").is_some() {
                return bad();
            }
            let tools = match peer {
                Peer::Quote(info) => scope(info["mcp_id"].as_str()?)
                    .await
                    .map(|info| json!([info["tool"]]))
                    .ok(),
                Peer::Agent(id) => request("agent.describe", json!({"access_id":id}))
                    .await
                    .map(|mut info| info["tools"].take())
                    .ok(),
            };
            json!({"tools":tools.unwrap_or(json!([]))})
        }
        "tools/call" => {
            let info = match peer {
                Peer::Quote(info) => info,
                Peer::Agent(access) => {
                    let Some(result) = work(access, params).await else {
                        return bad();
                    };
                    return Some(json!({"jsonrpc":"2.0","id":id,"result":result}));
                }
            };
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
    listen(Peer::Quote(info), LIMIT).await
}

/// Serves the tools of one job attempt. Core decides the scope and the role on every call.
pub async fn agent(access: String) -> io::Result<()> {
    request("agent.describe", json!({"access_id":access}))
        .await
        .map_err(io::Error::other)?;
    // Three text fields, with room for escaped characters.
    listen(
        Peer::Agent(access),
        arch_runtime::agents::MAX_TEXT * 3 * 2 + LIMIT,
    )
    .await
}

async fn listen(peer: Peer, limit: usize) -> io::Result<()> {
    let mut state = State::New;
    while let Some(data) = line(&mut io::stdin().lock(), limit)? {
        if let Some(reply) = respond(&peer, &mut state, &data).await {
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
        let info = Peer::Quote(json!({"mcp_id":"test"}));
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
        assert!(line(&mut &b"{}"[..], LIMIT).is_err());
        let mut data = vec![b' '; LIMIT];
        data.push(b'\n');
        assert!(line(&mut data.as_slice(), LIMIT).is_err());
        assert!(line(&mut &data[1..], LIMIT).unwrap().is_some());
    }
}
