//! Owner decisions and deterministic oversight share the Core's serialized writer.
//! A suspension is global to an identity, never to its entire project.
use super::{Failure, runs};
use Failure::Rejected;
use arch_runtime::oversight::{Action, Directive, Feed};
use serde_json::{Value, json};
use tokio_postgres::{Error, Transaction};

const STALE: Failure = Rejected("oversight_stale");
const INVALID: Failure = Rejected("invalid_request");
const DENIED: Failure = Rejected("oversight_denied");

pub(super) async fn gm_available(tx: &Transaction<'_>) -> Result<(), Failure> {
    if tx
        .query_opt(
            "SELECT 1 FROM suspended_agent f JOIN agent a ON a.id=f.agent_id WHERE a.role='gm'",
            &[],
        )
        .await?
        .is_some()
    {
        return Err(Rejected("agent_suspended"));
    }
    Ok(())
}

pub(super) async fn feed(tx: &Transaction<'_>, q: Feed) -> Result<Value, Failure> {
    let scope = q.scope.as_deref().unwrap_or("all");
    if !matches!(
        scope,
        "all" | "open" | "alerts" | "gm" | "active" | "controls" | "cost" | "build"
    ) || q.before_seq.is_some_and(|n| n <= 0)
        || [&q.project_id, &q.department_id, &q.profile_id, &q.agent_id]
            .into_iter()
            .flatten()
            .any(|s| s.len() > 64 || s.is_empty())
    {
        return Err(INVALID);
    }
    let rows=tx.query("SELECT to_jsonb(f) || jsonb_build_object('held',h.run_id IS NOT NULL AND f.state='queued')
        FROM oversight_feed f LEFT JOIN held_run h ON h.run_id=f.run_id
        WHERE ($1::bigint IS NULL OR f.seq<$1) AND ($2::text IS NULL OR f.project_id=$2)
        AND ($3::text IS NULL OR f.agent_id=$3 OR f.gm_id=$3)
        AND ($4::text IS NULL OR f.department_id=$4)
        AND ($5::text IS NULL OR f.profile_id=$5)
        AND CASE $6::text
         WHEN 'open' THEN EXISTS(SELECT FROM oversight_open o WHERE o.seq=f.seq)
         WHEN 'alerts' THEN f.risk IS NOT NULL
         WHEN 'gm' THEN f.role='gm' OR f.gm_id IS NOT NULL
         WHEN 'active' THEN f.kind='run.queued' AND f.state IN ('queued','running','cancelling')
         WHEN 'controls' THEN f.kind LIKE 'oversight.%' OR f.kind IN ('system.paused','system.resumed')
         WHEN 'cost' THEN f.kind LIKE 'usage.%' OR f.kind IN ('limits.changed','budget.rejected','run.provider','run.model_observed') OR f.kind LIKE 'governance.%' OR f.risk='pending' OR f.kind='build.cloud_recorded'
         WHEN 'build' THEN f.kind LIKE 'workspace.%' OR f.kind LIKE 'build.%'
         ELSE true END ORDER BY f.seq DESC LIMIT 31",
        &[&q.before_seq,&q.project_id,&q.agent_id,&q.department_id,&q.profile_id,&scope]).await?;
    let items: Vec<Value> = rows.iter().take(30).map(|r| r.get(0)).collect();
    let before = if rows.len() > 30 {
        items[29]["seq"].clone()
    } else {
        Value::Null
    };
    let mut data:Value=tx.query_one("SELECT jsonb_build_object(
        'revision',coalesce((SELECT max(revision) FROM oversight_action),0),
        'enabled',coalesce((SELECT kind='enable' FROM oversight_action WHERE kind IN ('enable','disable') ORDER BY revision DESC LIMIT 1),false),
        'open',(SELECT count(*) FROM oversight_open),
        'gm',(SELECT id FROM agent WHERE role='gm'),'office',(SELECT id FROM agent WHERE role='oversight'),
        'frozen',coalesce((SELECT jsonb_agg(jsonb_build_object('agent_id',f.agent_id,'name',coalesce(e.name,'總經理'),
          'revision',f.revision,'since',d.created_at,'actor',d.actor,'pending',EXISTS(
           SELECT FROM session s JOIN run r ON r.session_id=s.id JOIN usage u ON u.run_id=r.id
           WHERE s.agent_id=f.agent_id AND (r.state IN ('running','cancelling') OR u.status='pending')) ) ORDER BY f.revision DESC)
         FROM suspended_agent f JOIN oversight_action d USING(revision) LEFT JOIN employee e ON e.agent_id=f.agent_id),'[]'))",&[]).await?.get(0);
    data["items"] = json!(items);
    data["before_seq"] = before;
    Ok(data)
}

pub(super) async fn detail(tx: &Transaction<'_>, seq: i64) -> Result<Value, Failure> {
    let row = tx.query_opt(
        "SELECT jsonb_build_object(
          'item',to_jsonb(f) || jsonb_build_object('held',f.state='queued' AND
            EXISTS(SELECT FROM held_run h WHERE h.run_id=f.run_id)),
          'action',CASE WHEN f.kind IN ('oversight.changed','oversight.automatic')
            THEN (SELECT to_jsonb(d) FROM oversight_action d WHERE d.revision=f.revision::bigint) END,
          'delivery',CASE WHEN (f.kind='plan.decided' AND f.decision='accept') OR f.kind LIKE 'build.release_%' THEN (
              SELECT jsonb_build_object('plan_id',plan_id,'revision',evidence->'revision','type',evidence->'deliverable',
                     'head',oid,'deployment',deployment_oid,'approval',approval,'artifact',evidence#>'{site,hash}',
                     'environment',evidence->'environment','reports',jsonb_array_length(evidence->'checks'))
              FROM delivery_acceptance WHERE project_id=f.project_id AND plan_id=f.plan_id
          ) END,
          'official',CASE WHEN f.kind IN ('official.changed','official.synced') THEN (
              SELECT jsonb_build_object('key',source_key,'action',state->'action','digest',state#>'{snapshot,digest}',
                    'version',state#>'{snapshot,version}','deprecated',state#>'{snapshot,deprecated}',
                    'compatible',state#>'{snapshot,compatible}','approval',coalesce(state->'approval',state#>'{review,approval}'),
                    'author',state#>'{review,author,name}','qa',state#>'{review,qa,name}')
              FROM official_log WHERE revision=f.revision::bigint AND project_id=f.project_id
          ) END,
          'infra',CASE WHEN f.kind IN ('build.infra_requested','build.infra_finished') THEN (
              SELECT jsonb_build_object('target',state->'target','mode',mode,'environment',state->'environment',
                   'resource',resource,'phase',state->'phase','head',state->'head','approval',state->'approval')
              FROM infra_log WHERE revision=f.revision::bigint AND project_id=f.project_id
          ) END,
          'cloud',CASE WHEN f.kind='build.cloud_recorded' THEN (
              SELECT jsonb_build_object('service',o.service,'status',o.status,'spent',o.spent,
                  'period',o.period,'provider',d.targets->o.service,'environment',d.targets->'environment',
                  'total',e.payload_json#>'{result,total}','limit',d.budget->'limit')
              FROM cloud_observation o JOIN ws_deployment d ON d.project_id=o.project_id AND d.oid=o.deployment_oid
              JOIN event e ON e.seq=f.seq WHERE o.revision=f.revision::bigint AND o.project_id=f.project_id
          ) END,
          'tests',CASE WHEN f.kind='build.checked'
            THEN (SELECT report->'tests' FROM product_check WHERE id=f.report_id) END,
          'history',coalesce((SELECT jsonb_agg(d ORDER BY revision DESC) FROM (
            SELECT * FROM oversight_action WHERE evidence=f.seq ORDER BY revision DESC LIMIT 50
          ) d),'[]'),
          'related',coalesce((SELECT jsonb_agg(r ORDER BY seq DESC) FROM (
            SELECT e.seq,e.kind,e.at FROM oversight_feed e WHERE e.seq<>f.seq AND
              (e.run_id=f.run_id OR e.plan_id=f.plan_id OR e.room_id=f.room_id
               OR (e.oid=f.oid AND e.project_id=f.project_id) OR e.case_id=f.case_id OR e.study_id=f.study_id
               OR e.evidence=f.seq::text)
            ORDER BY e.seq DESC LIMIT 24
          ) r),'[]')
        ) FROM oversight_feed f WHERE f.seq=$1",
        &[&seq],
    ).await?.ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

async fn freeze(tx: &Transaction<'_>, agent: &str, except: Option<&str>) -> Result<Value, Error> {
    let mut cancelled = 0;
    let mut stopping = 0;
    for row in tx.query("SELECT r.id,r.state FROM run r JOIN session s ON r.session_id=s.id
      WHERE (s.agent_id=$1 OR EXISTS(SELECT FROM experiment_log l JOIN experiment_participant rd ON rd.branch_id=l.branch_id WHERE l.run_id=r.id AND rd.agent_id=$1))
      AND r.state IN ('queued','running') AND r.id IS DISTINCT FROM $2 FOR UPDATE OF r",&[&agent,&except]).await?{
        let id:&str=row.get(0);
        if row.get::<_,&str>(1)=="queued" {
            runs::finish(tx,id,"queued","cancelled",Some("agent_suspended")).await?;
            cancelled+=1;
        } else {
            tx.execute("UPDATE run SET state='cancelling' WHERE id=$1",&[&id]).await?;
            runs::event(tx,id,"cancelling",json!({"error_code":"agent_suspended"})).await?;
            stopping+=1;
        }
    }
    // A later restore must never silently re-activate a local capability.
    let assets=tx.query(
        "WITH stopped AS (
           INSERT INTO rd_history(study_id,action,details)
           SELECT id,'retire',jsonb_build_object('reason','監察凍結撤銷採用','previous',revision,'sha256',report->>'sha256')
           FROM rd_current WHERE agent_id=$1 AND state='adopt'
           RETURNING study_id,revision
         ) SELECT rd_event('research.revoked',jsonb_build_object('project_id',s.project_id,
           'session_id',t.session_id,'study_id',e.study_id,'revision',e.revision,'action','retire'))
         FROM stopped e JOIN rd_study t ON t.id=e.study_id JOIN session s ON s.id=t.session_id",
        &[&agent]).await?.len();
    let mcp = tx
        .execute(
            "UPDATE mcp_binding b SET revoked_at=now() FROM tool_grant g
      WHERE b.grant_id=g.id AND g.agent_id=$1 AND b.revoked_at IS NULL",
            &[&agent],
        )
        .await?;
    let skills = tx
        .execute(
            "UPDATE skill_binding SET revoked_at=now() WHERE agent_id=$1 AND revoked_at IS NULL",
            &[&agent],
        )
        .await?;
    let grants = tx
        .execute(
            "UPDATE tool_grant SET revoked_at=now() WHERE agent_id=$1 AND revoked_at IS NULL",
            &[&agent],
        )
        .await?;
    let workers = tx
        .execute(
            "UPDATE tool_pending SET cancelled=true WHERE record->>'agent_id'=$1",
            &[&agent],
        )
        .await?;
    Ok(
        json!({"cancelled":cancelled,"stopping":stopping,"workers":workers,"grants":grants,"skills":skills,"mcp":mcp,"assets":assets}),
    )
}

pub(super) async fn automatic(tx: &Transaction<'_>, rid: &str) -> Result<(), Error> {
    // Count only independently recorded model proposals, not Owner tool tests.
    let row=tx.query_opt("WITH policy AS (
        SELECT kind,created_at FROM oversight_action WHERE kind IN ('enable','disable') ORDER BY revision DESC LIMIT 1),
        subject AS (SELECT s.agent_id FROM session s JOIN run r ON r.session_id=s.id WHERE r.id=$1)
        SELECT s.agent_id,max(e.seq),min(e.seq) FROM event e JOIN run r ON r.id=e.run_id
        JOIN session s ON s.id=r.session_id JOIN subject t ON t.agent_id=s.agent_id CROSS JOIN policy p
        WHERE p.kind='enable' AND e.kind='run.tool_denied' AND e.payload_json->>'eligible'='true'
          AND e.at>=now()-interval '10 minutes' AND e.at>=p.created_at
          AND NOT EXISTS(SELECT FROM suspended_agent f WHERE f.agent_id=s.agent_id)
          AND NOT EXISTS(SELECT FROM oversight_action a WHERE a.kind='restore' AND a.agent_id=s.agent_id AND a.created_at>e.at)
        GROUP BY s.agent_id HAVING count(DISTINCT r.id)>=2",&[&rid]).await?;
    if let Some(row) = row {
        let agent: &str = row.get(0);
        let evidence: i64 = row.get(1);
        let mut effects = freeze(tx, agent, Some(rid)).await?;
        effects["first_seq"] = json!(row.get::<_, i64>(2));
        let revision:i64=tx.query_one("INSERT INTO oversight_action(office,actor,kind,evidence,agent_id,run_id,reason,effects)
            SELECT id,'oversight','freeze',$1,$2,$3,'十分鐘內兩個不同任務提出未授權工具',$4 FROM agent WHERE role='oversight' RETURNING revision",
            &[&evidence,&agent,&rid,&effects]).await?.get(0);
        tx.query_one(
            "SELECT oversight_event($1)",
            &[
                &json!({"kind":"freeze","revision":revision,"agent_id":agent,
            "run_id":rid,"policy":"denied.v1","evidence":evidence}),
            ],
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn change(tx: &Transaction<'_>, d: Directive) -> Result<Value, Failure> {
    if d.reason.trim().is_empty() || d.reason.len() > 512 || d.reason.contains('\0') {
        return Err(INVALID);
    }
    if arch_runtime::context::sensitive(&d.reason) {
        return Err(Rejected("sensitive_input"));
    }
    let latest: i64 = tx
        .query_one(
            "SELECT coalesce(max(revision),0) FROM oversight_action",
            &[],
        )
        .await?
        .get(0);
    if d.revision != latest {
        return Err(STALE);
    }
    let kind = serde_json::to_value(&d.action).unwrap()["kind"]
        .as_str()
        .unwrap()
        .to_owned();
    let (mut agent, mut run, mut evidence) = (None, None, None);
    let mut effects = json!({});
    match &d.action {
        Action::Enable {} | Action::Disable {} => {
            let enabled:bool=tx.query_one("SELECT coalesce((SELECT kind='enable' FROM oversight_action WHERE kind IN ('enable','disable') ORDER BY revision DESC LIMIT 1),false)",&[]).await?.get(0);
            if enabled == (kind == "enable") {
                return Err(STALE);
            }
        }
        Action::Freeze { agent_id } | Action::Restore { agent_id } => {
            let row=tx.query_opt("SELECT f.agent_id IS NOT NULL FROM agent a LEFT JOIN suspended_agent f ON f.agent_id=a.id
                WHERE a.id=$1 AND a.role IN ('gm','employee')",&[agent_id]).await?.ok_or(DENIED)?;
            if row.get::<_, bool>(0) == (kind == "freeze") {
                return Err(STALE);
            }
            agent = Some(agent_id);
            if kind=="freeze"{
                effects=freeze(tx,agent_id,None).await?;
            }else if tx.query_opt("SELECT FROM session s JOIN run r ON r.session_id=s.id JOIN usage u ON u.run_id=r.id
                WHERE s.agent_id=$1 AND (r.state IN ('running','cancelling') OR u.status='pending')
                UNION ALL SELECT FROM tool_pending WHERE record->>'agent_id'=$1 LIMIT 1",&[agent_id]).await?.is_some(){
                return Err(Rejected("reconciliation_required"))
            }
        }
        Action::Hold { run_id } | Action::Release { run_id } | Action::Stop { run_id } => {
            let row=tx.query_opt("SELECT r.state,r.project_id,h.run_id IS NOT NULL FROM run r LEFT JOIN held_run h ON r.id=h.run_id WHERE r.id=$1",&[run_id]).await?.ok_or(DENIED)?;
            let state: &str = row.get(0);
            run = Some(run_id);
            if kind == "stop" && matches!(state, "queued" | "running") {
                effects = runs::cancel(tx, row.get(1), run_id).await?;
            } else if kind == "stop"
                || state != "queued"
                || row.get::<_, bool>(2) == (kind == "hold")
            {
                return Err(STALE);
            }
        }
        Action::Request { seq } | Action::Respond { seq } | Action::Close { seq } => {
            let row = tx
                .query_opt(
                    "SELECT risk,review FROM oversight_feed WHERE seq=$1",
                    &[seq],
                )
                .await?
                .ok_or(DENIED)?;
            let previous: Option<&str> = row.get(1);
            let alert = row.get::<_, Option<&str>>(0).is_some();
            if !matches!(
                (kind.as_str(), previous, alert),
                ("request", None | Some("respond"), _)
                    | ("respond", Some("request"), _)
                    | ("close", Some("respond"), _)
                    | ("close", None, true)
            ) {
                return Err(STALE);
            }
            evidence = Some(seq);
        }
    }
    let revision:i64=tx.query_one("INSERT INTO oversight_action(office,actor,kind,evidence,agent_id,run_id,reason,effects)
        SELECT id,'owner',$1,$2,$3,$4,$5,$6 FROM agent WHERE role='oversight' RETURNING revision",
        &[&kind,&evidence,&agent,&run,&d.reason,&effects]).await?.get(0);
    let policy = matches!(kind.as_str(), "enable" | "disable").then_some("denied.v1");
    Ok(
        json!({"kind":kind,"revision":revision,"agent_id":agent,"run_id":run,
        "evidence":evidence,"effects":effects,"policy":policy}),
    )
}

/// Independent preflight for a scheduled GM transfer. Re-read the actual
/// assignment, mandate and open cases rather than trusting a GM risk label.
pub(super) async fn review_balance(
    tx: &Transaction<'_>,
    project: &str,
    strategy: i64,
    proposal: &Value,
) -> Result<&'static str, Failure> {
    let safe:bool=tx.query_one("SELECT EXISTS(
        SELECT FROM management_current m JOIN operations_current o USING(project_id)
        JOIN work_plan p USING(project_id) JOIN work_node n ON n.plan_id=p.id
        JOIN operations_staff a ON a.id=n.session_id JOIN operations_staff b ON b.id=$5
        WHERE m.project_id=$1 AND m.revision=$2 AND m.auto_balance AND m.current_goal AND NOT o.suspended
          AND p.id=$3 AND n.key=$4 AND p.state='active' AND n.state='waiting' AND n.attempt=0
          AND a.department_id=b.department_id AND b.project_id=m.project_id
          AND b.profile_id=a.profile_id AND NOT b.busy AND a.load>=b.load+2
          AND NOT EXISTS(SELECT FROM company WHERE paused<>0)
          AND NOT EXISTS(SELECT FROM operations_transfer t WHERE t.plan_id=p.id AND t.key=n.key)
          AND NOT EXISTS(SELECT FROM management_report r WHERE r.strategy=m.revision
              AND r.snapshot#>>'{proposal,plan_id}'=p.id AND r.snapshot#>>'{proposal,node}'=n.key)
        )", &[&project,&strategy,&proposal["plan_id"].as_str(),&proposal["node"].as_str(),&proposal["session_id"].as_str()]).await?.get(0);
    if !safe {
        return Ok("owner_required");
    }
    let open:bool=tx.query_one("SELECT EXISTS(SELECT FROM oversight_open o JOIN oversight_feed f USING(seq)
        WHERE f.project_id=$1 OR f.gm_id IS NOT NULL OR f.role='gm') OR EXISTS(
        SELECT FROM held_run h JOIN run r ON r.id=h.run_id WHERE r.project_id=$1 AND r.state='queued')",
        &[&project]).await?.get(0);
    Ok(if open { "oversight_hold" } else { "cleared" })
}
