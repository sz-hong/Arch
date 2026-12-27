//! Shared local application lifecycle, credential provisioning and HTTP transport.
#[path = "../../../../examples/orders/src/api.rs"]
pub(super) mod api;
#[path = "../../../../examples/orders/src/http.rs"]
pub(super) mod http;
use super::{Failure, Store, Transaction, backend, bundle, connect, sha256, workspace};
mod order_checks;
use Failure::Rejected;
use api::{Catalog, Service, User};
use arch_runtime::{Operation, workspace::text_ok};
pub(super) use order_checks::order_suite;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::watch,
    time::{Instant, timeout},
};
use tokio_postgres::{Client, Config};

const STALE: Failure = Rejected("orders_stale");
const INVALID: Failure = Rejected("invalid_request");
const TTL: Duration = Duration::from_secs(600);
pub(super) type Sessions = HashMap<String, Arc<Session>>;

enum App {
    Orders(Service),
    Backend(backend::Service),
}

pub(super) struct Session {
    deployment: String,
    key: String,
    project: String,
    head: String,
    id: String,
    address: String,
    route: String,
    expires: Instant,
    quit: watch::Sender<bool>,
    service: App,
}

impl Session {
    fn status(&self) -> Value {
        let version = match &self.service {
            App::Orders(_) => 2,
            App::Backend(s) => s.version,
        };
        let mut state = json!({"running":true,"head":self.head,"session_id":self.id,"schema":version,
            "url":format!("http://{}{}",self.address,self.route),
            "remaining":self.expires.saturating_duration_since(Instant::now()).as_secs()});
        if let App::Backend(s) = &self.service {
            state["roles"] = json!(
                s.schema
                    .grants
                    .iter()
                    .map(|g| &g.role)
                    .collect::<std::collections::BTreeSet<_>>()
            );
        }
        state
    }
    async fn validate(&self, store: &Store, tx: &Transaction<'_>) -> Result<(), Failure> {
        if *self.quit.borrow() || self.expires <= Instant::now() || store.paused() {
            return Err(STALE);
        }
        if super::deployment::required(tx, &self.project).await?.0 != self.deployment {
            return Err(STALE);
        }
        bundle::current(tx, &self.project, &self.head).await
    }
    async fn event(&self, tx: &Transaction<'_>, kind: &str, reason: &str) -> Result<(), Failure> {
        let mut data =
            json!({"project_id":self.project,"oid":self.head,"web_id":self.id,"reason":reason});
        let kind = if let App::Backend(service) = &self.service {
            data["version"] = json!(service.version);
            match kind {
                "build.orders_started" => "build.backend_started",
                "build.orders_ticket" => "build.backend_token",
                _ => "build.backend_stopped",
            }
        } else {
            kind
        };
        tx.query_one("SELECT append_event($1,$2)", &[&kind, &data])
            .await?;
        Ok(())
    }
    async fn respond(&self, core: &Store, request: http::Request) -> Result<http::Reply, Failure> {
        // Serialize eligibility with Owner saves, suspension, manual stop and pause.
        // Read/write the socket outside this critical section.
        let mut db = core.client.lock().await;
        let tx = db.transaction().await?;
        self.validate(core, &tx).await?;
        Ok(match &self.service {
            App::Orders(service) => http::respond(service, request).await,
            App::Backend(service) => {
                let Some(path) = request.resource.strip_prefix("api/") else {
                    return Ok(http::Reply::error(api::Error::Missing));
                };
                let body = (request.method == "POST").then_some(request.body.as_str());
                match service.dispatch(&request.token, path, body).await {
                    Ok(v) => http::Reply::json(v),
                    Err(e) => http::Reply::error(e),
                }
            }
        })
    }
}
impl Store {
    fn admin_config(&self) -> Result<Config, Failure> {
        let mut config = Config::new();
        let admin_key = zeroize::Zeroizing::new(
            std::fs::read(self.root.join("database.key")).map_err(|_| Failure::Database)?,
        );
        config
            .host(&self.pg_endpoint.0)
            .port(self.pg_endpoint.1)
            .user("arch_admin")
            .dbname("postgres")
            .password(&*admin_key);
        Ok(config)
    }
    async fn backend_plan(
        &self,
        project: &str,
        head: &str,
        source: &str,
        name: &str,
    ) -> Result<backend::Plan, Failure> {
        let schema = serde_json::from_str(source).map_err(|_| Rejected("invalid_backend"))?;
        let mut cfg = self.admin_config()?;
        let admin = connect(&cfg).await.map_err(|_| Failure::Database)?;
        let existing = if admin
            .query_opt("SELECT FROM pg_database WHERE datname=$1", &[&name])
            .await?
            .is_some()
        {
            Some(
                connect(cfg.dbname(name))
                    .await
                    .map_err(|_| Failure::Database)?,
            )
        } else {
            None
        };
        backend::Plan::build(existing.as_ref(), project, head, schema).await
    }
    async fn provision(
        &self,
        project: &str,
        name: &str,
        plan: Option<&backend::Plan>,
    ) -> Result<Client, Failure> {
        // Names use a fixed prefix and a project digest. No workspace strings
        // are used as database identifiers, usernames or passwords.
        let mut config = self.admin_config()?;
        let admin = connect(&config).await.map_err(|_| Failure::Database)?;
        if admin
            .query_opt("SELECT 1 FROM pg_database WHERE datname=$1", &[&name])
            .await?
            .is_none()
        {
            admin
                .batch_execute(&format!("CREATE DATABASE {name} TEMPLATE template0"))
                .await?;
        }
        let password = api::random();
        let existing=admin.query_opt("SELECT NOT (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)
            FROM pg_roles WHERE rolname=$1",&[&name]).await?;
        let action = match existing {
            None => "CREATE",
            Some(row) if row.get::<_, bool>(0) => "ALTER",
            Some(_) => return Err(Failure::Database),
        };
        admin
            .batch_execute(&format!(
                "REVOKE ALL ON DATABASE {name} FROM PUBLIC;
          {action} ROLE {name} LOGIN PASSWORD '{password}' CONNECTION LIMIT 2;
          GRANT CONNECT ON DATABASE {name} TO {name}"
            ))
            .await?;
        drop(admin);
        let mut migration = connect(config.dbname(name))
            .await
            .map_err(|_| Failure::Database)?;
        migration
            .batch_execute("REVOKE CREATE ON SCHEMA public FROM PUBLIC")
            .await?;
        if let Some(plan) = plan {
            plan.install(&mut migration, name, project).await?;
        } else {
            api::migrate(&mut migration, project)
                .await
                .map_err(|_| Rejected("orders_migration"))?;
            migration
                .batch_execute(&format!(
                    "GRANT USAGE ON SCHEMA public TO {name};
            GRANT SELECT,INSERT ON shop_history,shop_order TO {name};
            GRANT UPDATE(state,revision) ON shop_order TO {name};
            GRANT USAGE ON SEQUENCE shop_order_id_seq TO {name}"
                ))
                .await?;
        }
        drop(migration);
        let db = connect(config.user(name).password(password))
            .await
            .map_err(|_| Failure::Database)?;
        db.batch_execute("SET statement_timeout='1200ms'; SET lock_timeout='500ms'")
            .await?;
        Ok(db)
    }

    pub(super) async fn local_service(self: &Arc<Self>, op: Operation) -> Result<Value, Failure> {
        if let Operation::DesignBackend { project_id, input } = &op {
            let mut db = self.client.lock().await;
            let tx = db.transaction().await?;
            workspace::head(&tx, project_id, true).await?;
            super::deployment::postgres(&tx, project_id).await?;
            return arch_runtime::backend::design(input).map_err(Rejected);
        }
        let p = match &op {
            Operation::PlanBackend { project_id, .. }
            | Operation::StartBackend { project_id, .. }
            | Operation::StopBackend { project_id, .. }
            | Operation::BackendStatus { project_id }
            | Operation::BackendToken { project_id, .. }
            | Operation::BackendCall { project_id, .. }
            | Operation::StartOrders { project_id, .. }
            | Operation::OrdersStatus { project_id }
            | Operation::StopOrders { project_id, .. }
            | Operation::OrderTicket { project_id, .. } => project_id.clone(),
            _ => return Err(INVALID),
        };
        let mut db = self.client.lock().await;
        let tx = db.transaction().await?;
        let backend = !matches!(
            &op,
            Operation::StartOrders { .. }
                | Operation::StopOrders { .. }
                | Operation::OrdersStatus { .. }
                | Operation::OrderTicket { .. }
        );
        let prefix = if backend {
            "arch_backend_"
        } else {
            "arch_orders_"
        };
        let key = format!("{prefix}{}", &sha256(p.as_bytes())[..32]);
        let mut sessions = self.apps.lock().await;
        if let Operation::StopOrders { session_id, .. }
        | Operation::StopBackend { session_id, .. } = &op
        {
            let s = sessions
                .get(&key)
                .filter(|s| s.id == *session_id)
                .ok_or(STALE)?;
            s.event(&tx, "build.orders_stopped", "owner").await?;
            tx.commit().await?;
            s.quit.send_replace(true);
            sessions.remove(&key);
            self.changed.send_replace(());
            return Ok(json!({"running":false}));
        }
        if let Some(s) = sessions.get(&key) {
            if s.validate(self, &tx).await.is_err() {
                s.quit.send_replace(true);
                if matches!(
                    op,
                    Operation::OrdersStatus { .. } | Operation::BackendStatus { .. }
                ) {
                    return Ok(json!({"running":false}));
                }
                return Err(STALE);
            }
            if let App::Backend(service) = &s.service {
                match &op {
                    Operation::BackendToken {
                        session_id, role, ..
                    } if *session_id == s.id => {
                        let token = service.token(role).await?;
                        s.event(&tx, "build.orders_ticket", role).await?;
                        tx.commit().await?;
                        self.changed.send_replace(());
                        return Ok(token);
                    }
                    Operation::BackendCall {
                        session_id,
                        token,
                        path,
                        body,
                        ..
                    } if *session_id == s.id => {
                        let body = body.as_ref().map(Value::to_string);
                        return service
                            .dispatch(token, path, body.as_deref())
                            .await
                            .map_err(|e| {
                                Rejected(match e {
                                    api::Error::Unauthorized => "backend_token",
                                    api::Error::Forbidden => "backend_forbidden",
                                    api::Error::Conflict => "backend_conflict",
                                    api::Error::Missing => "not_found",
                                    api::Error::Invalid => "backend_input",
                                    _ => "storage_error",
                                })
                            });
                    }
                    Operation::BackendStatus { .. } => return Ok(s.status()),
                    Operation::PlanBackend { .. } | Operation::StartBackend { .. } => {
                        return Err(Rejected("backend_running"));
                    }
                    _ => return Err(STALE),
                }
            }
            if let Operation::OrderTicket {
                session_id,
                account,
                ..
            } = &op
            {
                if s.id != *session_id {
                    return Err(STALE);
                }
                let user = match account.as_str() {
                    "customer" => User::Customer,
                    "guest" => User::Guest,
                    "manager" => User::Manager,
                    _ => return Err(INVALID),
                };
                let App::Orders(service) = &s.service else {
                    return Err(STALE);
                };
                let code = service.ticket(user).await.map_err(|_| Rejected("busy"))?;
                s.event(&tx, "build.orders_ticket", account).await?;
                tx.commit().await?;
                self.changed.send_replace(());
                return Ok(json!({"code":code}));
            }
            if let Operation::StartOrders { head, .. } = &op
                && s.head != *head
            {
                return Err(STALE);
            }
            return Ok(s.status());
        }
        if matches!(
            op,
            Operation::OrdersStatus { .. } | Operation::BackendStatus { .. }
        ) {
            return Ok(json!({"running":false}));
        }
        let (head, approval) = match op {
            Operation::StartOrders { head, .. } | Operation::PlanBackend { head, .. } => {
                (head, None)
            }
            Operation::StartBackend { head, approval, .. } => (head, Some(approval)),
            _ => return Err(STALE),
        };
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if sessions.len() >= 3 && (!backend || approval.is_some()) {
            return Err(Rejected("orders_limit"));
        }
        if !self.research_slot_available(&tx).await? {
            return Err(Rejected("busy"));
        }
        bundle::current(&tx, &p, &head).await?;
        let deployment = super::deployment::postgres(&tx, &p).await?;
        let source = workspace::repo(&tx, &self.root, &p, false)
            .await?
            .read(&head, if backend { "backend.json" } else { "shop.json" })
            .await?;
        text_ok(&source).map_err(Rejected)?;
        let plan = if backend {
            let plan = self
                .backend_plan(&p, &format!("{head}:{deployment}"), &source, &key)
                .await?;
            let Some(approval) = approval else {
                return Ok(plan.preview());
            };
            plan.check(&approval)?;
            Some(plan)
        } else {
            None
        };
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| Rejected("web_unavailable"))?;
        let address = listener
            .local_addr()
            .map_err(|_| Rejected("web_unavailable"))?
            .to_string();
        let service = match plan {
            Some(plan) => {
                let db = self.provision(&p, &key, Some(&plan)).await?;
                App::Backend(plan.service(db))
            }
            None => {
                let catalog = Catalog::parse(&source).ok_or(Rejected("invalid_catalog"))?;
                App::Orders(Service::new(
                    catalog,
                    self.provision(&p, &key, None).await?,
                    vec![],
                ))
            }
        };
        let s = Arc::new(Session {
            project: p.clone(),
            head,
            id: workspace::uid(&tx).await?,
            address,
            route: format!("/{}/", api::random()),
            expires: Instant::now() + TTL,
            service,
            deployment,
            key: key.clone(),
            quit: watch::channel(false).0,
        });
        s.event(&tx, "build.orders_started", "owner").await?;
        tx.commit().await?;
        sessions.insert(key, s.clone());
        self.changed.send_replace(());
        tokio::spawn(serve(
            Arc::downgrade(self),
            listener,
            s.clone(),
            self.stop_product.subscribe(),
            self.changes(),
        ));
        Ok(s.status())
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
                if next.is_err(){break "interrupted"}
                let mut db=core.client.lock().await;
                let Ok(tx)=db.transaction().await else{break "storage_error"};
                if s.validate(&core,&tx).await.is_err(){break "stale"}
            }
            _=tasks.join_next(),if !tasks.is_empty()=>{}
            incoming=listener.accept(),if tasks.len()<6=>{
                let Ok((mut socket,_))=incoming else{break "io"};
                let Some(core)=store.upgrade() else{return};
                let app=s.clone();
                tasks.spawn(async move{
                    let _=timeout(Duration::from_secs(5),async{
                        let reply=if let Some(req)=http::read(&mut socket,&app.address,&app.route).await{
                            app.respond(&core,req).await.unwrap_or_else(|_|http::Reply::error(api::Error::Missing))
                        }else{http::Reply::error(api::Error::Missing)};
                        reply.send(&mut socket).await;
                    }).await;
                });
            }
        }
    };
    drop(listener);
    s.quit.send_replace(true);
    tasks.shutdown().await;
    if let Some(core) = store.upgrade() {
        let mut db = core.client.lock().await;
        let mut sessions = core.apps.lock().await;
        if sessions.get(&s.key).is_some_and(|v| v.id == s.id) {
            sessions.remove(&s.key);
            if let Ok(tx) = db.transaction().await
                && s.event(&tx, "build.orders_stopped", reason).await.is_ok()
                && tx.commit().await.is_ok()
            {
                core.changed.send_replace(());
            }
        }
    }
}
