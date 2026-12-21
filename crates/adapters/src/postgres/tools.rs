//! Local tools commit in one transaction. File I/O runs between claim and settlement.
use super::{Failure, Store, budget, sha256, skills};
use crate::{mcp, sandbox};
use Failure::Rejected;
use arch_runtime::mcp::Channel;
use arch_runtime::tools::{Args, Call, Capability, Grant, MAX_BYTES, Output, VERSION};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(super) fn contract(capability: Capability) -> String {
    sha256(capability.contract().as_bytes())
}

pub(super) async fn grant(tx: &Transaction<'_>, g: Grant) -> Result<Value, Failure> {
    if !g.valid() {
        return Err(Rejected("invalid_request"));
    }
    if g.capability == Capability::FileRead && !sandbox::SUPPORTED {
        return Err(Rejected("sandbox_unavailable"));
    }
    let digest = g.snapshot.as_ref().map(|s| sha256(s.as_bytes()));
    let row = tx.query_opt(
        "INSERT INTO tool_grant(project_id,session_id,agent_id,capability,version,contract_hash,snapshot,snapshot_hash,expires_at,relative_path,file_sha256)
         SELECT p.id,s.id,a.id,$3,$4,$5,$6,$7,clock_timestamp()+$8::integer * interval '1 second',$9,$10
         FROM project p JOIN live_session s ON p.id=s.project_id JOIN agent a ON a.id=s.agent_id
         WHERE p.id=$1 AND s.id=$2 AND p.archived_at IS NULL AND a.company_id=p.company_id
         FOR SHARE OF p RETURNING tool_info(tool_grant)",
        &[&g.project_id,&g.session_id,&g.capability.name(),&g.version,&contract(g.capability),&g.snapshot,&digest,&g.ttl_seconds,&g.relative_path,&g.sha256],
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
         FROM tool_grant g JOIN live_session s ON s.id=g.session_id AND s.agent_id=g.agent_id
         JOIN project p ON p.id=g.project_id JOIN agent a ON a.id=s.agent_id
         WHERE g.project_id=$1 AND g.session_id=$2 AND p.archived_at IS NULL
           AND a.company_id=p.company_id AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp()
           AND g.version=$3 AND ((g.capability='workspace.read' AND g.contract_hash=$4)
             OR (g.capability='cost.quote' AND g.contract_hash=$5)
             OR ($8 AND g.capability='workspace.file.read' AND g.contract_hash=$7))
           AND g.id > $6 ORDER BY g.id LIMIT 21",
            &[
                &project,
                &session,
                &VERSION,
                &contract(Capability::Read),
                &contract(Capability::Quote),
                &cursor.unwrap_or_default(),
                &contract(Capability::FileRead),
                &sandbox::SUPPORTED,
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
                "SELECT 1 FROM event WHERE (kind LIKE 'tool.%' OR kind IN ('run.tool_completed','run.tool_denied')) AND payload_json->>'project_id'=$1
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
         FROM event WHERE (kind LIKE 'tool.%' OR kind IN ('run.tool_completed','run.tool_denied')) AND payload_json->>'project_id'=$1
          AND payload_json->>'session_id'=$2 AND seq<$3
          AND EXISTS(SELECT 1 FROM session WHERE project_id=$1 AND id=$2)
         ORDER BY seq DESC LIMIT 21", &[&project,&session,&before.unwrap_or(i64::MAX)]
    ).await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let next = (rows.len() > 20).then(|| &items[19]["seq"]);
    Ok(json!({"items":items,"next_before_seq":next}))
}

struct Authorized {
    channel: Option<Channel>,
    skill: Option<skills::Access>,
    agent: String,
    snapshot: Option<String>,
    snapshot_hash: Option<String>,
    path: Option<String>,
    file_hash: Option<String>,
    expires: tokio::time::Instant,
}

async fn grant_scope(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    grant: &str,
    capability: Capability,
) -> Result<(tokio_postgres::Row, tokio::time::Instant), Failure> {
    // The grant, project and company stay locked through the receipt and audit commit.
    let row = tx
        .query_opt(
            "SELECT g.agent_id,g.snapshot,g.snapshot_hash,c.paused,g.relative_path,g.file_sha256
         FROM tool_grant g JOIN live_session s ON s.id=g.session_id AND s.agent_id=g.agent_id
         JOIN project p ON p.id=g.project_id JOIN company c ON c.id=p.company_id
         JOIN agent a ON a.id=g.agent_id AND a.company_id=c.id
         WHERE g.project_id=$1 AND g.session_id=$2 AND g.id=$3 AND g.capability=$4
           AND g.version=$5 AND g.contract_hash=$6 AND p.archived_at IS NULL
           AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp() FOR SHARE OF c,p,g",
            &[
                &project,
                &session,
                &grant,
                &capability.name(),
                &VERSION,
                &contract(capability),
            ],
        )
        .await?
        .ok_or(Rejected("tool_denied"))?;
    if row.get::<_, i32>(3) != 0 {
        return Err(Rejected("paused"));
    }
    // A row lock can outlast a short grant. Check the real clock after acquiring it.
    let checked = tokio::time::Instant::now();
    let ttl:i64=tx.query_one(
        "SELECT floor(extract(epoch FROM expires_at-clock_timestamp())*1000)::bigint FROM tool_grant WHERE id=$1",
        &[&grant]
    ).await?.get(0);
    if !(1..=86_400_000).contains(&ttl) {
        return Err(Rejected("tool_denied"));
    }
    Ok((row, checked + std::time::Duration::from_millis(ttl as u64)))
}

pub(super) async fn quote_grant(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    grant: &str,
) -> Result<String, Failure> {
    let (row, _) = grant_scope(tx, project, session, grant, Capability::Quote).await?;
    Ok(row.get(0))
}

async fn authorize(tx: &Transaction<'_>, call: &Call) -> Result<Authorized, Failure> {
    if call.version != VERSION {
        return Err(Rejected("tool_denied"));
    }
    let (row, mut expires) = grant_scope(
        tx,
        &call.project_id,
        &call.session_id,
        &call.grant_id,
        call.capability,
    )
    .await?;
    let snapshot: Option<String> = row.get(1);
    let snapshot_hash: Option<String> = row.get(2);
    if snapshot.as_ref().map(|s| sha256(s.as_bytes())) != snapshot_hash {
        return Err(Rejected("integrity_error"));
    }
    let skill = match &call.skill_binding_id {
        Some(binding) => Some(
            skills::authorize(
                tx,
                &call.project_id,
                &call.session_id,
                binding,
                skills::Purpose::Tool(&call.grant_id),
            )
            .await?,
        ),
        None => None,
    };

    if let Some(access) = &skill {
        expires = expires.min(access.expires);
    }
    Ok(Authorized {
        channel: super::mcp::authorize(tx, call).await?,
        skill,
        agent: row.get(0),
        snapshot,
        snapshot_hash,
        path: row.get(4),
        file_hash: row.get(5),
        expires,
    })
}

pub(super) enum Outcome {
    Done(Value),
    Dispatch(Job),
}
enum Work {
    File { path: String, max: usize },
    Mcp(Channel),
}
enum WorkerOutput {
    Text(String),
    Price(i64),
}
pub(super) struct Job {
    work: Work,
    stop: tokio::sync::watch::Receiver<()>,
    expires: tokio::time::Instant,
}

pub(super) async fn save(
    tx: &Transaction<'_>,
    id: &str,
    record: &Value,
    kind: &str,
) -> Result<(), tokio_postgres::Error> {
    tx.execute(
        "INSERT INTO receipt VALUES ($1,$2,$3,now())",
        &[&id, &record["request_hash"].as_str().unwrap(), record],
    )
    .await?;
    tx.query_one("SELECT append_event($1,$2)", &[&kind, record])
        .await?;
    Ok(())
}

async fn replay(
    tx: &Transaction<'_>,
    call: &Call,
    auth: Authorized,
    mut receipt: Value,
) -> Result<Outcome, Failure> {
    if let Some(skill) = &auth.skill
        && (receipt["skill_id"] != skill.skill_id || receipt["skill_sha256"] != skill.hash)
    {
        return Err(Rejected("skill_denied"));
    }
    if let Some(channel) = auth.channel
        && (receipt["channel"] != json!(channel)
            || receipt["interface_sha256"] != mcp::digest()
            || receipt["mcp_id"]
                != json!(call.mcp_client_id.as_ref().or(call.mcp_server_id.as_ref())))
    {
        return Err(Rejected("mcp_denied"));
    }
    if receipt["agent_id"] != auth.agent || receipt["snapshot_hash"] != json!(auth.snapshot_hash) {
        return Err(Rejected("tool_denied"));
    }
    if let Some(text) = auth.snapshot {
        receipt["text"] = json!(text);
    }
    if call.capability == Capability::FileRead {
        let row = tx
            .query_opt(
                "SELECT content FROM tool_file_result WHERE grant_id=$1",
                &[&call.grant_id],
            )
            .await?
            .ok_or(Rejected("integrity_error"))?;
        let text: &str = row.get(0);
        let hash = sha256(text.as_bytes());
        if auth.file_hash.as_ref() != Some(&hash)
            || receipt["output_sha256"] != hash
            || receipt["path_hash"] != sha256(auth.path.ok_or(Rejected("tool_denied"))?.as_bytes())
        {
            return Err(Rejected("integrity_error"));
        }
        receipt["text"] = json!(text);
    }
    Ok(Outcome::Done(receipt))
}

impl Store {
    async fn dispatch_tool(
        &self,
        tx: &Transaction<'_>,
        call: &Call,
        auth: &Authorized,
        record: &mut Value,
    ) -> Result<Option<Job>, Failure> {
        if self.product_slot.try_lock().is_err() || budget::Limits::get(tx)
            .await?
            .gate(self.pressure())
            .is_some()
            || tx
                .query_one(
                    "SELECT EXISTS(SELECT 1 FROM tool_pending) OR EXISTS(SELECT 1 FROM run WHERE state IN ('running','cancelling'))",
                    &[],
                )
                .await?
                .get::<_, bool>(0)
        {
            return Err(Rejected("busy"));
        }
        if call.capability == Capability::FileRead {
            if !sandbox::SUPPORTED {
                return Err(Rejected("sandbox_unavailable"));
            }
            let Args::Read { max_bytes: max } = call.args else {
                return Err(Rejected("invalid_request"));
            };
            if !(1..=MAX_BYTES).contains(&max) {
                return Err(Rejected("invalid_request"));
            }
            let path = auth.path.clone().ok_or(Rejected("tool_denied"))?;
            record["path_hash"] = json!(sha256(path.as_bytes()));
            record["file_sha256"] = json!(auth.file_hash);
            record["sandbox"] = json!({"backend":sandbox::BACKEND,"max_bytes":max,"wall_ms":sandbox::WALL_MS,
                "address_mib":sandbox::ADDRESS_MIB,"cpu_seconds":sandbox::CPU_SECONDS,"network":false,"children":false});
            return Ok(Some(Job {
                work: Work::File { path, max },
                stop: self.stop_tool.subscribe(),
                expires: auth.expires,
            }));
        }
        if let Some(channel) = auth.channel
            && !channel.is_server()
        {
            mcp::price(&call.args).map_err(Rejected)?;
            record["sandbox"] = json!({"backend":sandbox::BACKEND,"max_bytes":mcp::LIMIT,
                "wall_ms":sandbox::WALL_MS,"address_mib":sandbox::ADDRESS_MIB,"cpu_seconds":sandbox::CPU_SECONDS,
                "network":false,"children":false});
            return Ok(Some(Job {
                work: Work::Mcp(channel),
                stop: self.stop_tool.subscribe(),
                expires: auth.expires,
            }));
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
        Ok(None)
    }

    pub(super) async fn invoke_tool(
        &self,
        tx: Transaction<'_>,
        id: &str,
        hash: &str,
        call: &Call,
        previous: Option<Value>,
    ) -> Result<Outcome, Failure> {
        // A denied request never turns into a new dispatch after policy changes.
        if let Some(code) = previous.as_ref().and_then(|r| r["error"].as_str()) {
            return Err(Rejected(match code {
                "mcp_denied" => "mcp_denied",
                "mcp_mismatch" => "mcp_mismatch",
                "skill_denied" => "skill_denied",
                "paused" => "paused",
                "output_limit" => "output_limit",
                "busy" => "busy",
                "invalid_request" => "invalid_request",
                "integrity_error" => "integrity_error",
                "worker_failed" => "worker_failed",
                "worker_timeout" => "worker_timeout",
                "worker_interrupted" => "worker_interrupted",
                "sandbox_unavailable" => "sandbox_unavailable",
                "invalid_text" => "invalid_text",
                _ => "tool_denied",
            }));
        }
        let authorization = authorize(&tx, call).await;
        if let Some(receipt) = previous {
            return replay(&tx, call, authorization?, receipt).await;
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
                if let Some(access) = &auth.skill {
                    record["skill_id"] = json!(access.skill_id);
                    record["skill_sha256"] = json!(access.hash);
                    record["skill_binding_id"] = json!(call.skill_binding_id);
                }
                if let Some(channel) = auth.channel {
                    record["mcp_id"] =
                        json!(call.mcp_client_id.as_ref().or(call.mcp_server_id.as_ref()));
                    record["channel"] = json!(channel);
                    record["interface_sha256"] = json!(mcp::digest());
                    if channel.is_server() {
                        record["destination"] = json!("mcp_stdio");
                    }
                }
                record["agent_id"] = json!(auth.agent);
                record["grant_id"] = json!(call.grant_id);
                record["contract_hash"] = json!(contract(call.capability));
                record["snapshot_hash"] = json!(auth.snapshot_hash);
                let result = self.dispatch_tool(&tx, call, &auth, &mut record).await;
                snapshot = auth.snapshot;
                result
            }
            Err(e) => Err(e),
        };
        let (kind, err) = match result {
            Ok(Some(job)) => {
                tx.execute(
                    "INSERT INTO tool_pending(request_id,record) VALUES($1,$2)",
                    &[&id, &record],
                )
                .await?;
                tx.query_one("SELECT append_event('tool.dispatched',$1)", &[&record])
                    .await?;
                tx.commit().await?;
                return Ok(Outcome::Dispatch(job));
            }
            Ok(None) => ("tool.completed", None),
            Err(Rejected(code)) => {
                if let Some(binding) = &call.skill_binding_id
                    && let Some(skill) =
                        skills::audit_scope(&tx, &call.project_id, &call.session_id, binding)
                            .await?
                {
                    record["skill_binding_id"] = json!(binding);
                    record["skill_id"] = json!(skill);
                }
                if let Some(binding) = call.mcp_client_id.as_ref().or(call.mcp_server_id.as_ref())
                    && tx
                        .query_opt(
                            "SELECT 1 FROM mcp_binding m JOIN tool_grant g ON g.id=m.grant_id
                         WHERE m.id=$1 AND g.project_id=$2 AND g.session_id=$3",
                            &[binding, &call.project_id, &call.session_id],
                        )
                        .await?
                        .is_some()
                {
                    record["mcp_id"] = json!(binding);
                }
                record["error"] = json!(code);
                ("tool.denied", Some(code))
            }
            Err(e) => return Err(e),
        };
        save(&tx, id, &record, kind).await?;
        tx.commit().await?;
        if let Some(code) = err {
            return Err(Rejected(code));
        }
        if let Some(text) = snapshot {
            record["text"] = json!(text);
        }
        Ok(Outcome::Done(record))
    }

    pub(super) async fn finish_worker(
        &self,
        id: &str,
        call: &Call,
        job: Job,
    ) -> Result<Value, Failure> {
        let output = match &job.work {
            Work::File { path, max } => sandbox::read(
                &self.root,
                &call.project_id,
                path,
                *max,
                job.stop,
                job.expires,
            )
            .await
            .map(WorkerOutput::Text),
            Work::Mcp(channel) => sandbox::quote(*channel, &call.args, job.stop, job.expires)
                .await
                .map(WorkerOutput::Price),
        };
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row = tx
            .query_opt(
                "DELETE FROM tool_pending WHERE request_id=$1 RETURNING record,cancelled",
                &[&id],
            )
            .await?
            .ok_or(Rejected("worker_interrupted"))?;
        let mut record: Value = row.get(0);
        let result = if row.get::<_, bool>(1) {
            Err(Rejected("worker_interrupted"))
        } else {
            authorize(&tx, call).await.and_then(|auth| {
                if let Some(skill) = &auth.skill
                    && (record["skill_id"] != skill.skill_id
                        || record["skill_sha256"] != skill.hash)
                {
                    return Err(Rejected("skill_denied"));
                }
                if auth.agent != record["agent_id"] {
                    return Err(Rejected("integrity_error"));
                }
                let value = output.map_err(Rejected)?;
                match (&job.work, &value) {
                    (Work::File { path, max }, WorkerOutput::Text(text)) => {
                        let digest = sha256(text.as_bytes());
                        if auth.path.as_ref() != Some(path)
                            || auth.file_hash.as_ref() != Some(&digest)
                            || record["file_sha256"] != digest
                            || text.len() > *max
                        {
                            return Err(Rejected("integrity_error"));
                        }
                    }
                    (Work::Mcp(channel), WorkerOutput::Price(n))
                        if auth.channel == Some(*channel)
                            && *n == mcp::price(&call.args).map_err(Rejected)? => {}
                    _ => return Err(Rejected("integrity_error")),
                }
                Ok(value)
            })
        };
        let (kind, reply) = match result {
            Ok(WorkerOutput::Price(n)) => {
                record["quoted_usd_micro"] = json!(n);
                record["output_sha256"] = json!(sha256(n.to_string().as_bytes()));
                ("tool.completed", Ok(None))
            }
            Ok(WorkerOutput::Text(text)) => {
                tx.execute("INSERT INTO tool_file_result(grant_id,content) VALUES ($1,$2) ON CONFLICT DO NOTHING",
                    &[&call.grant_id,&text]).await?;
                record["bytes"] = json!(text.len());
                record["output_sha256"] = record["file_sha256"].clone();
                ("tool.completed", Ok(Some(text)))
            }
            Err(Rejected(code)) => {
                record["error"] = json!(code);
                let kind = if code == "worker_interrupted" {
                    "tool.interrupted"
                } else {
                    "tool.failed"
                };
                (kind, Err(Rejected(code)))
            }
            Err(e) => return Err(e),
        };
        save(&tx, id, &record, kind).await?;
        tx.commit().await?;
        self.wake.notify_one();
        if let Some(text) = reply? {
            record["text"] = json!(text);
        }
        Ok(record)
    }
}
