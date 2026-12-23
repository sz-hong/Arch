//! Read the current evidence on every decision, including corrections.
//! All writes use the normal IPC receipt and audit transaction.
use super::{Failure, memory, performance::reason, sha256};
use Failure::Rejected;
use arch_runtime::{
    learning::{Action, Assessment, Decision, Scope, WINDOW, practice, proficiency, trend},
    memory::{Publication, Visibility},
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const DENIED: Failure = Rejected("learning_denied");
const STALE: Failure = Rejected("learning_stale");

async fn member(tx: &Transaction<'_>, q: &Scope) -> Result<Value, Failure> {
    Ok(tx
        .query_opt(
            "SELECT jsonb_build_object('active',active,'role',template,'department',department_id)
        FROM perf_member WHERE project_id=$1 AND session_id=$2",
            &[&q.project_id, &q.session_id],
        )
        .await?
        .ok_or(DENIED)?
        .get(0))
}

// A return only counts when the reviewed cause is attributable to work
// quality. Mixed organizational or infrastructure issues stay in the profile.
const SAMPLES: &str = "
WITH ranked AS (
    SELECT config,model,reported,task,seq,run_id,revision,created_at,actual,verdict,causes,
        history_turns,max_output_tokens,
        count(*) OVER (PARTITION BY config) AS total,
        row_number() OVER (PARTITION BY config ORDER BY seq DESC) AS pos
    FROM perf_run
    WHERE project_id=$1 AND session_id=$2 AND dispatched AND state='completed'
      AND NOT simulated AND usage='settled' AND input_tokens IS NOT NULL AND output_tokens IS NOT NULL
      AND actual IS NOT NULL AND system_hash IS NOT NULL AND config IS NOT NULL
      AND coalesce(reported,'')<>'' AND coalesce(attempt,1)=1
      AND (verdict='pass' OR (verdict='return' AND causes <@ ARRAY['agent','model','knowledge','skill']))
)
SELECT config,model,reported,task,max(total),jsonb_agg(jsonb_build_object(
    'seq',seq,'run_id',run_id,'revision',revision,'at',created_at,'cost',actual,
    'passed',verdict='pass','causes',causes) ORDER BY seq DESC),
    max(history_turns),max(max_output_tokens)::bigint,
    max((SELECT c.policy->>'release_id' FROM run_context c WHERE c.run_id=ranked.run_id))
        FILTER (WHERE pos=1)
FROM ranked WHERE pos <= 40 GROUP BY config,model,reported,task
ORDER BY (config=$3) DESC,max(seq) DESC LIMIT 17";

fn passes(rows: &[Value]) -> usize {
    rows.iter().filter(|r| r["passed"] == true).count()
}

fn window(rows: &[Value]) -> Value {
    let spend: i128 = rows
        .iter()
        .filter_map(|r| r["cost"].as_i64())
        .map(i128::from)
        .sum();
    json!({"passed":passes(rows),"count":rows.len(),"from":rows.last().map(|x|&x["at"]),
        "to":rows.first().map(|x|&x["at"]),"avg_cost":spend.checked_div(rows.len() as i128).map(|x|x as i64)})
}

async fn observations(tx: &Transaction<'_>, q: &Scope, m: &Value) -> Result<Value, Failure> {
    let plan:Value=tx.query_one("SELECT (SELECT to_jsonb(t) FROM (SELECT revision,config,cutoff,action,evidence,note,created_at
        FROM learning_log WHERE session_id=$1 AND action<>'share' ORDER BY revision DESC LIMIT 1)t)",
        &[&q.session_id]).await?.get::<_,Option<Value>>(0).unwrap_or(Value::Null);
    let open = plan["action"] == "start";
    let active_config = if open { plan["config"].as_str() } else { None };
    let logs: Value = tx
        .query_one(
            "SELECT coalesce(jsonb_agg(x ORDER BY revision DESC),'[]') FROM
        (SELECT revision,action,config,note,created_at,source_id,evidence FROM learning_log
        WHERE session_id=$1 ORDER BY revision DESC LIMIT 20)x",
            &[&q.session_id],
        )
        .await?
        .get(0);
    let rows = tx
        .query(SAMPLES, &[&q.project_id, &q.session_id, &active_config])
        .await?;
    let mut groups = Vec::new();
    for row in rows.iter().take(16) {
        let config: &str = row.get(0);
        let data: Value = row.get(5);
        let all = data.as_array().ok_or(DENIED)?;
        let latest = &all[..WINDOW.min(all.len())];
        let previous = &all[latest.len()..(2 * WINDOW).min(all.len())];
        let tracking = active_config == Some(config);
        let after = if tracking {
            latest
                .iter()
                .take_while(|v| v["seq"].as_i64() > plan["cutoff"].as_i64())
                .count()
        } else {
            0
        };
        let personal: Vec<_> = latest
            .iter()
            .filter(|v| {
                v["causes"].as_array().is_some_and(|causes| {
                    causes
                        .iter()
                        .any(|x| matches!(x.as_str(), Some("knowledge" | "agent" | "skill")))
                })
            })
            .collect();
        let causes: Vec<_> = personal
            .iter()
            .flat_map(|r| r["causes"].as_array().unwrap())
            .filter_map(Value::as_str)
            .collect();
        let proposed = (latest.len() == WINDOW && personal.len() >= 2)
            .then(|| practice(m["role"].as_str().unwrap_or_default(), &causes));
        let history: Vec<_> = all.chunks_exact(WINDOW).rev().map(window).collect();
        let state = trend(passes(latest), passes(previous), all.len());
        let evidence = json!({"policy":"learning-v1","recent":latest,"previous":previous,"trend":state,"practice":proposed});
        let stamp = sha256(
            json!([
                q.project_id,
                q.session_id,
                config,
                evidence,
                plan["revision"],
                logs[0]["revision"]
            ])
            .to_string()
            .as_bytes(),
        );
        groups.push(json!({"config":config,"model":row.get::<_,&str>(1),"reported":row.get::<_,&str>(2),
            "history_turns":row.get::<_,i32>(6),"max_output_tokens":row.get::<_,i64>(7),"release":row.get::<_,Option<&str>>(8),
            "task":row.get::<_,&str>(3),"total":row.get::<_,i64>(4),"history":history,
            "current":window(latest),"prior":window(previous),"evidence":evidence,"stamp":stamp,
            "tracking":tracking,"progress":window(&latest[..after]),
            "start":!open && proposed.is_some(),"complete":tracking && after==WINDOW && passes(latest)>=4,
            "share":!m["department"].is_null() && passes(latest)==WINDOW}));
    }
    // Corrections can remove every qualifying observation. Preserve the
    // ability to close that plan without admitting its old results as new.
    if open && !groups.iter().any(|g| g["tracking"] == true) {
        groups.insert(0,json!({"config":plan["config"],"model":"原配置","reported":"無有效樣本","task":"unknown",
            "total":0,"history":[],"current":window(&[]),"prior":window(&[]),"progress":window(&[]),
            "tracking":true,"start":false,"complete":false,"share":false,
            "evidence":{"policy":"learning-v1","recent":[],"previous":[],"trend":"insufficient"},
            "stamp":sha256(plan.to_string().as_bytes())}));
    }
    Ok(
        json!({"groups":groups,"truncated":rows.len()>16,"log":logs,"active":m["active"],
        "plan":if open {plan} else {Value::Null}}),
    )
}

pub(super) async fn get(tx: &Transaction<'_>, q: &Scope) -> Result<Value, Failure> {
    let m = member(tx, q).await?;
    let mut result = observations(tx, q, &m).await?;
    let rows=tx.query("WITH uses AS MATERIALIZED (SELECT * FROM learning_use WHERE project_id=$1 AND session_id=$2),
        rated AS (SELECT skill_id,seq,verdict,row_number() OVER(PARTITION BY skill_id ORDER BY seq DESC) AS pos
            FROM uses WHERE verdict IN ('pass','return')),
        skills AS (SELECT skill_id,name,version,count(*) AS uses,max(seq) AS last FROM uses
            GROUP BY skill_id,name,version ORDER BY last DESC LIMIT 16)
        SELECT jsonb_build_object('skill_id',s.skill_id,'name',s.name,'version',s.version,'uses',s.uses),count(*) FILTER(WHERE pos<=5),count(*) FILTER(WHERE pos<=5 AND verdict='pass'),
            (SELECT jsonb_agg(x ORDER BY seq DESC) FROM (SELECT seq,at,capability,revision,verdict,reason FROM uses
            WHERE skill_id=s.skill_id ORDER BY seq DESC LIMIT 12)x)
        FROM skills s LEFT JOIN rated USING(skill_id) GROUP BY s.skill_id,s.name,s.version,s.uses,s.last ORDER BY s.last DESC",
        &[&q.project_id,&q.session_id]).await?;
    let mut skills = Vec::new();
    for row in rows {
        let mut skill: Value = row.get(0);
        let (count, passed) = (row.get::<_, i64>(1), row.get::<_, i64>(2));
        skill["count"] = json!(count);
        skill["passed"] = json!(passed);
        skill["level"] = json!(proficiency(count, passed));
        skill["receipts"] = row.get(3);
        skills.push(skill);
    }
    result["skills"] = json!(skills);
    result["assessments"] = tx
        .query_one(
            "SELECT coalesce(jsonb_agg(x ORDER BY revision DESC),'[]')
        FROM (SELECT r.revision,r.event_seq,r.verdict,r.reason,r.created_at,u.name,u.version
            FROM learning_review r JOIN learning_use u ON u.seq=r.event_seq
            WHERE u.project_id=$1 AND u.session_id=$2 ORDER BY r.revision DESC LIMIT 20)x",
            &[&q.project_id, &q.session_id],
        )
        .await?
        .get(0);
    Ok(result)
}

pub(super) async fn assess(tx: &Transaction<'_>, d: Assessment) -> Result<Value, Failure> {
    let q = &d.scope;
    let note = reason(&d.reason)?;
    if !matches!(d.verdict.as_str(), "pass" | "return" | "unknown") {
        return Err(Rejected("invalid_request"));
    }
    let row = tx
        .query_opt(
            "SELECT revision,skill_id FROM learning_use u JOIN live_session s ON s.id=u.session_id
        WHERE u.project_id=$1 AND u.session_id=$2 AND seq=$3",
            &[&q.project_id, &q.session_id, &d.seq],
        )
        .await?
        .ok_or(DENIED)?;
    if d.revision != row.get::<_, i64>(0) {
        return Err(STALE);
    }
    let revision:i64=tx.query_one("INSERT INTO learning_review(event_seq,verdict,reason) VALUES($1,$2,$3) RETURNING revision",
        &[&d.seq,&d.verdict,&note]).await?.get(0);
    Ok(
        json!({"project_id":q.project_id,"session_id":q.session_id,"skill_id":row.get::<_,&str>(1),
        "evidence":d.seq,"action":d.verdict,"revision":revision}),
    )
}

pub(super) async fn decide(tx: &Transaction<'_>, d: Decision) -> Result<Value, Failure> {
    let q = &d.scope;
    let note = reason(&d.note)?;
    let m = member(tx, q).await?;
    if m["active"] != true {
        return Err(DENIED);
    }
    let feed = observations(tx, q, &m).await?;
    let group = feed["groups"]
        .as_array()
        .ok_or(DENIED)?
        .iter()
        .find(|x| x["config"] == d.config)
        .ok_or(STALE)?;
    if group["stamp"] != d.stamp {
        return Err(STALE);
    }
    let mut source = None;
    match d.action {
        Action::Start if group["start"] == true => (),
        Action::Complete if group["complete"] == true => (),
        Action::Cancel if group["tracking"] == true => (),
        Action::Share if group["share"] == true => {
            let result = memory::publish(
                tx,
                Publication {
                    project_id: q.project_id.clone(),
                    session_id: q.session_id.clone(),
                    text: note.to_owned(),
                    visibility: Visibility::Department,
                    confirm_company_share: false,
                    run_id: None,
                    supersedes: None,
                    links: vec![],
                },
            )
            .await?;
            source = Some(result["source_id"].as_str().ok_or(DENIED)?.to_owned());
        }
        _ => return Err(DENIED),
    }
    let action = json!(d.action);
    let revision: i64 = tx
        .query_one(
            "INSERT INTO learning_log(session_id,config,action,cutoff,evidence,note,source_id)
        VALUES($1,$2,$3,(SELECT coalesce(max(seq),0) FROM event),$4,$5,$6) RETURNING revision",
            &[
                &q.session_id,
                &d.config,
                &action.as_str(),
                &group["evidence"],
                &note,
                &source,
            ],
        )
        .await?
        .get(0);
    Ok(
        json!({"project_id":q.project_id,"session_id":q.session_id,"config":d.config,"action":action,
        "revision":revision,"source_id":source}),
    )
}
