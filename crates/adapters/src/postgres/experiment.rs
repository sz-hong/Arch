//! Owner-mediated R&D. Trials use the regular scheduler, billing ledger and
//! TLS consent checks. A branch has no tool grants or private chat history.
use super::{Failure, budget, runs, sha256};
use Failure::Rejected;
use arch_runtime::{
    context::Policy,
    experiment::{self, Action, Draft, Target, check_text},
    profile::Limits,
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const DENIED: Failure = Rejected("experiment_denied");
const STALE: Failure = Rejected("experiment_stale");

pub(super) async fn direct(
    tx: &Transaction<'_>,
    session: &str,
    profile: &str,
    mut policy: Option<Policy>,
) -> Result<Option<Policy>, Failure> {
    if let Some(p) = &policy {
        if p.route_revision.is_some() || p.release_id.is_some() || p.benchmark.is_some() {
            return Err(DENIED);
        }
        if p.agent.is_some() {
            return Ok(policy);
        }
    }
    if !matches!(profile,"mock"|"mock-metered") && let Some(row)=tx.query_opt(
        "SELECT branch_id FROM experiment_head WHERE session_id=$1 AND profile_id=$2 AND branch_id IS NOT NULL",
        &[&session,&profile]).await?{
        policy.get_or_insert_default().release_id=Some(row.get(0));
    }
    Ok(policy)
}

pub(super) async fn list(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    before: Option<i64>,
) -> Result<Value, Failure> {
    let rows=tx.query("SELECT jsonb_build_object('branch_id',b.id,'source_run',b.source_run,
        'name',m.name,'research',rd.name,'action',b.action,'active',b.current_id=b.id,
        'created_at',b.created_at) FROM experiment_branch b
        JOIN perf_member m ON m.session_id=b.session_id JOIN perf_member rd ON rd.session_id=b.research_session
        WHERE b.project_id=$1 AND (b.session_id=$2 OR b.research_session=$2)
        AND ($3::bigint IS NULL OR b.id<$3) ORDER BY b.id DESC LIMIT 21",
        &[&project,&session,&before]).await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    Ok(json!({"items":items,"before":(rows.len()>20).then(||&items[19]["branch_id"])}))
}

// Appending an action, receipt and audit event is one serialized transaction.
pub(super) async fn record(
    tx: &Transaction<'_>,
    branch: i64,
    action: &str,
    reason: Option<&str>,
    step: Option<i32>,
    run: Option<&str>,
) -> Result<Value, Failure> {
    let row = tx
        .query_one(
            "INSERT INTO experiment_log(branch_id,action,reason,step,run_id)
        VALUES($1,$2,$3,$4,$5) RETURNING revision",
            &[&branch, &action, &reason, &step, &run],
        )
        .await?;
    let revision: i64 = row.get(0);
    let row=tx.query_one("SELECT project_id,session_id,profile_id,research_session,generation FROM experiment_branch WHERE id=$1",&[&branch]).await?;
    Ok(
        json!({"branch_id":branch,"action":action,"revision":revision,"step":step,"run_id":run,
        "project_id":row.get::<_,&str>(0),"session_id":row.get::<_,&str>(1),"profile_id":row.get::<_,&str>(2),
        "research_session":row.get::<_,&str>(3),"generation":row.get::<_,i64>(4)}),
    )
}

pub(super) async fn create(tx: &Transaction<'_>, d: Draft) -> Result<Value, Failure> {
    d.validate().map_err(Rejected)?;
    let row=tx.query_opt("SELECT coalesce(h.revision,0),h.branch_id,coalesce(b.instruction,''),p.limits_json,r.max_output_tokens
        FROM performance_referral f JOIN run r ON r.id=f.run_id JOIN profile p ON p.id=r.profile_id
        JOIN live_session s ON s.id=r.session_id AND s.project_id=r.project_id
        JOIN rd_team t ON t.session_id=f.research_session AND t.project_id=s.project_id
        LEFT JOIN experiment_head h ON h.session_id=s.id AND h.profile_id=r.profile_id
        LEFT JOIN experiment b ON b.id=h.branch_id
        WHERE r.project_id=$1 AND f.run_id=$2 AND t.session_id=$3 AND t.agent_id<>s.agent_id AND t.template='research'
        AND (s.profile_id IS NULL OR s.profile_id=p.id) AND p.disabled_at IS NULL AND p.kind='chat_completions'
        AND NOT EXISTS(SELECT FROM experiment_branch x WHERE x.source_run=f.run_id AND x.action IN ('create','trial','submit'))",
        &[&d.project_id,&d.source_run,&d.research_session]).await?.ok_or(DENIED)?;
    if row.get::<_, &str>(2) == d.instruction.trim() {
        return Err(DENIED);
    }
    let limits: Limits = serde_json::from_value(row.get(3)).map_err(|_| DENIED)?;
    let reserve = limits
        .reserve(row.get(4))
        .and_then(|v| v.checked_mul(2 * d.cases.len() as i64))
        .ok_or(DENIED)?;
    if reserve > d.budget_usd_micro {
        return Err(Rejected("experiment_budget"));
    }
    let branch:i64=tx.query_one("INSERT INTO experiment(source_run,research_session,base_revision,parent_id,instruction,cases,budget_usd_micro)
        VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING id",
        &[&d.source_run,&d.research_session,&row.get::<_,i64>(0),&row.get::<_,Option<i64>>(1),&d.instruction.trim(),&json!(d.cases),&d.budget_usd_micro]).await?.get(0);
    record(tx, branch, "create", None, None, None).await
}

pub(super) async fn get(tx: &Transaction<'_>, project: &str, id: i64) -> Result<Value, Failure> {
    let mut report:Value=tx.query_opt("SELECT to_jsonb(b)||jsonb_build_object(
        'name',m.name,'research',rd.name,'proposal',coalesce(f.reason,'自主研發 · 以獨立 QA 保留題比較'),
        'proof',x.proof,'local_checks',CASE WHEN x.mode='workflow' THEN x.holdout->'checks' END,
        'mode',x.mode,'qa',x.qa,'study_id',x.study_id,'alternate_profile',x.alternate_profile,
        'alternate_model',x.alternate_model,'alternate_endpoint',x.alternate_endpoint,
        'eligible',b.eligible AND (x.branch_id IS NULL OR x.valid IS TRUE),
        'results',coalesce((SELECT jsonb_agg(x ORDER BY step) FROM experiment_result x WHERE branch_id=b.id),'[]'),
        'log',(SELECT jsonb_agg(l ORDER BY revision DESC) FROM experiment_log l WHERE branch_id=b.id),
        'monitor',(SELECT jsonb_build_object('uses',count(*),'passed',count(*) FILTER(WHERE outcome='pass'),
            'returned',count(*) FILTER(WHERE outcome='return'),'failed',count(*) FILTER(WHERE state='failed'),
            'unsettled',count(*) FILTER(WHERE usage IN ('pending','held')),'spend',coalesce(sum(actual),0))
            FROM perf_run w JOIN run_context c USING(run_id) WHERE c.policy ? 'release_id' AND c.policy->>'release_id'=b.id::text))
        FROM experiment_branch b JOIN perf_member m ON m.session_id=b.session_id
        JOIN perf_member rd ON rd.session_id=b.research_session LEFT JOIN rd_comparison_state x ON x.branch_id=b.id
        LEFT JOIN performance_referral f ON f.run_id=b.source_run AND x.branch_id IS NULL
        WHERE b.project_id=$1 AND b.id=$2",&[&project,&id]).await?.ok_or(DENIED)?.get(0);
    let cross = report["mode"] == "model";
    let local = report["mode"] == "workflow";
    if cross {
        report["baseline"] = report["model"].clone();
    }
    let results = report["results"].as_array().ok_or(DENIED)?;
    let total = report["cases"].as_array().ok_or(DENIED)?.len();
    // Workflow evidence is the pinned sandbox report for these exact QA
    // inputs. Never invent a model run, metered token or invoice for it.
    let mut passed = [0_i64; 2];
    if local {
        let checks = report["local_checks"]
            .as_array()
            .filter(|c| c.len() == total)
            .ok_or(DENIED)?;
        passed[1] = checks.iter().filter(|v| **v == true).count() as i64;
    }
    let mut cost = [0_i64; 2];
    let mut status = "ready";
    for (k, item) in results.iter().enumerate() {
        let step = if local { k * 2 } else { k };
        let side = step % 2;
        if item["step"] != step {
            return Err(DENIED);
        }
        if matches!(
            item["state"].as_str(),
            Some("running" | "queued" | "cancelling")
        ) {
            status = "waiting";
        } else if item["state"] != "completed"
            || item["status"] != "settled"
            || item["input_tokens"].is_null()
            || item["output_tokens"].is_null()
            || item["actual"].as_i64() > item["reserved"].as_i64()
        {
            status = "incomplete";
        } else if item["system_hash"].is_null() || item["system_hash"] != results[0]["system_hash"]
        {
            status = "configuration";
        } else if item["reported"].as_str().is_none_or(str::is_empty)
            || item["reported"] != results[if cross { side } else { 0 }]["reported"]
            || (cross && side == 1 && item["reported"] == results[0]["reported"])
        {
            status = "model";
        }
        passed[side] += i64::from(item["passed"] == true);
        cost[side] += item["actual"].as_i64().unwrap_or(0);
    }
    let complete = results.len() == if local { total } else { total * 2 };
    if status == "ready" && complete {
        status = experiment::gate(total as i64, passed[0], passed[1], cost[0], cost[1]);
    }
    if !report["mode"].is_null() && !complete {
        for case in report["cases"].as_array_mut().ok_or(DENIED)? {
            case["expected"] = Value::Null;
        }
    }
    report["gate"] = json!(status);
    report["passed"] = json!(passed);
    report["cost"] = json!(cost);
    Ok(report)
}

async fn checked(tx: &Transaction<'_>, t: &Target) -> Result<Value, Failure> {
    let b = get(tx, &t.project_id, t.branch_id).await?;
    if b["revision"] != t.revision || b["generation"] != t.generation {
        return Err(STALE);
    }
    Ok(b)
}

fn valid(b: &Value) -> bool {
    b["eligible"] == true && b["generation"] == b["base_revision"]
}

struct Next {
    branch: Value,
    step: i32,
    prompt: String,
    policy: Policy,
    estimate: budget::Estimate,
    approval: String,
}

async fn next(tx: &Transaction<'_>, t: &Target) -> Result<Next, Failure> {
    let mut b = checked(tx, t).await?;
    if !valid(&b)
        || !matches!(b["action"].as_str(), Some("create" | "trial"))
        || b["gate"] != "ready"
    {
        return Err(DENIED);
    }
    let index = b["results"].as_array().ok_or(DENIED)?.len();
    let step = if b["mode"] == "workflow" {
        index * 2
    } else {
        index
    };
    let cross = b["mode"] == "model";
    // Each arm stays under its own assignment. A neutral benchmark omits
    // job titles, private instructions and any active production release.
    if cross && step % 2 == 1 {
        for (field, other) in [
            ("session_id", "research_session"),
            ("profile_id", "alternate_profile"),
            ("model", "alternate_model"),
            ("endpoint", "alternate_endpoint"),
        ] {
            b[field] = b[other].clone();
        }
    }
    let instruction = if cross {
        ""
    } else if step % 2 == 0 {
        b["baseline"].as_str().unwrap_or("")
    } else {
        b["instruction"].as_str().ok_or(DENIED)?
    };
    let prompt = experiment::prompt(
        instruction,
        b["cases"][step / 2]["input"].as_str().ok_or(DENIED)?,
    );
    let policy = Policy {
        history_turns: Some(0),
        benchmark: cross.then_some(t.branch_id),
        ..Default::default()
    };
    let estimate = budget::estimate(
        tx,
        &t.project_id,
        b["session_id"].as_str().ok_or(DENIED)?,
        b["profile_id"].as_str().ok_or(DENIED)?,
        &prompt,
        b["max_output_tokens"].as_u64().ok_or(DENIED)? as u32,
        &policy,
    )
    .await?;
    if b["cost"][0].as_i64().ok_or(DENIED)? + b["cost"][1].as_i64().ok_or(DENIED)? + estimate.cost
        > b["budget_usd_micro"].as_i64().ok_or(DENIED)?
    {
        return Err(Rejected("experiment_budget"));
    }
    let approval = sha256(
        json!([t, step, estimate.approval.as_deref().ok_or(DENIED)?])
            .to_string()
            .as_bytes(),
    );
    Ok(Next {
        branch: b,
        step: step as i32,
        prompt,
        policy,
        estimate,
        approval,
    })
}

pub(super) async fn preview(tx: &Transaction<'_>, t: Target) -> Result<Value, Failure> {
    let n = next(tx, &t).await?;
    Ok(
        json!({"step":n.step,"approval":n.approval,"reserved_usd_micro":n.estimate.cost,
        "model":n.branch["model"],"endpoint":n.branch["endpoint"],"max_output_tokens":n.branch["max_output_tokens"],
        "messages":serde_json::from_str::<Value>(&n.estimate.text).map_err(|_|DENIED)?}),
    )
}

pub(super) async fn run(
    tx: &Transaction<'_>,
    t: Target,
    approval: &str,
    id: &str,
    hash: &str,
    mismatch: bool,
) -> Result<Value, Failure> {
    if mismatch || budget::overrun(tx).await? {
        return Err(Rejected("reconciliation_required"));
    }
    let n = next(tx, &t).await?;
    if n.approval != approval {
        return Err(Rejected("approval_required"));
    }
    let r = runs::start(
        tx,
        (id, hash, n.estimate.approval.as_deref(), Some(&n.policy)),
        &t.project_id,
        n.branch["session_id"].as_str().ok_or(DENIED)?,
        n.branch["profile_id"].as_str().ok_or(DENIED)?,
        &n.prompt,
        n.branch["max_output_tokens"].as_u64().ok_or(DENIED)? as u32,
    )
    .await?;
    record(
        tx,
        t.branch_id,
        "trial",
        None,
        Some(n.step),
        Some(r["run_id"].as_str().ok_or(DENIED)?),
    )
    .await
}

pub(super) async fn decide(
    tx: &Transaction<'_>,
    t: Target,
    action: Action,
    reason: &str,
) -> Result<Value, Failure> {
    check_text(reason, 512).map_err(Rejected)?;
    let b = checked(tx, &t).await?;
    let state = b["action"].as_str().ok_or(DENIED)?;
    let open = matches!(state, "create" | "trial" | "submit");
    let advisory = matches!(b["mode"].as_str(), Some("model" | "workflow" | "skill"));
    let action = match action {
        Action::Endorse if advisory && state == "submit" && valid(&b) && b["gate"] == "pass" => {
            "endorse"
        }
        Action::Submit if state == "trial" && valid(&b) && b["gate"] == "pass" => "submit",
        Action::Reject if open && b["gate"] != "waiting" => "reject",
        Action::Deploy if !advisory && state == "submit" && valid(&b) && b["gate"] == "pass" => {
            if tx.query_one("SELECT paused<>0 OR EXISTS(SELECT FROM run WHERE session_id=$1 AND state IN ('queued','running','cancelling')) FROM company",
                &[&b["session_id"].as_str().ok_or(DENIED)?]).await?.get::<_,bool>(0){return Err(Rejected("busy"))}
            "deploy"
        }
        // Owner can always withdraw, including after staff leave or the company pauses.
        Action::Rollback if state == "deploy" && b["current_id"] == t.branch_id => {
            for r in tx.query("SELECT r.id FROM run r JOIN run_context c ON c.run_id=r.id
                WHERE r.state IN ('queued','running','cancelling') AND (
                    (r.session_id=$1 AND c.policy->>'release_id'=$2) OR EXISTS(SELECT FROM experiment_log l JOIN experiment b ON b.id=l.branch_id
                    WHERE l.run_id=r.id AND b.parent_id::text=$2))",
                &[&b["session_id"].as_str().ok_or(DENIED)?,&t.branch_id.to_string()]).await?{
                runs::cancel(tx,&t.project_id,r.get(0)).await?;
            }
            "rollback"
        }
        _ => return Err(DENIED),
    };
    record(tx, t.branch_id, action, Some(reason.trim()), None, None).await
}
