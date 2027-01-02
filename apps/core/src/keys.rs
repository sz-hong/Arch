//! Binds provider keys from a system window or a terminal. Keys never reach Studio.
use crate::cluster;
use arch_adapters::vault;
use serde_json::json;
use std::io;
use zeroize::Zeroizing;

/// Handles `--bind-KIND`, `--bind-KIND-dialog` and `--forget-KIND`.
pub async fn run(mode: &str, args: &[String]) -> io::Result<()> {
    let (mode, dialog) = match mode.strip_suffix("-dialog") {
        Some(mode) => (mode, true),
        None => (mode, false),
    };
    let binding = mode.starts_with("--bind-");
    let (account, target) = if mode.ends_with("-release-key") || mode.ends_with("-cloud-key") {
        let [project, environment, provider, target] = args else {
            return Err(io::Error::other("expected PROJECT ENV PROVIDER TARGET"));
        };
        cluster::configure_vault()?;
        let (account, purpose) = if mode.ends_with("-cloud-key") {
            (
                vault::cloud_binding(project, environment, provider, target),
                "雲端維運",
            )
        } else {
            (
                vault::release_binding(project, environment, provider, target),
                "送審與發布",
            )
        };
        (
            account.map_err(io::Error::other)?,
            format!("{purpose}　{provider}\n{target}\n{environment}　{project}"),
        )
    } else {
        let [id] = args else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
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
        if info["vault_scope"].as_str() != vault::scope().as_deref() {
            return Err(io::Error::other(
                "Core and CLI use different credential scopes",
            ));
        }
        if binding && info["disabled"] == true {
            return Err(io::Error::other("profile disabled"));
        }
        (
            vault::binding(id, endpoint, model),
            format!("模型　{model}\n{endpoint}"),
        )
    };
    if !binding {
        vault::remove(&account).map_err(io::Error::other)?;
        println!("Credential removed");
        return Ok(());
    }
    let key = if dialog {
        let Some(key) = ask(&target)? else {
            return Ok(());
        };
        key
    } else {
        eprintln!("{target}");
        Zeroizing::new(rpassword::prompt_password(if mode == "--bind-key" {
            "API key (hidden): "
        } else {
            "Token (hidden): "
        })?)
    };
    // Pasted keys often carry a space or a line break.
    vault::store(&account, key.trim()).map_err(io::Error::other)?;
    println!("Credential saved");
    Ok(())
}

/// The system window on macOS and Windows. Returns `None` when the Owner cancels.
#[cfg(not(target_os = "linux"))]
fn ask(target: &str) -> io::Result<Option<Zeroizing<String>>> {
    use std::ffi::{CString, c_char};
    unsafe extern "C" {
        fn arch_prompt_key(destination: *const c_char, buffer: *mut c_char, capacity: usize)
        -> i32;
    }
    let target = if cfg!(windows) {
        target.replace('\n', "\r\n")
    } else {
        target.to_owned()
    };
    let label = CString::new(target)?;
    let mut bytes = Zeroizing::new([0u8; 1025]);
    // SAFETY: the synchronous system call on the main thread borrows both buffers
    // only for this call and writes at most the passed capacity.
    let len = unsafe { arch_prompt_key(label.as_ptr(), bytes.as_mut_ptr().cast(), bytes.len()) };
    match len {
        0 => Ok(None),
        1..=1024 => text(&bytes[..len as usize]).map(Some),
        _ => Err(io::Error::other("invalid_credential")),
    }
}

/// Core has no window toolkit on Linux, so the installed desktop binary shows the
/// window in its own process and returns the key through a private pipe.
#[cfg(target_os = "linux")]
fn ask(target: &str) -> io::Result<Option<Zeroizing<String>>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new(std::env::current_exe()?.with_file_name("arch-desktop"))
        .args(["--ask-key", target])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(1026));
    let pipe = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let read = pipe.take(1025).read_to_end(&mut bytes);
    let status = child.wait()?;
    read?;
    if !status.success() {
        return Err(io::Error::other("window_unavailable"));
    }
    match bytes.len() {
        0 => Ok(None),
        1..=1024 => text(&bytes).map(Some),
        _ => Err(io::Error::other("invalid_credential")),
    }
}

fn text(bytes: &[u8]) -> io::Result<Zeroizing<String>> {
    std::str::from_utf8(bytes)
        .map(|key| Zeroizing::new(key.to_owned()))
        .map_err(|_| io::Error::other("invalid_credential"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::ask;
    use std::{ffi::c_void, iter::once, ptr::null, time::Duration};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn GetDlgItem(window: *mut c_void, id: i32) -> *mut c_void;
        fn SendMessageW(window: *mut c_void, message: u32, wide: usize, data: isize) -> isize;
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(once(0)).collect()
    }

    /// Types into the real window from another thread, then presses a button.
    fn answer(key: &str, button: usize) -> std::io::Result<Option<String>> {
        let key = wide(key);
        let typist = std::thread::spawn(move || {
            let class = wide("ArchKeyPrompt");
            for _ in 0..200 {
                std::thread::sleep(Duration::from_millis(50));
                // SAFETY: the strings outlive each synchronous call.
                unsafe {
                    let window = FindWindowW(class.as_ptr(), null());
                    let field = GetDlgItem(window, 100);
                    if !window.is_null() && !field.is_null() {
                        std::thread::sleep(Duration::from_millis(200));
                        SendMessageW(field, 0x000C, 0, key.as_ptr() as isize); // WM_SETTEXT
                        SendMessageW(window, 0x0111, button, 0); // WM_COMMAND
                        return;
                    }
                }
            }
            panic!("the key window did not open");
        });
        let result = ask("模型　sample\nhttps://provider.example/v1/chat/completions");
        typist.join().unwrap();
        result.map(|key| key.map(|key| key.to_string()))
    }

    #[test]
    fn window_returns_the_typed_key_or_nothing() {
        let long = "k".repeat(1024);
        assert_eq!(answer(&long, 1).unwrap().as_deref(), Some(long.as_str()));
        assert_eq!(answer("typed-then-cancelled", 2).unwrap(), None);
        assert!(answer("", 1).is_err());
    }
}
