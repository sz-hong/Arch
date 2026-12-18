//! Exercise real child processes with an isolated, short Unix socket path.
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Owner {
    home: PathBuf,
    children: Vec<Child>,
}

impl Owner {
    fn command(&self, arg: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_arch-core"));
        c.env("HOME", &self.home).arg(arg);
        c
    }
    fn start(&mut self) {
        let child = self
            .command("--serve-probe")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.children.push(child);
    }
    fn running(&mut self) -> usize {
        self.children
            .iter_mut()
            .map(|c| c.try_wait().unwrap().is_none() as usize)
            .sum()
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn eventually(mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "Core state timeout"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn singleton_two_clients_and_crash_recovery() {
    let home = PathBuf::from(format!("/tmp/arch-a01-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let mut owner = Owner {
        home,
        children: vec![],
    };
    let dir = owner.home.join(".arch-ipc");
    let key = dir.join("session.key");
    owner.start();
    owner.start();
    eventually(|| owner.running() == 1 && dir.join("core.sock").exists());
    let secret = fs::read(&key).unwrap();
    assert_eq!(secret.len(), 32);
    for path in [&dir, &key] {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }
    let clients: Vec<_> = (0..2)
        .map(|_| {
            owner
                .command("--connect")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for client in clients {
        let output = client.wait_with_output().unwrap();
        assert!(output.status.success());
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(reply["version"], 1);
        assert_eq!(reply["paused"], true);
    }
    fs::write(&key, [0; 32]).unwrap();
    assert!(!owner.command("--stop").output().unwrap().status.success());
    assert_eq!(owner.running(), 1);
    for child in &mut owner.children {
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
    assert!(dir.join("core.sock").exists());
    owner.start();
    eventually(|| {
        owner
            .command("--connect")
            .output()
            .unwrap()
            .status
            .success()
    });
    assert_ne!(secret, fs::read(&key).unwrap());
    assert!(owner.command("--stop").status().unwrap().success());
    eventually(|| owner.running() == 0);
    assert!(!key.exists() && !dir.join("core.sock").exists());
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        !owner
            .command("--serve-probe")
            .output()
            .unwrap()
            .status
            .success()
    );
}
