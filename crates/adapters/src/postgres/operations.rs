//! Local Owner portfolio. Policy gates admission and dispatch separately.
//! An estimate never reserves money and a transfer never submits paid work.
use super::{Failure, budget, performance::reason};
use Failure::Rejected;
use arch_runtime::{
    MAX_MONEY,
    context::SNAPSHOT_BYTES,
    operations::{Policy, Transfer, fits},
    profile::Limits,
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const STALE: Failure = Rejected("operations_stale");
const DENIED: Failure = Rejected("operations_denied");

async fn current(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    Ok(tx
        .query_opt(
            "SELECT to_jsonb(c) FROM operations_cost c WHERE project_id=$1",
            &[&project],
        )
        .await?
        .ok_or(DENIED)?
        .get(0))
}

fn check(c: &Value, cap: Option<i64>, cost: i64) -> Result<(), Failure> {
    if !fits(
        cap,
        c["spent"].as_i64().ok_or(DENIED)?,
        c["held"].as_i64().ok_or(DENIED)?,
        cost,
    ) {
        return Err(Rejected("project_budget"));
    }
    Ok(())
}

pub(super) async fn admit(tx: &Transaction<'_>, project: &str, cost: i64) -> Result<(), Failure> {
    let c = current(tx, project).await?;
    if c["suspended"] == true {
        return Err(Rejected("project_suspended"));
    }
    check(&c, c["cap"].as_i64(), cost)
}

pub(super) async fn set(tx: &Transaction<'_>, d: Policy) -> Result<Value, Failure> {
    let note = reason(&d.reason)?;
    if !(0..=2).contains(&d.priority) || d.cap.is_some_and(|n| !(0..=MAX_MONEY).contains(&n)) {
        return Err(Rejected("invalid_request"));
    }
    let c = current(tx, &d.project_id).await?;
    if c["revision"] != d.revision {
        return Err(STALE);
    }
    check(&c, d.cap, 0)?;
    let revision: i64 = tx
        .query_one(
            "INSERT INTO operations_policy(project_id,priority,suspended,cap,reason)
        VALUES($1,$2,$3,$4,$5) RETURNING revision",
            &[&d.project_id, &d.priority, &d.suspended, &d.cap, &note],
        )
        .await?
        .get(0);
    Ok(
        json!({"project_id":d.project_id,"revision":revision,"priority":d.priority,"suspended":d.suspended,
         "cap":d.cap,"action":if d.suspended {"suspend"}else{"schedule"}}),
    )
}

pub(super) async fn list(tx: &Transaction<'_>, after: Option<String>) -> Result<Value, Failure> {
    let rows=tx.query("SELECT to_jsonb(o)||jsonb_build_object(
        'management_pending',EXISTS(SELECT FROM management_current s
          JOIN LATERAL (SELECT * FROM management_report WHERE project_id=s.project_id ORDER BY id DESC LIMIT 1) r ON true
          WHERE s.project_id=o.project_id AND s.current_goal AND s.revision=r.strategy
          AND r.snapshot->>'proposal' IS NOT NULL AND NOT EXISTS(SELECT FROM management_decision WHERE report_id=r.id)),
        'plans',count(DISTINCT p.id),'blocked',count(*) FILTER(WHERE n.state='blocked'),
        'running',count(*) FILTER(WHERE r.state='running'),'approval',count(*) FILTER(WHERE n.state='approval'),
        'review',count(DISTINCT p.id) FILTER(WHERE p.state='review'))
        FROM (SELECT * FROM operations_current WHERE project_id>coalesce($1,'') ORDER BY project_id LIMIT 31)o
        LEFT JOIN work_plan p ON p.project_id=o.project_id AND p.state IN ('active','review')
        LEFT JOIN work_node n ON n.plan_id=p.id
        LEFT JOIN work_attempt a ON a.plan_id=n.plan_id AND a.key=n.key AND a.attempt=n.attempt
        LEFT JOIN run r ON r.id=a.run_id
        GROUP BY o,o.project_id ORDER BY o.project_id",&[&after]).await?;
    let items: Vec<Value> = rows.iter().take(30).map(|r| r.get(0)).collect();
    let next = (rows.len() > 30).then(|| &items[29]["project_id"]);
    Ok(json!({"items":items,"after":next}))
}

fn forecast(profile: &str, limits: Value) -> Option<i64> {
    match profile {
        "mock" => Some(0),
        budget::METERED => budget::price(profile, SNAPSHOT_BYTES as i64, 16384),
        _ => {
            let l: Limits = serde_json::from_value(limits).ok()?;
            l.reserve(l.max_output_tokens.min(1024))
        }
    }
}

pub(super) async fn costs(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    let mut result = current(tx, project).await?;
    // A single outstanding attempt per unfinished node. Downstream prompts
    // are not known yet, so use tariff ceilings, never guessed token counts.
    let mut remaining = Some(0_i64);
    let mut ceilings = std::collections::HashMap::<String, i64>::new();
    for row in tx
        .query(
            "SELECT m.id,m.limits_json,count(*),s.session_id FROM work_plan p JOIN work_node n ON n.plan_id=p.id
        JOIN assignment s ON s.session_id=n.session_id LEFT JOIN routing_pool z ON z.session_id=s.session_id JOIN profile m ON m.id=coalesce(z.profile_id,s.profile_id)
        WHERE p.project_id=$1 AND p.state='active' AND n.state IN ('waiting','approval','blocked')
        GROUP BY m.id,m.limits_json,s.session_id",
            &[&project],
        )
        .await?
    {
        let Some(value)=forecast(row.get(0),row.get(1)).and_then(|v|v.checked_mul(row.get(2))) else {remaining=None;break};
        let high=ceilings.entry(row.get(3)).or_default();
        *high=(*high).max(value);
    }
    for cost in ceilings.values() {
        remaining = remaining
            .and_then(|v| v.checked_add(*cost))
            .filter(|v| *v <= MAX_MONEY);
    }
    result["forecast"] = json!(remaining);
    result["available"] = tx
        .query_one(
            "SELECT coalesce((monthly_budget()->>'available')::bigint,0)",
            &[],
        )
        .await?
        .get::<_, i64>(0)
        .into();
    Ok(result)
}

pub(super) async fn get(
    tx: &Transaction<'_>,
    project: &str,
    after: Option<String>,
) -> Result<Value, Failure> {
    let mut result = costs(tx, project).await?;
    let rows=tx.query("SELECT p.id,jsonb_build_object('id',p.id,'state',p.state,'revision',p.revision,
        'template',p.template,'goal',left(p.goal,80),'nodes',(
         SELECT jsonb_agg(jsonb_build_object('key',n.key,'title',n.title,'state',n.state,'reason',n.reason,
            'session_id',n.session_id,'employee',e.name,'model',coalesce((SELECT model FROM profile WHERE id=r.profile_id
                AND r.session_id=n.session_id AND n.state NOT IN ('waiting','approval')),m.model),'attempt',n.attempt,'department',d.name,
            'active',s.id IS NOT NULL,'disabled',m.disabled_at IS NOT NULL AND NOT EXISTS(SELECT FROM routing_pool z
                JOIN profile alt ON alt.id=z.profile_id WHERE z.session_id=n.session_id AND alt.disabled_at IS NULL),'load',s.load,
            'decided',s.decided,'passed',s.passed,'busy',s.busy,'run',r.state,'usage',u.status,
            'held',h.run_id IS NOT NULL,'candidate',to_jsonb(b),
            'needs',ARRAY(SELECT t.title FROM work_node t WHERE t.plan_id=n.plan_id AND t.key=ANY(n.needs)
                    AND t.state<>'verified' ORDER BY t.position)) ORDER BY n.position)
         FROM work_node n JOIN assignment x ON x.session_id=n.session_id
         JOIN department d ON d.id=x.department_id JOIN employee e ON e.agent_id=x.agent_id
         JOIN profile m ON m.id=x.profile_id LEFT JOIN operations_staff s ON s.id=n.session_id
         LEFT JOIN operations_candidate b ON b.plan_id=n.plan_id AND b.key=n.key
         LEFT JOIN work_attempt a ON a.plan_id=n.plan_id AND a.key=n.key AND a.attempt=n.attempt
         LEFT JOIN run r ON r.id=a.run_id LEFT JOIN usage u ON u.run_id=r.id LEFT JOIN held_run h ON h.run_id=r.id
         WHERE n.plan_id=p.id))
        FROM (SELECT * FROM work_plan WHERE project_id=$1 AND state IN ('active','review')
            AND id>coalesce($2,'') ORDER BY id LIMIT 9)p ORDER BY p.id",&[&project,&after]).await?;
    result["after"] = json!((rows.len() > 8).then(|| rows[7].get::<_, &str>(0)));
    result["plans"] = Value::Array(rows.iter().take(8).map(|r| r.get(1)).collect());
    result["history"]=tx.query_one("SELECT coalesce(jsonb_agg(v ORDER BY created_at DESC),'[]') FROM (
        SELECT created_at,reason,'policy' AS action,priority,cap,suspended,NULL AS key,NULL AS employee,NULL AS plan_id
        FROM operations_policy WHERE project_id=$1
        UNION ALL SELECT t.created_at,t.reason,'transfer',NULL,NULL,NULL,t.key,t.evidence->>'name',t.plan_id
        FROM operations_transfer t JOIN work_plan p ON p.id=t.plan_id WHERE p.project_id=$1
        ORDER BY created_at DESC LIMIT 20)v",&[&project]).await?.get(0);
    Ok(result)
}

pub(super) async fn transfer(tx: &Transaction<'_>, d: Transfer) -> Result<Value, Failure> {
    let note = reason(&d.reason)?;
    let row=tx.query_opt("SELECT n.session_id,to_jsonb(b),n.state='blocked' AND n.attempt>0
        FROM work_plan p JOIN work_node n ON n.plan_id=p.id JOIN operations_candidate b ON b.plan_id=n.plan_id AND b.key=n.key
        WHERE p.project_id=$1 AND p.id=$2 AND p.revision=$3 AND n.key=$4 AND b.session_id=$5 FOR UPDATE OF p,n",
        &[&d.project_id,&d.plan_id,&d.revision,&d.node,&d.session_id]).await?.ok_or(STALE)?;
    let previous: &str = row.get(0);
    let evidence: Value = row.get(1);
    let retry: bool = row.get(2);
    let rev:i32=tx.query_one("UPDATE work_plan SET revision=revision+1,reworks=reworks+$2 WHERE id=$1 RETURNING revision",
        &[&d.plan_id,&i32::from(retry)]).await?.get(0);
    tx.execute(
        "UPDATE work_node SET state='waiting',session_id=$3,reason=NULL,digest=NULL
        WHERE plan_id=$1 AND key=$2",
        &[&d.plan_id, &d.node, &d.session_id],
    )
    .await?;
    tx.execute("INSERT INTO operations_transfer(plan_id,key,revision,previous_session,next_session,reason,evidence)
        VALUES($1,$2,$3,$4,$5,$6,$7)",&[&d.plan_id,&d.node,&rev,&previous,&d.session_id,&note,&evidence]).await?;
    Ok(
        json!({"project_id":d.project_id,"plan_id":d.plan_id,"key":d.node,"action":"transfer",
        "revision":rev,"session_id":d.session_id,"previous_session":previous,"retry":retry}),
    )
}
