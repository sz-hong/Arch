//! Broker fixed outbound requests only. The sandbox receives untrusted JSON
//! bodies. Only the exact expected canonical reply can advance the exchange.
use super::WALL_MS;
use crate::mcp::{self, LIMIT, VERSION};
use arch_runtime::{mcp::Channel, tools::Args};
use reqwest::{Client, header, redirect, retry};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::watch,
    time::Instant,
};

const FAILED: &str = "worker_failed";
const MISMATCH: &str = "mcp_mismatch";

async fn post(
    client: &Client,
    port: u16,
    body: &[u8],
    step: usize,
) -> Result<Vec<u8>, &'static str> {
    let mut req = client
        .post(format!("http://127.0.0.1:{port}/mcp"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.to_vec());
    if step != 0 {
        req = req.header("MCP-Protocol-Version", VERSION);
    }
    let mut reply = req.send().await.map_err(|_| FAILED)?;
    if reply.status().as_u16() != if step == 1 { 202 } else { 200 }
        || reply.headers().contains_key("Mcp-Session-Id")
        || (step != 1
            && reply
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                .is_none_or(|v| !v.trim().eq_ignore_ascii_case("application/json")))
    {
        return Err(MISMATCH);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|_| FAILED)? {
        if chunk.len() > LIMIT - bytes.len() {
            return Err("output_limit");
        }
        bytes.extend_from_slice(&chunk);
    }
    if (step == 1) != bytes.is_empty() {
        return Err(MISMATCH);
    }
    Ok(bytes)
}

pub async fn quote(
    channel: Channel,
    args: &Args,
    mut stop: watch::Receiver<()>,
    expires: Instant,
) -> Result<i64, &'static str> {
    let http = match channel {
        Channel::ClientHttp { port } if port >= 1024 => Some((
            Client::builder()
                .no_proxy()
                .redirect(redirect::Policy::none())
                .retry(retry::never())
                .http1_only()
                .build()
                .map_err(|_| FAILED)?,
            port,
        )),
        Channel::ClientStdio {} => None,
        _ => return Err("mcp_denied"),
    };
    let mut child = Command::new("/proc/self/exe")
        .arg(if http.is_some() {
            "--mcp-check"
        } else {
            "--mcp-quote"
        })
        .arg(std::process::id().to_string())
        .current_dir("/")
        .env_clear()
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "sandbox_unavailable")?;
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let exchange = async {
        // The process proves that setup and seccomp succeeded before any HTTP request.
        if http.is_some() && output.read_u8().await.map_err(|_| "sandbox_unavailable")? != 1 {
            return Err("sandbox_unavailable");
        }
        for (step, (request, expected)) in mcp::exchange(args)?.into_iter().enumerate() {
            let body = request.to_string();
            input
                .write_all(format!("{body}\n").as_bytes())
                .await
                .map_err(|_| FAILED)?;
            if let Some((client, port)) = &http {
                let bytes = post(client, *port, body.as_bytes(), step).await?;
                if expected.is_some() {
                    input
                        .write_u32(bytes.len() as u32)
                        .await
                        .map_err(|_| FAILED)?;
                    input.write_all(&bytes).await.map_err(|_| FAILED)?;
                }
            }
            if let Some(value) = expected {
                let expected = format!("{value}\n");
                let mut bytes = vec![0; expected.len()];
                output.read_exact(&mut bytes).await.map_err(|_| MISMATCH)?;
                if bytes != expected.as_bytes() {
                    return Err(MISMATCH);
                }
            }
        }
        drop(input);
        if output.read(&mut [0]).await.map_err(|_| FAILED)? != 0
            || !child.wait().await.map_err(|_| FAILED)?.success()
        {
            return Err(MISMATCH);
        }
        mcp::price(args)
    };
    let result = tokio::select! {
        biased;
        _=stop.changed()=>Err("worker_interrupted"),
        _=tokio::time::sleep_until(expires)=>Err("tool_denied"),
        _=tokio::time::sleep(Duration::from_millis(WALL_MS))=>Err("worker_timeout"),
        result=exchange=>result,
    };
    if result.is_err() {
        let _ = child.start_kill();
        child.wait().await.map_err(|_| FAILED)?;
    }
    result
}
