//! A single bounded mailbox, a single CPU session. Never wait for a model
//! while holding the PostgreSQL client. A cold start may outlive a search.
use super::{Failure, Store, budget, memory, sha256};
use arch_runtime::memory::Search;
use serde::Deserialize;
use serde_json::json;
use std::{
    env, io,
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{mpsc, oneshot, watch},
    time::{Instant, timeout},
};

pub(super) type ResultSet = Result<(String, String), &'static str>;
type Result<T, E = &'static str> = std::result::Result<T, E>;
const OFFLINE: &str = "worker_unavailable";

pub(super) struct Job {
    // A settings change creates a new Arc even on A -> off -> A. Queued
    // plaintext from a previous worker must not run after re-enabling it.
    generation: Arc<Config>,
    project: String,
    session: String,
    query: Option<(String, oneshot::Sender<ResultSet>)>,
}
#[derive(Clone)]
struct Config {
    python: PathBuf,
    directory: PathBuf,
    hash: String,
    idle: Duration,
}
impl Config {
    fn read() -> Option<Self> {
        Self::profile("ARCH_BGE_M3")
    }
    fn profile(prefix: &str) -> Option<Self> {
        let python = PathBuf::from(env::var_os("ARCH_EMBED_PYTHON")?);
        let directory = PathBuf::from(env::var_os(format!("{prefix}_DIR"))?);
        let hash = env::var(format!("{prefix}_SHA256")).ok()?;
        let idle = env::var("ARCH_EMBED_IDLE_SECONDS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60)
            .clamp(1, 600);
        if !cfg!(all(target_os = "linux", target_arch = "x86_64"))
            || !python.is_absolute()
            || !directory.is_absolute()
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            python,
            directory,
            hash: hash.to_ascii_lowercase(),
            idle: Duration::from_secs(idle),
        })
    }
}

pub(super) async fn initialize(
    tx: &tokio_postgres::Transaction<'_>,
) -> std::result::Result<bool, tokio_postgres::Error> {
    if Config::read().is_none() {
        return Ok(false);
    }
    tx.batch_execute("SAVEPOINT optional_vector").await?;
    if tx
        .batch_execute(include_str!("../memory_vector.sql"))
        .await
        .is_err()
    {
        tx.batch_execute("ROLLBACK TO SAVEPOINT optional_vector")
            .await?;
        return Ok(false);
    }
    tx.batch_execute("RELEASE SAVEPOINT optional_vector")
        .await?;
    Ok(true)
}

// Only Core supplies executable and model paths. A WebView can select a
// pinned fingerprint, never a filesystem path or a process command.
#[derive(Clone)]
struct Settings {
    model: Option<Arc<Config>>,
    idle: Duration,
}
pub(super) struct Manager {
    profiles: Vec<Config>,
    settings: watch::Sender<Settings>,
    state: watch::Sender<(&'static str, Option<u32>)>,
    queue: mpsc::Sender<Job>,
}
pub(super) struct Update<'a>(&'a Manager, Settings);
impl Update<'_> {
    pub(super) fn apply(self) {
        self.0.settings.send_replace(self.1);
    }
}
impl Manager {
    pub(super) fn prepare(&self, hash: &str, seconds: u64) -> Result<Update<'_>, Failure> {
        if !(1..=600).contains(&seconds) {
            return Err(Failure::Rejected("invalid_request"));
        }
        let model = if hash == "off" {
            None
        } else {
            Some(
                self.profiles
                    .iter()
                    .find(|c| c.hash == hash)
                    .cloned()
                    .ok_or(Failure::Rejected("model_mismatch"))?,
            )
        };
        Ok(Update(
            self,
            Settings {
                model: model.map(Arc::new),
                idle: Duration::from_secs(seconds),
            },
        ))
    }
    fn status(&self) -> serde_json::Value {
        let (state, pid) = *self.state.borrow();
        let status = pid.and_then(|id| std::fs::read_to_string(format!("/proc/{id}/status")).ok());
        let kib = |field: &str| {
            status.as_ref()?.lines().find_map(|line| {
                line.strip_prefix(field)?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        };
        let profiles: Vec<_> = self.profiles.iter().map(|c| &c.hash).collect();
        json!({"state":state, "rss_kib":kib("VmRSS:"),"peak_kib":kib("VmHWM:"),
            "profiles":profiles, "idle_seconds":self.settings.borrow().idle.as_secs()})
    }
}

impl Store {
    fn generation(&self) -> Option<Arc<Config>> {
        self.embeddings.get()?.settings.borrow().model.clone()
    }

    pub(super) fn active_model(&self) -> Option<String> {
        self.generation().map(|cfg| cfg.hash.clone())
    }

    pub fn start_embeddings(self: &Arc<Self>) {
        if !self.vector_enabled {
            return;
        }
        if let Some(config) = Config::read() {
            self.embeddings.get_or_init(|| {
                let (send, receive) = mpsc::channel(8);
                let mut profiles = vec![config.clone()];
                if let Some(alt) = Config::profile("ARCH_BGE_M3_ALT")
                    && alt.hash != config.hash
                {
                    profiles.push(alt);
                }
                let (settings, change) = watch::channel(Settings {
                    idle: config.idle,
                    model: Some(Arc::new(config)),
                });
                let (state, _) = watch::channel(("stopped", None));
                tokio::spawn(supervise(
                    Arc::downgrade(self),
                    change,
                    state.clone(),
                    receive,
                ));
                Manager {
                    profiles,
                    settings,
                    state,
                    queue: send,
                }
            });
        }
    }

    // A coverage snapshot, not a health check. Never loads the model and
    // never includes invisible, archived, superseded or revoked sources.
    pub(super) async fn index_status(
        &self,
        tx: &tokio_postgres::Transaction<'_>,
        p: &str,
        s: &str,
    ) -> Result<serde_json::Value, Failure> {
        memory::authorize(tx, p, s).await?;
        let hash = if self.vector_enabled {
            self.active_model()
        } else {
            Config::read().map(|cfg| cfg.hash)
        };
        let (total, indexed): (i64, i64) = if self.vector_enabled {
            let row = tx
                .query_one(
                    "SELECT count(*), count(e.source_id) FROM memory_visible($1,$2) m
                 LEFT JOIN memory_embedding e ON e.source_id=m.id AND e.model_hash=$3",
                    &[&p, &s, &hash],
                )
                .await?;
            (row.get(0), row.get(1))
        } else {
            let row = tx
                .query_one("SELECT count(*) FROM memory_visible($1,$2)", &[&p, &s])
                .await?;
            (row.get(0), 0)
        };
        let state = if hash.is_none() && self.vector_enabled {
            "disabled"
        } else if hash.is_none() {
            "unconfigured"
        } else if !self.vector_enabled {
            "vector_unavailable"
        } else if total == indexed {
            "current"
        } else if self.paused()
            || budget::Limits::get(tx)
                .await?
                .gate(self.pressure())
                .is_some()
        {
            "busy"
        } else {
            "pending"
        };
        let mut result = json!({"model_hash": hash, "state":state, "total":total,
                  "indexed":indexed,"missing":total-indexed});
        if let Some(manager) = self.embeddings.get() {
            result["worker"] = manager.status();
        }
        Ok(result)
    }

    pub(super) fn reserve_index(
        &self,
        project: String,
        session: String,
    ) -> Result<(mpsc::OwnedPermit<Job>, Job), Failure> {
        let sender = self
            .embeddings
            .get()
            .ok_or(Failure::Rejected("vector_unavailable"))?;
        let permit = sender
            .queue
            .clone()
            .try_reserve_owned()
            .map_err(|_| Failure::Rejected("busy"))?;
        Ok((
            permit,
            Job {
                generation: self
                    .generation()
                    .ok_or(Failure::Rejected("vector_unavailable"))?,
                project,
                session,
                query: None,
            },
        ))
    }

    pub(super) fn enqueue(&self, project: String, session: String) {
        if let Some(sender) = self.embeddings.get()
            && let Some(generation) = self.generation()
        {
            // The missing (source,model) row is also the durable backlog.
            let _ = sender.queue.try_send(Job {
                generation,
                project,
                session,
                query: None,
            });
        }
    }

    pub(super) async fn semantic(&self, q: &Search) -> ResultSet {
        let Some(sender) = self.embeddings.get() else {
            return Err(if Config::read().is_some() {
                "vector_unavailable"
            } else {
                "unconfigured"
            });
        };
        let (reply, wait) = oneshot::channel();
        sender
            .queue
            .try_send(Job {
                generation: sender.settings.borrow().model.clone().ok_or("disabled")?,
                project: q.project_id.clone(),
                session: q.session_id.clone(),
                query: Some((q.query.clone(), reply)),
            })
            .map_err(|_| "busy")?;
        timeout(Duration::from_millis(1200), wait)
            .await
            .map_err(|_| "warming")?
            .map_err(|_| OFFLINE)?
    }
}

#[derive(Deserialize)]
struct Reply {
    batch: u64,
    vectors: Vec<Vec<f32>>,
}
struct Worker {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    batch: u64,
}
impl Worker {
    async fn start(cfg: &Config) -> io::Result<Self> {
        let mut child = Command::new(&cfg.python)
            .args(["-I", "-B", "-u", "-c", include_str!("embedding.py")])
            .arg(&cfg.directory)
            .arg(&cfg.hash)
            .env_clear()
            .env("TOKENIZERS_PARALLELISM", "false")
            .env("OPENBLAS_NUM_THREADS", "1")
            .current_dir(&cfg.directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut worker = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            batch: 0,
        };
        if worker.line().await?.trim() != cfg.hash {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(worker)
    }
    async fn line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        (&mut self.output)
            .take(384 * 1024)
            .read_line(&mut line)
            .await?;
        if !line.ends_with('\n') {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(line)
    }
    async fn embed(&mut self, texts: &[&str]) -> io::Result<Vec<String>> {
        self.batch += 1;
        let mut line = json!({"batch":self.batch,"texts":texts}).to_string();
        line.push('\n');
        self.input.write_all(line.as_bytes()).await?;
        let output: Reply = serde_json::from_str(&self.line().await?)?;
        if output.batch != self.batch || output.vectors.len() != texts.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        output
            .vectors
            .into_iter()
            .map(|v| {
                let norm = v.iter().map(|n| n * n).sum::<f32>();
                if v.len() != 1024 || !(0.999..=1.001).contains(&norm) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Ok(serde_json::to_string(&v)?)
            })
            .collect()
    }
    async fn stop(mut self) {
        drop(self.input);
        if timeout(Duration::from_secs(1), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
    }
}

impl Job {
    async fn ready(&self, store: &Store) -> Result<()> {
        let mut client = store.client.lock().await;
        let tx = client.transaction().await.map_err(|_| OFFLINE)?;
        memory::authorize(&tx, &self.project, &self.session)
            .await
            .map_err(|_| "memory_denied")?;
        let limits = budget::Limits::get(&tx).await.map_err(|_| OFFLINE)?;
        if store.paused() || limits.gate(store.pressure()).is_some() {
            return Err("busy");
        }
        tx.commit().await.map_err(|_| OFFLINE)
    }

    async fn compute(&self, store: &Store, worker: &mut Worker, hash: &str) -> ResultSet {
        self.ready(store).await?;
        let (p, s) = (&self.project, &self.session);
        // Do not mix origin scopes in a document batch.
        let rows = store.client.lock().await.query(
            "SELECT id,body,sha256,session_id,visibility FROM memory_visible($1,$2) m
             WHERE NOT EXISTS(SELECT FROM memory_embedding e WHERE e.source_id=m.id AND e.model_hash=$3)
             ORDER BY session_id,visibility,published_at,id LIMIT 9", &[p,s,&hash]).await.map_err(|_|OFFLINE)?;
        if let Some(first) = rows.first() {
            let group = |r: &tokio_postgres::Row| {
                r.get::<_, &str>(3) == first.get::<_, &str>(3)
                    && r.get::<_, &str>(4) == first.get::<_, &str>(4)
            };
            let batch: Vec<_> = rows.iter().take(8).take_while(|r| group(r)).collect();
            let texts: Vec<&str> = batch.iter().map(|r| r.get(1)).collect();
            if batch
                .iter()
                .zip(&texts)
                .any(|(r, t)| r.get::<_, &str>(2) != sha256(t.as_bytes()))
            {
                return Err("integrity_error");
            }
            let vectors = worker.embed(&texts).await.map_err(|_| OFFLINE)?;
            self.ready(store).await?;
            let mut client = store.client.lock().await;
            let tx = client.transaction().await.map_err(|_| OFFLINE)?;
            for (row, vector) in batch.iter().zip(vectors) {
                tx.execute(
                    "INSERT INTO memory_embedding(source_id,model_hash,embedding)
                  SELECT id,$3,$4::text::vector FROM memory_visible($1,$2)
                  WHERE id=$5 AND sha256=$6 ON CONFLICT DO NOTHING",
                    &[
                        p,
                        s,
                        &hash,
                        &vector,
                        &row.get::<_, &str>(0),
                        &row.get::<_, &str>(2),
                    ],
                )
                .await
                .map_err(|_| OFFLINE)?;
            }
            tx.commit().await.map_err(|_| OFFLINE)?;
            if rows.len() > batch.len() {
                store.enqueue(p.clone(), s.clone())
            }
        }
        if let Some((query, reply)) = &self.query
            && !reply.is_closed()
        {
            self.ready(store).await?;
            let mut vectors = worker.embed(&[query]).await.map_err(|_| OFFLINE)?;
            return Ok((hash.to_owned(), vectors.pop().unwrap()));
        }
        Err("indexed")
    }
}

async fn supervise(
    store: Weak<Store>,
    mut settings: watch::Receiver<Settings>,
    state: watch::Sender<(&'static str, Option<u32>)>,
    mut queue: mpsc::Receiver<Job>,
) {
    loop {
        let current = {
            let settings = settings.borrow_and_update();
            if settings.model.is_none() {
                // Drain before releasing the read guard, so no work from a
                // newly enabled generation can be discarded.
                while let Ok(job) = queue.try_recv() {
                    if let Some((_, reply)) = job.query {
                        let _ = reply.send(Err("disabled"));
                    }
                }
            }
            settings.clone()
        };
        let Some(cfg) = current.model else {
            state.send_replace(("disabled", None));
            if settings.changed().await.is_err() {
                break;
            }
            continue;
        };
        state.send_replace(("stopped", None));
        let mut worker: Option<Worker> = None;
        // Cancel the old generation on a committed settings change, including
        // startup or a running inference. Reap it before starting the next.
        let changed = tokio::select! {
            biased;
            change=settings.changed() => change.is_ok(),
            ()=serve(&store,&cfg,current.idle,&state,&mut queue,&mut worker) => false,
        };
        if let Some(old) = worker.take() {
            state.send_replace(("stopping", old.child.id()));
            old.stop().await;
        }
        if !changed {
            break;
        }
    }
}

async fn serve(
    store: &Weak<Store>,
    cfg: &Config,
    idle: Duration,
    state: &watch::Sender<(&'static str, Option<u32>)>,
    queue: &mut mpsc::Receiver<Job>,
    worker: &mut Option<Worker>,
) {
    let mut retry = Instant::now();
    loop {
        let job = match timeout(idle, queue.recv()).await {
            Ok(Some(job)) => job,
            Ok(None) => break,
            Err(_) => {
                if let Some(old) = worker.take() {
                    old.stop().await;
                    state.send_replace(("stopped", None));
                }
                continue;
            }
        };
        let Some(store) = store.upgrade() else { break };
        let result = async {
            if !std::ptr::eq(job.generation.as_ref(), cfg) {
                return Err("model_changed");
            }
            job.ready(&store).await?;
            if Instant::now() < retry {
                return Err(OFFLINE);
            }
            if worker.is_none() {
                state.send_replace(("starting", None));
                *worker = Some(
                    timeout(Duration::from_secs(90), Worker::start(cfg))
                        .await
                        .map_err(|_| OFFLINE)?
                        .map_err(|_| OFFLINE)?,
                );
            }
            let active = worker.as_mut().unwrap();
            state.send_replace(("computing", active.child.id()));
            let result = timeout(
                Duration::from_secs(30),
                job.compute(&store, active, &cfg.hash),
            )
            .await
            .unwrap_or(Err(OFFLINE));
            state.send_replace(("idle", active.child.id()));
            result
        }
        .await;
        if matches!(result, Err(OFFLINE)) && Instant::now() >= retry {
            if let Some(old) = worker.take() {
                old.stop().await
            }
            state.send_replace(("failed", None));
            retry = Instant::now() + Duration::from_secs(5);
        }
        if let Some((_, reply)) = job.query {
            let _ = reply.send(result);
        }
    }
}
