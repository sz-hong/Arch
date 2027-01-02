#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod studio;
mod updates;
use std::{
    io,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
    time::Duration,
};
use tokio::sync::Mutex;

/// Returns where the exit code appears if the service stops early.
fn launch() -> io::Result<Arc<AtomicI32>> {
    let binary = std::env::current_exe()?
        .with_file_name(format!("arch-core{}", std::env::consts::EXE_SUFFIX));
    let mut command = Command::new(binary);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
    let mut child = command
        .arg("--serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reap an exited child without tying the service lifetime to the window.
    let exit = Arc::new(AtomicI32::new(0));
    let code = exit.clone();
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            code.store(status.code().unwrap_or_default(), Ordering::Relaxed);
        }
    });
    Ok(exit)
}

async fn connect(
    dir: &std::path::Path,
    launch_core: impl Fn() -> io::Result<Arc<AtomicI32>>,
) -> io::Result<arch_ipc::Hello> {
    let mut service: Option<Arc<AtomicI32>> = None;
    for _ in 0..350 {
        match arch_ipc::handshake(dir, &[arch_protocol::VERSION]).await {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                match service.as_ref().map(|exit| exit.load(Ordering::Relaxed)) {
                    None => service = Some(launch_core()?),
                    Some(arch_ipc::EXIT_POSTGRES_MISSING) => {
                        return Err(io::Error::other("missing_postgres"));
                    }
                    Some(arch_ipc::EXIT_DATABASE_FAILED) => {
                        return Err(io::Error::other("database_failed"));
                    }
                    // Another window may have started the service first.
                    Some(_) => {}
                }
            }
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(231) => {} // ERROR_PIPE_BUSY
            result => return result,
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    Err(io::ErrorKind::TimedOut.into())
}

#[tauri::command]
async fn core_hello() -> Result<arch_ipc::Hello, &'static str> {
    static CONNECT: Mutex<()> = Mutex::const_new(());
    let _guard = CONNECT.lock().await;
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    connect(&dir, launch).await.map_err(|err| match err.kind() {
        io::ErrorKind::Unsupported => "unsupported_version",
        io::ErrorKind::PermissionDenied => "authentication_failed",
        io::ErrorKind::TimedOut => "timeout",
        io::ErrorKind::NotFound => "missing_core",
        _ => match err.to_string().as_str() {
            "missing_postgres" => "missing_postgres",
            "database_failed" => "database_failed",
            _ => "connection_failed",
        },
    })
}

/// The installed Core path, so the key command works from any directory.
#[tauri::command]
fn core_path() -> Result<String, &'static str> {
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name(format!("arch-core{}", std::env::consts::EXE_SUFFIX)))
        .and_then(|path| path.to_str().map(str::to_owned))
        .ok_or("missing_core")
}

#[tauri::command]
async fn bind_model_key(
    window: tauri::WebviewWindow,
    profile_id: String,
) -> Result<bool, &'static str> {
    if !cfg!(target_os = "macos")
        || window.label() != "main"
        || !studio::uuid(&serde_json::json!(profile_id))
    {
        return Err("invalid_request");
    }
    static LOCK: Mutex<()> = Mutex::const_new(());
    let _guard = LOCK.try_lock().map_err(|_| "busy")?;
    // Only the immutable profile ID crosses the bridge. The helper resolves the
    // destination from Core and writes directly to the OS credential store.
    tokio::task::spawn_blocking(move || {
        let helper = std::env::current_exe()
            .map_err(|_| "missing_core")?
            .with_file_name("arch-core");
        let result = Command::new(helper)
            .args(["--bind-key-dialog", &profile_id])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "missing_core")?;
        if !result.status.success() {
            return Err("binding_failed");
        }
        Ok(result.stdout == b"Credential saved\n")
    })
    .await
    .map_err(|_| "binding_failed")?
}

fn main() {
    tauri::Builder::default()
        .manage(studio::Streams::default())
        .invoke_handler(tauri::generate_handler![
            core_hello,
            core_path,
            bind_model_key,
            updates::check_updates,
            studio::studio_call,
            studio::studio_watch,
            studio::studio_detach
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Arch Studio");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reconnect_reuses_running_service_and_rejects_bad_key() {
        let dir = std::env::temp_dir().join(format!("arch-bridge-{}", std::process::id()));
        let builder = &mut std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
        builder.create(&dir).unwrap();
        let mut services = tokio::task::JoinSet::new();
        let slot = std::cell::RefCell::new(&mut services);
        let start = || {
            let path = dir.clone();
            slot.borrow_mut()
                .spawn(async move { arch_ipc::serve(&path, "test", true).await });
            Ok(Arc::default())
        };
        assert!(connect(&dir, start).await.unwrap().paused);
        assert_eq!(connect(&dir, start).await.unwrap().core_version, "test");
        let key = dir.join("session.key");
        let saved = std::fs::read(&key).unwrap();
        std::fs::write(&key, [0; 32]).unwrap();
        assert_eq!(
            connect(&dir, start).await.unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        std::fs::write(&key, saved).unwrap();
        assert_eq!(services.len(), 1);
        arch_ipc::shutdown(&dir).await.unwrap();
        services.join_next().await.unwrap().unwrap().unwrap();
        for (code, reason) in [
            (arch_ipc::EXIT_POSTGRES_MISSING, "missing_postgres"),
            (arch_ipc::EXIT_DATABASE_FAILED, "database_failed"),
        ] {
            let failed = || Ok(Arc::new(AtomicI32::new(code)));
            assert_eq!(connect(&dir, failed).await.unwrap_err().to_string(), reason);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
