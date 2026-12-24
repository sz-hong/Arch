//! Review only a completed, settled and integrity-checked work attempt.
//! The supervisor and QA execute separate local rules. No additional model call.
use super::{Failure, sha256};
use arch_runtime::{
    delivery::{Delivery, Source},
    governance::safe_text,
};
use serde_json::{Value, json};
use tokio_postgres::{Error, Transaction};

pub(super) fn projection(text: &str) -> Result<Value, Failure> {
    let d: Delivery =
        serde_json::from_str(text).map_err(|_| Failure::Rejected("integrity_error"))?;
    if !d.safe() || d.risk != "low" || !d.lead_check() {
        return Err(Failure::Rejected("integrity_error"));
    }
    Ok(json!({"summary":d.summary,"caveat":d.caveat,"facts":d.facts}))
}

pub(super) struct Review<'a> {
    pub plan: &'a str,
    pub key: &'a str,
    pub run: &'a str,
    pub output: &'a str,
    pub simulated: bool,
    pub mismatch: bool,
}

pub(super) async fn review(
    tx: &Transaction<'_>,
    item: Review<'_>,
) -> Result<(&'static str, Option<&'static str>), Error> {
    let Review {
        plan,
        key,
        run,
        output,
        simulated,
        mismatch,
    } = item;
    // Resolve both identities again at review time. The QA lead reviews the
    // final QA specialist's own delivery. Nobody certifies their own output.
    let row=tx.query_one("SELECT n.attempt,p.goal,n.feedback,n.needs,
        (SELECT l.agent_id FROM live_session l JOIN employee e ON e.agent_id=l.agent_id AND e.is_lead
         WHERE l.project_id=p.project_id AND l.department_id=a.department_id AND l.agent_id=n.lead_id
            AND l.agent_id<>a.agent_id LIMIT 1),
        (SELECT s.agent_id FROM work_node q JOIN live_session s ON s.id=q.session_id
           JOIN department d ON d.id=s.department_id AND d.template='qa'
           JOIN employee e ON e.agent_id=s.agent_id AND NOT e.is_lead
         WHERE q.plan_id=n.plan_id AND q.key='qa' AND s.project_id=p.project_id
            AND s.agent_id<>a.agent_id AND s.department_id<>a.department_id),
        EXISTS(SELECT FROM live_session s JOIN department d ON d.id=s.department_id
            WHERE s.id=n.session_id AND d.template=n.key)
        AND NOT EXISTS(SELECT FROM run pending JOIN usage bill ON bill.run_id=pending.id
            WHERE pending.project_id=p.project_id AND bill.status='pending')
        AND NOT EXISTS(SELECT FROM suspended_agent f JOIN agent g ON g.id=f.agent_id WHERE g.role='gm')
        AND NOT EXISTS(SELECT FROM oversight_open o JOIN oversight_feed f USING(seq)
             WHERE f.project_id=p.project_id AND f.risk IN ('cost','anomaly','authority','interference','emergency'))
        FROM work_node n JOIN work_plan p ON p.id=n.plan_id JOIN assignment a ON a.session_id=n.session_id
        WHERE n.plan_id=$1 AND n.key=$2",&[&plan,&key]).await?;
    let attempt: i32 = row.get(0);
    let lead: Option<&str> = row.get(4);
    let qa: Option<&str> = row.get(5);
    let needs: Vec<String> = row.get(3);
    let sources = tx
        .query(
            "SELECT n.key,n.digest,r.output,v.outcome,
         EXISTS(SELECT FROM team_handoff h WHERE h.source_run=w.run_id AND h.target_run=$2)
         FROM work_node n JOIN work_attempt w USING(plan_id,key,attempt)
         JOIN run r ON r.id=w.run_id JOIN team_verdict v USING(run_id)
         WHERE n.plan_id=$1 AND n.state='verified' AND v.digest=n.digest ORDER BY n.position",
            &[&plan, &run],
        )
        .await?;
    let mut inputs = Vec::new();
    for dep in &needs {
        if let Some(s) = sources.iter().find(|s| s.get::<_, &str>(0) == dep)
            && s.get::<_, bool>(4)
            && let Some(digest) = s.get::<_, Option<String>>(1)
            && sha256(s.get::<_, &str>(2).as_bytes()) == digest
        {
            inputs.push(Source {
                node: dep.clone(),
                digest,
            });
        }
    }
    let mut detail = json!({"sources":inputs,"lead":"skipped","qa":"skipped"});
    let parsed = serde_json::from_str::<Delivery>(output);
    let (mut outcome, reason) = if inputs.len() != needs.len() {
        ("blocked", "source_integrity")
    } else if lead.is_none()
        || (key != "qa" && qa.is_none())
        || !row.get::<_, bool>(6)
        || mismatch
        || super::budget::overrun(tx).await?
    {
        ("owner", "review_unavailable")
    } else if simulated {
        detail["lead"] = json!("echo");
        detail["qa"] = json!("digest");
        ("simulation", "mock_only")
    } else if !safe_text(row.get(1)) || row.get::<_, Option<&str>>(2).is_some_and(|s| !safe_text(s))
    {
        ("owner", "restricted_scope")
    } else if let Ok(d) = parsed {
        if !d.safe() {
            ("owner", "restricted_scope")
        } else if d.risk != "low" {
            ("owner", "risk_review")
        } else if !d.lead_check() {
            detail["lead"] = json!("return");
            ("return", "missing_evidence")
        } else if !d.qa_check(&inputs) {
            detail["lead"] = json!("pass");
            detail["qa"] = json!("return");
            ("return", "qa_mismatch")
        } else {
            detail["lead"] = json!("pass");
            detail["qa"] = json!("pass");
            // Compare only currently verified, typed reports in this plan.
            let conflict = sources.iter().find_map(|s| {
                if s.get::<_, &str>(3) != "pass" {
                    return None;
                }
                let prior: Delivery = serde_json::from_str(s.get(2)).ok()?;
                let metric = d.conflict(&prior)?;
                Some(json!({"node":s.get::<_,&str>(0),"metric":metric,
                    "previous":prior.facts.iter().find(|f| f.metric==metric).map(|f|f.value),
                    "current":d.facts.iter().find(|f|f.metric==metric).map(|f|f.value)}))
            });
            if let Some(c) = conflict {
                detail["conflict"] = c;
                detail["qa"] = json!("conflict");
                ("owner", "metric_conflict")
            } else {
                ("pass", "checks_passed")
            }
        }
    } else {
        detail["lead"] = json!("return");
        ("return", "invalid_delivery")
    };
    if outcome == "return" {
        // Never consume a second retry or interfere with an in-flight sibling.
        let retry = attempt == 1 && tx.query_opt(
            "UPDATE work_plan p SET reworks=reworks+1
            WHERE id=$1 AND reworks<2 AND NOT EXISTS(SELECT FROM work_node n
                LEFT JOIN work_attempt a USING(plan_id,key,attempt) LEFT JOIN usage u ON u.run_id=a.run_id
                WHERE n.plan_id=p.id AND n.key<>$2 AND (n.state='submitted' OR u.status='pending'))
            RETURNING id", &[&plan, &key],
        ).await?.is_some();
        if retry {
            let note = if reason == "qa_mismatch" {
                "請提供獨立檢查步驟，逐一核對上游節點與版本。"
            } else {
                "請依交付協議補齊摘要、證據、限制和驗證步驟。"
            };
            tx.execute(
                "UPDATE work_node SET feedback=$3 WHERE plan_id=$1 AND key=$2",
                &[&plan, &key, &note],
            )
            .await?;
        } else {
            outcome = "owner"
        }
    }
    tx.execute(
        "INSERT INTO team_verdict(run_id,digest,lead_id,qa_id,outcome,reason,detail)
        VALUES($1,$2,$3,$4,$5,$6,$7)",
        &[
            &run,
            &sha256(output.as_bytes()),
            &lead,
            &qa,
            &outcome,
            &reason,
            &detail,
        ],
    )
    .await?;
    tx.query_one("SELECT team_event($1)", &[&run]).await?;
    Ok(match outcome {
        "pass" | "simulation" => ("verified", None),
        "return" => ("approval", Some(reason)),
        "blocked" => ("blocked", Some(reason)),
        _ => ("review", Some(reason)),
    })
}

pub(super) async fn handoff(
    tx: &Transaction<'_>,
    plan: &str,
    key: &str,
    target: &str,
) -> Result<(), Error> {
    tx.execute(
        "INSERT INTO team_handoff(source_run,target_run,mode)
        SELECT w.run_id,$3,CASE WHEN r.profile_id IN ('mock','mock-metered') THEN 'digest'
           WHEN v.outcome='pass' THEN 'summary' ELSE 'owner' END
        FROM team_plan p JOIN work_node child USING(plan_id)
        JOIN work_node src ON src.plan_id=p.plan_id AND src.key=ANY(child.needs)
        JOIN work_attempt w ON w.plan_id=p.plan_id AND w.key=src.key AND w.attempt=src.attempt
        JOIN run r ON r.id=w.run_id LEFT JOIN team_verdict v ON v.run_id=w.run_id
        WHERE p.plan_id=$1 AND child.key=$2 AND src.state='verified'",
        &[&plan, &key, &target],
    )
    .await?;
    Ok(())
}

pub(super) async fn briefing(tx: &Transaction<'_>, plan: &str) -> Result<Value, Error> {
    Ok(tx.query_one("SELECT jsonb_build_object(
        'handoffs',(SELECT count(*) FROM team_handoff h JOIN work_attempt w ON w.run_id=h.target_run WHERE w.plan_id=$1),
        'passed',count(*) FILTER(WHERE v.outcome='pass' AND n.state='verified'),
        'released',count(*) FILTER(WHERE v.outcome='owner' AND n.state='verified'),
        'simulated',count(*) FILTER(WHERE v.outcome='simulation' AND n.state='verified'),
        'owner',count(*) FILTER(WHERE n.state IN ('review','blocked','approval')),
        'held',(SELECT coalesce(sum(u.reserved),0) FROM work_attempt a JOIN usage u USING(run_id)
           WHERE a.plan_id=$1 AND u.status IN ('held','pending')),
        'issues',coalesce(jsonb_agg(jsonb_build_object('key',n.key,'title',n.title,'state',n.state,
           'reason',n.reason,'conflict',v.detail->'conflict') ORDER BY n.position)
           FILTER(WHERE n.state IN ('review','blocked','approval')),'[]'))
        FROM work_node n LEFT JOIN work_attempt w USING(plan_id,key,attempt)
        LEFT JOIN team_verdict v USING(run_id) WHERE n.plan_id=$1",&[&plan]).await?.get(0))
}
