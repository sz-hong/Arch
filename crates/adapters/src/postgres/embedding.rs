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
    sync::{mpsc, oneshot},
    time::{Instant, timeout},
};

pub(super) type ResultSet = Result<(String, String), &'static str>;
type Result<T, E = &'static str> = std::result::Result<T, E>;
const OFFLINE: &str = "worker_unavailable";

pub(super) struct Job {
    project: String,
    session: String,
    query: Option<(String, oneshot::Sender<ResultSet>)>,
}
struct Config {
    python: PathBuf,
    directory: PathBuf,
    hash: String,
    idle: Duration,
}
impl Config {
    fn read() -> Option<Self> {
        let python = PathBuf::from(env::var_os("ARCH_EMBED_PYTHON")?);
        let directory = PathBuf::from(env::var_os("ARCH_BGE_M3_DIR")?);
        let hash = env::var("ARCH_BGE_M3_SHA256").ok()?;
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

impl Store {
    pub fn start_embeddings(self: &Arc<Self>) {
        if !self.vector_enabled {
            return;
        }
        if let Some(config) = Config::read() {
            self.embeddings.get_or_init(|| {
                let (send, receive) = mpsc::channel(8);
                tokio::spawn(supervise(Arc::downgrade(self), config, receive));
                send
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
        let hash = Config::read().map(|cfg| cfg.hash);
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
        let state = if hash.is_none() {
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
        Ok(json!({"model_hash": hash, "state":state, "total":total,
                  "indexed":indexed,"missing":total-indexed}))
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
            .clone()
            .try_reserve_owned()
            .map_err(|_| Failure::Rejected("busy"))?;
        Ok((
            permit,
            Job {
                project,
                session,
                query: None,
            },
        ))
    }

    pub(super) fn enqueue(&self, project: String, session: String) {
        if let Some(sender) = self.embeddings.get() {
            // The missing (source,model) row is also the durable backlog.
            let _ = sender.try_send(Job {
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
            .try_send(Job {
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

async fn supervise(store: Weak<Store>, cfg: Config, mut queue: mpsc::Receiver<Job>) {
    let mut worker: Option<Worker> = None;
    let mut retry = Instant::now();
    loop {
        let job = match timeout(cfg.idle, queue.recv()).await {
            Ok(Some(job)) => job,
            Ok(None) => break,
            Err(_) => {
                if let Some(old) = worker.take() {
                    old.stop().await
                }
                continue;
            }
        };
        let Some(store) = store.upgrade() else { break };
        let result = async {
            job.ready(&store).await?;
            if Instant::now() < retry {
                return Err(OFFLINE);
            }
            if worker.is_none() {
                worker = Some(
                    timeout(Duration::from_secs(90), Worker::start(&cfg))
                        .await
                        .map_err(|_| OFFLINE)?
                        .map_err(|_| OFFLINE)?,
                );
            }
            timeout(
                Duration::from_secs(30),
                job.compute(&store, worker.as_mut().unwrap(), &cfg.hash),
            )
            .await
            .unwrap_or(Err(OFFLINE))
        }
        .await;
        if matches!(result, Err(OFFLINE)) && Instant::now() >= retry {
            if let Some(old) = worker.take() {
                old.stop().await
            }
            retry = Instant::now() + Duration::from_secs(5);
        }
        if let Some((_, reply)) = job.query {
            let _ = reply.send(result);
        }
    }
    if let Some(old) = worker {
        old.stop().await
    }
}
