//! Validated workspace declarations -> scoped PostgreSQL tables and CRUD routes.
use super::{
    Failure,
    Failure::Rejected,
    local_app::api::{self, Error},
    sha256,
};
use arch_runtime::backend::{Field, Model, Schema};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tokio_postgres::{Client, GenericClient, Transaction, error::SqlState};

const INCOMPATIBLE: Failure = Rejected("backend_destructive");
const STALE: Failure = Rejected("backend_stale");
pub(super) struct Plan {
    pub schema: Schema,
    version: i32,
    previous: Option<Schema>,
    approval: String,
    changes: Vec<String>,
}
async fn history(db: &impl GenericClient, project: &str) -> Result<(i32, Option<Schema>), Failure> {
    if !db
        .query_one(
            "SELECT to_regclass('public.arch_manifest') IS NOT NULL",
            &[],
        )
        .await?
        .get::<_, bool>(0)
    {
        return Ok((0, None));
    }
    let row = db
        .query_one(
            "SELECT version,body,project FROM arch_manifest ORDER BY version DESC LIMIT 1",
            &[],
        )
        .await?;
    if row.get::<_, String>(2) != project {
        return Err(STALE);
    }
    let schema: Schema = serde_json::from_value(row.get(1)).map_err(|_| STALE)?;
    schema.validate().map_err(|_| STALE)?;
    Ok((row.get(0), Some(schema)))
}
fn column(f: &Field) -> String {
    let ty = match f.kind.as_str() {
        "text" => "varchar(512)".into(),
        "integer" => "integer".into(),
        "boolean" => "boolean".into(),
        "ref" => format!(
            "integer REFERENCES m_{}(id) ON DELETE RESTRICT",
            f.target.as_ref().unwrap()
        ),
        _ => unreachable!(),
    };
    format!(
        r#""{}" {ty} {}"#,
        f.name,
        if f.required { "NOT NULL" } else { "" }
    )
}
fn ddl(old: Option<&Schema>, new: &Schema) -> Result<Vec<String>, Failure> {
    let mut sql = vec![];
    if let Some(s) = old {
        for prev in &s.models {
            let current = new
                .models
                .iter()
                .find(|m| m.name == prev.name)
                .ok_or(INCOMPATIBLE)?;
            if !prev.fields.iter().all(|f| current.fields.contains(f)) {
                return Err(INCOMPATIBLE);
            }
        }
    }
    for m in &new.models {
        if let Some(prev) = old.and_then(|s| s.models.iter().find(|p| p.name == m.name)) {
            for f in m.fields.iter().filter(|f| !prev.fields.contains(f)) {
                if f.required {
                    return Err(INCOMPATIBLE);
                }
                sql.push(format!("ALTER TABLE m_{} ADD COLUMN {}", m.name, column(f)))
            }
        } else {
            let fields = m.fields.iter().map(column).collect::<Vec<_>>().join(", ");
            sql.push(format!("CREATE TABLE m_{} (id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY, revision integer NOT NULL DEFAULT 1, {fields})",m.name));
        }
    }
    Ok(sql)
}
impl Plan {
    pub async fn build(
        db: Option<&Client>,
        project: &str,
        head: &str,
        schema: Schema,
    ) -> Result<Self, Failure> {
        schema.validate().map_err(Rejected)?;
        let (version, previous) = match db {
            Some(db) => history(db, project).await?,
            None => (0, None),
        };
        let changes = ddl(previous.as_ref(), &schema)?;
        let approval = sha256(
            json!([
                "backend-v1",
                project,
                head,
                version,
                previous,
                schema,
                changes
            ])
            .to_string()
            .as_bytes(),
        );
        Ok(Self {
            schema,
            version,
            previous,
            approval,
            changes,
        })
    }
    fn next(&self) -> i32 {
        self.version + i32::from(self.previous.as_ref() != Some(&self.schema))
    }
    pub fn preview(&self) -> Value {
        json!({"schema":self.schema,"version":self.version,"next":self.next(),"sql":self.changes,
            "previous_grants":self.previous.as_ref().map(|s|s.grants.as_slice()).unwrap_or_default(),"approval":self.approval})
    }
    pub fn check(&self, approval: &str) -> Result<(), Failure> {
        if approval != self.approval {
            return Err(STALE);
        }
        Ok(())
    }
    pub async fn install(&self, db: &mut Client, role: &str, project: &str) -> Result<(), Failure> {
        let tx = db.transaction().await?;
        tx.batch_execute("SET LOCAL lock_timeout='750ms'; SET LOCAL statement_timeout='2s'; SELECT pg_advisory_xact_lock(400024)").await?;
        let (version, prior) = history(&tx, project).await?;
        if version != self.version || prior != self.previous {
            return Err(STALE);
        }
        if version == 0 {
            tx.batch_execute("CREATE TABLE arch_manifest(version integer PRIMARY KEY,project text NOT NULL,body jsonb NOT NULL,approval text NOT NULL,at timestamptz NOT NULL DEFAULT now())").await?;
        }
        for sql in &self.changes {
            tx.batch_execute(sql).await?
        }
        if self.next() != self.version {
            tx.execute(
                "INSERT INTO arch_manifest(version,project,body,approval) VALUES($1,$2,$3,$4)",
                &[&self.next(), &project, &json!(self.schema), &self.approval],
            )
            .await?;
        }
        for m in &self.schema.models {
            tx.batch_execute(&format!(
                "GRANT SELECT,INSERT,UPDATE,DELETE ON m_{} TO {role}",
                m.name
            ))
            .await?;
        }
        // Test the actual application privileges before committing any DDL.
        tx.batch_execute(&format!("SAVEPOINT smoke; SET LOCAL ROLE {role}"))
            .await?;
        smoke(&tx, &self.schema)
            .await
            .map_err(|_| Rejected("backend_check"))?;
        tx.batch_execute("ROLLBACK TO SAVEPOINT smoke").await?;
        tx.commit().await?;
        Ok(())
    }
    pub fn service(self, db: Client) -> Service {
        Service {
            version: self.next(),
            schema: self.schema,
            db,
            tokens: Mutex::default(),
        }
    }
}

pub(super) struct Service {
    pub version: i32,
    pub schema: Schema,
    db: Client,
    tokens: Mutex<HashMap<String, (String, Instant)>>,
}
impl Service {
    pub async fn token(&self, role: &str) -> Result<Value, Failure> {
        if !self.schema.grants.iter().any(|g| g.role == role) {
            return Err(Rejected("backend_forbidden"));
        }
        let mut tokens = self.tokens.lock().await;
        let now = Instant::now();
        tokens.retain(|_, (_, expires)| *expires > now);
        if tokens.len() >= 64 {
            return Err(Rejected("busy"));
        }
        let token = api::random();
        tokens.insert(token.clone(), (role.into(), now + Duration::from_secs(600)));
        Ok(json!({"token":token}))
    }
    pub async fn dispatch(
        &self,
        token: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<Value, Error> {
        let role = self
            .tokens
            .lock()
            .await
            .get(token)
            .filter(|(_, expires)| *expires > Instant::now())
            .map(|(role, _)| role.clone())
            .ok_or(Error::Unauthorized)?;
        if path == "schema" && body.is_none() {
            return Ok(
                json!({"version":self.version,"role":role,"models":self.schema.models.iter().filter(|m| self.schema.access(&role,&m.name).is_some()).collect::<Vec<_>>(),
            "grants":self.schema.grants.iter().filter(|g|g.role==role).collect::<Vec<_>>()}),
            );
        }
        let mut parts = path.split('/');
        let name = parts.next().ok_or(Error::Missing)?;
        let access = self.schema.access(&role, name).ok_or(Error::Forbidden)?;
        let m = self
            .schema
            .models
            .iter()
            .find(|m| m.name == name)
            .ok_or(Error::Missing)?;
        let id = parts
            .next()
            .map(|s| {
                s.parse::<i32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(Error::Invalid)
            })
            .transpose()?;
        let suffix = parts.next();
        if parts.next().is_some() {
            return Err(Error::Missing);
        }
        match (id, suffix, body) {
            (None, None, None) => {
                let sql = format!("SELECT to_jsonb(t.*) FROM m_{name} t ORDER BY id DESC LIMIT 50");
                let rows = self
                    .db
                    .query(&sql, &[])
                    .await?
                    .into_iter()
                    .map(|r| r.get::<_, Value>(0))
                    .collect::<Vec<_>>();
                Ok(json!({"rows":rows}))
            }
            (Some(id), None, None) => get(&self.db, m, id).await,
            (_, _, Some(_)) if access == "read" => Err(Error::Forbidden),
            (id, None, Some(data)) => write(&self.db, m, id, &payload(data)?, false).await,
            (Some(id), Some("delete"), Some(data)) => {
                if access != "manage" {
                    return Err(Error::Forbidden);
                }
                let v = payload(data)?;
                if v.as_object().is_none_or(|o| o.len() != 1) {
                    return Err(Error::Invalid);
                }
                remove(&self.db, m, id, revision(&v)?).await
            }
            _ => Err(Error::Missing),
        }
    }
}
fn payload(s: &str) -> Result<Value, Error> {
    if s.len() > 8192 {
        return Err(Error::Invalid);
    }
    serde_json::from_str(s).map_err(|_| Error::Invalid)
}
fn revision(v: &Value) -> Result<i32, Error> {
    v["revision"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(Error::Invalid)
}
fn db_error(e: tokio_postgres::Error) -> Error {
    if e.code() == Some(&SqlState::FOREIGN_KEY_VIOLATION) {
        Error::Conflict
    } else {
        Error::Storage
    }
}
async fn get(db: &impl GenericClient, m: &Model, id: i32) -> Result<Value, Error> {
    let sql = format!("SELECT to_jsonb(t.*) FROM m_{} t WHERE id=$1", m.name);
    Ok(db
        .query_opt(&sql, &[&id])
        .await?
        .ok_or(Error::Missing)?
        .get(0))
}
async fn remove(db: &impl GenericClient, m: &Model, id: i32, rev: i32) -> Result<Value, Error> {
    let sql = format!("DELETE FROM m_{} WHERE id=$1 AND revision=$2", m.name);
    if db.execute(&sql, &[&id, &rev]).await.map_err(db_error)? != 1 {
        return Err(Error::Conflict);
    }
    Ok(json!({"deleted":id}))
}
async fn write(
    db: &impl GenericClient,
    m: &Model,
    id: Option<i32>,
    v: &Value,
    test: bool,
) -> Result<Value, Error> {
    let obj = v.as_object().ok_or(Error::Invalid)?;
    if obj
        .keys()
        .any(|k| !(id.is_some() && k == "revision" || m.fields.iter().any(|f| &f.name == k)))
    {
        return Err(Error::Invalid);
    }
    let mut names = vec![];
    let mut values = vec![];
    for f in &m.fields {
        let key = &f.name;
        let x = &v[key];
        let valid = match f.kind.as_str() {
            "text" => x.as_str().is_some_and(|s| {
                s.len() <= 512 && !s.contains('\0') && (!f.required || !s.trim().is_empty())
            }),
            "integer" => x.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
            "boolean" => x.is_boolean(),
            "ref" => x
                .as_i64()
                .is_some_and(|n| (1..=i32::MAX as i64).contains(&n) || (test && n == -1)),
            _ => false,
        };
        if !valid && (f.required || !x.is_null()) {
            return Err(Error::Invalid);
        }
        let ty = match f.kind.as_str() {
            "text" => "text",
            "boolean" => "boolean",
            _ => "integer",
        };
        names.push(format!(r#""{key}""#));
        values.push(format!("($1::jsonb->>'{key}')::{ty}"));
    }
    let table = format!("m_{}", m.name);
    let row = if let Some(id) = id {
        let sets = names
            .iter()
            .zip(values)
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "UPDATE {table} AS t SET {sets},revision=revision+1 WHERE id=$2 AND revision=$3 RETURNING to_jsonb(t.*)"
        );
        db.query_opt(&sql, &[v, &id, &revision(v)?]).await
    } else {
        let (col, extra, prefix) = if test {
            ("id,", "OVERRIDING SYSTEM VALUE", "-1,")
        } else {
            ("", "", "")
        };
        let sql = format!(
            "INSERT INTO {table} AS t ({col}{}) {extra} VALUES({prefix}{}) RETURNING to_jsonb(t.*)",
            names.join(","),
            values.join(",")
        );
        db.query_opt(&sql, &[v]).await
    };
    Ok(row.map_err(db_error)?.ok_or(Error::Conflict)?.get(0))
}

async fn smoke(db: &Transaction<'_>, schema: &Schema) -> Result<(), Error> {
    for m in &schema.models {
        let mut v = json!({});
        for f in &m.fields {
            v[&f.name] = match f.kind.as_str() {
                "text" => json!("sample"),
                "integer" => json!(1),
                "boolean" => json!(true),
                _ => json!(-1),
            }
        }
        let saved = write(db, m, None, &v, true).await?;
        if saved != get(db, m, -1).await? {
            return Err(Error::Storage);
        }
        v["revision"] = json!(1);
        if write(db, m, Some(-1), &v, true).await?["revision"] != 2 {
            return Err(Error::Storage);
        }
    }
    for m in schema.models.iter().rev() {
        remove(db, m, -1, 2).await?;
    }
    Ok(())
}
