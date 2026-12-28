//! Product acceptance links an immutable plan revision to a tested Git version.
//! A planning-only decision never creates a product receipt.
use super::{Failure, Failure::Rejected, deployment, release, sha256, workspace};
use arch_runtime::{context::sensitive, planning::Goal, product::Recipe};
use serde_json::{Value, json};
use std::path::Path;
use tokio_postgres::Transaction;

const INVALID: Failure = Rejected("invalid_request");
const STALE: Failure = Rejected("delivery_stale");

pub(super) fn kind(goal: &Goal, workflow: &str) -> Result<&'static str, Failure> {
    let kind = match goal.deliverable.as_str() {
        "" if workflow == "product.v1" => "software",
        "" | "report" => "report",
        "orders" => "orders",
        "software" => "software",
        "site" => "site",
        _ => return Err(INVALID),
    };
    let title = &goal.site_title;
    if (kind == "site") == title.is_empty()
        || title.trim() != title
        || title.len() > 120
        || title.contains(['<', '>'])
        || title.chars().any(char::is_control)
        || sensitive(title)
    {
        return Err(INVALID);
    }
    Ok(kind)
}

fn required(goal: &str, kind: &str) -> Vec<&'static str> {
    if kind == "orders" {
        return vec!["orders"];
    }
    if kind == "site" {
        return vec!["static-html-v1"];
    }
    let recipes = Recipe::for_goal(goal);
    if recipes.is_empty() {
        vec!["project"]
    } else {
        recipes.into_iter().map(Recipe::entry).collect()
    }
}

pub(super) fn order_targets(t: &Value) -> bool {
    t["frontend"] == "Cloudflare Pages"
        && t["backend"] == "Render Web Service"
        && t["database"] == "Render Postgres"
}

pub(super) async fn staffed(
    tx: &Transaction<'_>,
    project: &str,
    plan: &str,
) -> Result<bool, Failure> {
    Ok(tx.query_opt("SELECT FROM work_node e JOIN work_node q ON e.plan_id=q.plan_id
        JOIN live_session eng ON eng.id=e.session_id AND eng.project_id=$1
        JOIN live_session qa ON qa.id=q.session_id AND qa.project_id=$1 AND qa.agent_id<>eng.agent_id
        JOIN department a ON a.id=eng.department_id AND a.template='engineering'
        JOIN department b ON b.id=qa.department_id AND b.template='qa'
        WHERE e.plan_id=$2 AND e.key='engineering' AND q.key='qa' AND e.state='verified' AND q.state='verified'",
        &[&project,&plan]).await?.is_some())
}

pub(super) async fn inspect(
    tx: &Transaction<'_>,
    root: &Path,
    plan: &Value,
) -> Result<Value, Failure> {
    let kind = plan["deliverable"].as_str().ok_or(INVALID)?;
    if !matches!(kind, "software" | "site" | "orders") {
        return Ok(Value::Null);
    }
    let p = plan["project_id"].as_str().ok_or(INVALID)?;
    let id = plan["id"].as_str().ok_or(INVALID)?;
    let head = workspace::head(tx, p, false).await?;
    let d = deployment::state(tx, p).await?["current"].take();
    let needs = required(plan["goal"].as_str().ok_or(INVALID)?, kind);
    let checks = plan["checks"].as_array().ok_or(INVALID)?;
    let mut out = json!({"plan_id":id,"project_id":p,"revision":plan["revision"],"deliverable":kind,
        "required":needs,"head":head,"deployment":d["oid"],"environment":d["targets"]["environment"],
        "frontend":d["targets"]["frontend"],"checks":checks,"site_title":plan["site_title"]});
    if plan["state"] == "accepted" {
        let row=tx.query_opt("SELECT evidence,approval,accepted_at::text FROM delivery_acceptance WHERE project_id=$1 AND plan_id=$2",&[&p,&id]).await?.ok_or(STALE)?;
        let proof: Value = row.get(0);
        out["same_version"] = json!(
            proof["head"] == head
                && proof["deployment"] == d["oid"]
                && checks
                    .iter()
                    .all(|c| c["current"] == true && c["environment_current"] == true)
        );
        out["accepted"] =
            json!({"evidence":proof,"approval":row.get::<_,&str>(1),"at":row.get::<_,&str>(2)});
        out["release"]=tx.query_opt("SELECT jsonb_build_object('revision',revision,'phase',state->'phase',
            'action',state->'action','provider',state#>'{artifact,request,provider}','snapshot',state#>'{artifact,snapshot}',
            'hash',state#>'{artifact,hash}','at',recorded_at,'pending',state->'pending')
            FROM release_log WHERE project_id=$1 AND state#>>'{artifact,request,plan_id}'=$2 ORDER BY revision DESC LIMIT 1",
            &[&p,&id]).await?.map_or(Value::Null,|v|v.get(0));
        return Ok(out);
    }
    let blocker = if plan["state"] != "review" {
        "planning"
    } else if plan["developing"] == true {
        "developing"
    } else if !staffed(tx, p, id).await? {
        "staff"
    } else if d.is_null() {
        "deployment"
    } else if d["roadmap"].is_null() {
        "roadmap"
    } else if kind == "orders" && !order_targets(&d["targets"]) {
        "order_targets"
    } else if head.is_empty() {
        "code"
    } else if checks
        .iter()
        .any(|c| c["current"] != true || c["passed"] != true)
    {
        "tests"
    } else if checks.iter().any(|c| c["environment_current"] != true) {
        "environment"
    } else if kind == "site" {
        if d["targets"]["frontend"] == "none" {
            "frontend"
        } else {
            out["site"] = release::site_report(
                tx,
                root,
                p,
                &head,
                plan["site_title"].as_str().ok_or(INVALID)?,
            )
            .await?;
            if out["site"]["passed"] == true {
                ""
            } else {
                "site"
            }
        }
    } else if needs
        .iter()
        .any(|name| !checks.iter().any(|c| c["recipe"] == *name))
    {
        "missing"
    } else {
        ""
    };
    out["blocker"] = json!(blocker);
    if blocker.is_empty() {
        out["approval"] = json!(sha256(out.to_string().as_bytes()));
    }
    Ok(out)
}

pub(super) async fn accept(
    tx: &Transaction<'_>,
    root: &Path,
    p: &str,
    id: &str,
    checks: &Value,
    approval: &str,
) -> Result<Value, Failure> {
    let mut plan: Value = tx
        .query_one(
            "SELECT to_jsonb(p) FROM work_plan p WHERE project_id=$1 AND id=$2",
            &[&p, &id],
        )
        .await?
        .get(0);
    plan["checks"] = checks.clone();
    let evidence = inspect(tx, root, &plan).await?;
    if evidence.is_null() {
        return if approval.is_empty() {
            Ok(Value::Null)
        } else {
            Err(STALE)
        };
    }
    let key = evidence["approval"]
        .as_str()
        .ok_or(Rejected("build_required"))?;
    // A linked build increments plan.revision. A site can change independently.
    if (matches!(plan["deliverable"].as_str(), Some("site" | "orders")) || !approval.is_empty())
        && approval != key
    {
        return Err(STALE);
    }
    tx.execute(
        "INSERT INTO delivery_acceptance(project_id,plan_id,oid,deployment_oid,approval,evidence)
        VALUES ($1,$2,$3,$4,$5,$6)",
        &[
            &p,
            &id,
            &evidence["head"].as_str(),
            &evidence["deployment"].as_str(),
            &key,
            &evidence,
        ],
    )
    .await?;
    Ok(evidence)
}
