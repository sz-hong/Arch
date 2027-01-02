//! Only the Core holding the account lease may start or stop this cluster.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub struct Cluster {
    data: PathBuf,
    bin: PathBuf,
}

fn command(bin: &Path, name: &str) -> Command {
    let mut cmd = Command::new(bin.join(format!("{name}{}", env::consts::EXE_SUFFIX)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    for (k, _) in env::vars_os() {
        if k.to_string_lossy().starts_with("PG") {
            cmd.env_remove(k);
        }
    }
    cmd
}

fn run(cmd: &mut Command) -> io::Result<()> {
    if cmd.status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("PostgreSQL command failed"))
    }
}

pub fn configure_vault() -> io::Result<()> {
    let root = dirs::data_local_dir()
        .ok_or(io::ErrorKind::NotFound)?
        .join("Arch");
    let mut marker = String::new();
    arch_ipc::private_file(&root.join("managed-v1"), false)?
        .take(64)
        .read_to_string(&mut marker)?;
    arch_adapters::vault::configure(&marker)
}

fn has_tools(dir: &Path) -> bool {
    ["postgres", "pg_ctl", "initdb"].iter().all(|name| {
        dir.join(format!("{name}{}", env::consts::EXE_SUFFIX))
            .is_file()
    })
}

/// Fails with `NotFound` only when the PostgreSQL tools are not installed.
pub fn postgres_bin() -> io::Result<PathBuf> {
    if let Some(root) = arch_adapters::bundled_runtime() {
        let bin = root.join("postgres/bin");
        let version = command(&bin, "postgres")
            .arg("--version")
            .stdout(Stdio::piped())
            .output()?;
        if !version.status.success() || !version.stdout.starts_with(b"postgres (PostgreSQL) 16.") {
            return Err(io::Error::other("expected bundled PostgreSQL 16"));
        }
        return Ok(bin);
    }
    if let Some(path) = env::var_os("ARCH_PG_BIN") {
        let bin = PathBuf::from(path);
        return (bin.is_absolute() && has_tools(&bin))
            .then_some(bin)
            .ok_or(io::ErrorKind::NotFound.into());
    }
    #[cfg(windows)]
    let candidates = [PathBuf::from(r"C:\Program Files\PostgreSQL\16\bin")];
    #[cfg(target_os = "macos")]
    let candidates = [
        "/opt/homebrew/opt/postgresql@16/bin",
        "/usr/local/opt/postgresql@16/bin",
        "/Library/PostgreSQL/16/bin",
    ]
    .map(PathBuf::from);
    #[cfg(not(any(windows, target_os = "macos")))]
    let candidates = {
        let path = env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<_> = env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .collect();
        // Debian and Ubuntu keep the server tools outside PATH.
        dirs.push("/usr/lib/postgresql/16/bin".into());
        dirs
    };
    candidates
        .into_iter()
        .find(|dir| has_tools(dir))
        .ok_or(io::ErrorKind::NotFound.into())
}

impl Cluster {
    pub fn write_inventory(&self, mut data: serde_json::Value) -> io::Result<()> {
        data["core"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
        let root = self.data.parent().ok_or(io::ErrorKind::InvalidData)?;
        let mut file = arch_ipc::private_file(&root.join("backup-inventory.json"), true)?;
        serde_json::to_writer(&mut file, &data)?;
        file.sync_all()
    }

    pub async fn open(bin: PathBuf, socket: &Path) -> io::Result<(Self, arch_adapters::Store)> {
        let base = dirs::data_local_dir().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(&base)?;
        let root = base.join("Arch");
        arch_ipc::prepare(&root)?;
        let data = root.join("postgres");
        let key = root.join("database.key");
        let mut password = String::new();
        let marker = root.join("managed-v1");
        if !data.try_exists()? && marker.try_exists()? {
            return Err(io::Error::other(
                "missing managed cluster, restore required",
            ));
        }
        if !data.try_exists()? && !key.try_exists()? {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes).map_err(io::Error::other)?;
            let mut file = arch_ipc::private_file(&key, true)?;
            for b in bytes {
                write!(file, "{b:02x}")?;
            }
            file.sync_all()?;
        }
        arch_ipc::private_file(&key, false)?.read_to_string(&mut password)?;
        if password.len() != 64 || !password.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if !data.try_exists()? {
            run(command(&bin, "initdb")
                .args([
                    "-U",
                    "arch_admin",
                    "--auth=scram-sha-256",
                    "--encoding=UTF8",
                    "--no-locale",
                    "--pwfile",
                ])
                .arg(&key)
                .arg("-D")
                .arg(&data))?;
            let mut conf = fs::OpenOptions::new()
                .append(true)
                .open(data.join("postgresql.conf"))?;
            writeln!(conf, "\ninclude = 'arch.conf'")?;
            conf.sync_all()?;
            arch_ipc::private_file(&marker, true)?.sync_all()?;
        }
        arch_ipc::prepare(&data)?;
        if !marker.is_file() || !data.join("PG_VERSION").is_file() {
            return Err(io::Error::other("incomplete Arch cluster"));
        }
        configure_vault()?;
        // Invalidate the previous clean shutdown inventory before touching PG.
        let inventory = root.join("backup-inventory.json");
        if inventory.try_exists()? {
            fs::remove_file(inventory)?;
        }
        let mut ctl = command(&bin, "pg_ctl");
        ctl.arg("-D").arg(&data);
        match ctl.arg("status").status()?.code() {
            Some(0) => {} // Reattach after an unclean Core exit.
            Some(3) => {
                #[cfg(unix)]
                let config = {
                    let path = socket.to_str().ok_or(io::ErrorKind::InvalidData)?;
                    if path.contains(['\n', '\r', ',', '"']) {
                        return Err(io::ErrorKind::InvalidInput.into());
                    }
                    format!(
                        "listen_addresses=''\nunix_socket_directories='{}'\nport=5432",
                        path.replace('\\', "\\\\").replace('\'', "''")
                    )
                };
                #[cfg(windows)]
                let config = {
                    let port = std::net::TcpListener::bind(("127.0.0.1", 0))?
                        .local_addr()?
                        .port();
                    format!("listen_addresses='127.0.0.1'\nport={port}")
                };
                let temp = data.join("arch.tmp");
                fs::write(
                    &temp,
                    format!(
                        "{config}\nshared_buffers='32MB'\nmax_connections=12\nlog_min_error_statement=panic\n"
                    ),
                )?;
                fs::rename(temp, data.join("arch.conf"))?;
                run(command(&bin, "pg_ctl")
                    .arg("-D")
                    .arg(&data)
                    .arg("-l")
                    .arg(root.join("postgres.log"))
                    .args(["-w", "-t", "15", "start"]))?;
            }
            _ => return Err(io::Error::other("cannot inspect Arch cluster")),
        }
        let cluster = Self { bin, data };
        #[cfg(unix)]
        let host = socket.to_str().ok_or(io::ErrorKind::InvalidData)?;
        #[cfg(windows)]
        let host = {
            let _ = socket;
            "127.0.0.1"
        };
        let port = fs::read_to_string(cluster.data.join("postmaster.pid"))?
            .lines()
            .nth(3)
            .and_then(|s| s.parse().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let store = arch_adapters::Store::open(host, port, &password, root).await?;
        Ok((cluster, store))
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        if run(command(&self.bin, "pg_ctl")
            .arg("-D")
            .arg(&self.data)
            .args(["-w", "-m", "fast", "stop"]))
        .is_err()
        {
            eprintln!("Failed to stop Arch PostgreSQL");
        }
    }
}
