#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod studio;
mod updates;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
    time::Duration,
};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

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

/// Stores one key, or removes it when `key` is absent. Write-only: no command returns a key.
#[tauri::command]
async fn manage_key(
    window: tauri::WebviewWindow,
    kind: String,
    target: Vec<String>,
    key: Option<String>,
) -> Result<(), &'static str> {
    let key = key.map(Zeroizing::new);
    if window.label() != "main" {
        return Err("invalid_request");
    }
    let mode = key_mode(&kind, &target, key.is_some()).ok_or("invalid_request")?;
    static LOCK: Mutex<()> = Mutex::const_new(());
    let _guard = LOCK.try_lock().map_err(|_| "busy")?;
    tokio::task::spawn_blocking(move || {
        let helper = std::env::current_exe()
            .map_err(|_| "missing_core")?
            .with_file_name(format!("arch-core{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(helper);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
        let mut child = command
            .arg(mode)
            .args(target)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "missing_core")?;
        // The key travels through a private pipe, never in arguments that other programs can
        // list. Dropping the pipe ends the input. A failed write shows in the exit status.
        if let (Some(mut pipe), Some(key)) = (child.stdin.take(), key) {
            let _ = pipe.write_all(key.as_bytes());
        }
        let result = child.wait_with_output().map_err(|_| "key_failed")?;
        if result.status.success() {
            return Ok(());
        }
        let reason = String::from_utf8_lossy(&result.stderr);
        Err([
            "invalid_credential",
            "credential_missing",
            "vault_unavailable",
        ]
        .into_iter()
        .find(|code| reason.contains(code))
        .unwrap_or("key_failed"))
    })
    .await
    .map_err(|_| "key_failed")?
}

fn key_mode(kind: &str, target: &[String], save: bool) -> Option<&'static str> {
    let (bind, forget, count) = match kind {
        "model" => ("--bind-key-stdin", "--forget-key", 1),
        "release" => ("--bind-release-key-stdin", "--forget-release-key", 4),
        "cloud" => ("--bind-cloud-key-stdin", "--forget-cloud-key", 4),
        _ => return None,
    };
    // Core validates the rest of a release or cloud target.
    (target.len() == count
        && studio::uuid(&serde_json::json!(target[0]))
        && target.iter().all(|v| v.len() <= 256 && !v.contains('\0')))
    .then_some(if save { bind } else { forget })
}

/// Shows the system folder dialog. It has to start on the main thread.
#[cfg(target_os = "linux")]
async fn pick_folder(window: tauri::WebviewWindow) -> Result<Option<PathBuf>, &'static str> {
    use gtk::prelude::*;
    let (send, receive) = tokio::sync::oneshot::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            gtk::glib::MainContext::default().spawn_local(async move {
                let dialog = gtk::FileChooserNative::new(
                    Some("選擇資料夾"),
                    parent.gtk_window().ok().as_ref(),
                    gtk::FileChooserAction::SelectFolder,
                    Some("選擇"),
                    Some("取消"),
                );
                if let Some(home) = std::env::home_dir() {
                    dialog.set_current_folder(home);
                }
                let accepted = dialog.run_future().await == gtk::ResponseType::Accept;
                let _ = send.send(accepted.then(|| dialog.filename()).flatten());
            });
        })
        .map_err(|_| "dialog_failed")?;
    receive.await.map_err(|_| "dialog_failed")
}

#[cfg(not(target_os = "linux"))]
async fn pick_folder(window: tauri::WebviewWindow) -> Result<Option<PathBuf>, &'static str> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let dialog = rfd::AsyncFileDialog::new().set_parent(&parent);
            let _ = send.send(dialog.pick_folder());
        })
        .map_err(|_| "dialog_failed")?;
    let folder = receive.await.map_err(|_| "dialog_failed")?.await;
    Ok(folder.map(|f| f.path().to_path_buf()))
}

/// Returns only the folder the Owner picked in the system dialog.
#[tauri::command]
async fn choose_folder(window: tauri::WebviewWindow) -> Result<Option<String>, &'static str> {
    if window.label() != "main" {
        return Err("invalid_request");
    }
    static LOCK: Mutex<()> = Mutex::const_new(());
    let _guard = LOCK.try_lock().map_err(|_| "busy")?;
    pick_folder(window)
        .await?
        .map(|path| path.into_os_string().into_string().map_err(|_| "repo_path"))
        .transpose()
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
    tauri::Builder::default()
        .manage(studio::Streams::default())
        .invoke_handler(tauri::generate_handler![
            core_hello,
            manage_key,
            choose_folder,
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
        assert_eq!(key_mode("model", &one, true), Some("--bind-key-stdin"));
        assert_eq!(key_mode("cloud", &four, false), Some("--forget-cloud-key"));
        for (kind, target) in [
            ("model", &four[..]),
            ("release", &one[..]),
            ("--stop", &one[..]),
            ("model", &["--help".to_owned()][..]),
        ] {
            assert_eq!(key_mode(kind, target, true), None);
        }
    }
}
