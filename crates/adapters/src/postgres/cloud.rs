//! GM proposals, optional project-local deliberation and Owner observations.
use super::{
    Failure, Failure::Rejected, bundle, collaboration, deployment, oversight, sha256, workspace,
};
use arch_runtime::{
    cloud::{Choice, Observation, Request, SERVICES},
    collaboration::Open,
    release::Budget,
    workspace::Deployment,
};
use serde_json::{Value, json};
use std::path::Path;
use tokio_postgres::Transaction;

const STALE: Failure = Rejected("cloud_stale");
const INVALID: Failure = Rejected("invalid_cloud");
const REVIEW: Failure = Rejected("cloud_review");

fn digest(data: &Value) -> String {
    sha256(data.to_string().as_bytes())
}

pub(super) async fn team(tx: &Transaction<'_>, p: &str) -> Result<Vec<Value>, Failure> {
    Ok(tx.query("SELECT DISTINCT ON (d.template)
        jsonb_build_object('session',s.id,'department',d.template,'name',e.name)
        FROM live_session s JOIN department d ON d.id=s.department_id JOIN employee e ON e.agent_id=s.agent_id
        WHERE s.project_id=$1 AND d.template IN ('engineering','devops','finance')
        ORDER BY d.template,e.is_lead DESC,s.id",&[&p]).await?.iter().map(|r|r.get(0)).collect())
}

pub(super) async fn compare(tx: &Transaction<'_>, r: &Request) -> Result<Value, Failure> {
    oversight::gm_available(tx).await?;
    let p = &r.project_id;
    let mut report = arch_runtime::cloud::compare(r).map_err(Rejected)?;
    let current = deployment::state(tx, p).await?;
    if workspace::head(tx, p, false).await? != r.head
        || current["current"]["oid"].as_str().unwrap_or("") != r.previous
    {
        return Err(STALE);
    }
    let team = team(tx, p).await?;
    let meetings=tx.query("SELECT DISTINCT ON (c.choice) c.choice,c.fingerprint,
        jsonb_build_object('room_id',c.room_id,'outcome',d.outcome,'expired',m.deadline<=now(),'assessment',d.evidence->>'assessment')
        FROM cloud_review c JOIN collab_room m ON m.id=c.room_id LEFT JOIN collab_decision d ON d.room_id=c.room_id
        WHERE c.project_id=$1 AND c.request=$2 ORDER BY c.choice,c.seq DESC",&[p,&json!(r)]).await?;
    for (i, option) in report["options"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        let fingerprint = digest(&json!([r, i, option, team]));
        if let Some(row) = meetings.iter().find(|row| row.get::<_, i32>(0) == i as i32) {
            let mut meeting: Value = row.get(2);
            meeting["staff_changed"] = json!(row.get::<_, String>(1) != fingerprint);
            option["meeting"] = meeting;
        }
        option["fingerprint"] = json!(fingerprint);
        option["approval"] = json!(digest(option));
    }
    report["team"] = json!(team);
    Ok(report)
}

async fn choice(tx: &Transaction<'_>, c: &Choice) -> Result<Value, Failure> {
    let report = compare(tx, &c.request).await?;
    let option = &report["options"][c.option as usize];
    if option["approval"] != c.approval {
        return Err(STALE);
    }
    if option["allowed"] != true {
        return Err(Rejected("release_budget"));
    }
    Ok(report)
}

pub(super) async fn convene(tx: &Transaction<'_>, c: Choice) -> Result<Value, Failure> {
    let report = choice(tx, &c).await?;
    let t = &report["team"];
    let members = t
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["session"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    if members.len() != 3 {
        return Err(Rejected("cloud_staff"));
    }
    let r = c.request;
    let i = c.option as usize;
    let o = &report["options"][i];
    let m = &o["meeting"];
    if !m.is_null()
        && m["staff_changed"] == false
        && (m["outcome"] == "adopt" || (m["outcome"].is_null() && m["expired"] == false))
    {
        return Err(REVIEW);
    }
    let agenda = format!(
        "部署會審 · {} · {}\n{}\n各層月費美分（前端、行動、後端、資料庫、模型）{:?}，上限 {}。工程檢查相容性，DevOps 評估復原與容量，財務評估月費和風險。\n提案 {}",
        r.workload,
        o["name"].as_str().unwrap(),
        o["targets"],
        r.quotes[i].unwrap(),
        r.limit,
        &c.approval[..12]
    );
    let p = &r.project_id;
    let room = collaboration::open(
        tx,
        Open {
            project_id: p.clone(),
            kind: "meeting".into(),
            agenda,
            members,
            guest_brief: None,
            minutes: 1440,
        },
    )
    .await?;
    tx.execute("INSERT INTO cloud_review(project_id,room_id,request,choice,fingerprint) VALUES($1,$2,$3,$4,$5) ON CONFLICT(room_id) DO NOTHING",
        &[p,&room["room_id"].as_str(),&json!(r),&(i as i32),&o["fingerprint"].as_str()]).await?;
    Ok(room)
}

pub(super) async fn approve(
    tx: &Transaction<'_>,
    root: &Path,
    c: Choice,
) -> Result<Value, Failure> {
    let report = choice(tx, &c).await?;
    let r = c.request;
    let i = c.option as usize;
    let o = &report["options"][i];
    let m = &o["meeting"];
    if !m.is_null() && (m["outcome"] != "adopt" || m["staff_changed"] == true) {
        return Err(REVIEW);
    }
    let evidence = json!({"choice":i,"workload":r.workload,"name":o["name"],"recommended":report["recommended"],
        "quotes":r.quotes,"engineering":report["engineering"],"operations":o["operations"],"risks":o["risks"],"meeting":m,"approval":c.approval});
    deployment::confirm(
        tx,
        root,
        Deployment {
            roadmap: c.roadmap,
            project_id: r.project_id,
            head: r.head,
            previous: r.previous,
            targets: o["targets"].clone(),
            budget: Some(Budget {
                costs: r.quotes[i].ok_or(INVALID)?,
                limit: r.limit,
            }),
        },
        evidence,
    )
    .await
}

const ORDER: [&str; 5] = ["database", "model", "backend", "frontend", "mobile"];
fn dependencies(k: &str, t: &Value) -> Vec<&'static str> {
    let inputs: &[&str] = match k {
        "backend" => &["database", "model"],
        "frontend" | "mobile" => &["backend"],
        _ => &[],
    };
    inputs.iter().copied().filter(|s| t[s] != "none").collect()
}

pub(super) async fn inventory(
    tx: &Transaction<'_>,
    p: &str,
    d: &Value,
    head: &str,
) -> Result<Value, Failure> {
    let oid = d["oid"].as_str().ok_or(STALE)?;
    let period: String = tx
        .query_one("SELECT to_char(now() AT TIME ZONE 'UTC','YYYY-MM')", &[])
        .await?
        .get(0);
    let rows=tx.query("SELECT DISTINCT ON (service) service,status,head,revision,
        recorded_at::text,
        max(revision) FILTER(WHERE status<>'ready') OVER (PARTITION BY service)
        FROM cloud_observation WHERE project_id=$1 AND deployment_oid=$2 ORDER BY service,revision DESC",&[&p,&oid]).await?;
    // Readiness is per decision and commit. Costs survive a change of deployment.
    let bills:Vec<Value>=tx.query("SELECT DISTINCT ON (o.service,d.targets->o.service)
        jsonb_build_object('service',o.service,'provider',d.targets->o.service,'spent',o.spent)
        FROM cloud_observation o JOIN ws_deployment d ON d.project_id=o.project_id AND d.oid=o.deployment_oid
        WHERE o.project_id=$1 AND o.period=$2 AND d.targets->>'environment'=$3
        ORDER BY o.service,d.targets->o.service,o.revision DESC",
        &[&p,&period,&d["targets"]["environment"].as_str()]).await?.iter().map(|row|row.get(0)).collect();
    let spent = bills
        .iter()
        .filter_map(|b| b["spent"].as_u64())
        .sum::<u64>();
    let mut revision = 0i64;
    let mut steps = json!({});
    let t = &d["targets"];
    for k in ORDER {
        if t[k] == "none" {
            continue;
        }
        let deps = dependencies(k, t);
        let ready = deps.iter().all(|s| steps[s]["effective"] == true);
        let since = deps
            .iter()
            .filter_map(|s| steps[s]["invalidated"].as_i64())
            .max()
            .unwrap_or(0);
        let mut v = json!({"status":"pending","effective":false,"requires":deps,"unblocked":ready,"invalidated":since});
        if let Some(row) = rows.iter().find(|r| r.get::<_, &str>(0) == k) {
            let rev: i64 = row.get(3);
            let status: &str = row.get(1);
            let fresh = row.get::<_, &str>(2) == head;
            revision = revision.max(rev);
            v["status"] = json!(status);
            v["at"] = json!(row.get::<_, &str>(4));
            v["effective"] = json!(ready && status == "ready" && fresh && rev > since);
            v["invalidated"] = json!(since.max(row.get::<_, Option<i64>>(5).unwrap_or(0)));
        }
        if let Some(b) = bills
            .iter()
            .find(|b| b["service"] == k && b["provider"] == t[k])
        {
            v["spent"] = b["spent"].clone();
        }
        steps[k] = v;
    }
    let limit = d["budget"]["limit"].as_u64();
    let alert = match limit {
        Some(cap) if spent > cap => "over",
        Some(cap) if spent > 0 && spent * 5 >= cap * 4 => "warning",
        _ => "normal",
    };
    Ok(
        json!({"period":period,"bills":bills,"steps":steps,"revision":revision,"spent":spent,"limit":limit,"alert":alert}),
    )
}

pub(super) async fn status(tx: &Transaction<'_>, root: &Path, p: &str) -> Result<Value, Failure> {
    let head = workspace::head(tx, p, false).await?;
    let d = deployment::state(tx, p).await?["current"].take();
    let previous = d["oid"].as_str().unwrap_or("");
    let open=tx.query_opt("SELECT jsonb_build_object('request',request,'choice',choice) FROM cloud_review WHERE project_id=$1 AND request->>'previous'=$2 AND request->>'head'=$3 ORDER BY seq DESC LIMIT 1",&[&p,&previous,&head]).await?.map(|row|row.get::<_,Value>(0));
    let files = workspace::repo(tx, root, p, false)
        .await?
        .files(&head)
        .await?;
    let goal=tx.query_opt("SELECT goal FROM work_plan WHERE project_id=$1 AND state<>'cancelled' ORDER BY created_at DESC,id DESC LIMIT 1",&[&p]).await?
        .map(|row|row.get::<_,String>(0)).unwrap_or_default();
    let suggested = arch_runtime::cloud::suggest(&goal, &files);
    let workload = d["assessment"]["workload"].as_str().unwrap_or(suggested);
    let mut info = if d.is_null() {
        json!({})
    } else {
        inventory(tx, p, &d, &head).await?
    };
    info["deployment"] = d.clone();
    if let Some(open) = open {
        info["open"] = open["request"].clone();
        info["openChoice"] = open["choice"].clone();
    } else {
        info["open"] = Value::Null
    }
    info["head"] = json!(head);
    info["workload"] = json!(workload);
    info["suggested"] = json!(suggested);
    Ok(info)
}

pub(super) async fn record(tx: &Transaction<'_>, o: Observation) -> Result<Value, Failure> {
    let p = &o.project_id;
    bundle::current(tx, p, &o.head).await?;
    let d = deployment::state(tx, p).await?["current"].take();
    if d["oid"] != o.deployment {
        return Err(STALE);
    }
    let i = inventory(tx, p, &d, &o.head).await?;
    if i["revision"] != o.revision || i["period"] != o.period {
        return Err(STALE);
    }
    let step = &i["steps"][&o.service];
    if !SERVICES.contains(&o.service.as_str())
        || step.is_null()
        || !matches!(o.status.as_str(), "pending" | "ready" | "failed")
    {
        return Err(INVALID);
    }
    if o.status == "ready" && (o.head.is_empty() || step["unblocked"] != true) {
        return Err(Rejected("cloud_dependency"));
    }
    let rev:i64=tx.query_one("INSERT INTO cloud_observation(project_id,deployment_oid,head,service,status,period,spent)
        VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING revision",&[p,&o.deployment,&o.head,&o.service,&o.status,&o.period,&(o.spent as i64)]).await?.get(0);
    let updated = inventory(tx, p, &d, &o.head).await?;
    Ok(
        json!({"project_id":p,"oid":o.deployment,"revision":rev,"service":o.service,"status":o.status,"spent":o.spent,"period":o.period,"alert":updated["alert"],"total":updated["spent"],"limit":updated["limit"],"changed":updated["alert"]!=i["alert"]}),
    )
}

pub(super) async fn gate(tx: &Transaction<'_>, p: &str, head: &str) -> Result<(), Failure> {
    let d = deployment::state(tx, p).await?["current"].take();
    let i = inventory(tx, p, &d, head).await?;
    if i["alert"] == "over" {
        return Err(Rejected("release_budget"));
    }
    if !d["assessment"].is_null() && i["steps"]["frontend"]["unblocked"] != true {
        return Err(Rejected("cloud_dependency"));
    }
    Ok(())
}

pub(super) async fn export(
    tx: &Transaction<'_>,
    p: &str,
    oid: &str,
    head: &str,
) -> Result<Value, Failure> {
    let d = deployment::state(tx, p).await?["current"].take();
    if d["oid"] != oid || workspace::head(tx, p, false).await? != head {
        return Err(STALE);
    }
    let t = &d["targets"];
    let steps: Vec<_> = ORDER
        .into_iter()
        .filter(|k| t[k] != "none")
        .map(|k| json!({"service":k,"provider":t[k],"requires":dependencies(k,t)}))
        .collect();
    Ok(
        json!({"version":1,"project_id":p,"deployment":oid,"source":head,"targets":t,"steps":steps,"budget":d["budget"],"workload":d["assessment"]["workload"]}),
    )
}
