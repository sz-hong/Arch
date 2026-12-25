//! The listener and approved snapshot live only in Core. Never serve project HTML,
//! workspace paths, arbitrary scripts, cookies, or secrets from the IPC session.
use super::{
    Bundle, Failure, Operation, ProjectBuild, Store, Transaction, Value, check_preview, current,
    json, prepare, sha256, text_ok, workspace,
};
use Failure::Rejected;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, watch},
    time::{Instant, timeout},
};

const TTL: Duration = Duration::from_secs(600);
const LIMIT: usize = 4;
const UNAVAILABLE: Failure = Rejected("web_unavailable");
const STALE: Failure = Rejected("web_stale");
pub(in crate::postgres) type Sessions = HashMap<String, Arc<Session>>;

pub(in crate::postgres) struct Session {
    id: String,
    address: String,
    route: String,
    build: ProjectBuild,
    report: String,
    snapshot: Bundle,
    expires: Instant,
    quit: watch::Sender<bool>,
    logs: Mutex<VecDeque<Value>>,
}

impl Session {
    async fn status(&self) -> Value {
        json!({"running":true,"session_id":self.id,"head":self.build.head,"report_id":self.report,
        "url":format!("http://{}{}",self.address,self.route),"runtime":self.snapshot.manifest.runtime,
        "modules":self.snapshot.manifest.modules.len(),"dependencies":self.snapshot.manifest.dependencies.len(),
        "remaining":self.expires.saturating_duration_since(Instant::now()).as_secs(),"logs":*self.logs.lock().await})
    }
    async fn validate(&self, tx: &Transaction<'_>) -> Result<(), Failure> {
        if *self.quit.borrow() || Instant::now() >= self.expires {
            return Err(STALE);
        }
        current(tx, &self.build.project_id, &self.build.head).await?;
        check_preview(tx, &self.build, &self.report, &self.snapshot.digest).await
    }
    async fn event(&self, tx: &Transaction<'_>, kind: &str, reason: &str) -> Result<(), Failure> {
        let data = json!({"project_id":self.build.project_id,"oid":self.build.head,"report_id":self.report,
          "web_id":self.id,"runtime":self.snapshot.manifest.runtime,"reason":reason});
        tx.query_one("SELECT append_event($1,$2)", &[&kind, &data])
            .await?;
        Ok(())
    }
    async fn invoke(&self, store: &Store, input: &str) -> Result<Value, Failure> {
        text_ok(input).map_err(Rejected)?;
        let value: Value = serde_json::from_str(input).map_err(|_| Rejected("invalid_request"))?;
        if !value.is_object() {
            return Err(Rejected("invalid_request"));
        }
        text_ok(&value.to_string()).map_err(Rejected)?;
        let mut db = store.client.lock().await;
        let tx = db.transaction().await?;
        self.validate(&tx).await?;
        let _slot = store
            .product_slot
            .try_lock()
            .map_err(|_| Rejected("busy"))?;
        if !store.research_slot_available(&tx).await? {
            return Err(Rejected("busy"));
        }
        let stop = store.stop_product.subscribe();
        let data = self.snapshot.input(Some(value))?;
        tx.commit().await?;
        drop(db);
        let reply = self.snapshot.execute(&data, stop.clone()).await;
        let mut db = store.client.lock().await;
        let tx = db.transaction().await?;
        self.validate(&tx).await?;
        if stop.has_changed().unwrap_or(true) || !store.research_slot_available(&tx).await? {
            return Err(STALE);
        }
        self.snapshot.result(reply, true)
    }
}

impl Store {
    pub(in crate::postgres) async fn preview_service(
        self: &Arc<Self>,
        op: Operation,
    ) -> Result<Value, Failure> {
        let project = match &op {
            Operation::StartWeb { project_id, .. }
            | Operation::WebStatus { project_id }
            | Operation::StopWeb { project_id, .. } => project_id.clone(),
            _ => return Err(super::INVALID),
        };
        let mut db = self.client.lock().await;
        let tx = db.transaction().await?;
        let mut sessions = self.web.lock().await;
        if let Operation::StopWeb { session_id, .. } = &op {
            let s = sessions
                .get(&project)
                .filter(|s| s.id == *session_id)
                .ok_or(STALE)?;
            s.event(&tx, "build.web_stopped", "owner").await?;
            tx.commit().await?;
            s.quit.send_replace(true);
            sessions.remove(&project);
            self.changed.send_replace(());
            return Ok(json!({"running":false}));
        }
        if let Some(s) = sessions.get(&project) {
            if !self.paused() && s.validate(&tx).await.is_ok() {
                if let Operation::StartWeb {
                    head, report_id, ..
                } = &op
                    && (*head != s.build.head || *report_id != s.report)
                {
                    return Err(STALE);
                }
                return Ok(s.status().await);
            }
            s.quit.send_replace(true);
            if matches!(op, Operation::StartWeb { .. }) {
                return Err(STALE);
            }
            return Ok(json!({"running":false}));
        }
        let Operation::StartWeb {
            head, report_id, ..
        } = op
        else {
            return Ok(json!({"running":false}));
        };
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if sessions.len() >= LIMIT {
            return Err(Rejected("web_limit"));
        }
        let build = ProjectBuild {
            project_id: project.clone(),
            head,
            changes: vec![],
            plan: None,
        };
        current(&tx, &project, &build.head).await?;
        let snapshot = prepare(&tx, &self.root, &build).await?;
        if snapshot.frontend() {
            return Err(super::INVALID);
        }
        check_preview(&tx, &build, &report_id, &snapshot.digest).await?;
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| UNAVAILABLE)?;
        let address = listener.local_addr().map_err(|_| UNAVAILABLE)?.to_string();
        let token = sha256(workspace::uid(&tx).await?.as_bytes());
        let session = Arc::new(Session {
            id: workspace::uid(&tx).await?,
            address,
            route: format!("/{token}/"),
            build,
            report: report_id,
            snapshot,
            expires: Instant::now() + TTL,
            quit: watch::channel(false).0,
            logs: Mutex::default(),
        });
        session.event(&tx, "build.web_started", "owner").await?;
        tx.commit().await?;
        sessions.insert(project, session.clone());
        self.changed.send_replace(());
        tokio::spawn(serve(
            Arc::downgrade(self),
            listener,
            session.clone(),
            self.stop_product.subscribe(),
            self.changes(),
        ));
        Ok(session.status().await)
    }
}

async fn serve(
    store: Weak<Store>,
    listener: TcpListener,
    s: Arc<Session>,
    mut stop: watch::Receiver<()>,
    mut changes: watch::Receiver<()>,
) {
    let mut quit = s.quit.subscribe();
    let mut tasks = tokio::task::JoinSet::new();
    let reason = loop {
        if *quit.borrow() {
            break "stopped";
        }
        tokio::select! {
            biased;
            _=quit.changed()=>break "stopped",
            _=stop.changed()=>break "interrupted",
            _=tokio::time::sleep_until(s.expires)=>break "expired",
            next=changes.changed()=>{
                let Some(core)=store.upgrade() else{return};
                if next.is_err()||core.paused(){break "interrupted"}
                let mut db=core.client.lock().await;
                let Ok(tx)=db.transaction().await else{break "storage_error"};
                if s.validate(&tx).await.is_err(){break "stale"}
            }
            _=tasks.join_next(),if !tasks.is_empty()=>{}
            result=listener.accept(),if tasks.len()<4=>{
                let Ok((socket,_))=result else{break "io"};
                let Some(core)=store.upgrade() else{return};
                let session=s.clone();
                tasks.spawn(async move{let _=timeout(Duration::from_secs(7),respond(socket,&core,&session)).await;});
            }
        }
    };
    drop(listener);
    s.quit.send_replace(true);
    tasks.shutdown().await;
    if let Some(core) = store.upgrade() {
        let mut db = core.client.lock().await;
        let mut sessions = core.web.lock().await;
        if sessions
            .get(&s.build.project_id)
            .is_some_and(|v| v.id == s.id)
        {
            sessions.remove(&s.build.project_id);
            if let Ok(tx) = db.transaction().await
                && s.event(&tx, "build.web_stopped", reason).await.is_ok()
                && tx.commit().await.is_ok()
            {
                core.changed.send_replace(());
            }
        }
    }
}

struct Request {
    resource: String,
    body: String,
}

async fn receive(socket: &mut TcpStream, s: &Session) -> Option<Request> {
    let mut raw = [0u8; 16384];
    let mut n = 0;
    let (end, len, resource) = loop {
        let read = socket.read(&mut raw[n..]).await.ok()?;
        if read == 0 {
            return None;
        }
        n += read;
        let mut headers = [httparse::EMPTY_HEADER; 40];
        let mut req = httparse::Request::new(&mut headers);
        let httparse::Status::Complete(end) = req.parse(&raw[..n]).ok()? else {
            if n >= 8192 {
                return None;
            }
            continue;
        };
        if end > 8192 || req.version != Some(1) {
            return None;
        }
        let mut fields = HashMap::new();
        for h in req.headers.iter() {
            if fields
                .insert(
                    h.name.to_ascii_lowercase(),
                    std::str::from_utf8(h.value).ok()?,
                )
                .is_some()
            {
                return None;
            }
        }
        if fields.get("host") != Some(&s.address.as_str())
            || fields.contains_key("transfer-encoding")
            || fields.contains_key("expect")
        {
            return None;
        }
        let resource = req.path?.strip_prefix(&s.route)?;
        let len = fields
            .get("content-length")
            .copied()
            .unwrap_or("0")
            .parse::<usize>()
            .ok()?;
        match (req.method?, resource) {
            ("GET", "" | "app.js" | "config") if len == 0 => {}
            ("POST", "run")
                if (1..=8192).contains(&len)
                    && fields.get("content-type") == Some(&"application/json")
                    && fields.get("origin").copied()
                        == Some(format!("http://{}", s.address).as_str()) => {}
            _ => return None,
        }
        break (end, len, resource.to_owned());
    };
    if n > end + len {
        return None;
    }
    socket.read_exact(&mut raw[n..end + len]).await.ok()?;
    let body = std::str::from_utf8(&raw[end..end + len]).ok()?.to_owned();
    Some(Request { resource, body })
}

async fn respond(mut socket: TcpStream, core: &Store, s: &Session) {
    let req = timeout(Duration::from_secs(2), receive(&mut socket, s))
        .await
        .ok()
        .flatten();
    let json_type = "application/json";
    let (status, mime, content) = match req {
        Some(r) if r.resource.is_empty() => (
            "200 OK",
            "text/html",
            include_str!("preview.html").to_owned(),
        ),
        Some(r) if r.resource == "app.js" => (
            "200 OK",
            "text/javascript",
            include_str!("preview.js").to_owned(),
        ),
        Some(r) if r.resource == "config" => (
            "200 OK",
            json_type,
            json!({"web":s.snapshot.manifest.web,"runtime":s.snapshot.manifest.runtime})
                .to_string(),
        ),
        Some(r) => {
            let start = Instant::now();
            let (status, body) = match s.invoke(core, &r.body).await {
                Ok(result) => ("200 OK", result),
                Err(Rejected("busy")) => ("429 Too Many Requests", json!({"error":"busy"})),
                Err(_) => (
                    "422 Unprocessable Content",
                    json!({"error":"preview_failed"}),
                ),
            };
            let mut logs = s.logs.lock().await;
            if logs.len() >= 16 {
                logs.pop_front();
            }
            logs.push_back(
                json!({"status":status,"elapsed_ms":start.elapsed().as_millis() as u64}),
            );
            (status, json_type, body.to_string())
        }
        None => ("404 Not Found", json_type, "{}".to_owned()),
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors http://127.0.0.1:* http://localhost:* tauri://localhost http://tauri.localhost\r\n\r\n",
        content.len()
    );
    if socket.write_all(header.as_bytes()).await.is_ok() {
        let _ = socket.write_all(content.as_bytes()).await;
    }
}
