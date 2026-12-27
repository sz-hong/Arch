//! A mandate belongs to one assignment, never to an entire employee or project.
use super::{Failure, budget, governance, oversight, performance, runs};
use Failure::Rejected;
use arch_runtime::{
    context::Policy,
    routing::{self, Policy as Mandate},
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

async fn current(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    writing: bool,
) -> Result<Value, Failure> {
    Ok(tx.query_opt("SELECT coalesce(to_jsonb(p),jsonb_build_object('mode','fixed','revision',0,'candidates','[]'::jsonb))
        FROM session s JOIN assignment a ON a.session_id=s.id JOIN profile m ON m.id=a.profile_id
        LEFT JOIN routing_current p ON p.session_id=s.id
        WHERE s.project_id=$1 AND s.id=$2 AND m.kind<>'mock' AND (NOT $3 OR EXISTS(SELECT FROM live_session l WHERE l.id=s.id))", &[&project,&session,&writing])
        .await?.ok_or(Rejected("not_found"))?.get(0))
}

pub(super) async fn set(tx: &Transaction<'_>, d: Mandate) -> Result<Value, Failure> {
    if !d.valid() {
        return Err(Rejected("invalid_request"));
    }
    let reason = performance::reason(&d.reason)?;
    let (project, session) = (&d.project_id, &d.session_id);
    if current(tx, project, session, true).await?["revision"] != d.revision {
        return Err(Rejected("routing_stale"));
    }
    if d.mode != "fixed" {
        oversight::gm_available(tx).await?;
    }
    for candidate in &d.candidates {
        tx.query_opt(
            "SELECT FROM profile WHERE id=$1 AND kind<>'mock' AND disabled_at IS NULL",
            &[&candidate.profile_id],
        )
        .await?
        .ok_or(Rejected("invalid_request"))?;
    }
    let revision: i64 = tx
        .query_one(
            "INSERT INTO routing_policy(session_id,mode,candidates,reason)
        VALUES($1,$2,$3,$4) RETURNING revision",
            &[session, &d.mode, &json!(d.candidates), &reason],
        )
        .await?
        .get(0);
    let pending = tx
        .query(
            "SELECT id FROM run r JOIN work_attempt a ON a.run_id=r.id
        WHERE r.session_id=$1 AND r.state IN ('queued','running')",
            &[session],
        )
        .await?;
    for r in &pending {
        runs::cancel(tx, project, r.get(0)).await?;
    }
    Ok(
        json!({"project_id":project,"session_id":session,"revision":revision,"mode":d.mode,
        "candidates":d.candidates,"cancelled":pending.len()}),
    )
}

pub(super) async fn get(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
) -> Result<Value, Failure> {
    let policy = current(tx, project, session, false).await?;
    let history = tx
        .query(
            "SELECT jsonb_build_object('run_id',r.id,'plan_id',w.plan_id,'node',w.key,
        'decision',d.evidence,'reason',p.reason,'state',r.state,'usage',u.status,'actual',u.actual)
        FROM routing_decision d JOIN routing_policy p USING(revision) JOIN run r ON r.id=d.run_id
        JOIN work_attempt w USING(run_id) JOIN usage u USING(run_id)
        WHERE r.project_id=$1 AND r.session_id=$2 ORDER BY r.created_at DESC,r.id LIMIT 10",
            &[&project, &session],
        )
        .await?;
    let skills=tx.query("SELECT jsonb_build_object('name',name,'version',version,
        'passed',count(*) FILTER(WHERE verdict='pass'),'reviewed',count(*) FILTER(WHERE verdict IN ('pass','return')))
        FROM learning_use WHERE project_id=$1 AND session_id=$2 GROUP BY skill_id,name,version
        ORDER BY max(seq) DESC LIMIT 10",&[&project,&session]).await?;
    let values = |rows: Vec<tokio_postgres::Row>| {
        rows.iter()
            .map(|r| r.get::<_, Value>(0))
            .collect::<Vec<_>>()
    };
    Ok(json!({"policy":policy,"history":values(history),"skills":values(skills)}))
}

pub(super) struct Task<'a> {
    pub project: &'a str,
    pub session: &'a str,
    pub node: &'a str,
    pub prompt: &'a str,
    pub tier: i32,
}

pub(super) struct Selection {
    pub winner: Option<(String, u32)>,
    pub evidence: Value,
}

pub(super) async fn select(
    tx: &Transaction<'_>,
    t: Task<'_>,
    policy: &mut Policy,
) -> Result<Option<Selection>, Failure> {
    let rows=tx.query("SELECT z.revision,z.mode,m.id,m.kind,m.model,z.tier,m.disabled_at IS NOT NULL,
        least((m.limits_json->>'max_output_tokens')::int,1024),h.retry_at>now(),h.retry_at::text,
        EXISTS(SELECT FROM run r JOIN usage u ON u.run_id=r.id WHERE r.project_id=$1 AND r.profile_id=m.id AND u.status='pending'),
        m.endpoint FROM routing_pool z JOIN profile m ON m.id=z.profile_id
        LEFT JOIN routing_health h ON h.project_id=$1 AND h.profile_id=m.id
        WHERE z.session_id=$2 ORDER BY z.ord",&[&t.project,&t.session]).await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    oversight::gm_available(tx).await?;
    let mode: &str = first.get(1);
    policy.route_revision = Some(first.get(0));
    let available: i64 = tx
        .query_one(
            "SELECT coalesce((monthly_budget()->>'available')::bigint,0)",
            &[],
        )
        .await?
        .get(0);
    let mut candidates = Vec::new();
    let mut best = None;
    let mut winner = None;
    for r in &rows {
        let id: &str = r.get(2);
        let limit: i32 = r.get(7);
        let tier: i32 = r.get(5);
        // Only compare first attempts on this task type and the latest reported model.
        let stats=tx.query_one("WITH recent AS MATERIALIZED (
            SELECT seq,reported,outcome,causes,elapsed_ms,actual FROM perf_run
            WHERE project_id=$1 AND session_id=$2 AND profile_id=$3 AND node=$4 AND attempt=1
              AND state='completed' AND usage='settled' AND reported IS NOT NULL ORDER BY seq DESC LIMIT 20)
            SELECT max(reported),count(*) FILTER(WHERE outcome='pass'),
             count(*) FILTER(WHERE outcome='pass' OR (outcome='return' AND causes <@ ARRAY['agent','model','knowledge','skill'])),
             round(avg(elapsed_ms))::bigint,round(avg(actual))::bigint
            FROM recent WHERE reported=(SELECT reported FROM recent ORDER BY seq DESC LIMIT 1)",
            &[&t.project,&t.session,&id,&t.node]).await?;
        let passed: i64 = stats.get(1);
        let reviewed: i64 = stats.get(2);
        let score = routing::quality(passed, reviewed);
        let ms: Option<i64> = stats.get(3);
        let mut cost = None;
        let reason = if r.get::<_, bool>(6) {
            Some("disabled")
        } else if r.get::<_, bool>(10) {
            Some("pending")
        } else if r.get::<_, Option<bool>>(8) == Some(true) {
            Some("cooldown")
        } else if tier < t.tier {
            Some("tier")
        } else if mode != "locked" && reviewed >= 4 && score < 500 {
            Some("quality")
        } else {
            match budget::estimate(tx, t.project, t.session, id, t.prompt, limit as u32, policy)
                .await
            {
                Ok(e) => {
                    cost = Some(e.cost);
                    if e.cost > available {
                        Some("budget_exceeded")
                    } else {
                        match governance::admit(tx, t.project, t.session, e.cost).await {
                            Ok(()) => {
                                let rank = routing::rank(mode, e.cost, score, ms);
                                if best.is_none_or(|b| rank < b) {
                                    best = Some(rank);
                                    winner = Some((id.to_owned(), limit as u32));
                                }
                                None
                            }
                            Err(Rejected(code)) => Some(code),
                            Err(e) => return Err(e),
                        }
                    }
                }
                Err(Rejected(code)) => Some(code),
                Err(e) => return Err(e),
            }
        };
        let origin = crate::gateway::endpoint(r.get(11)).map(|u| u.origin().ascii_serialization());
        candidates.push(json!({"profile_id":id,"kind":r.get::<_,&str>(3),"model":r.get::<_,&str>(4),
            "origin":origin,"tier":tier,"max_output_tokens":limit,"reason":reason,"reserved":cost,
            "retry_at":r.get::<_,Option<&str>>(9),"reported":stats.get::<_,Option<&str>>(0),"passed":passed,
            "reviewed":reviewed,"score":score,"elapsed_ms":ms,"mean_cost":stats.get::<_,Option<i64>>(4)}));
    }
    let evidence = json!({"revision":policy.route_revision,"mode":mode,"tier":t.tier,
        "selected":winner.as_ref().map(|(id,_)|id),"candidates":candidates});
    Ok(Some(Selection { winner, evidence }))
}
