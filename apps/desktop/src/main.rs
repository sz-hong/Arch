#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod ask_key;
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

static CONNECT: Mutex<()> = Mutex::const_new(());

#[tauri::command]
async fn core_hello() -> Result<arch_ipc::Hello, &'static str> {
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

/// Binds or removes one key. Only the target crosses the bridge. The helper shows the
/// system window and writes directly to the OS credential store.
#[tauri::command]
async fn manage_key(
    window: tauri::WebviewWindow,
    action: String,
    kind: String,
    target: Vec<String>,
) -> Result<bool, &'static str> {
    if window.label() != "main" {
        return Err("invalid_request");
    }
    let mode = key_mode(&action, &kind, &target).ok_or("invalid_request")?;
    static LOCK: Mutex<()> = Mutex::const_new(());
    let _guard = LOCK.try_lock().map_err(|_| "busy")?;
    tokio::task::spawn_blocking(move || {
        let helper = std::env::current_exe()
            .map_err(|_| "missing_core")?
            .with_file_name(format!("arch-core{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(helper);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
        let result = command
            .arg(mode)
            .args(target)
            .stdin(Stdio::null())
            .output()
            .map_err(|_| "missing_core")?;
        if !result.status.success() {
            let reason = String::from_utf8_lossy(&result.stderr);
            return Err([
                "invalid_credential",
                "credential_missing",
                "vault_unavailable",
                "window_unavailable",
            ]
            .into_iter()
            .find(|code| reason.contains(code))
            .unwrap_or("binding_failed"));
        }
        Ok(result.stdout.starts_with(b"Credential "))
    })
    .await
    .map_err(|_| "binding_failed")?
}

fn key_mode(action: &str, kind: &str, target: &[String]) -> Option<&'static str> {
    let (bind, forget, count) = match kind {
        "model" => ("--bind-key-dialog", "--forget-key", 1),
        "release" => ("--bind-release-key-dialog", "--forget-release-key", 4),
        "cloud" => ("--bind-cloud-key-dialog", "--forget-cloud-key", 4),
        _ => return None,
    };
    // Core validates the rest of a release or cloud target.
    if target.len() != count
        || !studio::uuid(&serde_json::json!(target[0]))
        || target.iter().any(|v| v.len() > 256 || v.contains('\0'))
    {
        return None;
    }
    match action {
        "bind" => Some(bind),
        "forget" => Some(forget),
        _ => None,
    }
}

/// Stops Core and its database, then closes Studio. Updates may replace files afterwards.
#[tauri::command]
async fn quit(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err("invalid_request");
    }
    let _guard = CONNECT.lock().await; // A reconnecting page must not start Core again.
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    stop(&dir, Duration::from_secs(40))
        .await
        .map_err(|err| match err.kind() {
            io::ErrorKind::Unsupported => "unsupported_version",
            io::ErrorKind::PermissionDenied => "authentication_failed",
            _ => "stop_failed",
        })?;
    app.exit(0);
    Ok(())
}

async fn stop(dir: &std::path::Path, limit: Duration) -> io::Result<()> {
    match arch_ipc::shutdown(dir).await {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Ok(()); // Not running.
        }
        result => result?,
    }
    // Core removes this file last, after PostgreSQL has stopped.
    let key = dir.join("session.key");
    tokio::time::timeout(limit, async {
        while key.exists() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| io::ErrorKind::TimedOut.into())
}

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("--ask-key") {
        std::process::exit(ask_key::run(&std::env::args().nth(2).unwrap_or_default()));
    }
    tauri::Builder::default()
        .manage(studio::Streams::default())
        .invoke_handler(tauri::generate_handler![
            core_hello,
            manage_key,
            quit,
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
        stop(&dir, Duration::from_secs(5)).await.unwrap();
        assert!(!key.exists());
        stop(&dir, Duration::from_secs(5)).await.unwrap(); // Already stopped.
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

    #[test]
    fn key_commands_accept_only_known_targets() {
        let id = "0190a0c4-0000-7000-8000-000000000000".to_owned();
        let one = [id.clone()];
        let four = ["staging", "render", "tea-sample"];
        let four: Vec<_> = [id].into_iter().chain(four.map(str::to_owned)).collect();
        assert_eq!(key_mode("bind", "model", &one), Some("--bind-key-dialog"));
        assert_eq!(
            key_mode("forget", "cloud", &four),
            Some("--forget-cloud-key")
        );
        for (action, kind, target) in [
            ("bind", "model", &four[..]),
            ("bind", "release", &one[..]),
            ("serve", "model", &one[..]),
            ("bind", "--stop", &one[..]),
            ("bind", "model", &["--help".to_owned()][..]),
        ] {
            assert_eq!(key_mode(action, kind, target), None);
        }
    }
}
