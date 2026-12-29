use super::Failure;
use Failure::Rejected;
use arch_runtime::organization::{Directive, Placement, Plan, TEMPLATES, template, valid_label};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const DENIED: Failure = Rejected("organization_denied");

pub(super) async fn revision(tx: &Transaction<'_>) -> Result<i64, Failure> {
    Ok(tx
        .query_one(
            "SELECT coalesce(max(seq),0) FROM event WHERE kind IN ('org.changed','project.archived')",
            &[],
        )
        .await?
        .get(0))
}

pub(super) async fn snapshot(tx: &Transaction<'_>) -> Result<Value, Failure> {
    let mut result:Value=tx.query_one(
        "SELECT jsonb_build_object(
          'gm',(SELECT id FROM agent WHERE role='gm'),
          'oversight',(SELECT id FROM agent WHERE role='oversight'),
          'departments',coalesce((SELECT jsonb_agg(d ORDER BY depth,name) FROM department d),'[]'),
          'employees',coalesce((SELECT jsonb_agg(e ORDER BY name) FROM employee e WHERE archived_at IS NULL),'[]'),
          'assignments',coalesce((SELECT jsonb_agg(x ORDER BY project_id,session_id)
            FROM assignment x WHERE ended_at IS NULL),'[]'))", &[]).await?.get(0);
    result["revision"] = json!(revision(tx).await?);
    result["templates"] = json!(TEMPLATES);
    Ok(result)
}

// Only identifiers and decisions cross the independent reporting boundary.
// In particular no prompts, hand-authored names from tools, or secret references.
pub(super) async fn audit(tx: &Transaction<'_>, before: Option<i64>) -> Result<Value, Failure> {
    let rows = tx
        .query(
            "SELECT e.seq,jsonb_build_object('seq',e.seq,'kind',e.kind,'at',e.at,'actor',e.actor,
          'run_id',r.id,'agent_id',s.agent_id,'project_id',coalesce(s.project_id,e.payload_json->>'project_id',e.payload_json#>>'{result,project_id}'),'session_id',s.id,
          'oid',e.payload_json#>>'{result,oid}', 'report_id',e.payload_json#>>'{result,report_id}',
          'room_id',e.payload_json#>>'{result,room_id}',
          'outcome',e.payload_json#>>'{result,outcome}',
          'plan_id',coalesce(e.payload_json->>'plan_id',e.payload_json#>>'{result,plan_id}'),
          'step',coalesce(e.payload_json->>'key',e.payload_json#>>'{result,node}'),
          'decision_kind',CASE WHEN e.kind='plan.decided' THEN e.payload_json#>>'{result,kind}' END,
          'decision',CASE WHEN e.kind='org.changed' THEN e.payload_json->'result' END)
         FROM event e LEFT JOIN run r ON r.id=coalesce(e.run_id,e.payload_json#>>'{result,run_id}')
         LEFT JOIN session s ON s.id=coalesce(r.session_id,e.payload_json->>'session_id',
            e.payload_json#>>'{result,session_id}')
         WHERE e.kind<>'run.delta' AND ($1::bigint IS NULL OR e.seq<$1)
         ORDER BY e.seq DESC LIMIT 31",
            &[&before],
        )
        .await?;
    let items: Vec<Value> = rows.iter().take(30).map(|r| r.get(1)).collect();
    let next = (rows.len() > 30).then(|| rows[29].get::<_, i64>(0));
    Ok(json!({"items":items,"before_seq":next}))
}

async fn specialist(tx: &Transaction<'_>, dept: &str) -> Result<&'static str, Failure> {
    let row = tx
        .query_opt("SELECT template FROM department WHERE id=$1", &[&dept])
        .await?
        .ok_or(DENIED)?;
    Ok(template(row.get(0)).map_err(Rejected)?.specialist)
}

async fn hire(
    tx: &Transaction<'_>,
    name: &str,
    dept: &str,
    title: &str,
    is_lead: bool,
) -> Result<String, Failure> {
    if !valid_label(name) {
        return Err(Rejected("invalid_request"));
    }
    let agent: String = tx
        .query_opt(
            "INSERT INTO agent SELECT gen_random_uuid()::text,1,'employee'
         WHERE (SELECT count(*) FROM employee WHERE archived_at IS NULL)<256 RETURNING id",
            &[],
        )
        .await?
        .ok_or(Rejected("organization_limit"))?
        .get(0);
    tx.query_opt(
        "INSERT INTO employee(agent_id,name,department_id,title,is_lead) VALUES($1,$2,$3,$4,$5)
        ON CONFLICT DO NOTHING RETURNING agent_id",
        &[&agent, &name, &dept, &title, &is_lead],
    )
    .await?
    .ok_or(Rejected("organization_conflict"))?;
    Ok(agent)
}

async fn assign(tx: &Transaction<'_>, agent: &str, placement: Placement) -> Result<Value, Failure> {
    let project = placement.project_id;
    // Resolve only a profile ID. No credential, conversation or grant is inherited.
    let (profile, reason)=if let Some(id)=placement.profile_id {
        (id,"owner")
    } else if let Some(row)=tx.query_opt(
        "SELECT s.profile_id FROM employee e JOIN live_session s ON s.department_id=e.department_id
         JOIN employee lead ON lead.agent_id=s.agent_id AND lead.is_lead
         JOIN profile m ON m.id=s.profile_id AND m.disabled_at IS NULL
         WHERE e.agent_id=$1 AND s.project_id=$2",&[&agent,&project]).await? {
        (row.get(0),"project_lead")
    } else {
        ("mock".to_owned(),"fallback")
    };
    let row=tx.query_opt(
        "WITH added AS (
           INSERT INTO session(id,project_id,agent_id,created_at)
           SELECT gen_random_uuid()::text,p.id,e.agent_id,now()
           FROM employee e JOIN project p ON p.id=$2 JOIN profile m ON m.id=$3
           WHERE e.agent_id=$1 AND e.archived_at IS NULL AND p.archived_at IS NULL AND m.disabled_at IS NULL
             AND (SELECT count(*) FROM assignment WHERE ended_at IS NULL)<1024
           RETURNING *)
         INSERT INTO assignment(session_id,agent_id,project_id,department_id,title,profile_id)
         SELECT s.id,s.agent_id,s.project_id,e.department_id,e.title,$3 FROM added s JOIN employee e USING(agent_id)
         ON CONFLICT DO NOTHING RETURNING to_jsonb(assignment)",
        &[&agent,&project,&profile]).await?.ok_or(DENIED)?;
    let mut result: Value = row.get(0);
    result["model_source"] = json!(reason);
    Ok(result)
}

// No permission is carried to the new scope. Reject instead of silently moving
// pending charges, queued runs, or an in-flight sandbox action.
async fn withdraw(
    tx: &Transaction<'_>,
    agent: &str,
    session: Option<&str>,
) -> Result<u64, Failure> {
    let busy: bool = tx
        .query_one(
            "SELECT EXISTS(SELECT FROM assignment x WHERE x.agent_id=$1
          AND ($2::text IS NULL OR x.session_id=$2) AND (
            EXISTS(SELECT FROM run r JOIN usage u ON u.run_id=r.id WHERE r.session_id=x.session_id
                   AND (r.state IN ('queued','running','cancelling') OR u.status='pending'))
            OR EXISTS(SELECT FROM experiment_participant b JOIN experiment_log l ON l.branch_id=b.branch_id
              JOIN run r ON r.id=l.run_id WHERE b.session_id=x.session_id
              AND r.state IN ('queued','running','cancelling'))
            OR EXISTS(SELECT FROM work_node n JOIN work_plan p ON p.id=n.plan_id
              WHERE p.state IN ('active','review') AND (n.session_id=x.session_id
                OR (n.lead_id=x.agent_id AND n.project_id=x.project_id AND x.ended_at IS NULL)
                OR (n.project_id=x.project_id AND x.ended_at IS NULL AND EXISTS(
                  SELECT FROM assignment worker JOIN plan_lineage path USING(department_id)
                  JOIN employee head ON head.department_id=path.ancestor_id
                  WHERE worker.session_id=n.session_id AND path.ancestor_id<>path.department_id
                    AND head.agent_id=x.agent_id AND head.is_lead))))
            OR EXISTS(SELECT FROM tool_pending t WHERE t.record->>'session_id'=x.session_id)))",
            &[&agent, &session],
        )
        .await?
        .get(0);
    if busy {
        return Err(Rejected("busy"));
    }
    end_assignments(tx, Some(agent), session, None).await
}

pub(super) async fn end_assignments(
    tx: &Transaction<'_>,
    agent: Option<&str>,
    session: Option<&str>,
    project: Option<&str>,
) -> Result<u64, Failure> {
    if agent.is_none() && project.is_none() {
        return Err(DENIED);
    }
    let closed = tx
        .query(
            "UPDATE assignment SET ended_at=now() WHERE ended_at IS NULL
          AND ($1::text IS NULL OR agent_id=$1) AND ($2::text IS NULL OR session_id=$2)
          AND ($3::text IS NULL OR project_id=$3) RETURNING session_id",
            &[&agent, &session, &project],
        )
        .await?;
    let ids: Vec<&str> = closed.iter().map(|r| r.get(0)).collect();
    if !ids.is_empty() {
        tx.execute(
            "UPDATE mcp_binding b SET revoked_at=now() FROM tool_grant g WHERE b.grant_id=g.id
          AND g.session_id=ANY($1) AND b.revoked_at IS NULL",
            &[&ids],
        )
        .await?;
        tx.execute("UPDATE skill_binding SET revoked_at=now() WHERE session_id=ANY($1) AND revoked_at IS NULL",&[&ids]).await?;
        tx.execute("UPDATE tool_grant SET revoked_at=now() WHERE session_id=ANY($1) AND revoked_at IS NULL",&[&ids]).await?;
    }
    Ok(ids.len() as u64)
}

// Only persist the protected office and the attempted operation. Never record
// untrusted handover text, and never attribute a local request to the GM.
pub(super) async fn protected(tx: &Transaction<'_>, plan: &Plan) -> Result<bool, Failure> {
    let (agent, action) = match plan {
        Plan::Archive { agent_id, .. } => (agent_id, "archive"),
        Plan::Transfer { agent_id, .. } => (agent_id, "transfer"),
        Plan::Assign { agent_id, .. } => (agent_id, "assign"),
        _ => return Ok(false),
    };
    Ok(tx.query_opt("SELECT append_event('oversight.protected',$2) FROM agent WHERE id=$1 AND role='oversight'",
        &[agent,&json!({"agent_id":agent,"action":action})]).await?.is_some())
}

pub(super) async fn change(tx: &Transaction<'_>, directive: Directive) -> Result<Value, Failure> {
    if !matches!(directive.plan, Plan::Release { .. } | Plan::Archive { .. }) {
        super::oversight::gm_available(tx).await?;
    }
    if directive.revision != revision(tx).await? {
        return Err(Rejected("organization_stale"));
    }
    let mut result = match directive.plan {
        Plan::Establish {
            template: key,
            parent_id,
            name,
            placement,
        } => {
            let spec = template(&key).map_err(Rejected)?;
            let row = tx
                .query_opt(
                    "INSERT INTO department(parent_id,template,name,depth)
                 SELECT $1,$2,coalesce(p.name||' / ','')||$3,coalesce(p.depth,0)+1
                 FROM (SELECT 1) root LEFT JOIN department p ON p.id=$1
                 WHERE ($1::text IS NULL OR p.depth<6) AND (SELECT count(*) FROM department)<64
                 ON CONFLICT DO NOTHING RETURNING id,name",
                    &[&parent_id, &key, &spec.department],
                )
                .await?
                .ok_or(Rejected("organization_conflict"))?;
            let dept: &str = row.get(0);
            let title = format!("{}主管", spec.department);
            let agent = hire(tx, &name, dept, &title, true).await?;
            let mut data = assign(tx, &agent, placement).await?;
            data["department"] = json!(row.get::<_, &str>(1));
            data["template"] = json!(key);
            data["action"] = json!("establish");
            data
        }
        Plan::Hire {
            department_id,
            name,
            placement,
        } => {
            let title = specialist(tx, &department_id).await?;
            let agent = hire(tx, &name, &department_id, title, false).await?;
            let mut data = assign(tx, &agent, placement).await?;
            data["action"] = json!("hire");
            data
        }
        Plan::Assign {
            agent_id,
            placement,
        } => {
            let mut data = assign(tx, &agent_id, placement).await?;
            data["action"] = json!("assign");
            data
        }
        Plan::Release { session_id } => {
            let row=tx.query_opt("SELECT agent_id,project_id FROM assignment WHERE session_id=$1 AND ended_at IS NULL",
                &[&session_id]).await?.ok_or(DENIED)?;
            let agent: &str = row.get(0);
            withdraw(tx, agent, Some(&session_id)).await?;
            json!({"action":"release","agent_id":agent,"session_id":session_id,"project_id":row.get::<_,&str>(1)})
        }
        Plan::Transfer {
            agent_id,
            department_id,
            placement,
            confirm_revoke: true,
        } => {
            let title = specialist(tx, &department_id).await?;
            let count = withdraw(tx, &agent_id, None).await?;
            tx.query_opt(
                "UPDATE employee SET department_id=$2,title=$3,is_lead=false
                WHERE agent_id=$1 AND department_id<>$2 AND archived_at IS NULL RETURNING agent_id",
                &[&agent_id, &department_id, &title],
            )
            .await?
            .ok_or(DENIED)?;
            let mut data = assign(tx, &agent_id, placement).await?;
            data["action"] = json!("transfer");
            data["withdrawn"] = json!(count);
            data
        }
        Plan::Archive {
            agent_id,
            handover,
            confirm_revoke: true,
        } if valid_label(&handover) => {
            let count = withdraw(tx, &agent_id, None).await?;
            tx.query_opt(
                "UPDATE employee SET archived_at=now() WHERE agent_id=$1 AND archived_at IS NULL
                RETURNING agent_id",
                &[&agent_id],
            )
            .await?
            .ok_or(DENIED)?;
            json!({"action":"archive","agent_id":agent_id,"handover":handover,"withdrawn":count})
        }
        _ => return Err(DENIED),
    };
    let row = tx
        .query_one(
            "SELECT name,department_id,title,(SELECT id FROM agent WHERE role='gm')
        FROM employee WHERE agent_id=$1",
            &[&result["agent_id"].as_str().unwrap()],
        )
        .await?;
    result["name"] = json!(row.get::<_, &str>(0));
    result["department_id"] = json!(row.get::<_, &str>(1));
    result["title"] = json!(row.get::<_, &str>(2));
    result["gm_id"] = json!(row.get::<_, &str>(3));
    result["policy"] = json!("gm.rules.v1");
    Ok(result)
}
