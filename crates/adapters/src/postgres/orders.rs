//! Fixed full-stack template. The project supplies only a checked shop.json.
//! No project SQL, JavaScript, config files or credentials enter the host.
#[path = "../../../../examples/orders/src/api.rs"]
mod api;
#[path = "../../../../examples/orders/src/http.rs"]
pub(super) mod http;
use super::{Failure, Store, Transaction, bundle, connect, sha256, workspace};
use Failure::Rejected;
use api::{Catalog, Service, User};
use arch_runtime::{Operation, workspace::text_ok};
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

pub(super) struct Session {
    project: String,
    head: String,
    id: String,
    address: String,
    route: String,
    expires: Instant,
    quit: watch::Sender<bool>,
    service: Service,
}

impl Session {
    fn status(&self) -> Value {
        json!({"running":true,"head":self.head,"session_id":self.id,"schema":2,
            "url":format!("http://{}{}",self.address,self.route),
            "remaining":self.expires.saturating_duration_since(Instant::now()).as_secs()})
    }
    async fn validate(&self, store: &Store, tx: &Transaction<'_>) -> Result<(), Failure> {
        if *self.quit.borrow() || self.expires <= Instant::now() || store.paused() {
            return Err(STALE);
        }
        bundle::current(tx, &self.project, &self.head).await
    }
    async fn event(&self, tx: &Transaction<'_>, kind: &str, reason: &str) -> Result<(), Failure> {
        let data =
            json!({"project_id":self.project,"oid":self.head,"web_id":self.id,"reason":reason});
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
        Ok(http::respond(&self.service, request).await)
    }
}
impl Store {
    async fn orders_db(&self, project: &str) -> Result<Client, Failure> {
        // Identifiers contain a constant prefix and hex only. A separate login
        // without DDL privileges is used for every application's HTTP queries.
        let name = format!("arch_orders_{}", &sha256(project.as_bytes())[..32]);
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
        let mut migration = connect(config.dbname(&name))
            .await
            .map_err(|_| Failure::Database)?;
        migration
            .batch_execute("REVOKE CREATE ON SCHEMA public FROM PUBLIC")
            .await?;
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
        drop(migration);
        let db = connect(config.user(&name).password(password))
            .await
            .map_err(|_| Failure::Database)?;
        db.batch_execute("SET statement_timeout='1200ms'; SET lock_timeout='500ms'")
            .await?;
        Ok(db)
    }

    pub(super) async fn order_service(self: &Arc<Self>, op: Operation) -> Result<Value, Failure> {
        let p = match &op {
            Operation::StartOrders { project_id, .. }
            | Operation::OrdersStatus { project_id }
            | Operation::StopOrders { project_id, .. }
            | Operation::OrderTicket { project_id, .. } => project_id.clone(),
            _ => return Err(INVALID),
        };
        let mut db = self.client.lock().await;
        let tx = db.transaction().await?;
        let mut sessions = self.orders.lock().await;
        if let Operation::StopOrders { session_id, .. } = &op {
            let s = sessions
                .get(&p)
                .filter(|s| s.id == *session_id)
                .ok_or(STALE)?;
            s.event(&tx, "build.orders_stopped", "owner").await?;
            tx.commit().await?;
            s.quit.send_replace(true);
            sessions.remove(&p);
            self.changed.send_replace(());
            return Ok(json!({"running":false}));
        }
        if let Some(s) = sessions.get(&p) {
            if s.validate(self, &tx).await.is_err() {
                s.quit.send_replace(true);
                if matches!(op, Operation::OrdersStatus { .. }) {
                    return Ok(json!({"running":false}));
                }
                return Err(STALE);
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
                let code = s.service.ticket(user).await.map_err(|_| Rejected("busy"))?;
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
        if matches!(op, Operation::OrdersStatus { .. }) {
            return Ok(json!({"running":false}));
        }
        let Operation::StartOrders { head, .. } = op else {
            return Err(STALE);
        };
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if sessions.len() >= 3 {
            return Err(Rejected("orders_limit"));
        }
        if !self.research_slot_available(&tx).await? {
            return Err(Rejected("busy"));
        }
        bundle::current(&tx, &p, &head).await?;
        let source = workspace::repo(&tx, &self.root, &p, false)
            .await?
            .read(&head, "shop.json")
            .await?;
        text_ok(&source).map_err(Rejected)?;
        let catalog = Catalog::parse(&source).ok_or(Rejected("invalid_catalog"))?;
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| Rejected("web_unavailable"))?;
        let address = listener
            .local_addr()
            .map_err(|_| Rejected("web_unavailable"))?
            .to_string();
        let client = self.orders_db(&p).await?;
        let s = Arc::new(Session {
            project: p.clone(),
            head,
            id: workspace::uid(&tx).await?,
            address,
            route: format!("/{}/", api::random()),
            expires: Instant::now() + TTL,
            service: Service::new(catalog, client, vec![]),
            quit: watch::channel(false).0,
        });
        s.event(&tx, "build.orders_started", "owner").await?;
        tx.commit().await?;
        sessions.insert(p, s.clone());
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
        let mut sessions = core.orders.lock().await;
        if sessions.get(&s.project).is_some_and(|v| v.id == s.id) {
            sessions.remove(&s.project);
            if let Ok(tx) = db.transaction().await
                && s.event(&tx, "build.orders_stopped", reason).await.is_ok()
                && tx.commit().await.is_ok()
            {
                core.changed.send_replace(());
            }
        }
    }
}
