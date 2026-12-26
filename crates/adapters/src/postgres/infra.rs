//! Project-scoped infrastructure. Persist the intent before any external effect.
mod provider;
use super::{Failure, Failure::Rejected, Store, bundle, cloud, deployment, sha256, workspace};
use crate::vault;
use arch_runtime::infra::{Request, account, repository};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio_postgres::Transaction;

const INVALID: Failure = Rejected("invalid_infra");
const STALE: Failure = Rejected("cloud_stale");
const INTERRUPTED: Failure = Rejected("infra_interrupted");

fn resource(p: &str, env: &str, service: &str, target: &str) -> String {
    let hash = sha256(format!("{p}/{service}/{target}").as_bytes());
    format!("arch-{}-{env}", &hash[..16])
}

fn provider(service: &str, target: &str) -> Option<&'static str> {
    match (service, target) {
        ("backend", "Render Web Service") | ("database", "Render Postgres") => Some("render"),
        ("frontend", "Vercel") => Some("vercel"),
        ("frontend", "Cloudflare Pages") => Some("cloudflare"),
        _ => None,
    }
}

async fn latest(tx: &Transaction<'_>, p: &str, name: &str, mode: &str) -> Result<Value, Failure> {
    Ok(tx
        .query_opt(
            "SELECT state || jsonb_build_object('revision',revision) FROM infra_log
        WHERE project_id=$1 AND resource=$2 AND mode=$3 ORDER BY revision DESC LIMIT 1",
            &[&p, &name, &mode],
        )
        .await?
        .map_or(json!({"revision":0,"phase":"idle"}), |row| row.get(0)))
}

async fn devops(tx: &Transaction<'_>, p: &str) -> Result<Option<Value>, Failure> {
    Ok(cloud::team(tx, p)
        .await?
        .into_iter()
        .find(|v| v["department"] == "devops"))
}

pub(super) async fn status(tx: &Transaction<'_>, p: &str) -> Result<Value, Failure> {
    let head = workspace::head(tx, p, false).await?;
    let (oid, t) = deployment::required(tx, p).await?;
    let env = t["environment"].as_str().ok_or(INVALID)?;
    let mut items = vec![];
    for service in ["database", "backend", "frontend"] {
        let target = t[service].as_str().ok_or(INVALID)?;
        if let Some(kind) = provider(service, target) {
            let name = resource(p, env, service, target);
            items.push(json!({"service":service,"target":target,"provider":kind,"resource":name,
                "live":latest(tx,p,&name,"live").await?,"simulate":latest(tx,p,&name,"simulate").await?}));
        }
    }
    let history:Vec<Value>=tx.query("SELECT jsonb_build_object('revision',revision,'at',recorded_at,'target',state->>'target','environment',state->>'environment','mode',mode,'action',state->>'action','phase',state->>'phase','error',state->>'error','resource',resource)
        FROM infra_log WHERE project_id=$1 ORDER BY revision DESC LIMIT 20",&[&p]).await?.iter().map(|r|r.get(0)).collect();
    Ok(
        json!({"head":head,"deployment":oid,"environment":env,"items":items,"devops":devops(tx,p).await?,"history":history}),
    )
}

async fn inventory(tx: &Transaction<'_>, s: &Value) -> Result<Value, Failure> {
    let p = s["project_id"].as_str().ok_or(INVALID)?;
    let head = s["head"].as_str().ok_or(INVALID)?;
    bundle::current(tx, p, head).await?;
    let d = deployment::state(tx, p).await?["current"].take();
    if d["oid"] != s["deployment"] {
        return Err(STALE);
    }
    let inv = cloud::inventory(tx, p, &d, head).await?;
    let service = s["service"].as_str().ok_or(INVALID)?;
    if s["mode"] == "live" && matches!(s["action"].as_str(), Some("create" | "deploy")) {
        if inv["limit"].as_u64().unwrap_or(0) == 0 || inv["alert"] == "over" {
            return Err(Rejected("release_budget"));
        }
        if inv["steps"][service]["unblocked"] != true {
            return Err(Rejected("cloud_dependency"));
        }
    }
    Ok(
        json!({"budget":d["budget"],"spent":inv["spent"],"alert":inv["alert"],"period":inv["period"],"revision":inv["revision"]}),
    )
}

pub(super) async fn preview(tx: &Transaction<'_>, r: &Request) -> Result<Value, Failure> {
    let p = &r.project_id;
    let (oid, t) = deployment::required(tx, p).await?;
    if oid != r.deployment {
        return Err(STALE);
    }
    let env = t["environment"].as_str().ok_or(INVALID)?;
    let target = t[&r.service].as_str().ok_or(INVALID)?;
    let kind = provider(&r.service, target).ok_or(INVALID)?;
    let name = resource(p, env, &r.service, target);
    let a = match r.mode.as_str() {
        "simulate" if r.account.is_empty() => match kind {
            "render" => "tea-demo",
            "vercel" => "team_demo",
            _ => "00000000000000000000000000000000",
        },
        "live" if account(kind, &r.account) => &r.account,
        _ => return Err(INVALID),
    };
    let last = latest(tx, p, &name, &r.mode).await?;
    if last["pending"] == true {
        return Err(Rejected("infra_pending"));
    }
    if last["revision"] != r.revision {
        return Err(STALE);
    }
    let action = r.action.as_str();
    let create = action == "create";
    let write = matches!(action, "create" | "deploy" | "rollback");
    if create == last["id"].is_string()
        || (!create && last["account"] != a)
        || (write && r.head.is_empty())
    {
        return Err(INVALID);
    }
    let mut s = json!({"project_id":p,"deployment":oid,"head":r.head,"service":r.service,"environment":env,
        "target":target,"provider":kind,"resource":name,"mode":r.mode,"account":a,"action":action,
        "revision":r.revision,"id":last["id"],"deploy":last["deploy"],"source":last["source"],
        "image":last["image"],"healthy":last["healthy"],"previous":last["previous"],"bill":last["bill"]});
    if target == "Render Web Service" && matches!(action, "create" | "deploy") {
        let repo = repository(&r.image).ok_or(INVALID)?;
        if create {
            s["source"] = json!(repo)
        }
        s["image"] = json!(r.image);
    } else if !r.image.is_empty() {
        return Err(INVALID);
    }
    if action == "rollback" && target == "Render Web Service" {
        s["image"] = if last["healthy"].is_string() && last["healthy"] != last["image"] {
            last["healthy"].clone()
        } else {
            last["previous"].clone()
        };
    }
    if action == "watch" {
        super::oversight::gm_available(tx).await?;
        s["devops"] = devops(tx, p).await?.ok_or(Rejected("infra_staff"))?;
        s["session_id"] = s["devops"]["session"].clone();
    }
    // Never interpret a prior deployment's live status as confirmation of a new digest.
    if target == "Render Web Service" && write {
        s["deploy"] = Value::Null;
    }
    let costs = inventory(tx, &s).await?;
    s["period"] = costs["period"].clone();
    if action == "billing" {
        let date:Value=tx.query_one("SELECT jsonb_build_object('tomorrow',today+1,'elapsed',extract(day from today)::int,'days',extract(day from date_trunc('month',today)+interval '1 month - 1 day')::int) FROM (SELECT (now() AT TIME ZONE 'UTC')::date AS today) d",&[]).await?.get(0);
        for k in ["tomorrow", "elapsed", "days"] {
            s[k] = date[k].clone()
        }
    }
    let req = provider::plan(&s, if action == "watch" { "check" } else { action })?;
    let confirmation = if write && r.mode == "live" {
        format!("{} {env} {name}", action.to_uppercase())
    } else {
        String::new()
    };
    let mut result = json!({"state":s,"request":req,"costs":costs,"confirmation":confirmation});
    result["approval"] = json!(sha256(result.to_string().as_bytes()));
    Ok(result)
}

async fn record(tx: &Transaction<'_>, mut s: Value) -> Result<Value, Failure> {
    let rev:i64=tx.query_one("INSERT INTO infra_log(project_id,deployment_oid,resource,mode,state) VALUES($1,$2,$3,$4,$5) RETURNING revision",
        &[&s["project_id"].as_str(),&s["deployment"].as_str(),&s["resource"].as_str(),&s["mode"].as_str(),&s]).await?.get(0);
    s["revision"] = json!(rev);
    Ok(s)
}

pub(super) async fn apply(
    tx: &Transaction<'_>,
    r: Request,
    approval: String,
    confirmation: String,
) -> Result<Value, Failure> {
    let mut plan = preview(tx, &r).await?;
    if plan["approval"] != approval || plan["confirmation"] != confirmation {
        return Err(STALE);
    }
    let mut s = plan["state"].take();
    s["costs"] = plan["costs"].take();
    s["approval"] = json!(approval);
    s["pending"] = json!(r.mode == "live");
    s["phase"] = json!("pending");
    if r.mode == "simulate" {
        provider::simulate(
            &mut s,
            if r.action == "watch" {
                "check"
            } else {
                &r.action
            },
        )?;
    }
    record(tx, s).await
}

fn field<'a>(s: &'a Value, key: &str) -> Result<&'a str, Failure> {
    s[key].as_str().ok_or(INVALID)
}

async fn perform(store: &Store, s: &mut Value) -> Result<(), Failure> {
    let key = vault::load(
        vault::cloud_binding(
            field(s, "project_id")?,
            field(s, "environment")?,
            field(s, "provider")?,
            field(s, "account")?,
        )
        .map_err(Rejected)?,
    )
    .await
    .map_err(Rejected)?;
    let watch = s["action"] == "watch";
    let action = if watch {
        "check".to_string()
    } else {
        field(s, "action")?.to_string()
    };
    let plan = provider::plan(s, &action)?;
    // Only GETs may repeat. Release the DB lock during both the wait and HTTPS.
    for i in 0..if watch { 3 } else { 1 } {
        if i > 0 {
            tokio::time::sleep(Duration::from_secs(5)).await
        }
        {
            let mut client = store.client.lock().await;
            let tx = client.transaction().await?;
            if store.paused() || inventory(&tx, s).await? != s["costs"] {
                return Err(STALE);
            }
            if watch {
                super::oversight::gm_available(&tx).await?;
                if devops(&tx, field(s, "project_id")?).await?.as_ref() != Some(&s["devops"]) {
                    return Err(STALE);
                }
            }
        }
        let bytes = provider::send(&plan, &key).await?;
        provider::receive(s, &action, &bytes)?;
        if s["phase"] != "building" {
            break;
        }
    }
    Ok(())
}

pub(super) async fn dispatch(
    store: Arc<Store>,
    mut s: Value,
    mut stop: tokio::sync::watch::Receiver<()>,
) -> Result<(), Failure> {
    loop {
        let result = tokio::select! {
            biased;
            _=stop.changed()=>Err(INTERRUPTED),
            r=tokio::time::timeout(Duration::from_secs(60),perform(&store,&mut s))=>r.unwrap_or(Err(INTERRUPTED)),
        };
        let mut client = store.client.lock().await;
        let tx = client.transaction().await?;
        let p = field(&s, "project_id")?;
        if latest(&tx, p, field(&s, "resource")?, "live").await?["revision"] != s["revision"] {
            return Err(STALE);
        }
        if let Err(e) = result {
            s["error"] = json!(match e {
                Rejected(code) => code,
                _ => "storage_error",
            });
            s["phase"] = json!(if s["error"] == "infra_interrupted" {
                "interrupted"
            } else {
                "failed"
            });
        }
        if s["provider"] == "vercel" && s["id"].is_string() {
            tx.execute(
                "INSERT INTO release_target VALUES($1,$2,$3) ON CONFLICT DO NOTHING",
                &[
                    &s["id"].as_str(),
                    &s["project_id"].as_str(),
                    &s["environment"].as_str(),
                ],
            )
            .await?;
            if tx.query_opt("SELECT FROM release_target WHERE target=$1 AND project_id=$2 AND environment=$3",
                &[&s["id"].as_str(),&s["project_id"].as_str(),&s["environment"].as_str()]).await?.is_none(){
                s["id"]=Value::Null;
                s["error"]=json!("release_isolation");
                s["phase"]=json!("failed");
            }
        }
        s["pending"] = json!(false);
        s = record(&tx, s).await?;
        tx.query_one(
            "SELECT append_event('build.infra_finished',$1)",
            &[&json!({"result":s})],
        )
        .await?;
        let poll = s["phase"] == "building"
            && matches!(s["action"].as_str(), Some("create" | "deploy" | "rollback"));
        if poll {
            s["action"] = json!("check");
            s["pending"] = json!(true);
            s["phase"] = json!("pending");
            s = record(&tx, s).await?;
        }
        tx.commit().await?;
        store.changed.send_replace(());
        if !poll {
            return Ok(());
        }
    }
}
