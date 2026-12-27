//! One bounded portfolio inspection per scheduler pass. The report, independent
//! check, action and audit events commit together under the store's writer lock.
use super::{Failure, operations, oversight, performance::reason};
use Failure::Rejected;
use arch_runtime::{
    management::{Decision, Goal, Strategy, valid_schedule},
    operations::{Policy, Transfer, fits},
};
use serde_json::{Value, json};
use tokio_postgres::{Error, Transaction};

const STALE: Failure = Rejected("management_stale");
const INVALID: Failure = Rejected("invalid_request");

async fn mission(tx: &Transaction<'_>) -> Result<Value, Failure> {
    Ok(tx
        .query_opt(
            "SELECT to_jsonb(g) FROM management_goal g ORDER BY revision DESC LIMIT 1",
            &[],
        )
        .await?
        .map_or_else(|| json!({"revision":0,"goal":""}), |r| r.get(0)))
}

async fn mandate(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    Ok(tx.query_opt("SELECT to_jsonb(m) FROM operations_current o LEFT JOIN management_current m USING(project_id)
        WHERE o.project_id=$1",&[&project]).await?.ok_or(Rejected("operations_denied"))?
        .get::<_,Option<Value>>(0).unwrap_or_else(||json!({"revision":0,"current_goal":false})))
}

pub(super) async fn goal(tx: &Transaction<'_>, d: Goal) -> Result<Value, Failure> {
    let text = reason(&d.goal)?;
    let note = reason(&d.reason)?;
    if mission(tx).await?["revision"] != d.revision {
        return Err(STALE);
    }
    let revision: i64 = tx
        .query_one(
            "INSERT INTO management_goal(goal,reason) VALUES($1,$2) RETURNING revision",
            &[&text, &note],
        )
        .await?
        .get(0);
    Ok(json!({"revision":revision}))
}

pub(super) async fn strategy(tx: &Transaction<'_>, d: Strategy) -> Result<Value, Failure> {
    if !valid_schedule(d.interval_hours, d.auto_balance) {
        return Err(INVALID);
    }
    let text = reason(&d.objective)?;
    let note = reason(&d.reason)?;
    if d.goal_revision <= 0
        || mission(tx).await?["revision"] != d.goal_revision
        || mandate(tx, &d.project_id).await?["revision"] != d.revision
    {
        return Err(STALE);
    }
    let revision:i64=tx.query_one("INSERT INTO management_strategy(project_id,goal_revision,objective,interval_hours,auto_balance,reason)
        VALUES($1,$2,$3,$4,$5,$6) RETURNING revision",
        &[&d.project_id,&d.goal_revision,&text,&d.interval_hours,&d.auto_balance,&note]).await?.get(0);
    Ok(
        json!({"project_id":d.project_id,"revision":revision,"interval_hours":d.interval_hours,"auto_balance":d.auto_balance}),
    )
}

pub(super) async fn get(
    tx: &Transaction<'_>,
    project: &str,
    before: Option<i64>,
) -> Result<Value, Failure> {
    if before.is_some_and(|v| v <= 0) {
        return Err(INVALID);
    }
    let strategy = mandate(tx, project).await?;
    let rows=tx.query("SELECT to_jsonb(r)||jsonb_build_object('decision',to_jsonb(d),'goal',g.goal,'objective',s.objective,
        'latest',r.id=(SELECT max(id) FROM management_report WHERE project_id=$1))
        FROM management_report r JOIN management_strategy s ON s.revision=r.strategy
        JOIN management_goal g ON g.revision=s.goal_revision LEFT JOIN management_decision d ON d.report_id=r.id
        WHERE r.project_id=$1 AND ($2::bigint IS NULL OR r.id<$2) ORDER BY r.id DESC LIMIT 11",&[&project,&before]).await?;
    let reports: Vec<Value> = rows.iter().take(10).map(|r| r.get(0)).collect();
    let next = (rows.len() > 10).then(|| &reports[9]["id"]);
    let frozen:bool=tx.query_one("SELECT EXISTS(SELECT FROM suspended_agent f JOIN agent a ON a.id=f.agent_id WHERE a.role='gm')",&[]).await?.get(0);
    Ok(
        json!({"mission":mission(tx).await?,"strategy":strategy,"reports":reports,"before":next,"frozen":frozen}),
    )
}

async fn snapshot(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    let cost = operations::costs(tx, project).await?;
    let workload:Value=tx.query_one("WITH work AS (
        SELECT n.plan_id,n.key,n.state,n.reason,n.session_id,l.id IS NULL OR m.disabled_at IS NOT NULL AS unavailable
        FROM work_plan p JOIN work_node n ON n.plan_id=p.id JOIN assignment a ON a.session_id=n.session_id
        JOIN profile m ON m.id=a.profile_id LEFT JOIN live_session l ON l.id=n.session_id
        WHERE p.project_id=$1 AND p.state IN ('active','review')
    ), teams AS (
        SELECT key,count(*) AS total,count(*) FILTER(WHERE state='verified') AS verified,
        count(*) FILTER(WHERE state='blocked') AS blocked,
        count(*) FILTER(WHERE unavailable AND state<>'verified') AS unavailable,
        count(*) FILTER(WHERE state='approval') AS approval,
        count(*) FILTER(WHERE state='review') AS review,
        min(reason) FILTER(WHERE state='blocked') AS issue
        FROM work GROUP BY key
    ) SELECT jsonb_build_object('teams',coalesce(jsonb_agg(teams ORDER BY key),'[]'),
        'build_failures',ARRAY(SELECT recipe FROM (
            SELECT DISTINCT ON (recipe) recipe,report->>'passed' AS passed FROM product_check
            WHERE project_id=$1 AND oid=(SELECT oid FROM ws_version WHERE project_id=$1 AND kind<>'agent' ORDER BY seq DESC LIMIT 1)
            ORDER BY recipe,seq DESC) recent WHERE passed='false'),
        'plans',(SELECT count(DISTINCT plan_id) FROM work),
        'acceptance',(SELECT count(*) FROM work_plan WHERE project_id=$1 AND state='review'),
        'overloaded',(SELECT count(*) FROM operations_staff WHERE project_id=$1 AND load>=2),
        'blocked',coalesce(sum(blocked),0),'unavailable',coalesce(sum(unavailable),0),
        'approval',coalesce(sum(approval),0),'review',coalesce(sum(review),0),
        'total',coalesce(sum(total),0),'verified',coalesce(sum(verified),0)) FROM teams",
        &[&project]).await?.get(0);
    let risk = match cost["forecast"].as_i64() {
        None => Some("unknown"),
        Some(_) if cost["pending"] != 0 => Some("pending"),
        Some(amount)
            if !fits(
                cost["cap"].as_i64(),
                cost["spent"].as_i64().ok_or(INVALID)?,
                cost["held"].as_i64().ok_or(INVALID)?,
                amount,
            ) =>
        {
            Some("project")
        }
        Some(amount) if amount > cost["available"].as_i64().ok_or(INVALID)? => Some("company"),
        _ => None,
    };
    let proposal = if cost["suspended"] == true {
        Value::Null
    } else if risk.is_some() {
        json!({"action":"suspend","revision":cost["revision"],"risk":risk})
    } else {
        tx.query_opt("SELECT jsonb_build_object('action','rebalance','plan_id',p.id,'revision',p.revision,
                'node',n.key,'title',n.title,'state',n.state,'attempt',n.attempt,'from',a.name,'to',b.name,
                'old_session',a.id,'session_id',b.session_id,'load',a.load,'new_load',b.load,
                'model',a.model,'new_model',b.model) FROM work_plan p JOIN work_node n ON n.plan_id=p.id
            JOIN operations_staff a ON a.id=n.session_id
            JOIN operations_candidate b ON b.plan_id=p.id AND b.key=n.key
            WHERE p.project_id=$1 AND (n.state='blocked' OR a.load>=b.load+2)
            ORDER BY (n.state='blocked') DESC,(a.load-b.load) DESC,p.created_at,p.id,n.position LIMIT 1",
            &[&project]).await?.map_or(Value::Null,|r|r.get(0))
    };
    Ok(json!({"cost":cost,"work":workload,"risk":risk,"proposal":proposal}))
}

async fn apply(
    tx: &Transaction<'_>,
    project: &str,
    id: i64,
    snap: &Value,
    note: &str,
    automatic: bool,
) -> Result<Value, Failure> {
    let p = &snap["proposal"];
    let c = &snap["cost"];
    let outcome = match p["action"].as_str() {
        Some("suspend") if !automatic => {
            operations::set(
                tx,
                Policy {
                    project_id: project.into(),
                    revision: c["revision"].as_i64().ok_or(STALE)?,
                    priority: serde_json::from_value(c["priority"].clone()).map_err(|_| STALE)?,
                    suspended: true,
                    cap: c["cap"].as_i64(),
                    reason: note.into(),
                },
            )
            .await?
        }
        Some("rebalance") => {
            operations::transfer(
                tx,
                Transfer {
                    project_id: project.into(),
                    plan_id: p["plan_id"].as_str().ok_or(STALE)?.into(),
                    node: p["node"].as_str().ok_or(STALE)?.into(),
                    revision: serde_json::from_value(p["revision"].clone()).map_err(|_| STALE)?,
                    session_id: p["session_id"].as_str().ok_or(STALE)?.into(),
                    reason: note.into(),
                },
            )
            .await?
        }
        _ => return Err(STALE),
    };
    let actor = if automatic { "gm" } else { "owner" };
    tx.execute(
        "INSERT INTO management_decision VALUES($1,$2,true,$3,$4,DEFAULT)",
        &[&id, &actor, &note, &outcome],
    )
    .await?;
    Ok(outcome)
}

pub(super) async fn inspect(
    tx: &Transaction<'_>,
    project: &str,
    revision: i64,
    scheduled: bool,
) -> Result<Value, Failure> {
    oversight::gm_available(tx).await?;
    let strategy = mandate(tx, project).await?;
    if strategy["current_goal"] != true || strategy["revision"] != revision {
        return Err(STALE);
    }
    let mut snap = snapshot(tx, project).await?;
    // Don't keep asking about a declined proposal on every timer tick.
    // A manual review can always request a fresh decision.
    let declined = scheduled && !snap["proposal"].is_null() && tx.query_one(
        "SELECT EXISTS(SELECT FROM management_report r JOIN management_decision d ON d.report_id=r.id
            WHERE r.strategy=$1 AND NOT d.approved AND r.snapshot->'proposal'=$2 AND r.snapshot->'cost'=$3)",
        &[&revision,&snap["proposal"],&snap["cost"]]).await?.get::<_,bool>(0);
    let review = if declined {
        snap["proposal"] = Value::Null;
        "declined"
    } else if snap["proposal"].is_null() {
        "observe"
    } else if scheduled
        && snap["proposal"]["action"] == "rebalance"
        && strategy["auto_balance"] == true
    {
        oversight::review_balance(tx, project, revision, &snap["proposal"]).await?
    } else {
        "owner_required"
    };
    let id: i64 = tx
        .query_one(
            "INSERT INTO management_report(project_id,strategy,scheduled,snapshot,review)
        VALUES($1,$2,$3,$4,$5) RETURNING id",
            &[&project, &revision, &scheduled, &snap, &review],
        )
        .await?
        .get(0);
    let moved = review == "cleared";
    if moved {
        apply(
            tx,
            project,
            id,
            &snap,
            "總經理依專案授權平衡同部門工作量",
            true,
        )
        .await?;
    }
    tx.query_one("SELECT management_event($1,$2)", &[&id, &moved])
        .await?;
    Ok(json!({"project_id":project,"report_id":id,"action":review}))
}

pub(super) async fn decide(tx: &Transaction<'_>, d: Decision) -> Result<Value, Failure> {
    let project = &d.project_id;
    let note = reason(&d.reason)?;
    let stored: Value = tx
        .query_opt(
            "SELECT r.snapshot FROM management_report r JOIN management_current s
        ON s.project_id=r.project_id AND s.revision=r.strategy AND s.current_goal
        WHERE r.project_id=$1 AND r.id=$2 AND r.snapshot->>'proposal' IS NOT NULL
          AND NOT EXISTS(SELECT FROM management_report WHERE project_id=$1 AND id>r.id)
          AND NOT EXISTS(SELECT FROM management_decision WHERE report_id=r.id)",
            &[project, &d.report_id],
        )
        .await?
        .ok_or(STALE)?
        .get(0);
    let outcome = if d.approve {
        oversight::gm_available(tx).await?;
        let now = snapshot(tx, project).await?;
        if now["proposal"] != stored["proposal"] || now["cost"] != stored["cost"] {
            return Err(STALE);
        }
        apply(tx, project, d.report_id, &now, note, false).await?
    } else {
        tx.execute(
            "INSERT INTO management_decision VALUES($1,'owner',false,$2,'{}',DEFAULT)",
            &[&d.report_id, &note],
        )
        .await?;
        json!({"action":"decline"})
    };
    Ok(
        json!({"project_id":project,"report_id":d.report_id,"action":outcome["action"],"outcome":outcome}),
    )
}

pub(super) async fn due(tx: &Transaction<'_>) -> Result<bool, Error> {
    let Some(row) = tx
        .query_opt(
            "SELECT project_id,revision FROM management_current
        WHERE current_goal AND due<=now() AND NOT EXISTS(
            SELECT FROM suspended_agent f JOIN agent a ON a.id=f.agent_id WHERE a.role='gm')
        ORDER BY due,project_id LIMIT 1",
            &[],
        )
        .await?
    else {
        return Ok(false);
    };
    let project: &str = row.get(0);
    let revision: i64 = row.get(1);
    // Roll back a failed inspection as a unit. Record the failure once for
    // this interval without stopping dispatch or spinning on a broken project.
    tx.batch_execute("SAVEPOINT inspection").await?;
    if inspect(tx, project, revision, true).await.is_err() {
        tx.batch_execute("ROLLBACK TO inspection").await?;
        let id: i64 = tx
            .query_one(
                "INSERT INTO management_report(project_id,strategy,scheduled,snapshot,review)
            VALUES($1,$2,true,'{}','inspection_failed') RETURNING id",
                &[&project, &revision],
            )
            .await?
            .get(0);
        tx.query_one("SELECT management_event($1,false)", &[&id])
            .await?;
    }
    tx.batch_execute("RELEASE inspection").await?;
    Ok(true)
}
