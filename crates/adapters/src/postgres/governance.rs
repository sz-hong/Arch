//! A project/department has one cumulative plan budget and at most one
//! delegated assignment. The billing ledger remains the only source of spend.
use super::{Failure, operations, oversight, performance, runs};
use Failure::Rejected;
use arch_runtime::{governance::Policy, operations::fits};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(super) async fn get(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
) -> Result<Value, Failure> {
    let row=tx.query_opt("SELECT jsonb_build_object('department',d.name,'department_id',d.id,'employee',e.name,
        'revision',coalesce(g.revision,0),'cap',g.cap,'spent',coalesce(c.spent,0),'held',coalesce(c.held,0),
        'period',to_char(now() AT TIME ZONE 'UTC','YYYY-MM'),'project_cap',o.cap,
        'auto_limit',coalesce(g.auto_limit,0),'delegate',owner.name,'delegate_session',g.session_id,
        'active',x.revision IS NOT NULL,'expires',g.period,'reason',g.reason,
        'eligible',d.template IN ('market','research') AND NOT e.is_lead AND s.id IS NOT NULL,
        'route_revision',coalesce(z.revision,0),'profiles',coalesce((SELECT jsonb_agg(m.model ORDER BY rp.ord)
            FROM routing_pool rp JOIN profile m ON m.id=rp.profile_id WHERE rp.session_id=a.session_id),'[]'))
        FROM assignment a JOIN employee e ON e.agent_id=a.agent_id JOIN department d ON d.id=a.department_id
        JOIN operations_current o ON o.project_id=a.project_id LEFT JOIN live_session s ON s.id=a.session_id
        LEFT JOIN governance_current g ON g.project_id=a.project_id AND g.department_id=d.id
        LEFT JOIN assignment b ON b.session_id=g.session_id LEFT JOIN employee owner ON owner.agent_id=b.agent_id
        LEFT JOIN governance_cost c ON c.project_id=a.project_id AND c.department_id=d.id
        LEFT JOIN governance_active x ON x.revision=g.revision
        LEFT JOIN routing_current z ON z.session_id=a.session_id AND z.mode<>'fixed'
        WHERE a.project_id=$1 AND a.session_id=$2",&[&project,&session]).await?.ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

pub(super) async fn set(tx: &Transaction<'_>, d: Policy) -> Result<Value, Failure> {
    if !d.valid() {
        return Err(Rejected("invalid_request"));
    }
    let reason = performance::reason(&d.reason)?;
    let c = get(tx, &d.project_id, &d.session_id).await?;
    if c["revision"] != d.revision || c["period"] != d.period {
        return Err(Rejected("governance_stale"));
    }
    if !fits(
        d.cap,
        c["spent"].as_i64().ok_or(Rejected("department_budget"))?,
        c["held"].as_i64().ok_or(Rejected("department_budget"))?,
        0,
    ) {
        return Err(Rejected("department_budget"));
    }
    let route = (d.auto_limit > 0).then_some(d.route_revision);
    if route.is_some() {
        oversight::gm_available(tx).await?;
        if c["route_revision"] != d.route_revision
            || c["eligible"] != true
            || c["project_cap"].is_null()
        {
            return Err(Rejected("delegation_denied"));
        }
    }
    let dept = c["department_id"].as_str().ok_or(Rejected("not_found"))?;
    let revision:i64=tx.query_one("INSERT INTO governance_policy(project_id,department_id,session_id,
        period,cap,auto_limit,route_revision,reason) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING revision",
        &[&d.project_id,&dept,&d.session_id,&d.period,&d.cap,&d.auto_limit,&route,&reason]).await?.get(0);
    let pending = tx
        .query(
            "SELECT r.id FROM governance_dispatch a JOIN run r ON r.id=a.run_id
        JOIN governance_policy p USING(revision) WHERE p.project_id=$1 AND p.department_id=$2
        AND r.state IN ('queued','running')",
            &[&d.project_id, &dept],
        )
        .await?;
    for r in &pending {
        runs::cancel(tx, &d.project_id, r.get(0)).await?;
    }
    Ok(
        json!({"project_id":d.project_id,"department_id":dept,"session_id":d.session_id,
        "revision":revision,"auto_limit":d.auto_limit,"cap":d.cap,"cancelled":pending.len(),
        "action":if route.is_some(){"delegate"}else{"manual"}}),
    )
}

pub(super) async fn admit(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    cost: i64,
) -> Result<(), Failure> {
    operations::admit(tx, project, cost).await?;
    let valid: bool = tx
        .query_one(
            "SELECT NOT EXISTS (SELECT FROM assignment a JOIN governance_current g
        USING(project_id,department_id) LEFT JOIN governance_cost c USING(project_id,department_id)
        WHERE a.project_id=$1 AND a.session_id=$2 AND g.cap IS NOT NULL
        AND coalesce(c.spent,0)+coalesce(c.held,0)+$3::bigint>g.cap)",
            &[&project, &session, &cost],
        )
        .await?
        .get(0);
    if !valid {
        return Err(Rejected("department_budget"));
    }
    Ok(())
}

pub(super) async fn preview(tx: &Transaction<'_>, session: &str) -> Result<Value, Failure> {
    let Some(row) = tx
        .query_opt(
            "SELECT revision,route_revision,auto_limit,period FROM governance_active
        WHERE session_id=$1",
            &[&session],
        )
        .await?
    else {
        return Ok(Value::Null);
    };
    let profiles=tx.query("SELECT p.id,p.model,p.endpoint,p.kind FROM routing_pool z JOIN profile p ON p.id=z.profile_id
        WHERE z.session_id=$1 AND p.disabled_at IS NULL ORDER BY z.ord",&[&session]).await?;
    let profiles:Vec<_>=profiles.iter().map(|r|json!({"profile_id":r.get::<_,&str>(0),"model":r.get::<_,&str>(1),
        "origin":crate::gateway::endpoint(r.get(2)).map(|u|u.origin().ascii_serialization()),"kind":r.get::<_,&str>(3)})).collect();
    if profiles.is_empty() {
        return Ok(Value::Null);
    }
    Ok(
        json!({"revision":row.get::<_,i64>(0),"route_revision":row.get::<_,i64>(1),
        "limit":row.get::<_,i64>(2),"period":row.get::<_,&str>(3),"profiles":profiles}),
    )
}
