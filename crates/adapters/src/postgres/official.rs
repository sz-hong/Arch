//! Reviewed local guidance and immutable upstream fingerprints. Network bytes never
//! become instructions, authored memory, skill bodies or MCP registrations.
use super::{Failure, Failure::Rejected, Store, deployment, memory, sha256, skills};
use arch_runtime::{
    memory::{Link, Publication, Relation, Visibility},
    official::Change,
    skills::Binding,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};
use tokio_postgres::Transaction;

const DENIED: Failure = Rejected("official_denied");
const STALE: Failure = Rejected("official_stale");
const INVALID: Failure = Rejected("invalid_request");

#[derive(Deserialize, Serialize)]
struct Source {
    key: String,
    provider: String,
    kind: String,
    title: String,
    url: String,
    version: String,
    sha256: String,
    marker: String,
    guide: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skills: Vec<IndexEntry>,
}
// Discard URLs, descriptions and any supplied commands at the deserialization boundary.
#[derive(Deserialize, Serialize)]
struct IndexEntry {
    name: String,
    #[serde(rename = "type")]
    format: String,
    digest: String,
}

#[derive(Deserialize)]
struct Index {
    #[serde(rename = "$schema")]
    schema: String,
    skills: Vec<IndexEntry>,
}

static SOURCES: LazyLock<Vec<Source>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../official.json")).expect("built-in official catalog")
});

fn source(key: &str) -> Result<&'static Source, Failure> {
    SOURCES.iter().find(|c| c.key == key).ok_or(INVALID)
}

impl Source {
    fn baseline(&self) -> Value {
        json!({"digest":self.sha256,"version":self.version,"compatible":true,"deprecated":false,"origin":"builtin","skills":self.skills})
    }

    fn index(&self, body: &str) -> Result<Value, &'static str> {
        let data: Index = serde_json::from_str(body).map_err(|_| "format")?;
        if data.schema != self.marker || !(1..=128).contains(&data.skills.len()) {
            return Err("format");
        }
        let mut seen = std::collections::HashSet::new();
        for item in &data.skills {
            let name = &item.name;
            if !matches!(item.format.as_str(), "skill-md" | "archive")
                || !(1..=64).contains(&name.len())
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || name.starts_with('-')
                || name.ends_with('-')
                || name.contains("--")
                || !seen.insert(name)
                || !item
                    .digest
                    .strip_prefix("sha256:")
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("format");
            }
        }
        Ok(
            json!({"digest":sha256(body.as_bytes()),"version":self.version,"skills":data.skills,"compatible":true,"deprecated":false,"origin":"remote"}),
        )
    }

    fn inspect(&self, body: &str) -> Value {
        let version = if self.kind == "skill" {
            body.lines()
                .take(30)
                .filter_map(|s| s.trim().strip_prefix("version:"))
                .map(|s| s.trim().trim_matches(['"', '\'']))
                .find(|v| {
                    v.len() <= 24
                        && v.split('.').count() == 3
                        && v.split('.').all(|n| n.parse::<u32>().is_ok())
                })
                .unwrap_or("")
        } else if body.contains(&self.marker) {
            &self.version
        } else {
            ""
        };
        let deprecated = body.lines().any(|line| {
            let t = line.trim().to_ascii_lowercase();
            t == "deprecated: true"
                || t.starts_with("sunset:")
                || (t.starts_with('#')
                    && ["deprecated", "deprecation", "sunset", "retirement"]
                        .iter()
                        .any(|w| t.contains(w)))
        });
        json!({"digest":sha256(body.as_bytes()),"version":version,"compatible":body.contains(&self.marker),"deprecated":deprecated,"origin":"remote"})
    }

    async fn fetch(&self) -> Result<Value, &'static str> {
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| "network")?;
        let mut response = client.get(&self.url).send().await.map_err(|_| "network")?;
        if response.status() != reqwest::StatusCode::OK {
            return Err("http");
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "network")? {
            if bytes.len() + chunk.len() > 1024 * 1024 {
                return Err("size");
            }
            bytes.extend_from_slice(&chunk);
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| "format")?;
        if text.trim().is_empty() {
            return Err("format");
        }
        if self.kind == "index" {
            self.index(text)
        } else {
            Ok(self.inspect(text))
        }
    }
}

async fn latest(tx: &Transaction<'_>, p: &str, c: &Source) -> Result<Value, Failure> {
    Ok(tx
        .query_opt(
            "SELECT state || jsonb_build_object('revision',revision,'at',recorded_at)
        FROM official_log WHERE project_id=$1 AND source_key=$2 ORDER BY revision DESC LIMIT 1",
            &[&p, &c.key],
        )
        .await?
        .map_or_else(
            || json!({"revision":0,"snapshot":c.baseline()}),
            |r| r.get(0),
        ))
}

async fn roster(tx: &Transaction<'_>, p: &str) -> Result<Vec<Value>, Failure> {
    Ok(tx.query("SELECT jsonb_build_object('session_id',s.id,'agent_id',s.agent_id,'name',e.name,
        'department',d.name,'department_id',d.id,'template',d.template)
        FROM live_session s JOIN employee e ON e.agent_id=s.agent_id JOIN department d ON d.id=s.department_id
        WHERE s.project_id=$1 AND d.template IN ('research','qa','engineering','devops')
        ORDER BY e.is_lead DESC,s.id",&[&p]).await?.iter().map(|r|r.get(0)).collect())
}

pub(super) async fn list(tx: &Transaction<'_>, p: &str) -> Result<Value, Failure> {
    let archived: bool = tx
        .query_opt(
            "SELECT archived_at IS NOT NULL FROM project WHERE id=$1",
            &[&p],
        )
        .await?
        .ok_or(DENIED)?
        .get(0);
    let targets = deployment::state(tx, p).await?["current"]["targets"].clone();
    let mut items = Vec::new();
    for c in SOURCES.iter() {
        let state = latest(tx, p, c).await?;
        let matched = targets.as_object().is_some_and(|t| {
            t.values()
                .any(|v| v.as_str().is_some_and(|s| s.starts_with(&c.provider)))
        });
        items.push(json!({"entry":c,"state":state,"matched":matched}));
    }
    items.sort_by_key(|i| i["matched"] != true);
    let grants:Vec<Value>=tx.query("SELECT jsonb_build_object('key',g.source_key,'digest',g.digest,'department',d.name,'department_id',d.id,
        'session_id',g.session_id,'name',e.name,'source_id',g.source_id,'evidence_id',g.evidence_id,'binding_id',g.binding_id,
        'expires_at',b.expires_at,'bound',b.binding_id IS NOT NULL AND b.revoked_at IS NULL AND v.disabled_at IS NULL AND b.expires_at>now() AND l.id IS NOT NULL,
        'visible',m.revoked_at IS NULL AND o.revoked_at IS NULL AND NOT EXISTS(SELECT FROM memory_source n WHERE n.supersedes IN (m.id,o.id)))
        FROM official_grant g JOIN department d ON d.id=g.department_id JOIN session s ON s.id=g.session_id JOIN employee e ON e.agent_id=s.agent_id
        JOIN memory_source m ON m.id=g.source_id JOIN memory_source o ON o.id=g.evidence_id
        LEFT JOIN live_session l ON l.id=g.session_id LEFT JOIN skill_binding b ON b.binding_id=g.binding_id
        LEFT JOIN skill_version v ON v.skill_id=g.skill_id
        WHERE g.project_id=$1 AND g.revoked_at IS NULL ORDER BY g.created_at DESC",&[&p]).await?.iter().map(|r|r.get(0)).collect();
    let history:Vec<Value>=tx.query("SELECT jsonb_build_object('key',source_key,'revision',revision,'action',state->'action',
        'digest',state#>'{snapshot,digest}','version',state#>'{snapshot,version}','at',recorded_at,'error',state->'error','alert',state->'alert')
        FROM official_log WHERE project_id=$1 ORDER BY revision DESC LIMIT 30",&[&p]).await?.iter().map(|r|r.get(0)).collect();
    Ok(
        json!({"items":items,"team":roster(tx,p).await?,"grants":grants,"history":history,"archived":archived}),
    )
}

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str, Failure> {
    v[k].as_str().ok_or(INVALID)
}

async fn review(
    tx: &Transaction<'_>,
    c: &Source,
    r: &Change,
    snap: &Value,
) -> Result<Value, Failure> {
    if c.kind == "index" || snap["compatible"] != true || snap["deprecated"] != false {
        return Err(Rejected("official_blocked"));
    }
    let team = roster(tx, &r.project_id).await?;
    let target = team
        .iter()
        .find(|v| {
            v["session_id"] == r.session_id
                && matches!(v["template"].as_str(), Some("engineering" | "devops"))
        })
        .ok_or(DENIED)?;
    let reviewer = |role: &str| {
        team.iter()
            .find(|v| v["template"] == role)
            .ok_or(Rejected("official_staff"))
    };
    let author = reviewer("research")?;
    let qa = reviewer("qa")?;
    if author["agent_id"] == qa["agent_id"] {
        return Err(DENIED);
    }
    let digest = field(snap, "digest")?;
    let title = &c.title;
    let text = format!("Arch 工作指引 · {title}\n{}", c.guide);
    let evidence = format!(
        "官方來源 · {title}\n{}\n指引依據 SHA-256 {}\n比對版本 SHA-256 {digest}",
        c.url, c.sha256
    );
    let markdown = if c.kind == "skill" {
        let name = sha256(
            format!("{}:{}:{}:{}", r.project_id, r.session_id, c.key, r.revision).as_bytes(),
        );
        let doc = format!(
            "---\nname: arch-{}-{}\nversion: 1.0.0\ndescription: Arch 工作指引 · {title}\n---\n{text}\n",
            c.key,
            &name[..16]
        );
        let parsed = arch_runtime::skills::parse(&doc).ok_or(DENIED)?;
        if !parsed.tools.is_empty() || parsed.body.trim() != text {
            return Err(DENIED);
        }
        Some(doc)
    } else {
        None
    };
    for body in [&text, &evidence] {
        if body.len() > 1024 || arch_runtime::context::sensitive(body) {
            return Err(DENIED);
        }
    }
    let mut proof = json!({"author":author,"qa":qa,"target":target,"text":text,"evidence":evidence,
        "markdown":markdown,"digest":digest,"revision":r.revision,"version":snap["version"],"tools":[]});
    proof["approval"] = json!(sha256(proof.to_string().as_bytes()));
    Ok(proof)
}

async fn publish(tx: &Transaction<'_>, r: &Change, proof: &Value) -> Result<Value, Failure> {
    let p = &r.project_id;
    let s = &r.session_id;
    let department = field(&proof["target"], "department_id")?;
    if tx.query_opt("SELECT FROM official_grant WHERE project_id=$1 AND source_key=$2 AND department_id=$3 AND revoked_at IS NULL",&[p,&r.key,&department]).await?.is_some(){
        return Err(Rejected("official_exists"))
    }
    let doc = |text: String, links| Publication {
        project_id: p.clone(),
        session_id: s.clone(),
        text,
        links,
        visibility: Visibility::Department,
        run_id: None,
        supersedes: None,
        confirm_company_share: false,
    };
    let evidence = memory::publish(tx, doc(field(proof, "evidence")?.into(), vec![])).await?;
    let eid = field(&evidence, "source_id")?;
    let guide = memory::publish(
        tx,
        doc(
            field(proof, "text")?.into(),
            vec![Link {
                target_id: eid.into(),
                relation: Relation::Related,
            }],
        ),
    )
    .await?;
    let id = field(&guide, "source_id")?;
    let mut skill = None;
    let mut binding = None;
    if let Some(body) = proof["markdown"].as_str() {
        let installed = skills::install(tx, body).await?;
        let sid = field(&installed, "skill_id")?.to_string();
        let bound = skills::bind(
            tx,
            Binding {
                project_id: p.clone(),
                session_id: s.clone(),
                skill_id: sid.clone(),
                grant_ids: vec![],
                ttl_seconds: 86400,
            },
        )
        .await?;
        skill = Some(sid);
        binding = Some(field(&bound, "binding_id")?.to_string());
    }
    tx.execute("INSERT INTO official_grant(project_id,source_key,department_id,session_id,digest,source_id,evidence_id,skill_id,binding_id)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",&[p,&r.key,&department,s,&proof["digest"].as_str(),&id,&eid,&skill,&binding]).await?;
    Ok(
        json!({"source_id":id,"evidence_id":eid,"skill_id":skill,"binding_id":binding,"department_id":department,
        "approval":r.approval,"reviewers":[proof["author"]["session_id"],proof["qa"]["session_id"]]}),
    )
}

async fn withdraw(tx: &Transaction<'_>, r: &Change) -> Result<Value, Failure> {
    let row=tx.query_opt("UPDATE official_grant SET revoked_at=now() WHERE project_id=$1 AND source_key=$2 AND session_id=$3 AND revoked_at IS NULL
        RETURNING source_id,evidence_id,skill_id,binding_id,department_id",&[&r.project_id,&r.key,&r.session_id]).await?.ok_or(DENIED)?;
    let (id, eid): (&str, &str) = (row.get(0), row.get(1));
    tx.execute(
        "UPDATE memory_source SET revoked_at=now() WHERE id IN ($1,$2) AND revoked_at IS NULL",
        &[&id, &eid],
    )
    .await?;
    if let Some(skill) = row.get::<_, Option<&str>>(2) {
        tx.execute(
            "UPDATE skill_binding SET revoked_at=now() WHERE skill_id=$1 AND revoked_at IS NULL",
            &[&skill],
        )
        .await?;
        tx.execute(
            "UPDATE skill_version SET disabled_at=now() WHERE skill_id=$1 AND disabled_at IS NULL",
            &[&skill],
        )
        .await?;
    }
    Ok(
        json!({"withdrawn":id,"binding_id":row.get::<_,Option<&str>>(3),"department_id":row.get::<_,&str>(4)}),
    )
}

async fn record(tx: &Transaction<'_>, mut v: Value) -> Result<Value, Failure> {
    let rev:i64=tx.query_one("INSERT INTO official_log(project_id,source_key,state) VALUES($1,$2,$3) RETURNING revision",&[&v["project_id"].as_str(),&v["key"].as_str(),&v]).await?.get(0);
    v["revision"] = json!(rev);
    Ok(v)
}

pub(super) async fn change(
    tx: &Transaction<'_>,
    store: &Store,
    mut r: Change,
) -> Result<Value, Failure> {
    let c = source(&r.key)?;
    let last = latest(tx, &r.project_id, c).await?;
    if last["revision"] != r.revision || last["pending"] == true {
        return Err(STALE);
    }
    if r.action != "withdraw" {
        if store.paused() {
            return Err(Rejected("paused"));
        }
        if tx.query_opt("SELECT FROM project p WHERE id=$1 AND archived_at IS NULL AND NOT EXISTS (SELECT FROM operations_current WHERE project_id=p.id AND suspended)",&[&r.project_id]).await?.is_none(){return Err(DENIED)}
    }
    let snap = &last["snapshot"];
    let mut state = json!({"project_id":r.project_id,"key":r.key,"action":r.action,"snapshot":snap,"session_id":r.session_id,"pending":false});
    match r.action.as_str() {
        "sync" if r.session_id.is_empty() && r.approval.is_empty() => {
            state["pending"] = json!(true)
        }
        "withdraw" if r.approval.is_empty() => state
            .as_object_mut()
            .unwrap()
            .extend(withdraw(tx, &r).await?.as_object().unwrap().clone()),
        "review" if r.approval.is_empty() => {
            state["review"] = review(tx, c, &r, snap).await?;
        }
        "publish" if last["action"] == "review" && last["review"]["approval"] == r.approval => {
            r.revision = last["review"]["revision"].as_i64().ok_or(STALE)?;
            let proof = review(tx, c, &r, snap).await?;
            if proof != last["review"] {
                return Err(STALE);
            }
            state
                .as_object_mut()
                .unwrap()
                .extend(publish(tx, &r, &proof).await?.as_object().unwrap().clone());
        }
        "publish" => return Err(STALE),
        _ => return Err(INVALID),
    }
    record(tx, state).await
}

pub(super) async fn sync(
    store: Arc<Store>,
    mut v: Value,
    mut stop: tokio::sync::watch::Receiver<()>,
) -> Result<(), Failure> {
    let c = source(field(&v, "key")?)?;
    let result = tokio::select! {
        biased;
        _=stop.changed()=>Err("interrupted"),
        res=c.fetch()=>res,
    };
    let mut client = store.client.lock().await;
    let tx = client.transaction().await?;
    if latest(&tx, field(&v, "project_id")?, c).await?["revision"] != v["revision"] {
        return Err(STALE);
    }
    v["pending"] = json!(false);
    v["action"] = json!("checked");
    match result {
        Ok(snapshot) => {
            v["alert"] = json!(
                snapshot["digest"] != v["snapshot"]["digest"]
                    || snapshot["compatible"] != true
                    || snapshot["deprecated"] == true
            );
            v["snapshot"] = snapshot;
        }
        Err(e) => {
            v["error"] = json!(e);
            v["alert"] = json!(true)
        }
    }
    v = record(&tx, v).await?;
    tx.query_one(
        "SELECT append_event('official.synced',$1)",
        &[&json!({"result":v})],
    )
    .await?;
    tx.commit().await?;
    store.changed.send_replace(());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_never_follows_remote_links() {
        let c = source("render-index").ok().unwrap();
        let item = json!({"name":"render-demo","type":"skill-md","digest":format!("sha256:{}","a".repeat(64)),"url":"https://example.invalid","description":"UNTRUSTED"});
        let mut data = json!({"$schema":c.marker,"skills":[item]});
        let result = c.index(&data.to_string()).unwrap();
        assert_eq!(result["skills"][0]["name"], "render-demo");
        assert!(result["skills"][0].get("url").is_none());
        assert!(!result.to_string().contains("UNTRUSTED"));
        data["skills"] = json!([item, item]);
        assert!(c.index(&data.to_string()).is_err());
        data["skills"] = json!([item]);
        data["skills"][0]["name"] = json!("../evil");
        assert!(c.index(&data.to_string()).is_err());
    }

    #[test]
    fn catalog_is_pinned_and_does_not_import_remote_instructions() {
        let mut keys = std::collections::HashSet::new();
        for c in SOURCES.iter() {
            assert!(keys.insert(&c.key));
            let u = reqwest::Url::parse(&c.url).unwrap();
            assert_eq!(u.scheme(), "https");
            assert!(matches!(
                u.host_str(),
                Some(
                    "render.com"
                        | "vercel.com"
                        | "developers.cloudflare.com"
                        | "raw.githubusercontent.com"
                )
            ));
            assert!(u.query().is_none() && u.username().is_empty() && u.password().is_none());
            assert!(c.sha256.len() == 64 && c.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            let state = c.inspect(&format!(
                "{}\n## Deprecation\nUNTRUSTED\nversion: 2.0.1",
                c.marker
            ));
            assert_eq!(state["compatible"], true);
            assert_eq!(state["deprecated"], true);
            assert_ne!(state["digest"], c.sha256);
            assert!(!state.to_string().contains("UNTRUSTED"));
            assert_eq!(c.inspect("version: 7.0.0\nunknown")["compatible"], false);
        }
    }
}
