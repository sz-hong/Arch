//! The webview never receives the IPC key, filesystem access or lifecycle commands.
use serde_json::{Value, json};
use std::collections::HashMap;
use tauri::{State, ipc::Channel};
use tokio::sync::{Mutex, oneshot};

type Reply<T> = Result<T, &'static str>;
#[derive(Default)]
pub struct Streams(Mutex<HashMap<String, oneshot::Sender<()>>>);

fn allowed(method: &str, params: &Value) -> bool {
    params.is_object()
        && match method {
            "profile.create" | "profile.list" | "profile.disable" | "profile.check"
            | "project.list" | "project.create" | "project.archive" | "session.list"
            | "session.create" | "run.source" | "run.list" | "run.get" | "run.read"
            | "run.cancel" | "system.status" | "usage.resolve" | "mock.status"
            | "system.resume" | "system.pause" => true,
            "run.start" | "run.estimate" => {
                params.get("context").is_none_or(|c| {
                    c.as_object()
                        .is_some_and(|o| o.keys().all(|k| k == "history_turns"))
                }) && params["profile_id"].as_str().is_some_and(|id| {
                    matches!(id, "mock" | "mock-metered")
                        || (id.len() == 36
                            && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
                })
            }
            "limits.set" => params["limit_usd_micro"]
                .as_u64()
                .is_some_and(|n| n <= 9_007_199_254_740_991),
            _ => false,
        }
}

fn envelope(id: &str, method: &str, params: Value) -> Value {
    json!({"v":arch_protocol::VERSION,"id":id,"method":method,"params":params})
}

#[tauri::command]
pub async fn studio_call(id: String, method: String, params: Value) -> Reply<Value> {
    if !allowed(&method, &params) {
        return Err("invalid_request");
    }
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    arch_ipc::request(&dir, &envelope(&id, &method, params))
        .await
        .map_err(|_| "connection_failed")
}

#[tauri::command]
pub async fn studio_watch(
    streams: State<'_, Streams>,
    id: String,
    params: Value,
    events: Channel<Value>,
) -> Reply<()> {
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    let (stop, closed) = oneshot::channel();
    {
        let mut active = streams.0.lock().await;
        if active.len() >= 6 || active.contains_key(&id) {
            return Err("busy");
        }
        active.insert(id.clone(), stop);
    }
    let req = envelope(&id, "events.subscribe", params);
    let result = tokio::select! {
        _=closed=>Ok(()),
        result=arch_ipc::watch(&dir,&req,|frame|{let _=events.send(frame);})=>result.map_err(|_|"connection_failed"),
    };
    streams.0.lock().await.remove(&id);
    result
}

#[tauri::command]
pub async fn studio_detach(streams: State<'_, Streams>, id: String) -> Reply<()> {
    if let Some(tx) = streams.0.lock().await.remove(&id) {
        let _ = tx.send(());
    }
    Ok(())
}

#[test]
fn restrict_studio_commands() {
    assert!(allowed("run.start", &json!({"profile_id":"mock"})));
    for method in ["run.estimate", "run.start"] {
        assert!(!allowed(
            method,
            &json!({"profile_id":"mock","context":{"agent":{}}})
        ));
    }
    assert!(allowed(
        "run.estimate",
        &json!({"profile_id":"mock-metered"})
    ));
    assert!(allowed("limits.set", &json!({"limit_usd_micro":100})));
    assert!(!allowed(
        "limits.set",
        &json!({"limit_usd_micro":9007199254740992u64})
    ));
    assert!(!allowed("run.start", &json!({"profile_id":"paid"})));
    assert!(!allowed(
        "run.start",
        &json!({"profile_id":"mock","context":{"skill_binding_id":"id"}})
    ));
    assert!(allowed(
        "run.estimate",
        &json!({"profile_id":"mock","context":{"history_turns":0}})
    ));
    assert!(!allowed("limits.set", &json!({"limit_usd_micro":-1})));
    assert!(!allowed("system.shutdown", &json!({})));
    assert!(!allowed("profile.get", &json!({})));
    for method in [
        "skill.install",
        "skill.catalog",
        "skill.bind",
        "skill.list",
        "skill.load",
        "skill.unbind",
        "skill.disable",
        "skill.history",
        "mcp.register",
        "mcp.describe",
        "mcp.list",
        "mcp.disable",
        "tool.grant",
        "tool.invoke",
        "tool.list",
        "tool.history",
        "tool.revoke",
    ] {
        assert!(!allowed(method, &json!({})));
    }
}
