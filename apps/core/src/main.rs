//! Single-owner local service and native diagnostics.
use arch_protocol::{hello, read_frame, write_frame};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    sync::Arc,
};
mod cluster;
mod events;
mod mcp;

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
    if let Some(context) = params.get("context")
        && context.as_object().is_none_or(|o| {
            o.values().any(Value::is_null) || o.get("agent").is_some_and(|a| !a.is_object())
        })
    {
        return error("invalid_request");
    }
    if req.method.starts_with("memory.")
        && (params.get("links").is_some_and(|v| {
            v.as_array()
                .is_none_or(|a| a.iter().any(|x| !x.is_object()))
        }) || params.values().any(Value::is_null))
    {
        return error("invalid_request");
    }
    if req.method.starts_with("mcp.")
        || req.method.starts_with("tool.")
        || req.method.starts_with("skill.")
        || req.method.starts_with("memory.")
    {
        for key in [
            "project_id",
            "session_id",
            "source_id",
            "grant_id",
            "version",
            "cursor",
            "skill_id",
            "binding_id",
            "skill_binding_id",
            "mcp_id",
            "mcp_client_id",
            "mcp_server_id",
        ] {
            if let Some(Value::String(text)) = params.get(key)
                && !arch_runtime::profile::identifier(text, 128)
            {
                return error("invalid_request");
            }
        }
        if ["capability", "mcp_client_id", "mcp_server_id"]
            .iter()
            .any(|key| params.get(*key).is_some_and(|v| !v.is_string()))
            || (req.method == "tool.invoke" && !req.params["args"].is_object())
        {
            return error("invalid_request");
        }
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
        // Once dispatched, the worker must be reaped and its receipt finalized
        // even if this IPC connection reaches its own deadline.
        call @ arch_runtime::Operation::ToolInvoke(_) => {
            let request_id = id.clone();
            tokio::spawn(async move { store.execute(&request_id, call).await })
                .await
                .unwrap_or(Err("storage_error"))
                .map(|value| (value, None))
        }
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

fn main() -> io::Result<()> {
    match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|v| v.to_str())
    {
        Some("--mcp-quote") => arch_adapters::sandbox::mcp_worker(|| mcp::worker(false).is_ok()),
        Some("--mcp-check") => arch_adapters::sandbox::mcp_worker(|| mcp::worker(true).is_ok()),
        Some("--sandbox-read") => arch_adapters::sandbox::worker(),
        _ => {}
    }
    run()
}

#[tokio::main(flavor = "current_thread")]
async fn run() -> io::Result<()> {
    let paused = arch_runtime::is_paused(&arch_adapters::Offline);
    let version = env!("CARGO_PKG_VERSION");
    match std::env::args().nth(1).as_deref() {
        Some(
            mode @ ("--bind-release-key"
            | "--forget-release-key"
            | "--bind-cloud-key"
            | "--forget-cloud-key"),
        ) => {
            let args = std::env::args().skip(2).collect::<Vec<_>>();
            let [project, environment, provider, target] = args.as_slice() else {
                return Err(io::Error::other("expected PROJECT ENV PROVIDER TARGET"));
            };
            cluster::configure_vault()?;
            let binding = if mode.ends_with("-cloud-key") {
                arch_adapters::vault::cloud_binding
            } else {
                arch_adapters::vault::release_binding
            };
            let account =
                binding(project, environment, provider, target).map_err(io::Error::other)?;
            if mode.starts_with("--bind-") {
                eprintln!("{project} · {environment} · {provider} · {target}");
                let key = zeroize::Zeroizing::new(rpassword::prompt_password("Token (hidden): ")?);
                arch_adapters::vault::store(&account, &key).map_err(io::Error::other)?;
                println!("Credential saved")
            } else {
                arch_adapters::vault::remove(&account).map_err(io::Error::other)?;
                println!("Credential removed")
            }
            Ok(())
        }
        Some(mode @ ("--bind-key" | "--bind-key-dialog" | "--forget-key")) => {
            let id = std::env::args().nth(2).ok_or(io::ErrorKind::InvalidInput)?;
            let req = json!({"v":1,"id":"vault","method":"profile.get","params":{"profile_id":id}});
            let data = arch_ipc::request(&arch_ipc::directory()?, &req).await?;
            let info = &data["result"];
            let Some(model) = info["model"].as_str() else {
                return Err(io::Error::other("profile not found"));
            };
            let endpoint = info["endpoint"]
                .as_str()
                .ok_or(io::ErrorKind::InvalidInput)?;
            cluster::configure_vault()?;
            if info["vault_scope"].as_str() != arch_adapters::vault::scope().as_deref() {
                return Err(io::Error::other(
                    "Core and CLI use different credential scopes",
                ));
            }
            let account = arch_adapters::vault::binding(&id, endpoint, model);
            if mode != "--forget-key" {
                if info["disabled"] == true {
                    return Err(io::Error::other("profile disabled"));
                }
                eprintln!("Model {model} · {endpoint}");
                let key = if mode == "--bind-key-dialog" {
                    #[cfg(not(target_os = "macos"))]
                    return Err(io::ErrorKind::Unsupported.into());
                    #[cfg(target_os = "macos")]
                    match prompt_key(model, endpoint)? {
                        Some(key) => key,
                        None => return Ok(()),
                    }
                } else {
                    zeroize::Zeroizing::new(rpassword::prompt_password("API key (hidden): ")?)
                };
                arch_adapters::vault::store(&account, &key).map_err(io::Error::other)?;
                println!("Credential saved")
            } else {
                arch_adapters::vault::remove(&account).map_err(io::Error::other)?;
                println!("Credential removed")
            }
            Ok(())
        }
        Some("--install-skill") => {
            let id = std::env::args().nth(2).ok_or(io::ErrorKind::InvalidInput)?;
            let mut markdown = String::new();
            let max = arch_runtime::skills::MAX_MARKDOWN;
            io::stdin()
                .take(max as u64 + 1)
                .read_to_string(&mut markdown)?;
            if markdown.len() > max {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let request =
                json!({"v":1,"id":id,"method":"skill.install","params":{"markdown":markdown}});
            let reply = arch_ipc::request(&arch_ipc::directory()?, &request).await?;
            println!("{reply}");
            if reply.get("error").is_some() {
                return Err(io::Error::other("skill installation rejected"));
            }
            Ok(())
        }
        Some("--mcp-serve") => {
            mcp::serve(std::env::args().nth(2).ok_or(io::ErrorKind::InvalidInput)?).await
        }
        Some("--serve") => {
            let dir = arch_ipc::directory()?;
            let server = arch_ipc::Server::acquire(&dir)?;
            // Studio explains these exit codes, so keep the two causes apart.
            let opened = match cluster::postgres_bin() {
                Ok(bin) => cluster::Cluster::open(bin, &dir)
                    .await
                    .map_err(|error| (arch_ipc::EXIT_DATABASE_FAILED, error)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    Err((arch_ipc::EXIT_POSTGRES_MISSING, error))
                }
                Err(error) => Err((arch_ipc::EXIT_DATABASE_FAILED, error)),
            };
            let (cluster, store) = match opened {
                Ok(opened) => opened,
                Err((code, error)) => {
                    eprintln!("Cannot open the Arch database: {error}");
                    drop(server); // Release the account lease.
                    std::process::exit(code);
                }
            };
            store.interrupt_active().await.map_err(io::Error::other)?;
            let store = Arc::new(store);
            store.start_embeddings();
            let handler = store.clone();
            tokio::select! {
                result=server.run(version,||store.paused(),move |v|dispatch(handler.clone(),v))=>result,
                result=arch_runtime::scheduler::schedule(store.as_ref())=>result.map_err(io::Error::other),
                result=tokio::signal::ctrl_c()=>result,
            }?;
            // Listener and scheduler are dropped before finalizing any in-flight run.
            store.interrupt_active().await.map_err(io::Error::other)?;
            if let Some(inventory) = store.backup_inventory().await? {
                cluster.write_inventory(inventory)?;
            }
            Ok(())
        }
        Some(mode @ ("--request" | "--watch")) => {
            let mut bytes = Vec::new();
            io::stdin()
                .take(arch_protocol::MAX_FRAME as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > arch_protocol::MAX_FRAME {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let value = arch_protocol::parse_command(&bytes)?;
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
            "use --mcp-serve ID, --bind-key ID, --forget-key ID, --serve, --request, --watch, --serve-probe, --connect, --stop, --probe or --stdio-once",
        )),
    }
}

#[cfg(target_os = "macos")]
fn prompt_key(model: &str, endpoint: &str) -> io::Result<Option<zeroize::Zeroizing<String>>> {
    use std::ffi::{CString, c_char};
    unsafe extern "C" {
        fn arch_prompt_key(destination: *const c_char, buffer: *mut c_char, capacity: usize)
        -> i32;
    }
    let label = CString::new(format!("{model}\n{endpoint}"))?;
    let mut bytes = zeroize::Zeroizing::new([0u8; 1025]);
    // SAFETY: the synchronous AppKit call on the main thread borrows both buffers
    // only for this call and writes at most the passed capacity.
    let len = unsafe { arch_prompt_key(label.as_ptr(), bytes.as_mut_ptr().cast(), bytes.len()) };
    match len {
        0 => Ok(None),
        1..=1024 => {
            let value = std::str::from_utf8(&bytes[..len as usize])
                .map_err(|_| io::ErrorKind::InvalidData)?;
            Ok(Some(zeroize::Zeroizing::new(value.to_owned())))
        }
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
