// Shared by Arch Core and the exported server. Only the catalog is project data.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tokio_postgres::{Client, Transaction};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    name: String,
    pickup: String,
    menu: Vec<Product>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Product {
    id: String,
    name: String,
    label: String,
    price: i32,
    color: String,
}
fn key(v: &str) -> bool {
    (1..=48).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
impl Catalog {
    pub fn parse(text: &str) -> Option<Self> {
        let value: Self = serde_json::from_str(text).ok()?;
        let label =
            |s: &str| !s.trim().is_empty() && s.len() <= 96 && !s.chars().any(char::is_control);
        let mut ids = std::collections::HashSet::new();
        if !label(&value.name)
            || !label(&value.pickup)
            || !(1..=24).contains(&value.menu.len())
            || value.menu.iter().any(|p| {
                !label(&p.name)
                    || !label(&p.label)
                    || !key(&p.id)
                    || !ids.insert(p.id.as_str())
                    || !(1..=100000).contains(&p.price)
                    || !matches!(p.color.as_str(), "oat" | "tea" | "cocoa")
            })
        {
            return None;
        }
        Some(value)
    }
    fn quote(&self, cart: &BTreeMap<String, i32>) -> Result<(Value, i32), Error> {
        if cart.is_empty() || cart.len() > 24 {
            return Err(Error::Invalid);
        }
        let mut total = 0;
        let mut rows = Vec::new();
        for (id, qty) in cart {
            let product = self
                .menu
                .iter()
                .find(|p| &p.id == id)
                .ok_or(Error::Invalid)?;
            if !(1..=20).contains(qty) {
                return Err(Error::Invalid);
            }
            total += qty * product.price;
            rows.push(json!({"id":id,"name":product.name,"quantity":qty,"price":product.price}));
        }
        Ok((Value::Array(rows), total))
    }
}

#[derive(Debug)]
pub enum Error {
    Invalid,
    Unauthorized,
    Forbidden,
    Conflict,
    Missing,
    Busy,
    Storage,
}
impl From<tokio_postgres::Error> for Error {
    fn from(_: tokio_postgres::Error) -> Self {
        Error::Storage
    }
}
impl Error {
    pub fn response(self) -> (&'static str, Value) {
        let (status, code) = match self {
            Self::Invalid => ("422 Unprocessable Content", "invalid"),
            Self::Unauthorized => ("401 Unauthorized", "login_required"),
            Self::Forbidden => ("403 Forbidden", "forbidden"),
            Self::Conflict => ("409 Conflict", "conflict"),
            Self::Missing => ("404 Not Found", "not_found"),
            Self::Busy => ("429 Too Many Requests", "busy"),
            Self::Storage => ("503 Service Unavailable", "unavailable"),
        };
        (status, json!({"error":code}))
    }
}

pub async fn migrate(client: &mut Client, scope: &str) -> Result<(), Error> {
    let tx = client.transaction().await?;
    tx.batch_execute("SET LOCAL lock_timeout='750ms'; SELECT pg_advisory_xact_lock(390022);")
        .await?;
    tx.batch_execute(include_str!("schema.sql")).await?;
    tx.execute(
        "INSERT INTO shop_schema VALUES(true,0,$1) ON CONFLICT DO NOTHING",
        &[&scope],
    )
    .await?;
    let row = tx
        .query_one("SELECT version,scope FROM shop_schema", &[])
        .await?;
    if !(0..=2).contains(&row.get::<_, i32>(0)) || row.get::<_, String>(1) != scope {
        return Err(Error::Conflict);
    }
    tx.batch_execute(include_str!("migration.sql")).await?;
    tx.commit().await?;
    Ok(())
}

pub fn random() -> String {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).expect("OS randomness");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum User {
    Customer,
    Guest,
    Manager,
}
impl User {
    fn name(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Guest => "guest",
            Self::Manager => "manager",
        }
    }
}
struct Pass {
    user: User,
    expires: Instant,
}
pub struct Service {
    catalog: Catalog,
    db: Mutex<Client>,
    tickets: Mutex<HashMap<String, Pass>>,
    sessions: Mutex<HashMap<String, Pass>>,
    access: Vec<(String, User)>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    code: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    nonce: String,
    cart: BTreeMap<String, i32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    id: i64,
    revision: i32,
    state: String,
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_json::from_str(text).map_err(|_| Error::Invalid)
}
fn transition(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("pending", "preparing" | "cancelled") | ("preparing", "ready") | ("ready", "completed")
    )
}

async fn history(tx: &Transaction<'_>, id: i64, user: User) -> Result<(), Error> {
    tx.execute(
        "INSERT INTO shop_history(order_id,revision,actor,state)
        SELECT id,revision,$2,state FROM shop_order WHERE id=$1",
        &[&id, &user.name()],
    )
    .await?;
    Ok(())
}

impl Service {
    pub fn new(catalog: Catalog, client: Client, access: Vec<(String, User)>) -> Self {
        Self {
            catalog,
            db: Mutex::new(client),
            access,
            tickets: Mutex::default(),
            sessions: Mutex::default(),
        }
    }
    pub async fn health(&self) -> Result<(), Error> {
        self.db.lock().await.query_one("SELECT 1", &[]).await?;
        Ok(())
    }
    pub async fn ticket(&self, user: User) -> Result<String, Error> {
        let mut map = self.tickets.lock().await;
        let now = Instant::now();
        map.retain(|_, p| p.expires > now);
        if map.len() >= 32 {
            return Err(Error::Busy);
        }
        let code = random();
        map.insert(
            code.clone(),
            Pass {
                user,
                expires: now + Duration::from_secs(60),
            },
        );
        Ok(code)
    }
    async fn login(&self, code: String) -> Result<Value, Error> {
        let now = Instant::now();
        let user = self
            .tickets
            .lock()
            .await
            .remove(&code)
            .filter(|p| p.expires > now)
            .map(|p| p.user)
            .or_else(|| {
                self.access
                    .iter()
                    .find(|(k, _)| k == &code)
                    .map(|(_, u)| *u)
            })
            .ok_or(Error::Unauthorized)?;
        let mut sessions = self.sessions.lock().await;
        sessions.retain(|_, p| p.expires > now);
        if sessions.len() >= 64 {
            return Err(Error::Busy);
        }
        let token = random();
        sessions.insert(
            token.clone(),
            Pass {
                user,
                expires: now + Duration::from_secs(900),
            },
        );
        Ok(json!({"token":token,"account":user.name()}))
    }
    pub async fn dispatch(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: &str,
    ) -> Result<Value, Error> {
        if (method, path) == ("POST", "api/login") {
            return self.login(parse::<Login>(body)?.code).await;
        }
        let user = self
            .sessions
            .lock()
            .await
            .get(token)
            .filter(|p| p.expires > Instant::now())
            .map(|p| p.user)
            .ok_or(Error::Unauthorized)?;
        match (method, path) {
            ("POST", "api/logout") => {
                self.sessions.lock().await.remove(token);
                Ok(json!({"ok":true}))
            }
            ("GET", "api/menu") => Ok(json!(self.catalog)),
            ("GET", "api/orders") => {
                let orders: Value = self
                    .db
                    .lock()
                    .await
                    .query_one(
                        "SELECT coalesce(jsonb_agg(to_jsonb(q) ORDER BY q.id DESC),'[]'::jsonb)
                    FROM (SELECT id,buyer,items,total,state,revision,created_at FROM shop_order
                    WHERE $1 OR buyer=$2 ORDER BY id DESC LIMIT 50) q",
                        &[&(user == User::Manager), &user.name()],
                    )
                    .await?
                    .get(0);
                Ok(json!({"orders":orders}))
            }
            ("POST", "api/orders") => {
                if user == User::Manager {
                    return Err(Error::Forbidden);
                }
                let order: Order = parse(body)?;
                if !key(&order.nonce) || order.nonce.len() < 12 {
                    return Err(Error::Invalid);
                }
                let (items, total) = self.catalog.quote(&order.cart)?;
                let cart = json!(order.cart);
                let mut db = self.db.lock().await;
                let tx = db.transaction().await?;
                let inserted = tx
                    .query_opt(
                        "INSERT INTO shop_order(buyer,nonce,cart,items,total)
                    VALUES($1,$2,$3,$4,$5) ON CONFLICT(buyer,nonce) DO NOTHING RETURNING id",
                        &[&user.name(), &order.nonce, &cart, &items, &total],
                    )
                    .await?;
                if let Some(row) = inserted {
                    history(&tx, row.get(0), user).await?;
                }
                let row = tx
                    .query_opt(
                        "SELECT id,total FROM shop_order WHERE buyer=$1 AND nonce=$2 AND cart=$3",
                        &[&user.name(), &order.nonce, &cart],
                    )
                    .await?
                    .ok_or(Error::Conflict)?;
                let result = json!({"id":row.get::<_,i64>(0),"total":row.get::<_,i32>(1)});
                tx.commit().await?;
                Ok(result)
            }
            ("POST", "api/status") => {
                if user != User::Manager {
                    return Err(Error::Forbidden);
                }
                let m: Move = parse(body)?;
                let mut db = self.db.lock().await;
                let tx = db.transaction().await?;
                let row = tx
                    .query_opt(
                        "SELECT state,revision FROM shop_order WHERE id=$1 FOR UPDATE",
                        &[&m.id],
                    )
                    .await?
                    .ok_or(Error::Missing)?;
                if m.revision != row.get::<_, i32>(1) || !transition(row.get(0), &m.state) {
                    return Err(Error::Conflict);
                }
                tx.execute(
                    "UPDATE shop_order SET state=$2,revision=revision+1 WHERE id=$1",
                    &[&m.id, &m.state],
                )
                .await?;
                history(&tx, m.id, user).await?;
                tx.commit().await?;
                Ok(json!({"id":m.id,"revision":m.revision+1,"state":m.state}))
            }
            _ => Err(Error::Missing),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_rules() {
        let source = r#"{"name":"Test","pickup":"Here","menu":[
          {"id":"latte","name":"Latte","label":"L","price":130,"color":"oat"},
          {"id":"tea","name":"Tea","label":"T","price":120,"color":"tea"}
        ]}"#;
        let menu = Catalog::parse(source).unwrap();
        assert_eq!(
            menu.quote(&BTreeMap::from([("latte".into(), 1), ("tea".into(), 1)]))
                .unwrap()
                .1,
            250
        );
        assert!(menu.quote(&BTreeMap::from([("latte".into(), -1)])).is_err());
        assert!(Catalog::parse(&source.replace("latte", "tea")).is_none());
        assert!(!transition("pending", "completed"));
        assert!(!transition("cancelled", "ready"));
    }
}
