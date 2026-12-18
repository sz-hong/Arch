//! Single-owner local service and native diagnostics.
use arch_protocol::{hello, read_frame, write_frame};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    sync::Arc,
};
mod cluster;
mod events;

async fn dispatch(store: Arc<arch_adapters::Store>, value: Value) -> arch_ipc::Response {
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let error = |code: &str| {
        (
            json!({"v":arch_protocol::VERSION,"id":id,"error":{"code":code,"message":code,"retryable":code=="storage_error"}}),
            None,
        )
    };
    let Ok(req) = serde_json::from_value::<arch_protocol::Request>(value) else {
        return error("invalid_request");
    };
    if req.v != arch_protocol::VERSION {
        return error("unsupported_version");
    }
    let Some(params) = req.params.as_object() else {
        return error("invalid_request");
    };
    if id.trim().is_empty()
        || id.len() > 128
        || id.contains('\0')
        || params
            .values()
            .any(|v| v.as_str().is_some_and(|s| s.contains('\0')))
    {
        return error("invalid_request");
    }
    let Ok(op) = serde_json::from_value(json!({"method":req.method,"params":req.params})) else {
        return error("invalid_request");
    };
    let result = match op {
        arch_runtime::Operation::Subscribe {
            project_id,
            run_id,
            after_seq,
        } => events::subscribe(store, project_id, run_id, after_seq).await,
        other => store.execute(&id, other).await.map(|value| (value, None)),
    };
    match result {
        Ok((result, stream)) => (
            json!({"v":arch_protocol::VERSION,"id":id,"result":result}),
            stream,
        ),
        Err(code) => error(code),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let paused = arch_runtime::is_paused(&arch_adapters::Offline);
    let version = env!("CARGO_PKG_VERSION");
    match std::env::args().nth(1).as_deref() {
        Some("--serve") => {
            let dir = arch_ipc::directory()?;
            let server = arch_ipc::Server::acquire(&dir)?;
            let (_cluster, store) = cluster::Cluster::open(&dir).await?;
            store.interrupt_active().await.map_err(io::Error::other)?;
            let store = Arc::new(store);
            let handler = store.clone();
            tokio::select! {
                result=server.run(version,||store.paused(),move |v|dispatch(handler.clone(),v))=>result,
                result=arch_runtime::scheduler::schedule(store.as_ref())=>result.map_err(io::Error::other),
                result=tokio::signal::ctrl_c()=>result,
            }?;
            // Listener and scheduler are dropped before finalizing any in-flight run.
            store.interrupt_active().await.map_err(io::Error::other)
        }
        Some(mode @ ("--request" | "--watch")) => {
            let mut bytes = Vec::new();
            io::stdin()
                .take(arch_protocol::MAX_FRAME as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > arch_protocol::MAX_FRAME {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let value = serde_json::from_slice(&bytes)?;
            if mode == "--watch" {
                return arch_ipc::watch(&arch_ipc::directory()?, &value, |frame| {
                    println!("{frame}")
                })
                .await;
            }
            let reply = arch_ipc::request(&arch_ipc::directory()?, &value).await?;
            println!("{reply}");
            Ok(())
        }
        Some("--serve-probe") => {
            let dir = arch_ipc::directory()?;
            tokio::select! {
                result = arch_ipc::serve(&dir, version, paused) => result,
                result = tokio::signal::ctrl_c() => result,
            }
        }
        Some("--connect") => {
            let hello =
                arch_ipc::handshake(&arch_ipc::directory()?, &[arch_protocol::VERSION]).await?;
            serde_json::to_writer(io::stdout().lock(), &hello)?;
            println!();
            Ok(())
        }
        Some("--stop") => arch_ipc::shutdown(&arch_ipc::directory()?).await,
        Some("--probe") => {
            let request = include_bytes!("../../../packages/protocol/hello.json");
            let reply = hello(request, version, paused)?;
            serde_json::to_writer(io::stdout().lock(), &reply)?;
            println!();
            Ok(())
        }
        Some("--stdio-once") => {
            let request = read_frame(io::stdin().lock())?;
            write_frame(io::stdout().lock(), &hello(&request, version, paused)?)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use --serve, --request, --watch, --serve-probe, --connect, --stop, --probe or --stdio-once",
        )),
    }
}
