//! A version-pinned, one-shot build. The child never receives expected answers.
//! The database lock is released during execution so a pause can stop the worker.
use super::{Failure, Store, budget, sha256, workspace};
use crate::sandbox;
use Failure::Rejected;
use arch_runtime::{
    Operation,
    product::{Build, Input, Preview, Recipe, valid_items},
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const STALE: Failure = Rejected("workspace_stale");
const INVALID: Failure = Rejected("invalid_request");
const PLAN: Failure = Rejected("plan_stale");
const SUITE: &str = "python-seccomp-v1";

pub(super) async fn status(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    let plans: Vec<Value> = tx
        .query(
            "SELECT jsonb_build_object('plan_id',id,'goal',left(goal,80),'revision',revision,
            'engineer',(SELECT session_id FROM work_node n WHERE n.plan_id=work_plan.id AND n.key='engineering'))
        FROM work_plan WHERE project_id=$1 AND template='product.v1' AND state='review'
        ORDER BY created_at DESC LIMIT 64",
            &[&project],
        )
        .await?
        .iter()
        .map(|r| r.get(0))
        .collect();
    let bundle_plans:Vec<Value>=tx.query(
        "SELECT jsonb_build_object('plan_id',id,'goal',left(goal,80),'revision',revision,'template',template)
         FROM work_plan WHERE project_id=$1 AND template IN ('product.v1','pricing.v1','research.v1')
         AND state='review' ORDER BY created_at DESC LIMIT 64",&[&project]).await?.iter().map(|r|r.get(0)).collect();
    let reports: Vec<Value> = tx
        .query(
            "SELECT c.report || jsonb_build_object('report_id',c.id,'at',c.created_at)
        FROM product_check c WHERE c.project_id=$1 AND recipe IN ('login','todo') ORDER BY c.seq DESC LIMIT 20",
            &[&project],
        )
        .await?
        .iter()
        .map(|r| r.get(0))
        .collect();
    let batches = super::development::status(tx, project).await?;
    let project_report: Option<Value> = tx
        .query_opt(
            "SELECT report || jsonb_build_object('report_id',id,'at',created_at)
        FROM product_check WHERE project_id=$1 AND recipe='project' ORDER BY seq DESC LIMIT 1",
            &[&project],
        )
        .await?
        .map(|r| r.get(0));
    Ok(
        json!({"bundle_plans":bundle_plans,"project_report":project_report,"plans":plans,"reports":reports,"batches":batches}),
    )
}

pub(super) async fn linked(tx: &Transaction<'_>, plan: &str) -> Result<Value, Failure> {
    let items:Vec<Value>=tx.query("SELECT DISTINCT ON (c.recipe)
        (CASE WHEN c.recipe='orders' THEN jsonb_build_object('tests',c.report->'tests') ELSE '{}'::jsonb END) ||
        jsonb_build_object('recipe',c.recipe,'oid',c.oid,'report_id',c.id,'passed',c.report->'passed','suite',c.report->>'suite',
         'sha256',c.report->>'sha256','deployment',c.deployment_oid,
         'environment_current',coalesce(c.deployment_oid=(SELECT oid FROM ws_deployment WHERE project_id=c.project_id ORDER BY revision DESC LIMIT 1),false),
         'current',c.reworks=p.reworks AND CASE WHEN c.recipe='orders' THEN c.report->>'suite'=$4 WHEN c.recipe='project' THEN c.report->>'suite' IN ($3,'node-json-v1','typescript-json-v1','react-vite-v1') ELSE c.report->>'suite'=$2 END
          AND NOT EXISTS(SELECT FROM product_check f WHERE f.project_id=c.project_id AND f.recipe=c.recipe
              AND f.seq>c.seq AND f.report->>'passed'='false') AND c.oid=(
           SELECT oid FROM ws_version WHERE project_id=c.project_id AND kind<>'agent' ORDER BY seq DESC LIMIT 1))
        FROM product_check c JOIN work_plan p ON c.plan_id=p.id
        WHERE c.plan_id=$1 ORDER BY c.recipe,c.seq DESC",&[&plan,&SUITE,&super::bundle::SUITE,&super::local_app::order_suite()]).await?.iter().map(|r|r.get(0)).collect();
    Ok(json!(items))
}

struct Case(&'static str, Value, Value);
fn suite(recipe: Recipe) -> Vec<Case> {
    match recipe {
        Recipe::Login => vec![
            Case(
                "示範帳號與正確驗證碼",
                json!(["guest@example.test", "246810"]),
                json!(true),
            ),
            Case(
                "忽略帳號大小寫與前後空白",
                json!([" Guest@Example.Test ", "246810"]),
                json!(true),
            ),
            Case(
                "拒絕錯誤驗證碼",
                json!(["guest@example.test", "000000"]),
                json!(false),
            ),
            Case(
                "拒絕其他帳號",
                json!(["other@example.test", "246810"]),
                json!(false),
            ),
            Case("拒絕空白輸入", json!(["", ""]), json!(false)),
        ],
        Recipe::Todo => vec![
            Case(
                "新增並移除首尾空白",
                json!([[], "add", " 設計 "]),
                json!([["設計", false]]),
            ),
            Case(
                "忽略空白項目",
                json!([[["A", true]], "add", "  "]),
                json!([["A", true]]),
            ),
            Case(
                "保留舊項目與順序",
                json!([[["A", true]], "add", "B"]),
                json!([["A", true], ["B", false]]),
            ),
            Case(
                "只完成指定項目",
                json!([[["A", false], ["B", false]], "toggle", "1"]),
                json!([["A", false], ["B", true]]),
            ),
            Case(
                "取消完成",
                json!([[["A", true]], "toggle", "0"]),
                json!([["A", false]]),
            ),
            Case(
                "移除指定項目",
                json!([[["A", true], ["B", false]], "remove", "0"]),
                json!([["B", false]]),
            ),
        ],
    }
}
fn arguments(input: &Input) -> Value {
    match input {
        Input::Login { account, code } => json!([account, code]),
        Input::Todo {
            items,
            action,
            value,
        } => json!([items, action, value]),
    }
}

fn result(
    recipe: Recipe,
    reply: Result<String, &'static str>,
    preview: bool,
) -> Result<Value, Failure> {
    let failure = |error: &str, line: u64| {
        if preview {
            Err(Rejected("preview_failed"))
        } else {
            Ok(json!({"passed":false,"error":error,"line":line,"tests":[]}))
        }
    };
    let body = match reply {
        Err(e @ ("sandbox_unavailable" | "worker_interrupted")) => return Err(Rejected(e)),
        Err(e) => return failure(e, 0),
        Ok(s) => s,
    };
    let Ok(response) = serde_json::from_str::<Value>(&body) else {
        return failure("invalid_output", 0);
    };
    if let Some(e @ ("compile" | "runtime")) = response["error"].as_str() {
        return failure(e, response["line"].as_u64().unwrap_or(0).min(32769));
    }
    let Some(values) = response["values"].as_array() else {
        return failure("invalid_output", 0);
    };
    if preview {
        if values.len() != 1 {
            return Err(Rejected("preview_failed"));
        }
        let data = &values[0];
        let valid = match recipe {
            Recipe::Login => data.is_boolean(),
            Recipe::Todo => serde_json::from_value::<Vec<(String, bool)>>(data.clone())
                .is_ok_and(|rows| valid_items(&rows)),
        };
        return if valid {
            Ok(json!({"value":data}))
        } else {
            Err(Rejected("preview_failed"))
        };
    }
    let cases = suite(recipe);
    if cases.len() != values.len() {
        return failure("invalid_output", 0);
    }
    let tests: Vec<_> = cases
        .iter()
        .zip(values)
        .map(|(Case(name, _, expected), actual)| json!({"name":name,"passed":actual==expected}))
        .collect();
    Ok(json!({"passed":tests.iter().all(|t|t["passed"]==true),"tests":tests}))
}

pub(super) async fn test_candidate(
    recipe: Recipe,
    source: &str,
    stop: tokio::sync::watch::Receiver<()>,
) -> Result<Value, Failure> {
    let inputs: Vec<_> = suite(recipe).into_iter().map(|c| c.1).collect();
    let input = json!({"entry":recipe.entry(),"source":source,"inputs":inputs}).to_string();
    let start = std::time::Instant::now();
    let mut report = result(recipe, sandbox::product(&input, stop).await, false)?;
    report["elapsed_ms"] = json!(start.elapsed().as_millis() as u64);
    report["recipe"] = json!(recipe);
    report["suite"] = json!(SUITE);
    report["sha256"] = json!(sha256(source.as_bytes()));
    Ok(report)
}

async fn plan_state(tx: &Transaction<'_>, b: &Build) -> Result<Option<i32>, Failure> {
    check_plan(tx, &b.project_id, b.plan.as_ref(), false).await
}
pub(super) async fn check_plan(
    tx: &Transaction<'_>,
    project: &str,
    plan: Option<&arch_runtime::product::Link>,
    bundle: bool,
) -> Result<Option<i32>, Failure> {
    let Some(link) = plan else { return Ok(None) };
    super::development::unlocked(tx, &link.plan_id).await?;
    Ok(Some(
        tx.query_opt(
            "SELECT reworks FROM work_plan p WHERE project_id=$1 AND id=$2 AND revision=$3
         AND (template='product.v1' OR ($4 AND template IN ('pricing.v1','research.v1')))
         AND (NOT $4 OR EXISTS(
           SELECT FROM work_node e JOIN work_node q ON q.plan_id=e.plan_id
           JOIN live_session es ON es.id=e.session_id
           JOIN live_session qs ON qs.id=q.session_id AND qs.agent_id<>es.agent_id
           JOIN department qa ON qa.id=qs.department_id AND qa.template='qa'
           WHERE e.plan_id=p.id AND e.key='engineering' AND q.key='qa'))
         AND state='review' AND 5=(SELECT count(*) FROM work_node n
         WHERE n.plan_id=p.id AND n.state='verified' AND n.digest IS NOT NULL)",
            &[&project, &link.plan_id, &link.revision, &bundle],
        )
        .await?
        .ok_or(PLAN)?
        .get(0),
    ))
}

async fn validate_preview(
    tx: &Transaction<'_>,
    p: &Preview,
    recipe: Recipe,
) -> Result<(), Failure> {
    tx.query_opt(
        "SELECT 1 FROM product_check c WHERE project_id=$1 AND oid=$2 AND recipe=$3
        AND id=$4 AND report->>'passed'='true' AND report->>'suite'=$5
        AND NOT EXISTS (SELECT FROM product_check newer WHERE newer.project_id=c.project_id
            AND newer.recipe=c.recipe AND newer.seq>c.seq)",
        &[
            &p.project_id,
            &p.head,
            &recipe.entry(),
            &p.report_id,
            &SUITE,
        ],
    )
    .await?
    .ok_or(Rejected("build_required"))?;
    Ok(())
}

async fn record(
    tx: &Transaction<'_>,
    id: &str,
    hash: &str,
    b: &Build,
    report: Value,
) -> Result<Value, Failure> {
    let reworks = plan_state(tx, b).await?;
    let data = insert_report(tx, b, reworks, report).await?;
    if let Some(link) = &b.plan {
        tx.execute(
            "UPDATE work_plan SET revision=revision+1 WHERE id=$1",
            &[&link.plan_id],
        )
        .await?;
    }
    tx.execute(
        "INSERT INTO receipt VALUES ($1,$2,$3,now())",
        &[&id, &hash, &data],
    )
    .await?;
    tx.query_one(
        "SELECT append_event('build.checked',$1)",
        &[&json!({"request_id":id,"result":data})],
    )
    .await?;
    Ok(data)
}

pub(super) async fn insert_report(
    tx: &Transaction<'_>,
    b: &Build,
    reworks: Option<i32>,
    report: Value,
) -> Result<Value, Failure> {
    save_report(
        tx,
        &b.project_id,
        &b.head,
        b.recipe.entry(),
        b.plan.as_ref().map(|p| p.plan_id.as_str()),
        reworks,
        report,
    )
    .await
}
pub(super) async fn save_report(
    tx: &Transaction<'_>,
    project: &str,
    head: &str,
    recipe: &str,
    plan: Option<&str>,
    reworks: Option<i32>,
    report: Value,
) -> Result<Value, Failure> {
    let row = tx
        .query_one(
            "INSERT INTO product_check(project_id,oid,recipe,plan_id,reworks,report)
        VALUES($1,$2,$3,$4,$5,$6) RETURNING id,created_at::text",
            &[&project, &head, &recipe, &plan, &reworks, &report],
        )
        .await?;
    let mut data = report;
    data["report_id"] = json!(row.get::<_, &str>(0));
    data["at"] = json!(row.get::<_, &str>(1));
    Ok(data)
}

impl Store {
    pub(super) async fn product(&self, id: &str, op: Operation) -> Result<Value, Failure> {
        let hash = sha256(&serde_json::to_vec(&op).map_err(|_| INVALID)?);
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let (project, head, recipe, inputs) = match &op {
            Operation::CheckProduct(b) => {
                if let Some(row) = tx
                    .query_opt(
                        "SELECT request_hash,result_json FROM receipt WHERE request_id=$1",
                        &[&id],
                    )
                    .await?
                {
                    if row.get::<_, &str>(0) != hash {
                        return Err(Rejected("id_conflict"));
                    }
                    return Ok(row.get(1));
                }
                if tx
                    .query_opt("SELECT FROM tool_pending WHERE request_id=$1", &[&id])
                    .await?
                    .is_some()
                {
                    return Err(Rejected("id_conflict"));
                }
                plan_state(&tx, b).await?;
                (
                    &b.project_id,
                    &b.head,
                    b.recipe,
                    suite(b.recipe).into_iter().map(|c| c.1).collect::<Vec<_>>(),
                )
            }
            Operation::PreviewProduct(p) => {
                let recipe = p.input.validate().map_err(Rejected)?;
                validate_preview(&tx, p, recipe).await?;
                (&p.project_id, &p.head, recipe, vec![arguments(&p.input)])
            }
            _ => return Err(INVALID),
        };
        let _slot = self.product_slot.try_lock().map_err(|_| Rejected("busy"))?;
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if budget::Limits::get(&tx).await?.gate(self.pressure()).is_some() ||
            tx.query_one("SELECT EXISTS(SELECT FROM tool_pending) OR EXISTS(SELECT FROM run WHERE state IN ('running','cancelling'))",&[]).await?.get::<_,bool>(0) {
            return Err(Rejected("busy"))
        }
        if head.is_empty() || workspace::head(&tx, project, true).await? != *head {
            return Err(STALE);
        }
        let target = super::deployment::required(&tx, project).await?.0;
        let file = workspace::read(&tx, &self.root, project, head, recipe.path()).await?;
        let input =
            json!({"entry":recipe.entry(),"source":file["content"],"inputs":inputs}).to_string();
        let stop = self.stop_product.subscribe();
        tx.commit().await?;
        drop(client);
        let start = std::time::Instant::now();
        let output = sandbox::product(&input, stop.clone()).await;
        let elapsed = start.elapsed().as_millis() as u64;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if stop.has_changed().unwrap_or(true) || self.paused() {
            return Err(Rejected("worker_interrupted"));
        }
        if workspace::head(&tx, project, true).await? != *head
            || super::deployment::required(&tx, project).await?.0 != target
        {
            return Err(STALE);
        }
        if let Operation::PreviewProduct(p) = &op {
            validate_preview(&tx, p, recipe).await?;
            return result(recipe, output, true);
        }
        let Operation::CheckProduct(b) = &op else {
            return Err(INVALID);
        };
        if tx
            .query_opt("SELECT FROM receipt WHERE request_id=$1", &[&id])
            .await?
            .is_some()
        {
            return Err(Rejected("id_conflict"));
        }
        let mut report = result(recipe, output, false)?;
        report["project_id"] = json!(project);
        report["oid"] = json!(head);
        report["recipe"] = json!(recipe);
        report["suite"] = json!(SUITE);
        report["sha256"] = file["sha256"].clone();
        report["elapsed_ms"] = json!(elapsed);
        report["plan_id"] = json!(b.plan.as_ref().map(|p| &p.plan_id));
        let data = record(&tx, id, &hash, b, report).await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(data)
    }
}
