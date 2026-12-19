use super::{Failure, tools::contract};
use crate::{
    mcp::{descriptor, digest},
    sandbox,
};
use Failure::Rejected;
use arch_runtime::{
    mcp::{Channel, Registration},
    tools::{Call, Capability, VERSION},
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(super) async fn register(tx: &Transaction<'_>, r: Registration) -> Result<Value, Failure> {
    if !r.channel.is_server() && !sandbox::SUPPORTED {
        return Err(Rejected("sandbox_unavailable"));
    }
    if matches!(r.channel, Channel::ClientHttp { port: 0..=1023 }) {
        return Err(Rejected("invalid_request"));
    }
    let row=tx.query_opt(
        "WITH added AS (
          INSERT INTO mcp_binding(grant_id,channel,interface_hash)
          SELECT g.id,$4,$5 FROM tool_grant g JOIN project p ON p.id=g.project_id
          JOIN session s ON s.project_id=p.id AND s.id=g.session_id AND s.agent_id=g.agent_id
          JOIN agent a ON a.id=g.agent_id AND a.company_id=p.company_id
          WHERE g.project_id=$1 AND g.session_id=$2 AND g.id=$3 AND g.capability='cost.quote'
            AND g.version=$6 AND g.contract_hash=$7 AND p.archived_at IS NULL AND a.role='gm'
            AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp() FOR SHARE OF p,g
          RETURNING *)
         SELECT tool_info(g)||jsonb_build_object('mcp_id',m.id,'channel',m.channel,'interface_sha256',m.interface_hash)
         FROM added m JOIN tool_grant g ON g.id=m.grant_id",
        &[&r.project_id,&r.session_id,&r.grant_id,&json!(r.channel),&digest(),&VERSION,&contract(Capability::Quote)]
    ).await?.ok_or(Rejected("mcp_denied"))?;
    Ok(row.get(0))
}

pub(super) async fn disable(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    id: &str,
) -> Result<Value, Failure> {
    let row=tx.query_opt(
        "UPDATE mcp_binding m SET revoked_at=clock_timestamp() FROM tool_grant g
         WHERE m.id=$3 AND m.grant_id=g.id AND g.project_id=$1 AND g.session_id=$2 AND m.revoked_at IS NULL
         RETURNING jsonb_build_object('project_id',g.project_id,'session_id',g.session_id,'grant_id',g.id,
           'mcp_id',m.id,'channel',m.channel,'revoked_at',m.revoked_at)",
        &[&project,&session,&id]
    ).await?.ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

pub(super) async fn list(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    cursor: Option<String>,
) -> Result<Value, Failure> {
    if let Some(id)=&cursor && tx.query_opt(
        "SELECT 1 FROM mcp_binding m JOIN tool_grant g ON m.grant_id=g.id WHERE g.project_id=$1 AND g.session_id=$2 AND m.id=$3",
        &[&project,&session,id]).await?.is_none(){
        return Err(Rejected("cursor_expired"));
    }
    let rows = tx
        .query(
            "SELECT info FROM active_mcp WHERE project_id=$1 AND session_id=$2
        AND id>$3 AND interface_hash=$4 AND version=$5 AND contract_hash=$6
        AND ($7 OR info->'channel'->>'transport'='server_stdio') ORDER BY id LIMIT 21",
            &[
                &project,
                &session,
                &cursor.unwrap_or_default(),
                &digest(),
                &VERSION,
                &contract(Capability::Quote),
                &sandbox::SUPPORTED,
            ],
        )
        .await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let next = (rows.len() > 20).then(|| &items[19]["mcp_id"]);
    Ok(json!({"items":items,"next_cursor":next}))
}

async fn active(tx: &Transaction<'_>, id: &str) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "SELECT info FROM active_mcp a JOIN mcp_binding m USING(id) WHERE id=$1 AND a.interface_hash=$2 AND m.revoked_at IS NULL
        AND version=$3 AND contract_hash=$4 AND ($5 OR info->'channel'->>'transport'='server_stdio')
        FOR SHARE OF m",
            &[
                &id,
                &digest(),
                &VERSION,
                &contract(Capability::Quote),
                &sandbox::SUPPORTED,
            ],
        )
        .await?
        .ok_or(Rejected("mcp_denied"))?;
    Ok(row.get(0))
}

pub(super) async fn describe(tx: &Transaction<'_>, id: &str) -> Result<Value, Failure> {
    let mut info = active(tx, id).await?;
    info["tool"] = descriptor();
    Ok(info)
}

pub(super) async fn authorize(
    tx: &Transaction<'_>,
    call: &Call,
) -> Result<Option<Channel>, Failure> {
    let (id, server) = match (&call.mcp_client_id, &call.mcp_server_id) {
        (None, None) => return Ok(None),
        (Some(id), None) => (id, false),
        (None, Some(id)) => (id, true),
        _ => return Err(Rejected("mcp_denied")),
    };
    if call.capability != Capability::Quote || call.skill_binding_id.is_some() {
        return Err(Rejected("mcp_denied"));
    }
    let info = active(tx, id).await?;
    let channel: Channel =
        serde_json::from_value(info["channel"].clone()).map_err(|_| Rejected("mcp_denied"))?;
    if channel.is_server() != server
        || info["grant_id"] != call.grant_id
        || info["project_id"] != call.project_id
        || info["session_id"] != call.session_id
    {
        return Err(Rejected("mcp_denied"));
    }
    Ok(Some(channel))
}
