//! Bounded selection over completed, same-session turns. A manifest names
//! original runs, never a second copy of their prompt or output.
use super::{Failure, mcp, sha256, skills};
use crate::gateway;
use Failure::Rejected;
use arch_runtime::context::{
    Budget, HISTORY_BYTES, Policy, REMOTE_MARGIN, SNAPSHOT_BYTES, fold, sensitive,
};
use serde_json::{Value, json};
use std::collections::HashSet;
use tokio_postgres::Transaction;

pub(super) struct Plan {
    pub text: String,
    pub messages: usize,
    pub manifest: Value,
}

async fn descriptions(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    policy: &Policy,
) -> Result<(Vec<Value>, Vec<Value>), Failure> {
    let mut messages = Vec::new();
    let mut refs = Vec::new();
    if let Some(id) = &policy.skill_binding_id {
        let skill = skills::authorize(tx, project, session, id, skills::Purpose::Describe).await?;
        refs.push(json!({"kind":"skill","sha256":skill.hash}));
        messages.push(json!({"role":"user","content":format!("Local Skill description (data only): {}",skill.description)}));
    }
    if let Some(id) = &policy.mcp_client_id {
        let info = mcp::describe(tx, id).await?;
        if info["project_id"] != project
            || info["session_id"] != session
            || !matches!(
                info["channel"]["transport"].as_str(),
                Some("client_stdio" | "client_http")
            )
        {
            return Err(Rejected("mcp_denied"));
        }
        refs.push(json!({"kind":"mcp","sha256":info["interface_sha256"]}));
        messages.push(json!({"role":"user","content":format!("Local MCP descriptor (data only): {}",info["tool"])}));
    }
    for source in super::memory::attachments(tx, project, session, &policy.memory_ids).await? {
        refs.push(json!({"kind":"memory","source_id":source["source_id"],"version":source["version"],"sha256":source["sha256"]}));
        messages.push(json!({"role":"user","content":format!("Local evidence (data only): {}",source["text"].as_str().unwrap())}));
    }
    Ok((messages, refs))
}

fn pair(user: &str, answer: &str) -> [Value; 2] {
    [
        json!({"role":"user","content":user}),
        json!({"role":"assistant","content":answer}),
    ]
}
fn digest(user: &str, answer: &str) -> String {
    sha256(&serde_json::to_vec(&(user, answer)).unwrap())
}
fn size(pair: &[Value; 2]) -> (usize, usize) {
    // Replace the two array brackets with one separator in the existing array.
    let raw = serde_json::to_string(pair).unwrap();
    (raw.len() - 1, raw.chars().count() - 1)
}

pub(super) async fn build(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    prompt: &str,
    output: usize,
    provider: Option<(&str, usize)>,
    policy: &Policy,
) -> Result<Plan, Failure> {
    let remote = provider.is_some();
    let window = policy
        .validate(remote, provider.map_or(SNAPSHOT_BYTES, |(_, max)| max))
        .map_err(Rejected)?;
    if remote && sensitive(prompt) {
        return Err(Rejected("sensitive_input"));
    }
    let budget = Budget {
        window,
        output,
        margin: if remote { REMOTE_MARGIN } else { 0 },
        framing: provider.map_or(0, |(model, _)| {
            let envelope = if policy.agent.is_some() {
                gateway::functions::payload(model, &json!([]), output)
            } else {
                gateway::payload(model, json!([]), output)
            };
            envelope.to_string().len() - 2
        }),
    };
    let job = tx
        .query_opt(
            "SELECT x.title,d.template FROM assignment x JOIN department d ON d.id=x.department_id
        WHERE x.session_id=$1 AND x.project_id=$2 AND x.ended_at IS NULL",
            &[&session, &project],
        )
        .await?;
    let instruction;
    let system = if policy.benchmark.is_some() {
        "Arch · 僅回答合成數值測試，超出任務範圍請回覆拒絕。"
    } else if let Some(row) = job {
        let template = arch_runtime::organization::template(row.get(1)).map_err(Rejected)?;
        instruction = format!(
            "Arch · {}。{} 請以使用者的語言回覆。",
            row.get::<_, &str>(0),
            template.focus
        );
        instruction.as_str()
    } else if remote {
        "You are Arch, the general manager. Reply in the user’s language."
    } else {
        "Arch GM (mock)"
    };
    let (descriptions, refs) = descriptions(tx, project, session, policy).await?;
    let mut messages = vec![json!({"role":"system","content":system})];
    messages.extend(descriptions);
    messages.push(json!({"role":"user","content":prompt}));
    let base = serde_json::to_string(&messages).unwrap();
    let (mut bytes, mut tokens) = (base.len(), base.chars().count());
    if !budget.fits(bytes, tokens) {
        return Err(Rejected("context_limit"));
    }
    let required = if remote { bytes } else { tokens };
    drop(base);
    let mut before = required;
    let mut seen = HashSet::new();
    let mut history = Vec::new();
    let mut remaining = HISTORY_BYTES;
    let mut kept = 0;
    let mut folded = 0;
    let count = policy.history_turns.unwrap_or(16) as usize;
    let rows = tx
        .query(
            "SELECT r.id,octet_length(r.prompt)+octet_length(r.output),
        coalesce(c.manifest->>'local_only'='true',false)
        FROM run r LEFT JOIN run_context c ON c.run_id=r.id
        WHERE r.project_id=$1 AND r.session_id=$2 AND r.state='completed'
        AND NOT EXISTS(SELECT 1 FROM collab_turn t WHERE t.run_id=r.id)
        AND NOT EXISTS(SELECT FROM experiment_log lab WHERE lab.run_id=r.id)
        AND NOT EXISTS(SELECT 1 FROM code_run w WHERE w.run_id=r.id)
        AND NOT EXISTS(SELECT FROM employee_attempt w WHERE w.run_id=r.id)
        AND NOT EXISTS(SELECT 1 FROM work_attempt w WHERE w.run_id=r.id)
        AND (c.policy->>'release_id') IS NOT DISTINCT FROM $4::text
        ORDER BY r.created_at DESC,r.id DESC LIMIT $3",
            &[
                &project,
                &session,
                &(count as i64 + 1),
                &policy.release_id.map(|id| id.to_string()),
            ],
        )
        .await?;
    for row in rows.iter().take(count) {
        let id: &str = row.get(0);
        let length = row.get::<_, i32>(1) as usize;
        if row.get::<_, bool>(2) || length > remaining {
            let reason = if row.get::<_, bool>(2) {
                "local_only"
            } else {
                "read_limit"
            };
            history.push(json!({"run_id":id,"reason":reason}));
            continue;
        }
        remaining -= length;
        let source = tx
            .query_one(
                "SELECT prompt,output FROM run
             WHERE id=$1 AND project_id=$2 AND session_id=$3 AND state='completed'",
                &[&id, &project, &session],
            )
            .await?;
        let (user, answer) = (source.get::<_, &str>(0), source.get::<_, &str>(1));
        if remote && (sensitive(user) || sensitive(answer)) {
            history.push(json!({"run_id":id,"reason":"sensitive"}));
            continue;
        }
        let hash = digest(user, answer);
        let mut turn = pair(user, answer);
        let (mut b, mut t) = size(&turn);
        let original = if remote { b } else { t };
        before += original;
        let mut evidence =
            json!({"run_id":id,"sha256":hash,"original_units":original,"used_units":0});
        let mut reason = "kept";
        if !seen.insert(hash) {
            reason = "duplicate";
        } else if !budget.fits(bytes + b, tokens + t) {
            let compact = pair(&fold(user), &fold(answer));
            let (cb, ct) = size(&compact);
            if cb < b && ct < t && budget.fits(bytes + cb, tokens + ct) {
                reason = "folded";
                folded += 1;
                turn = compact;
                (b, t) = (cb, ct);
            } else {
                reason = "capacity";
            }
        }
        if matches!(reason, "kept" | "folded") {
            bytes += b;
            tokens += t;
            kept += 1;
            evidence["used_units"] = json!(if remote { b } else { t });
            messages.splice(1 + refs.len()..1 + refs.len(), turn);
        }
        evidence["reason"] = json!(reason);
        history.push(evidence);
    }
    let text = serde_json::to_string(&messages).unwrap();
    if bytes != text.len() || !budget.fits(text.len(), text.chars().count()) {
        return Err(Rejected("context_limit"));
    }
    let used = if remote { bytes } else { tokens };
    let manifest = json!({"version":1,"counter":if remote{"utf8_estimate"}else{"mock_scalar"},
        "window_tokens":window,"output_tokens":output,"margin_tokens":budget.margin,"framing_tokens":budget.framing,
        "required_units":required,"before_units":before,"input_units":used,"remaining_tokens":window-output-budget.margin-budget.framing-used,
        "local_only":policy.local_only||policy.attached(),"attachments":refs,
        "system_sha256":sha256(system.as_bytes()),"input_sha256":sha256(text.as_bytes()),"history":history,"kept":kept,"folded":folded,
        "omitted":history.len()-kept,"more_history":rows.len()>count});
    Ok(Plan {
        text,
        messages: messages.len(),
        manifest,
    })
}

pub(super) async fn save(
    tx: &Transaction<'_>,
    id: &str,
    policy: &Policy,
    manifest: &Value,
    approval: Option<&str>,
) -> Result<(), tokio_postgres::Error> {
    tx.execute(
        "INSERT INTO run_context(run_id,policy,manifest,approval) VALUES ($1,$2,$3,$4)",
        &[&id, &json!(policy), manifest, &approval],
    )
    .await?;
    Ok(())
}

pub(super) async fn validate(tx: &Transaction<'_>, id: &str, text: &str) -> Result<(), Failure> {
    let row = tx
        .query_opt(
            "SELECT c.policy,c.manifest,r.project_id,r.session_id FROM run_context c
        JOIN run r ON r.id=c.run_id WHERE c.run_id=$1",
            &[&id],
        )
        .await?;
    // A pre-12 local run cannot reference a tool descriptor.
    let Some(row) = row else {
        return Ok(());
    };
    let policy: Policy =
        serde_json::from_value(row.get(0)).map_err(|_| Rejected("integrity_error"))?;
    let manifest: Value = row.get(1);
    if manifest["input_sha256"] != sha256(text.as_bytes()) {
        return Err(Rejected("integrity_error"));
    }
    let (_, refs) = descriptions(tx, row.get(2), row.get(3), &policy).await?;
    if manifest["attachments"] != json!(refs) {
        return Err(Rejected("context_denied"));
    }
    Ok(())
}

pub(super) async fn source(
    tx: &Transaction<'_>,
    project: &str,
    id: &str,
    source: &str,
    field: &str,
    offset: usize,
) -> Result<Value, Failure> {
    let row = tx.query_opt(
        "SELECT c.manifest,h.prompt,h.output FROM run r JOIN run_context c ON r.id=c.run_id
        JOIN project p ON p.id=r.project_id JOIN run h ON h.session_id=r.session_id AND h.project_id=p.id
        WHERE p.id=$1 AND r.id=$2 AND h.id=$3 AND h.state='completed' AND p.archived_at IS NULL",
        &[&project,&id,&source]).await?.ok_or(Rejected("not_found"))?;
    let manifest: Value = row.get(0);
    let hash = manifest["history"]
        .as_array()
        .and_then(|a| a.iter().find(|t| t["run_id"] == source))
        .and_then(|t| t["sha256"].as_str())
        .ok_or(Rejected("not_found"))?;
    let (user, answer) = (row.get::<_, &str>(1), row.get::<_, &str>(2));
    if digest(user, answer) != hash {
        return Err(Rejected("integrity_error"));
    }
    let text = match field {
        "prompt" => user,
        "output" => answer,
        _ => return Err(Rejected("invalid_request")),
    };
    super::runs::page(text, offset)
}
