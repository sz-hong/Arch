//! Each transition is committed before network dispatch. No remote call holds the Store mutex.
mod approval;
mod providers;
use super::{Failure, Failure::Rejected, Store, bundle, deployment, sha256, workspace};
use arch_runtime::{
    release::{Action, Plan, destination},
    workspace::resolved,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};
use tokio_postgres::Transaction;

const INVALID: Failure = Rejected("invalid_release");
const STALE: Failure = Rejected("release_stale");
const STEP: Failure = Rejected("release_step");
type Files = Vec<(String, String)>;

async fn latest(tx: &Transaction<'_>, p: &str, d: &str) -> Result<Value, Failure> {
    Ok(tx.query_opt("SELECT state || jsonb_build_object('revision',revision) FROM release_log WHERE project_id=$1 AND deployment_oid=$2 ORDER BY revision DESC LIMIT 1",&[&p,&d]).await?.map_or(json!({"revision":0,"phase":"idle"}),|r|r.get(0)))
}

pub(super) async fn status(tx: &Transaction<'_>, p: &str) -> Result<Value, Failure> {
    let (d, targets) = deployment::required(tx, p).await?;
    let history:Vec<Value>=tx.query("SELECT jsonb_build_object('revision',revision,'phase',state->>'phase','action',state->>'action','source',state#>>'{artifact,request,source}','at',recorded_at,'error',state->>'error') FROM release_log WHERE project_id=$1 AND deployment_oid=$2 ORDER BY revision DESC LIMIT 20",&[&p,&d]).await?.iter().map(|r|r.get(0)).collect();
    let head = workspace::head(tx, p, false).await?;
    let accepted: Vec<Value> = tx
        .query(
            "SELECT jsonb_build_object('plan_id',a.plan_id,'goal',left(w.goal,80),
        'files',a.evidence#>'{site,files}','approval',a.approval,'revision',a.evidence->'revision')
        FROM delivery_acceptance a JOIN work_plan w ON w.id=a.plan_id
        WHERE a.project_id=$1 AND a.deployment_oid=$2 AND a.oid=$3 AND w.deliverable='site'
        ORDER BY a.accepted_at DESC LIMIT 64",
            &[&p, &d, &head],
        )
        .await?
        .iter()
        .map(|r| r.get(0))
        .collect();
    Ok(
        json!({"deployment":d,"targets":targets,"current":latest(tx,p,&d).await?,"history":history,"accepted":accepted}),
    )
}

pub(super) async fn inspect(
    tx: &Transaction<'_>,
    root: &Path,
    p: &str,
    revision: i64,
) -> Result<Value, Failure> {
    let (oid, _) = deployment::required(tx, p).await?;
    let state = latest(tx, p, &oid).await?;
    if revision <= 0 || state["revision"] != revision {
        return Err(STALE);
    }
    Ok(json!({"files":snapshot(tx,root,&state["artifact"]).await?}))
}

async fn record(tx: &Transaction<'_>, mut state: Value) -> Result<Value, Failure> {
    state["plan_id"] = state["artifact"]["request"]["plan_id"].clone();
    let rev:i64=tx.query_one("INSERT INTO release_log(project_id,deployment_oid,state) VALUES($1,$2,$3) RETURNING revision",&[&state["project_id"].as_str(),&state["deployment"].as_str(),&state]).await?.get(0);
    state["revision"] = json!(rev);
    Ok(state)
}

fn validate(d: &Plan, targets: &Value) -> Result<u64, Failure> {
    let local = d.provider == "local";
    let employee = d.source != d.head;
    if employee && d.files.len() != 1
        || (employee && d.provider == "github") != d.handoff.is_some()
        || d.handoff.as_ref().is_some_and(|h| !h.valid())
    {
        return Err(INVALID);
    }
    if !(1..=16).contains(&d.files.len())
        || d.head.is_empty()
        || d.source.is_empty()
        || (local && (!d.repository.is_empty() || !d.vercel.is_empty()))
        || (!local
            && (!matches!(d.provider.as_str(), "github" | "gitlab")
                || !destination(&d.provider, &d.repository)))
        || (!d.vercel.is_empty()
            && (!destination("vercel", &d.vercel) || targets["frontend"] != "Vercel"))
    {
        return Err(INVALID);
    }
    arch_runtime::release::estimate(d.costs, targets).ok_or(INVALID)
}

async fn source(tx: &Transaction<'_>, d: &Plan, oid: &str) -> Result<String, Failure> {
    bundle::current(tx, &d.project_id, &d.head).await?;
    let branch = tx
        .query_opt(
            "SELECT v.branch FROM ws_version v LEFT JOIN ws_edit w ON w.run_id=v.source_run
        WHERE v.project_id=$1 AND v.oid=$2 AND (v.kind<>'agent' AND v.oid=$3 OR
        (v.kind='agent' AND v.deployment_oid=$4 AND w.base_oid=$3 AND w.path=ANY($5)
        AND NOT EXISTS(SELECT FROM ws_rejected WHERE run_id=w.run_id)
        AND NOT EXISTS(SELECT FROM ws_merged WHERE run_id=w.run_id)))",
            &[&d.project_id, &d.source, &d.head, &oid, &d.files],
        )
        .await?
        .ok_or(STALE)?;
    Ok(branch.get(0))
}

async fn contents(
    tx: &Transaction<'_>,
    root: &Path,
    d: &Plan,
    oid: &str,
) -> Result<Files, Failure> {
    let repo = workspace::repo(tx, root, &d.project_id, false).await?;
    let inventory = repo.files(oid).await?;
    let mut files = vec![];
    let mut size = 0;
    for (i, path) in d.files.iter().enumerate() {
        if !inventory.contains(path) || d.files[..i].iter().any(|p| p.eq_ignore_ascii_case(path)) {
            return Err(INVALID);
        }
        let text = repo.read(oid, path).await?;
        size += text.len();
        if size > 131072 || !resolved(&text) {
            return Err(INVALID);
        }
        files.push((path.clone(), text));
    }
    Ok(files)
}

fn static_site(files: &Files) -> bool {
    files
        .iter()
        .any(|(p, t)| p == "public/index.html" && !t.trim().is_empty())
        && files.iter().all(|(p, _)| {
            p.starts_with("public/")
                && !p.to_ascii_lowercase().starts_with("public/api/")
                && !p.eq_ignore_ascii_case("public/middleware.js")
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
                && p.rsplit_once('.')
                    .is_some_and(|(_, ext)| matches!(ext, "html" | "css" | "js" | "svg" | "txt"))
        })
}

fn digest(files: &Files) -> String {
    sha256(&serde_json::to_vec(files).unwrap())
}

// Local, deterministic HTML smoke test. Do not run any project script.
pub(super) async fn site_report(
    tx: &Transaction<'_>,
    root: &Path,
    p: &str,
    head: &str,
    title: &str,
) -> Result<Value, Failure> {
    let repo = workspace::repo(tx, root, p, false).await?;
    let paths: Vec<_> = repo
        .files(head)
        .await?
        .into_iter()
        .filter(|path| path.starts_with("public/"))
        .collect();
    let mut files = vec![];
    let mut size = 0;
    let mut report = json!({"suite":"static-html-v1","passed":false,"files":paths});
    if !(1..=16).contains(&paths.len()) {
        return Ok(report);
    }
    for path in paths {
        let text = repo.read(head, &path).await?;
        size += text.len();
        if size > 131072 || !resolved(&text) {
            return Ok(report);
        }
        files.push((path, text));
    }
    let index = files
        .iter()
        .find(|(path, _)| path == "public/index.html")
        .map_or("", |(_, text)| text);
    let title_ok = index.contains(&format!("<title>{title}</title>"));
    let body_ok = index
        .split_once("<body>")
        .and_then(|(_, body)| body.split_once("</body>"))
        .is_some_and(|(body, _)| !body.trim().is_empty());
    report["title"] = json!(title_ok);
    report["body"] = json!(body_ok);
    report["allowed"] = json!(static_site(&files));
    report["passed"] = json!(title_ok && body_ok && report["allowed"] == true);
    report["hash"] = json!(digest(&files));
    Ok(report)
}

async fn link(tx: &Transaction<'_>, d: &Plan, oid: &str, hash: &str) -> Result<Value, Failure> {
    let stale = Rejected("delivery_stale");
    if d.source != d.head || !super::acceptance::staffed(tx, &d.project_id, &d.plan_id).await? {
        return Err(stale);
    }
    let row=tx.query_opt("SELECT jsonb_build_object('plan_id',a.plan_id,'revision',a.evidence->'revision',
        'approval',a.approval,'at',a.accepted_at) FROM delivery_acceptance a JOIN work_plan p ON p.id=a.plan_id
        WHERE a.project_id=$1 AND a.plan_id=$2 AND a.oid=$3 AND a.deployment_oid=$4
        AND p.state='accepted' AND p.deliverable='site' AND a.evidence#>>'{site,hash}'=$5
        AND a.evidence#>>'{site,passed}'='true'", &[&d.project_id,&d.plan_id,&d.head,&oid,&hash]).await?.ok_or(stale)?;
    let checks = super::product::linked(tx, &d.plan_id).await?;
    if checks
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["current"] != true || c["passed"] != true || c["environment_current"] != true)
    {
        return Err(Rejected("delivery_stale"));
    }
    Ok(row.get(0))
}

pub(super) async fn plan(tx: &Transaction<'_>, root: &Path, d: &Plan) -> Result<Value, Failure> {
    let (oid, targets) = deployment::required(tx, &d.project_id).await?;
    let total = validate(d, &targets)?;
    let ceiling: Option<i64> = tx
        .query_one(
            "SELECT (budget->>'limit')::bigint FROM ws_deployment WHERE project_id=$1 AND oid=$2",
            &[&d.project_id, &oid],
        )
        .await?
        .get(0);
    let limit = ceiling.map_or(d.limit, |cap| d.limit.min(cap as u32));
    let current = latest(tx, &d.project_id, &oid).await?;
    if current["pending"] == true {
        return Err(STEP);
    }
    let branch = source(tx, d, &oid).await?;
    let files = contents(tx, root, d, &d.source).await?;
    let site = static_site(&files) && d.source == d.head;
    if !d.vercel.is_empty() && !site {
        return Err(Rejected("release_static"));
    }
    let mut artifact = json!({"request":d,"source_branch":branch,"hash":digest(&files),"total":total,"deployable":site&&(d.provider=="local"||!d.vercel.is_empty())});
    if !d.plan_id.is_empty() {
        artifact["acceptance"] =
            link(tx, d, &oid, artifact["hash"].as_str().ok_or(INVALID)?).await?;
    }
    let approval = sha256(&serde_json::to_vec(&(&artifact, &oid, &current["revision"])).unwrap());
    Ok(
        json!({"approval":approval,"artifact":artifact,"deployment":oid,"targets":targets,"files":files,"limit":limit,"over":total>u64::from(limit)}),
    )
}

pub(super) async fn open(
    tx: &Transaction<'_>,
    store: &Store,
    d: &Plan,
    approval: &str,
) -> Result<Value, Failure> {
    let preview = plan(tx, &store.root, d).await?;
    if preview["approval"] != approval {
        return Err(STALE);
    }
    if preview["over"] == true {
        return Err(Rejected("release_budget"));
    }
    let external = d.provider != "local";
    if external && store.paused() {
        return Err(Rejected("paused"));
    }
    let env = &preview["targets"]["environment"];
    if !d.vercel.is_empty() {
        tx.execute(
            "INSERT INTO release_target VALUES($1,$2,$3) ON CONFLICT DO NOTHING",
            &[&d.vercel, &d.project_id, &env.as_str()],
        )
        .await?;
        if tx
            .query_opt(
                "SELECT FROM release_target WHERE target=$1 AND project_id=$2 AND environment=$3",
                &[&d.vercel, &d.project_id, &env.as_str()],
            )
            .await?
            .is_none()
        {
            return Err(Rejected("release_isolation"));
        }
    }
    let mut artifact = preview["artifact"].clone();
    let files: Files = serde_json::from_value(preview["files"].clone()).map_err(|_| INVALID)?;
    let repo = workspace::repo(tx, &store.root, &d.project_id, false).await?;
    let id = workspace::uid(tx).await?;
    let tree = repo
        .write_tree(
            &id,
            "",
            files
                .iter()
                .map(|(p, t)| (p.as_str(), Some(t.as_str())))
                .collect::<Vec<_>>(),
        )
        .await?;
    let (snapshot, branch) = repo
        .publish_tree(&id, "", &tree, "review", std::iter::empty())
        .await?;
    artifact["snapshot"] = json!(snapshot);
    artifact["branch"] = json!(branch);
    artifact["id"] = json!(id);
    let previous = prior(tx, &preview["deployment"], &artifact).await?;
    record(tx,json!({"project_id":d.project_id,"deployment":preview["deployment"],"environment":env,"artifact":artifact,"previous":previous,
        "action":"open","pending":external,"phase":if external{"opening"}else{"review"}})).await
}

// Only healthy revisions of this exact deployment decision and destination are eligible.
async fn prior(tx: &Transaction<'_>, deployment: &Value, a: &Value) -> Result<Value, Failure> {
    let r = &a["request"];
    Ok(tx.query_opt("SELECT state->'artifact' FROM release_log WHERE project_id=$1 AND deployment_oid=$2 AND state->>'phase'='healthy'
        AND state#>>'{artifact,request,vercel}'=$3 AND state#>>'{artifact,request,provider}'=$4
        AND state#>>'{artifact,request,repository}'=$5 AND state#>>'{artifact,hash}'<>$6 ORDER BY revision DESC LIMIT 1",
        &[&r["project_id"].as_str(),&deployment.as_str(),&r["vercel"].as_str(),&r["provider"].as_str(),&r["repository"].as_str(),&a["hash"].as_str()]).await?.map_or(Value::Null,|row|row.get(0)))
}

async fn verify(tx: &Transaction<'_>, store: &Store, state: &Value) -> Result<Files, Failure> {
    let a = &state["artifact"];
    let d: Plan = serde_json::from_value(a["request"].clone()).map_err(|_| INVALID)?;
    let (oid, targets) = deployment::required(tx, &d.project_id).await?;
    if state["deployment"] != oid
        || state["environment"] != targets["environment"]
        || state["project_id"] != d.project_id
    {
        return Err(STALE);
    }
    if matches!(state["action"].as_str(), Some("check" | "rollback")) {
        let head = workspace::head(tx, &d.project_id, true).await?;
        bundle::current(tx, &d.project_id, &head).await?;
    } else {
        source(tx, &d, &oid).await?;
        if !d.plan_id.is_empty()
            && a["acceptance"] != link(tx, &d, &oid, a["hash"].as_str().ok_or(INVALID)?).await?
        {
            return Err(Rejected("delivery_stale"));
        }
    }
    if state["action"] == "deploy" {
        super::cloud::gate(tx, &d.project_id, &d.head).await?;
    }
    snapshot(tx, &store.root, a).await
}

async fn snapshot(tx: &Transaction<'_>, root: &Path, a: &Value) -> Result<Files, Failure> {
    let d: Plan = serde_json::from_value(a["request"].clone()).map_err(|_| INVALID)?;
    let files = contents(tx, root, &d, a["snapshot"].as_str().ok_or(INVALID)?).await?;
    if a["hash"] != digest(&files) {
        return Err(STALE);
    }
    Ok(files)
}

pub(super) async fn act(tx: &Transaction<'_>, store: &Store, op: Action) -> Result<Value, Failure> {
    let (oid, _) = deployment::required(tx, &op.project_id).await?;
    let mut s = latest(tx, &op.project_id, &oid).await?;
    if s["revision"] != op.revision || op.revision <= 0 {
        return Err(STALE);
    }
    if s["pending"] == true {
        return Err(STEP);
    }
    let phase = s["phase"].as_str().ok_or(STEP)?;
    let action = op.action.as_str();
    let next = match action {
        "reject" if matches!(phase, "review" | "approved") => "rejected",
        "approve" if phase == "review" => "approved",
        "deploy" if phase == "approved" && s["artifact"]["deployable"] == true => "submitted",
        "check" if matches!(phase, "submitted" | "healthy" | "unhealthy") => "healthy",
        "rollback"
            if matches!(
                phase,
                "healthy" | "submitted" | "unhealthy" | "interrupted" | "failed"
            ) && s["previous"].is_object() =>
        {
            s["artifact"] = s["previous"].take();
            s["previous"] = prior(tx, &s["deployment"], &s["artifact"]).await?;
            "submitted"
        }
        _ => return Err(STEP),
    };
    if matches!(action, "deploy" | "rollback") {
        let a = &s["artifact"];
        if a["request"]["provider"] != "local"
            && (!a["ci"].is_string() || a["ci"] != a["remote"]["commit"])
        {
            return Err(Rejected("release_ci"));
        }
        if s["environment"] == "production" {
            let expected = format!(
                "PRODUCTION {action} {}",
                &s["artifact"]["snapshot"].as_str().ok_or(STEP)?[..8]
            );
            if op.confirmation != expected {
                return Err(Rejected("production_confirmation"));
            }
        }
        s["deployment_id"] = Value::Null;
    }
    let local = s["artifact"]["request"]["provider"] == "local";
    s["action"] = json!(action);
    s["error"] = Value::Null;
    if action != "reject" {
        let files = verify(tx, store, &s).await?;
        if matches!(action, "deploy" | "rollback" | "check") && !static_site(&files) {
            return Err(STEP);
        }
        if !local && store.paused() {
            return Err(Rejected("paused"));
        }
    }
    let pending = !local && action != "reject";
    s["pending"] = json!(pending);
    if !pending {
        s["phase"] = json!(next)
    }
    record(tx, s).await
}

async fn perform(store: &Store, s: &Value) -> Result<Value, Failure> {
    let files = {
        let mut client = store.client.lock().await;
        let tx = client.transaction().await?;
        if store.paused() {
            return Err(Rejected("paused"));
        }
        verify(&tx, store, s).await?
    };
    let mut result = providers::run(s, &files).await.map_err(Rejected)?;
    if s["action"] == "check" {
        for _ in 0..3 {
            if result["phase"] != "submitted" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            result = providers::run(s, &files).await.map_err(Rejected)?;
        }
    }
    Ok(result)
}

pub(super) async fn dispatch(
    store: Arc<Store>,
    mut s: Value,
    mut stop: tokio::sync::watch::Receiver<()>,
) -> Result<(), Failure> {
    loop {
        let result = tokio::select! {
            biased;
            _=stop.changed()=>Err(Rejected("release_interrupted")),
            r=tokio::time::timeout(std::time::Duration::from_secs(60),perform(&store,&s))=>r.unwrap_or(Err(Rejected("release_interrupted"))),
        };
        match finish(&store, s, result).await? {
            Some(check) => s = check,
            None => return Ok(()),
        }
    }
}

async fn finish(
    store: &Store,
    mut s: Value,
    result: Result<Value, Failure>,
) -> Result<Option<Value>, Failure> {
    let mut client = store.client.lock().await;
    let tx = client.transaction().await?;
    let p = s["project_id"].as_str().ok_or(INVALID)?;
    let d = s["deployment"].as_str().ok_or(INVALID)?;
    if latest(&tx, p, d).await?["revision"] != s["revision"] {
        return Err(STALE);
    }
    let result = result.and_then(|v| {
        if store.paused() {
            Err(Rejected("release_interrupted"))
        } else {
            Ok(v)
        }
    });
    let result = match result {
        Ok(v) => verify(&tx, store, &s).await.map(|_| v),
        other => other,
    };
    match result {
        Ok(v) => {
            s["phase"] = v["phase"].clone();
            if v["ci"].is_string() {
                s["artifact"]["ci"] = v["ci"].clone()
            }
            if v["reviews"].is_object() {
                s["artifact"]["reviews"] = v["reviews"].clone()
            }
            if v["remote"].is_object() {
                s["artifact"]["remote"] = v["remote"].clone()
            }
            if v["deployment_id"].is_string() {
                s["deployment_id"] = v["deployment_id"].clone()
            }
        }
        Err(e) => {
            let code = match e {
                Rejected(code) => code,
                _ => "storage_error",
            };
            s["error"] = json!(code);
            s["phase"] = json!(match s["action"].as_str() {
                Some("approve") => "review",
                Some("check") => "unhealthy",
                _ => "failed",
            });
        }
    }
    s["pending"] = json!(false);
    let state = record(&tx, s).await?;
    tx.query_one(
        "SELECT append_event('build.release_finished',$1)",
        &[&json!({"result":state})],
    )
    .await?;
    // Persist the deployment ID before polling. Only reads are repeated.
    let next = if matches!(state["action"].as_str(), Some("deploy" | "rollback"))
        && state["phase"] == "submitted"
    {
        let mut check = state;
        check["action"] = json!("check");
        check["pending"] = json!(true);
        Some(record(&tx, check).await?)
    } else {
        None
    };
    tx.commit().await?;
    store.changed.send_replace(());
    Ok(next)
}
