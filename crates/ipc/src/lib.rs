//! Local, single-owner Core transport. No model or database operations.
#[cfg_attr(unix, path = "unix.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod platform;

use arch_protocol::{MAX_FRAME, VERSION};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    task::JoinSet,
    time::timeout,
};

/// Exit codes of `arch-core --serve` that Studio turns into setup instructions.
pub const EXIT_POSTGRES_MISSING: i32 = 3;
pub const EXIT_DATABASE_FAILED: i32 = 4;

const DEADLINE: Duration = Duration::from_secs(3);
const MAX_CLIENTS: usize = 16;
type Secret = [u8; 32];

pub fn directory() -> io::Result<PathBuf> {
    let home = dirs::home_dir().ok_or(io::ErrorKind::NotFound)?;
    let dir = home.join(".arch-ipc");
    platform::prepare(&dir)?;
    Ok(dir)
}

fn random() -> io::Result<Secret> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("OS randomness unavailable"))?;
    Ok(bytes)
}

pub use platform::{prepare, private_file};

struct Lease {
    key_path: PathBuf,
    _lock: File,
}

impl Lease {
    fn acquire(dir: &Path, secret: &Secret) -> io::Result<Self> {
        let path = dir.join("core.lock");
        let lock = match private_file(&path, true) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => private_file(&path, false)?,
            result => result?,
        };
        lock.try_lock().map_err(|e| match e {
            fs::TryLockError::WouldBlock => {
                io::Error::new(io::ErrorKind::AddrInUse, "Core already running")
            }
            fs::TryLockError::Error(e) => e,
        })?;
        let key_path = dir.join("session.key");
        match fs::remove_file(&key_path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let lease = Self {
            key_path,
            _lock: lock,
        };
        private_file(&lease.key_path, true)?.write_all(secret)?;
        Ok(lease)
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.key_path);
    }
}

fn proof(key: &Secret, role: &[u8], server: &Secret, client: &Secret) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("fixed HMAC key");
    mac.update(role);
    mac.update(server);
    mac.update(client);
    mac
}

async fn receive(s: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let len = s.read_u32().await? as usize;
    if !(1..=MAX_FRAME).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut buf = vec![0; len];
    s.read_exact(&mut buf).await?;
    Ok(buf)
}

async fn send(s: &mut (impl AsyncWrite + Unpin), value: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    s.write_u32(bytes.len() as u32).await?;
    s.write_all(&bytes).await?;
    s.flush().await
}

async fn authenticate(
    s: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &Secret,
    server_side: bool,
) -> io::Result<()> {
    let mut peer = [0u8; 32];
    let local = random()?;
    s.write_all(&local).await?;
    s.read_exact(&mut peer).await?;
    let (server, client, ours, theirs) = if server_side {
        (&local, &peer, b"server", b"client")
    } else {
        (&peer, &local, b"client", b"server")
    };
    let tag = proof(key, ours, server, client).finalize().into_bytes();
    s.write_all(&tag).await?;
    let mut received = [0; 32];
    s.read_exact(&mut received).await?;
    proof(key, theirs, server, client)
        .verify_slice(&received)
        .map_err(|_| io::ErrorKind::PermissionDenied.into())
}

pub type Response = (Value, Option<tokio::sync::mpsc::Receiver<Value>>);

async fn session<Fut: Future<Output = Response>>(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    key: Secret,
    version: &str,
    paused: bool,
    dispatch: impl FnOnce(Value) -> Fut,
) -> io::Result<bool> {
    let (stopping, response, events) = timeout(DEADLINE, async {
        authenticate(&mut stream, &key, true).await?;
        let bytes = receive(&mut stream).await?;
        let reply = arch_protocol::hello(&bytes, version, paused)?;
        send(&mut stream, &reply).await?;
        if !reply.is_success() {
            return Ok((false, Value::Null, None));
        }
        // Only the native CLI sends a second frame, after version negotiation.
        let next: Value = match receive(&mut stream).await {
            Ok(bytes) => arch_protocol::parse_command(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                return Ok((false, Value::Null, None));
            }
            Err(e) => return Err(e),
        };
        let stopping =
            next == json!({"v":VERSION,"id":"stop","method":"system.shutdown","params":{}});
        let (response, events) = if stopping {
            (
                json!({"v":VERSION,"id":"stop","result":{"stopping":true}}),
                None,
            )
        } else {
            dispatch(next).await
        };
        send(&mut stream, &response).await?;
        Ok::<_, io::Error>((stopping, response, events))
    })
    .await??;
    if let Some(mut events) = events {
        let (mut reader, mut writer) = tokio::io::split(&mut stream);
        // Keep a single read future alive across writes so partial frames are never discarded.
        let incoming = receive(&mut reader);
        tokio::pin!(incoming);
        loop {
            tokio::select! {
                bytes = &mut incoming => {
                    let req: Value = arch_protocol::parse_command(&bytes?)?;
                    let expected = json!({
                        "v": VERSION, "id": req["id"], "method": "events.unsubscribe",
                        "params": {"subscription_id": response["result"]["subscription_id"]}
                    });
                    if req["id"].is_string() && req == expected {
                        let ack = json!({"v":VERSION,"id":req["id"],"result":{"removed":true}});
                        timeout(DEADLINE, send(&mut writer, &ack)).await??;
                    }
                    break;
                }
                event = events.recv() => {
                    let Some(event) = event else { break };
                    timeout(DEADLINE, send(&mut writer, &event)).await??;
                }
            }
        }
    }
    // Let the native client read the ack before a named pipe is closed.
    let _ = timeout(Duration::from_millis(150), stream.read_u8()).await;
    Ok(stopping)
}

pub async fn serve(dir: &Path, version: &'static str, paused: bool) -> io::Result<()> {
    Server::acquire(dir)?
        .run(version, || paused, |_| async { (Value::Null, None) })
        .await
}

pub struct Server<'a> {
    dir: &'a Path,
    key: Secret,
    _lease: Lease,
}

impl<'a> Server<'a> {
    pub fn acquire(dir: &'a Path) -> io::Result<Self> {
        platform::prepare(dir)?;
        let key = random()?;
        Ok(Self {
            dir,
            key,
            _lease: Lease::acquire(dir, &key)?,
        })
    }

    pub async fn run<F, Fut>(
        &self,
        version: &'static str,
        paused: impl Fn() -> bool,
        dispatch: F,
    ) -> io::Result<()>
    where
        F: Fn(Value) -> Fut + Clone + Send + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        let key = self.key;
        let mut listener = platform::Listener::bind(self.dir)?;
        let mut clients = JoinSet::new();
        loop {
            tokio::select! {
                result = clients.join_next(), if !clients.is_empty() => {
                    if let Some(Ok(true)) = result {
                        return Ok(());
                    }
                }
                incoming = listener.accept(), if clients.len() < MAX_CLIENTS => {
                    if let Some(stream) = incoming? {
                        let handle = dispatch.clone();
                        let paused=paused();
                        clients.spawn(async move {
                            // Untrusted input or a stalled connection only ends this session.
                            matches!(session(stream, key, version, paused, handle).await, Ok(true))
                        });
                    }
                }
            }
        }
    }
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Hello {
    pub version: u32,
    pub core_version: String,
    pub paused: bool,
    pub capabilities: Vec<String>,
}

async fn exchange(
    dir: &Path,
    versions: &[u32],
    request: Option<&Value>,
) -> io::Result<(Hello, Option<Value>, impl AsyncRead + Unpin)> {
    let mut stream = platform::connect(dir).await?;
    let mut key = [0; 32];
    let mut file = private_file(&dir.join("session.key"), false)
        .map_err(|_| io::ErrorKind::PermissionDenied)?;
    if file.metadata()?.len() != 32 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    file.read_exact(&mut key)?;
    drop(file);
    authenticate(&mut stream, &key, false).await?;
    send(
        &mut stream,
        &json!({"v":VERSION,"id":"hello","method":"system.hello","params":{"versions":versions}}),
    )
    .await?;
    let reply: Value = serde_json::from_slice(&receive(&mut stream).await?)?;
    if reply["id"] != "hello" || reply.get("error").is_some() && reply.get("result").is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if reply["v"] != VERSION || reply["error"]["code"] == "unsupported_version" {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let hello: Hello = serde_json::from_value(reply["result"].clone())?;
    if hello.version != VERSION || !versions.contains(&hello.version) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let response = if let Some(value) = request {
        send(&mut stream, value).await?;
        let reply: Value = serde_json::from_slice(&receive(&mut stream).await?)?;
        if reply["v"] != VERSION
            || reply["id"] != value["id"]
            || reply.get("error").is_some() == reply.get("result").is_some()
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Some(reply)
    } else {
        None
    };
    Ok((hello, response, stream))
}

pub async fn handshake(dir: &Path, versions: &[u32]) -> io::Result<Hello> {
    platform::prepare(dir)?;
    Ok(timeout(DEADLINE, exchange(dir, versions, None)).await??.0)
}

pub async fn request(dir: &Path, value: &Value) -> io::Result<Value> {
    platform::prepare(dir)?;
    timeout(DEADLINE, exchange(dir, &[VERSION], Some(value)))
        .await??
        .1
        .ok_or(io::ErrorKind::InvalidData.into())
}

pub async fn watch(dir: &Path, value: &Value, mut emit: impl FnMut(Value)) -> io::Result<()> {
    platform::prepare(dir)?;
    if value["method"] != "events.subscribe" {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (_, reply, mut stream) =
        timeout(DEADLINE, exchange(dir, &[VERSION], Some(value))).await??;
    let reply = reply.ok_or(io::ErrorKind::InvalidData)?;
    let done = reply.get("error").is_some() || reply["result"]["caught_up"] == true;
    let through = reply["result"]["through_seq"].as_u64().unwrap_or(0);
    emit(reply);
    if !done {
        loop {
            let event: Value = serde_json::from_slice(&receive(&mut stream).await?)?;
            if event["v"] != VERSION || event["run_id"] != value["params"]["run_id"] {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let end = matches!(
                event["event"].as_str(),
                Some(
                    "run.completed"
                        | "run.failed"
                        | "run.cancelled"
                        | "run.interrupted"
                        | "usage.resolved"
                )
            ) && event["seq"].as_u64().is_some_and(|seq| seq >= through);
            emit(event);
            if end {
                break;
            }
        }
    }
    Ok(())
}

pub async fn shutdown(dir: &Path) -> io::Result<()> {
    let ack = request(
        dir,
        &json!({"v":VERSION,"id":"stop","method":"system.shutdown","params":{}}),
    )
    .await?;
    if ack["result"]["stopping"] != true {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stalled_subscriber_releases_its_channel() {
        let (server, mut client) = tokio::io::duplex(512);
        let key = [9; 32];
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let peer = async {
            authenticate(&mut client, &key, false).await.unwrap();
            send(&mut client,&json!({"v":VERSION,"id":"h","method":"system.hello","params":{"versions":[VERSION]}})).await.unwrap();
            receive(&mut client).await.unwrap();
            send(
                &mut client,
                &json!({"v":VERSION,"id":"s","method":"events.subscribe","params":{}}),
            )
            .await
            .unwrap();
            receive(&mut client).await.unwrap();
            tx.send(json!({"data":"x".repeat(2048)})).await.unwrap();
            timeout(DEADLINE * 2, tx.closed()).await.unwrap();
            drop(client);
        };
        let service = session(server, key, "test", false, |_| async move {
            (
                json!({"v":VERSION,"id":"s","result":{"subscription_id":"1"}}),
                Some(rx),
            )
        });
        let (result, ()) = tokio::join!(service, peer);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[tokio::test]
    async fn subscription_can_unsubscribe_on_the_authenticated_connection() {
        let (server, mut client) = tokio::io::duplex(2048);
        let key = [7; 32];
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let peer = async {
            authenticate(&mut client, &key, false).await.unwrap();
            send(&mut client,&json!({"v":VERSION,"id":"h","method":"system.hello","params":{"versions":[VERSION]}})).await.unwrap();
            receive(&mut client).await.unwrap();
            send(
                &mut client,
                &json!({"v":VERSION,"id":"s","method":"events.subscribe","params":{}}),
            )
            .await
            .unwrap();
            receive(&mut client).await.unwrap();
            tx.send(json!({"seq":7})).await.unwrap();
            let frame: Value =
                serde_json::from_slice(&receive(&mut client).await.unwrap()).unwrap();
            assert_eq!(frame["seq"], 7);
            send(&mut client,&json!({"v":VERSION,"id":"u","method":"events.unsubscribe","params":{"subscription_id":"1"}})).await.unwrap();
            let reply: Value =
                serde_json::from_slice(&receive(&mut client).await.unwrap()).unwrap();
            assert_eq!(reply["result"]["removed"], true);
            drop(client);
        };
        let service = session(server, key, "test", false, |_| async move {
            (
                json!({"v":VERSION,"id":"s","result":{"subscription_id":"1"}}),
                Some(rx),
            )
        });
        let (result, ()) = tokio::join!(service, peer);
        assert!(!result.unwrap());
    }

    #[tokio::test]
    async fn wrong_secret_rejected_on_both_ends() {
        let (mut server, mut client) = tokio::io::duplex(128);
        let (a, b) = tokio::join!(
            authenticate(&mut server, &[1; 32], true),
            authenticate(&mut client, &[2; 32], false)
        );
        for result in [a, b] {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[tokio::test]
    async fn replay_cannot_authenticate_another_connection() {
        let key = random().unwrap();
        let mut recorded = [0; 64];
        for attempt in 0..2 {
            let (mut server, mut client) = tokio::io::duplex(128);
            let peer = async {
                let mut challenge = [0; 32];
                client.read_exact(&mut challenge).await.unwrap();
                if attempt == 0 {
                    recorded[32..].copy_from_slice(
                        &proof(&key, b"client", &challenge, &[0; 32])
                            .finalize()
                            .into_bytes(),
                    );
                }
                client.write_all(&recorded).await.unwrap();
            };
            let (result, _) = tokio::join!(authenticate(&mut server, &key, true), peer);
            assert_eq!(result.is_ok(), attempt == 0);
        }
    }

    #[tokio::test]
    async fn unsupported_version_ends_session_before_shutdown() {
        let (server, mut client) = tokio::io::duplex(1024);
        let key = random().unwrap();
        let peer = async {
            authenticate(&mut client, &key, false).await.unwrap();
            send(
                &mut client,
                &json!({"v":VERSION,"id":"x","method":"system.hello","params":{"versions":[99]}}),
            )
            .await
            .unwrap();
            send(
                &mut client,
                &json!({"v":VERSION,"id":"stop","method":"system.shutdown","params":{}}),
            )
            .await
            .unwrap();
            let reply: Value =
                serde_json::from_slice(&receive(&mut client).await.unwrap()).unwrap();
            assert_eq!(reply["error"]["code"], "unsupported_version");
        };
        let (result, _) = tokio::join!(
            session(server, key, "test", true, |_| async { (Value::Null, None) }),
            peer
        );
        assert!(!result.unwrap());
    }

    #[tokio::test]
    async fn local_transport_reconnect_and_shutdown() {
        let dir = std::env::temp_dir().join(format!(
            "arch-{:x}",
            u64::from_ne_bytes(random().unwrap()[..8].try_into().unwrap())
        ));
        let service_dir = dir.clone();
        let service = tokio::spawn(async move { serve(&service_dir, "test", true).await });
        timeout(DEADLINE, async {
            while !dir.join("session.key").exists() {
                assert!(!service.is_finished());
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        for _ in 0..2 {
            assert_eq!(
                handshake(&dir, &[VERSION]).await.unwrap().core_version,
                "test"
            );
        }
        assert_eq!(
            handshake(&dir, &[99]).await.unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        shutdown(&dir).await.unwrap();
        timeout(DEADLINE, service).await.unwrap().unwrap().unwrap();
        assert!(!dir.join("session.key").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
