//! Zero-cost, synchronous tools only. Effects outside PostgreSQL must use a Worker.
use super::{Failure, Store, budget, sha256};
use Failure::Rejected;
use arch_runtime::tools::{Call, Capability, Grant, Output, VERSION};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

fn contract(capability: Capability) -> String {
    sha256(capability.contract().as_bytes())
}

pub(super) async fn grant(tx: &Transaction<'_>, g: Grant) -> Result<Value, Failure> {
    if !g.valid() {
        return Err(Rejected("invalid_request"));
    }
    let digest = g.snapshot.as_ref().map(|s| sha256(s.as_bytes()));
    let row = tx.query_opt(
        "INSERT INTO tool_grant(project_id,session_id,agent_id,capability,version,contract_hash,snapshot,snapshot_hash,expires_at)
         SELECT p.id,s.id,a.id,$3,$4,$5,$6,$7,clock_timestamp()+$8::integer * interval '1 second'
         FROM project p JOIN session s ON p.id=s.project_id JOIN agent a ON a.id=s.agent_id
         WHERE p.id=$1 AND s.id=$2 AND p.archived_at IS NULL AND a.role='gm' AND a.company_id=p.company_id
         FOR SHARE OF p RETURNING tool_info(tool_grant)",
        &[&g.project_id,&g.session_id,&g.capability.name(),&g.version,&contract(g.capability),&g.snapshot,&digest,&g.ttl_seconds],
    ).await?.ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

pub(super) async fn revoke(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    grant: &str,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "UPDATE tool_grant SET revoked_at=clock_timestamp()
         WHERE project_id=$1 AND session_id=$2 AND id=$3 AND revoked_at IS NULL
         RETURNING tool_info(tool_grant)",
            &[&project, &session, &grant],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    Ok(row.get(0))
}

pub(super) async fn list(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    cursor: Option<String>,
) -> Result<Value, Failure> {
    if let Some(id) = &cursor
        && tx
            .query_opt(
                "SELECT 1 FROM tool_grant WHERE project_id=$1 AND session_id=$2 AND id=$3",
                &[&project, &session, id],
            )
            .await?
            .is_none()
    {
        return Err(Rejected("cursor_expired"));
    }
    let rows = tx
        .query(
            "SELECT tool_info(g)
         FROM tool_grant g JOIN session s ON s.id=g.session_id AND s.agent_id=g.agent_id
         JOIN project p ON p.id=g.project_id JOIN agent a ON a.id=s.agent_id
         WHERE g.project_id=$1 AND g.session_id=$2 AND p.archived_at IS NULL AND a.role='gm'
           AND a.company_id=p.company_id AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp()
           AND g.version=$3 AND ((g.capability='workspace.read' AND g.contract_hash=$4)
             OR (g.capability='cost.quote' AND g.contract_hash=$5))
           AND g.id > $6 ORDER BY g.id LIMIT 21",
            &[
                &project,
                &session,
                &VERSION,
                &contract(Capability::Read),
                &contract(Capability::Quote),
                &cursor.unwrap_or_default(),
            ],
        )
        .await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let next = (rows.len() > 20).then(|| &items[19]["grant_id"]);
    Ok(json!({"items":items,"next_cursor":next}))
}

pub(super) async fn history(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    before: Option<i64>,
) -> Result<Value, Failure> {
    if before.is_some_and(|n| !(1..=arch_runtime::MAX_MONEY).contains(&n)) {
        return Err(Rejected("invalid_request"));
    }
    if let Some(seq) = before
        && tx
            .query_opt(
                "SELECT 1 FROM event WHERE kind LIKE 'tool.%' AND payload_json->>'project_id'=$1
             AND payload_json->>'session_id'=$2 AND seq=$3",
                &[&project, &session, &seq],
            )
            .await?
            .is_none()
    {
        return Err(Rejected("cursor_expired"));
    }
    let rows = tx.query(
        "SELECT jsonb_build_object('seq',seq,'at',at,'event',kind,'actor',actor,'data',payload_json)
         FROM event WHERE kind LIKE 'tool.%' AND payload_json->>'project_id'=$1
          AND payload_json->>'session_id'=$2 AND seq<$3
          AND EXISTS(SELECT 1 FROM session WHERE project_id=$1 AND id=$2)
         ORDER BY seq DESC LIMIT 21", &[&project,&session,&before.unwrap_or(i64::MAX)]
    ).await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let next = (rows.len() > 20).then(|| &items[19]["seq"]);
    Ok(json!({"items":items,"next_before_seq":next}))
}

struct Authorized {
    agent: String,
    snapshot: Option<String>,
    snapshot_hash: Option<String>,
}

async fn authorize(tx: &Transaction<'_>, call: &Call) -> Result<Authorized, Failure> {
    if call.version != VERSION {
        return Err(Rejected("tool_denied"));
    }
    // The grant, project and company stay locked through the receipt and audit commit.
    let row = tx
        .query_opt(
            "SELECT g.agent_id,g.snapshot,g.snapshot_hash,c.paused
         FROM tool_grant g JOIN session s ON s.id=g.session_id AND s.agent_id=g.agent_id
         JOIN project p ON p.id=g.project_id JOIN company c ON c.id=p.company_id
         JOIN agent a ON a.id=g.agent_id AND a.company_id=c.id
         WHERE g.project_id=$1 AND g.session_id=$2 AND g.id=$3 AND g.capability=$4
           AND g.version=$5 AND g.contract_hash=$6 AND a.role='gm' AND p.archived_at IS NULL
           AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp() FOR SHARE OF c,p,g",
            &[
                &call.project_id,
                &call.session_id,
                &call.grant_id,
                &call.capability.name(),
                &VERSION,
                &contract(call.capability),
            ],
        )
        .await?
        .ok_or(Rejected("tool_denied"))?;
    if row.get::<_, i32>(3) != 0 {
        return Err(Rejected("paused"));
    }
    // A row lock can outlast a short grant. Check the real clock after acquiring it.
    if tx
        .query_opt(
            "SELECT 1 FROM tool_grant WHERE id=$1 AND expires_at>clock_timestamp()",
            &[&call.grant_id],
        )
        .await?
        .is_none()
    {
        return Err(Rejected("tool_denied"));
    }
    let snapshot: Option<String> = row.get(1);
    let snapshot_hash: Option<String> = row.get(2);
    if snapshot.as_ref().map(|s| sha256(s.as_bytes())) != snapshot_hash {
        return Err(Rejected("integrity_error"));
    }
    Ok(Authorized {
        agent: row.get(0),
        snapshot,
        snapshot_hash,
    })
}

impl Store {
    async fn dispatch_tool(
        &self,
        tx: &Transaction<'_>,
        call: &Call,
        auth: &Authorized,
        record: &mut Value,
    ) -> Result<(), Failure> {
        if budget::Limits::get(tx)
            .await?
            .gate(self.pressure())
            .is_some()
            || tx
                .query_one(
                    "SELECT EXISTS(SELECT 1 FROM run WHERE state IN ('running','cancelling'))",
                    &[],
                )
                .await?
                .get::<_, bool>(0)
        {
            return Err(Rejected("busy"));
        }
        match call
            .args
            .execute(call.capability, auth.snapshot.as_deref())
            .map_err(Rejected)?
        {
            Output::Text(text) => {
                record["bytes"] = json!(text.len());
                record["output_sha256"] = json!(auth.snapshot_hash);
            }
            Output::Price(cost) => {
                record["quoted_usd_micro"] = json!(cost);
                record["output_sha256"] = json!(sha256(cost.to_string().as_bytes()));
            }
        }
        Ok(())
    }

    pub(super) async fn invoke_tool(
        &self,
        tx: Transaction<'_>,
        id: &str,
        hash: &str,
        call: Call,
        previous: Option<Value>,
    ) -> Result<Value, Failure> {
        // A denied request never turns into a new dispatch after policy changes.
        if let Some(code) = previous.as_ref().and_then(|r| r["error"].as_str()) {
            return Err(Rejected(match code {
                "paused" => "paused",
                "output_limit" => "output_limit",
                "busy" => "busy",
                "invalid_request" => "invalid_request",
                "integrity_error" => "integrity_error",
                _ => "tool_denied",
            }));
        }
        let authorization = authorize(&tx, &call).await;
        if let Some(mut receipt) = previous {
            let auth = authorization?;
            if receipt["agent_id"] != auth.agent
                || receipt["snapshot_hash"] != json!(auth.snapshot_hash)
            {
                return Err(Rejected("tool_denied"));
            }
            if let Some(text) = auth.snapshot {
                receipt["text"] = json!(text);
            }
            return Ok(receipt);
        }
        let operation: String = tx
            .query_one("SELECT gen_random_uuid()::text", &[])
            .await?
            .get(0);
        let mut record = json!({"operation_id":operation,"project_id":call.project_id,"session_id":call.session_id,
            "capability":call.capability,"version":call.version,"request_hash":hash,
            "destination":"local_owner","cost_usd_micro":0});
        let mut snapshot = None;
        let result = match authorization {
            Ok(auth) => {
                record["agent_id"] = json!(auth.agent);
                record["grant_id"] = json!(call.grant_id);
                record["contract_hash"] = json!(contract(call.capability));
                record["snapshot_hash"] = json!(auth.snapshot_hash);
                let result = self.dispatch_tool(&tx, &call, &auth, &mut record).await;
                snapshot = auth.snapshot;
                result
            }
            Err(e) => Err(e),
        };
        let (kind, err) = match result {
            Ok(()) => ("tool.completed", None),
            Err(Rejected(code)) => {
                record["error"] = json!(code);
                ("tool.denied", Some(code))
            }
            Err(e) => return Err(e),
        };
        tx.execute(
            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
            &[&id, &hash, &record],
        )
        .await?;
        tx.query_one("SELECT append_event($1,$2)", &[&kind, &record])
            .await?;
        tx.commit().await?;
        if let Some(code) = err {
            return Err(Rejected(code));
        }
        if let Some(text) = snapshot {
            record["text"] = json!(text);
        }
        Ok(record)
    }
}
