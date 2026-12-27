use super::{Failure, Store, budget, context};
use Failure::Rejected;
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(super) async fn period(tx: &Transaction<'_>) -> Result<String, Failure> {
    tx.query_one("SELECT mock_period()", &[])
        .await?
        .get::<_, Option<String>>(0)
        .ok_or(Rejected("budget_exceeded"))
}

pub(super) async fn event(
    tx: &Transaction<'_>,
    rid: &str,
    state: &str,
    data: Value,
) -> Result<(), tokio_postgres::Error> {
    tx.query_one(
        "SELECT append_run_event($1,$2,$3)",
        &[&rid, &format!("run.{state}"), &data],
    )
    .await?;
    Ok(())
}

pub(super) async fn start(
    tx: &Transaction<'_>,
    (id, hash, approval, policy): (
        &str,
        &str,
        Option<&str>,
        Option<&arch_runtime::context::Policy>,
    ),
    project: &str,
    session: &str,
    profile: &str,
    prompt: &str,
    limit: u32,
) -> Result<Value, Failure> {
    if prompt.trim().is_empty() || prompt.len() > 65536 || !(1..=65536).contains(&limit) {
        return Err(Rejected("invalid_request"));
    }
    if tx.query_opt("SELECT FROM suspended_agent f JOIN session s ON s.agent_id=f.agent_id WHERE s.project_id=$1 AND s.id=$2",&[&project,&session]).await?.is_some(){
        return Err(Rejected("agent_suspended"));
    }
    let row = tx
        .query_opt(
            "SELECT c.paused FROM live_session s JOIN project p ON s.project_id=p.id
         JOIN company c ON c.id=p.company_id JOIN profile m ON m.id=$3
         WHERE s.project_id=$1 AND s.id=$2 AND p.archived_at IS NULL
         AND route_allowed(s.id,s.profile_id,m.id,$4) AND m.disabled_at IS NULL FOR UPDATE OF p",
            &[
                &project,
                &session,
                &profile,
                &policy.and_then(|p| p.route_revision),
            ],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    if row.get::<_, i32>(0) != 0 {
        return Err(Rejected("paused"));
    }
    let period = period(tx).await?;
    let default = arch_runtime::context::Policy::default();
    let mut manifest = None;
    let (input, reserved) = if profile != "mock" || policy.is_some() {
        let estimate = budget::estimate(
            tx,
            project,
            session,
            profile,
            prompt,
            limit,
            policy.unwrap_or(&default),
        )
        .await?;
        if approval != estimate.approval.as_deref() {
            return Err(Rejected("approval_required"));
        }
        manifest = Some(estimate.manifest);
        let (input, cost) = (estimate.text, estimate.cost);
        if profile != "mock"
            && !tx
                .query_one("SELECT reserve_cost($1,$2)", &[&period, &cost])
                .await?
                .get::<_, bool>(0)
        {
            return Err(Rejected("budget_exceeded"));
        }
        (Some(input), cost)
    } else {
        (None, 0)
    };
    let row = tx.query_opt(
        "INSERT INTO run(id,request_id,request_hash,project_id,session_id,profile_id,period,state,max_output_tokens,prompt,created_at,input_snapshot)
         VALUES(gen_random_uuid()::text,$1,$2,$3,$4,$5,$6,'queued',$7,$8,now(),$9)
         ON CONFLICT DO NOTHING RETURNING id",
        &[&id,&hash,&project,&session,&profile,&period,&i64::from(limit),&prompt,&input],
    ).await?.ok_or(Rejected("busy"))?;
    let rid: String = row.get(0);
    if let Some(manifest) = manifest {
        context::save(tx, &rid, policy.unwrap_or(&default), &manifest, approval).await?;
    }
    tx.execute(
        "INSERT INTO usage(run_id,reserved,status) VALUES($1,$2,'held')",
        &[&rid, &reserved],
    )
    .await?;
    event(tx, &rid, "queued", json!({})).await?;
    Ok(json!({"run_id":rid,"state":"queued","reserved_usd_micro":reserved}))
}

// The caller holds the run row lock. Only the current state can win the terminal transition.
pub(super) async fn finish(
    tx: &Transaction<'_>,
    rid: &str,
    from: &str,
    state: &str,
    error: Option<&str>,
) -> Result<(), tokio_postgres::Error> {
    let status = match (from, state) {
        ("queued", _) => "released",
        (_, "interrupted" | "cancelled") => "pending",
        _ => "settled",
    };
    let row = tx.query_one(
        "UPDATE run SET state=$3,ended_at=now(),error_code=$4
         WHERE id=$1 AND state=$2 RETURNING profile_id,length(input_snapshot)::bigint,length(output)::bigint",
        &[&rid, &from, &state, &error],
    ).await?;
    let charge = if status == "settled" {
        budget::price(row.get(0), row.get(1), row.get(2))
    } else {
        None
    };
    tx.query_one(
        "SELECT 1 WHERE settle_cost($1,'held',$2,$3)",
        &[&rid, &status, &charge],
    )
    .await?;
    event(
        tx,
        rid,
        state,
        json!({"usage_status":status,"error_code":error}),
    )
    .await
}

pub(super) async fn cancel(
    tx: &Transaction<'_>,
    project: &str,
    rid: &str,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "SELECT state FROM run WHERE project_id=$1 AND id=$2 FOR UPDATE",
            &[&project, &rid],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    let state: String = row.get(0);
    let state = match state.as_str() {
        "queued" => {
            finish(tx, rid, "queued", "cancelled", None).await?;
            "cancelled"
        }
        "running" => {
            tx.execute("UPDATE run SET state='cancelling' WHERE id=$1", &[&rid])
                .await?;
            event(tx, rid, "cancelling", json!({})).await?;
            "cancelling"
        }
        other => other,
    };
    Ok(json!({"run_id":rid,"state":state}))
}

pub(super) async fn pause(
    tx: &Transaction<'_>,
    paused: bool,
    reason: &str,
) -> Result<Value, Failure> {
    if tx
        .execute(
            "UPDATE company SET paused=$1 WHERE id=1 AND paused<>$1",
            &[&i32::from(paused)],
        )
        .await?
        != 0
    {
        let kind = if paused {
            "system.paused"
        } else {
            "system.resumed"
        };
        tx.query_one(
            "SELECT append_event($1,$2)",
            &[&kind, &json!({"reason":reason})],
        )
        .await?;
        if paused {
            let rows = tx
                .query(
                    "SELECT project_id,id FROM run WHERE state IN ('queued','running')
                 ORDER BY id FOR UPDATE",
                    &[],
                )
                .await?;
            for row in rows {
                cancel(tx, row.get(0), row.get(1)).await?;
            }
        }
    }
    Ok(json!({"paused":paused}))
}

pub(super) async fn get(tx: &Transaction<'_>, project: &str, rid: &str) -> Result<Value, Failure> {
    let row = tx.query_opt(
        "SELECT jsonb_build_object('state',state,'run_id',id,'error_code',error_code,
         'agent_steps',coalesce((SELECT jsonb_agg(info ORDER BY step) FROM agent_history WHERE run_id=r.id),'[]'::jsonb),
         'delegation',(SELECT jsonb_build_object('revision',g.revision,'limit',g.auto_limit,'cap',g.cap,
              'period',g.period,'reason',g.reason,'preview_hash',c.preview_hash,'approval',d.approval)
              FROM governance_dispatch d JOIN governance_policy g USING(revision)
              JOIN work_attempt w USING(run_id) JOIN governance_clearance c USING(plan_id,key,revision)
              WHERE d.run_id=r.id),
         'routing',(SELECT d.evidence || jsonb_build_object('reason',p.reason)
             FROM routing_decision d JOIN routing_policy p USING(revision) WHERE d.run_id=r.id),
         'context',(SELECT manifest FROM run_context WHERE run_id=r.id),
         'model',(SELECT model FROM profile WHERE id=r.profile_id),
         'provider',(SELECT payload_json FROM event WHERE run_id=r.id AND kind='run.provider' ORDER BY seq DESC LIMIT 1),
         'prompt',prompt,'profile_id',profile_id,'max_output_tokens',max_output_tokens,
         'last_seq',coalesce((SELECT max(seq) FROM event WHERE run_id=r.id),0),
         'input_bytes',octet_length(coalesce(input_snapshot,'')),'output_bytes',octet_length(output),
         'usage',to_jsonb(u)-'run_id')
         FROM run r JOIN usage u ON r.id=u.run_id WHERE project_id=$1 AND id=$2",
        &[&project,&rid],
    ).await?.ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

pub(super) async fn read(
    tx: &Transaction<'_>,
    project: &str,
    rid: &str,
    field: &str,
    offset: usize,
) -> Result<Value, Failure> {
    if !matches!(field, "output" | "input_snapshot") {
        return Err(Rejected("invalid_request"));
    }
    let row = tx.query_opt(
        "SELECT CASE WHEN $3='output' THEN output ELSE coalesce(input_snapshot,'') END FROM run WHERE project_id=$1 AND id=$2",
        &[&project,&rid,&field],
    ).await?.ok_or(Rejected("not_found"))?;
    let text: &str = row.get(0);
    if field == "input_snapshot" {
        context::validate(tx, rid, text).await?;
    }
    page(text, offset)
}

pub(super) fn page(text: &str, offset: usize) -> Result<Value, Failure> {
    if !text.is_char_boundary(offset) {
        return Err(Rejected("invalid_request"));
    }
    let end = text.floor_char_boundary((offset + 32768).min(text.len()));
    Ok(json!({"text":&text[offset..end],"next_offset":end,"eof":end==text.len()}))
}

pub(super) async fn list(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    cursor: Option<String>,
    limit: u16,
) -> Result<Value, Failure> {
    if !(1..=100).contains(&limit) {
        return Err(Rejected("invalid_request"));
    }
    if tx
        .query_opt(
            "SELECT 1 FROM session WHERE project_id=$1 AND id=$2",
            &[&project, &session],
        )
        .await?
        .is_none()
    {
        return Err(Rejected("not_found"));
    }
    if cursor.is_some()
        && tx
            .query_opt(
                "SELECT 1 FROM run WHERE project_id=$1 AND session_id=$2 AND id=$3",
                &[&project, &session, &cursor],
            )
            .await?
            .is_none()
    {
        return Err(Rejected("cursor_expired"));
    }
    let rows = tx
        .query(
            "SELECT jsonb_build_object('run_id',id,'state',state,'error_code',error_code,
         'created_at',to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'))
         FROM run WHERE project_id=$1 AND session_id=$2
         AND NOT EXISTS(SELECT FROM collab_turn t WHERE t.run_id=run.id)
         AND NOT EXISTS(SELECT FROM experiment_log lab WHERE lab.run_id=run.id)
         AND NOT EXISTS(SELECT FROM code_run w WHERE w.run_id=run.id)
         AND ($3::text IS NULL OR (created_at,id)<(SELECT created_at,id FROM run WHERE id=$3))
         ORDER BY created_at DESC,id DESC LIMIT $4",
            &[&project, &session, &cursor, &(i64::from(limit) + 1)],
        )
        .await?;
    let mut items: Vec<Value> = rows.iter().map(|r| r.get(0)).collect();
    let next = if items.len() > usize::from(limit) {
        items.pop();
        items.last().unwrap()["run_id"].clone()
    } else {
        Value::Null
    };
    Ok(json!({"items":items,"next_cursor":next}))
}

impl Store {
    pub async fn events(
        &self,
        project: &str,
        rid: &str,
        after: i64,
    ) -> Result<Vec<Value>, &'static str> {
        let client = self.client.lock().await;
        let rows = client.query(
            "SELECT jsonb_build_object('v',1,'run_id',e.run_id,'seq',e.seq,'event',e.kind,
             'at',to_char(e.at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),'data',e.payload_json)
             FROM event e JOIN run r ON e.run_id=r.id WHERE r.project_id=$1 AND r.id=$2 AND e.seq>$3 ORDER BY e.seq LIMIT 32",
            &[&project,&rid,&after],
        ).await.map_err(|_|"storage_error")?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }
}
