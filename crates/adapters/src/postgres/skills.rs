//! Skills are data. An immutable version and its exact set of grants are checked
//! independently of the tool's own authorization, including on receipt replay.
use super::{Failure, sha256, tools::contract};
use crate::sandbox;
use Failure::Rejected;
use arch_runtime::{
    skills::{self, Binding, Document},
    tools::{Capability, VERSION},
};
use serde_json::{Value, json};
use tokio_postgres::{Row, Transaction};

fn manifest(doc: &Document<'_>) -> (Vec<&'static str>, Vec<String>) {
    doc.tools.iter().map(|&c| (c.name(), contract(c))).unzip()
}

pub(super) async fn install(tx: &Transaction<'_>, markdown: &str) -> Result<Value, Failure> {
    let doc = skills::parse(markdown).ok_or(Rejected("invalid_skill"))?;
    let digest = sha256(markdown.as_bytes());
    let (names, contracts) = manifest(&doc);
    let row = tx
        .query_opt(
            "INSERT INTO skill_version(name,version,description,sha256,body_bytes,tools,contracts)
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT(name,version) DO NOTHING
         RETURNING skill_id",
            &[
                &doc.name,
                &doc.version,
                &doc.description,
                &digest,
                &(doc.body.len() as i32),
                &names,
                &contracts,
            ],
        )
        .await?
        .ok_or(Rejected("version_conflict"))?;
    let id: &str = row.get(0);
    tx.execute("INSERT INTO skill_source VALUES($1,$2)", &[&id, &markdown])
        .await?;
    Ok(
        json!({"skill_id":id,"name":doc.name,"version":doc.version,"sha256":digest,
        "body_bytes":doc.body.len(),"tools":names}),
    )
}

pub(super) async fn disable(tx: &Transaction<'_>, skill: &str) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "UPDATE skill_version SET disabled_at=clock_timestamp()
         WHERE skill_id=$1 AND disabled_at IS NULL RETURNING sha256",
            &[&skill],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    Ok(json!({"skill_id":skill,"sha256":row.get::<_,&str>(0),"disabled":true}))
}

pub(super) async fn unbind(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    binding: &str,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "UPDATE skill_binding SET revoked_at=clock_timestamp()
         WHERE project_id=$1 AND session_id=$2 AND binding_id=$3 AND revoked_at IS NULL
         RETURNING skill_id",
            &[&project, &session, &binding],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    Ok(
        json!({"skill_id":row.get::<_,&str>(0),"project_id":project,"session_id":session,
        "binding_id":binding,"revoked":true}),
    )
}

// Match one grant per declared capability. Never borrow another grant from the session.
async fn grants(
    tx: &Transaction<'_>,
    scope: (&str, &str, &str),
    ids: &[String],
    required: &[Capability],
) -> Result<tokio::time::Instant, Failure> {
    let (project, session, agent) = scope;
    if ids.len() != required.len() {
        return Err(Rejected("skill_denied"));
    }
    let checked = tokio::time::Instant::now();
    let rows=tx.query(
        "SELECT capability,contract_hash,floor(extract(epoch FROM expires_at-clock_timestamp())*1000)::bigint
         FROM tool_grant WHERE project_id=$1 AND session_id=$2 AND agent_id=$3 AND id=ANY($4)
         AND version=$5 AND revoked_at IS NULL AND expires_at>clock_timestamp()
         ORDER BY id FOR SHARE", &[&project,&session,&agent,&ids,&VERSION]).await?;
    if rows.len() != ids.len() {
        return Err(Rejected("skill_denied"));
    }
    let mut ms = 86_400_000i64;
    for cap in required {
        if *cap == Capability::FileRead && !sandbox::SUPPORTED {
            return Err(Rejected("sandbox_unavailable"));
        }
        let row = rows
            .iter()
            .find(|r| r.get::<_, &str>(0) == cap.name())
            .ok_or(Rejected("skill_denied"))?;
        if row.get::<_, &str>(1) != contract(*cap) {
            return Err(Rejected("skill_denied"));
        }
        ms = ms.min(row.get(2));
    }
    if ms <= 0 {
        return Err(Rejected("skill_denied"));
    }
    Ok(checked + std::time::Duration::from_millis(ms as u64))
}

pub(super) fn verified(row: &Row) -> Result<Document<'_>, Failure> {
    let raw: &str = row.get("markdown");
    let doc = skills::parse(raw).ok_or(Rejected("integrity_error"))?;
    let (names, contracts) = manifest(&doc);
    if sha256(raw.as_bytes()) != row.get::<_, &str>("sha256")
        || doc.name != row.get::<_, &str>("name")
        || doc.version != row.get::<_, &str>("version")
        || doc.description != row.get::<_, &str>("description")
        || doc.body.len() != row.get::<_, i32>("body_bytes") as usize
        || names != row.get::<_, Vec<String>>("tools")
        || contracts != row.get::<_, Vec<String>>("contracts")
    {
        return Err(Rejected("integrity_error"));
    }
    Ok(doc)
}

pub(super) async fn bind(tx: &Transaction<'_>, b: Binding) -> Result<Value, Failure> {
    // Managed guides are bound once, inside the reviewed publication transaction.
    if tx
        .query_opt(
            "SELECT FROM official_grant WHERE skill_id=$1",
            &[&b.skill_id],
        )
        .await?
        .is_some()
    {
        return Err(Rejected("skill_denied"));
    }
    if !(1..=86400).contains(&b.ttl_seconds)
        || b.grant_ids.len() > 3
        || b.grant_ids
            .iter()
            .any(|id| !arch_runtime::profile::identifier(id, 128))
    {
        return Err(Rejected("invalid_request"));
    }
    let row=tx.query_opt(
        "SELECT v.*,d.markdown,s.agent_id FROM skill_version v JOIN skill_source d USING(skill_id)
         JOIN live_session s ON s.project_id=$1 AND s.id=$2 JOIN project p ON p.id=s.project_id
         JOIN agent a ON a.id=s.agent_id AND a.company_id=p.company_id
         WHERE v.skill_id=$3 AND v.disabled_at IS NULL AND p.archived_at IS NULL
         FOR SHARE OF v,p", &[&b.project_id,&b.session_id,&b.skill_id]).await?.ok_or(Rejected("skill_denied"))?;
    let agent: &str = row.get("agent_id");
    let doc = verified(&row)?;
    grants(
        tx,
        (&b.project_id, &b.session_id, agent),
        &b.grant_ids,
        &doc.tools,
    )
    .await?;
    let result=tx.query_one(
        "INSERT INTO skill_binding(skill_id,project_id,session_id,agent_id,grant_ids,expires_at)
         VALUES($1,$2,$3,$4,$5,clock_timestamp()+$6::integer * interval '1 second')
         RETURNING to_jsonb(skill_binding)", &[&b.skill_id,&b.project_id,&b.session_id,&agent,&b.grant_ids,&b.ttl_seconds]).await?;
    Ok(result.get(0))
}

pub(super) enum Purpose<'a> {
    Describe,
    Load,
    Tool(&'a str),
}

pub(super) struct Access {
    pub description: String,
    pub skill_id: String,
    pub hash: String,
    pub expires: tokio::time::Instant,
    agent: String,
    grants: Vec<String>,
    body: String,
}

pub(super) async fn authorize(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    binding: &str,
    purpose: Purpose<'_>,
) -> Result<Access, Failure> {
    let checked = tokio::time::Instant::now();
    let row=tx.query_opt(
        "SELECT v.*,d.markdown,b.agent_id,b.grant_ids,
             floor(extract(epoch FROM b.expires_at-clock_timestamp())*1000)::bigint AS ttl
         FROM skill_binding b JOIN skill_version v USING(skill_id) JOIN skill_source d USING(skill_id)
         JOIN live_session s ON s.id=b.session_id AND s.agent_id=b.agent_id AND s.project_id=b.project_id
         JOIN project p ON p.id=s.project_id JOIN company c ON c.id=p.company_id
         JOIN agent a ON a.id=b.agent_id AND a.company_id=c.id
         WHERE b.project_id=$1 AND b.session_id=$2 AND b.binding_id=$3
           AND v.disabled_at IS NULL AND b.revoked_at IS NULL AND b.expires_at>clock_timestamp()
           AND p.archived_at IS NULL AND c.paused=0 FOR SHARE OF b,v,p,c",
        &[&project,&session,&binding]).await?.ok_or(Rejected("skill_denied"))?;
    let ids: Vec<String> = row.get("grant_ids");
    if let Purpose::Tool(g) = purpose
        && !ids.iter().any(|id| id == g)
    {
        return Err(Rejected("skill_denied"));
    }
    let doc = verified(&row)?;
    let agent: &str = row.get("agent_id");
    let ttl: i64 = row.get("ttl");
    if !(1..=86_400_000).contains(&ttl) {
        return Err(Rejected("skill_denied"));
    }
    let expires = (checked + std::time::Duration::from_millis(ttl as u64))
        .min(grants(tx, (project, session, agent), &ids, &doc.tools).await?);
    if expires <= tokio::time::Instant::now() {
        return Err(Rejected("skill_denied"));
    }
    Ok(Access {
        description: if matches!(purpose, Purpose::Describe) {
            doc.description.to_owned()
        } else {
            String::new()
        },
        skill_id: row.get("skill_id"),
        hash: row.get("sha256"),
        agent: agent.into(),
        grants: ids,
        // Verify the original bytes, but copy instructions only for an explicit load.
        body: if matches!(purpose, Purpose::Load) {
            doc.body.to_owned()
        } else {
            String::new()
        },
        expires,
    })
}

// Do not associate an attempted operation with a different project's Skill.
pub(super) async fn audit_scope(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    binding: &str,
) -> Result<Option<String>, Failure> {
    Ok(tx.query_opt(
        "SELECT skill_id FROM skill_binding WHERE project_id=$1 AND session_id=$2 AND binding_id=$3",
        &[&project,&session,&binding]).await?.map(|r|r.get(0)))
}

pub(super) async fn load(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    binding: &str,
    max: usize,
) -> Result<(Value, String), Failure> {
    if !(1..=skills::MAX_MARKDOWN).contains(&max) {
        return Err(Rejected("invalid_request"));
    }
    let access = authorize(tx, project, session, binding, Purpose::Load).await?;
    if access.body.len() > max {
        return Err(Rejected("output_limit"));
    }
    let data = json!({"skill_id":access.skill_id,"sha256":access.hash,"binding_id":binding,
        "project_id":project,"session_id":session,"agent_id":access.agent,
        "grant_ids":access.grants,"body_bytes":access.body.len()});
    Ok((data, access.body))
}

pub(super) async fn list(
    tx: &Transaction<'_>,
    scope: Option<(&str, &str)>,
    query: Option<String>,
    cursor: Option<String>,
) -> Result<Value, Failure> {
    let query = query.unwrap_or_default();
    if query.len() > 256 {
        return Err(Rejected("invalid_request"));
    }
    let from = cursor.as_deref().unwrap_or_default();
    let rows = if let Some((project, session)) = scope {
        if cursor.is_some() && tx.query_opt(
            "SELECT 1 FROM skill_binding WHERE project_id=$1 AND session_id=$2 AND binding_id=$3",
            &[&project,&session,&from]).await?.is_none(){return Err(Rejected("cursor_expired"));}
        tx.query(
            "SELECT (to_jsonb(v)-'contracts') || to_jsonb(b)
             FROM skill_binding b JOIN skill_version v USING(skill_id)
             JOIN live_session s ON s.id=b.session_id AND s.agent_id=b.agent_id AND s.project_id=b.project_id
             JOIN project p ON p.id=s.project_id JOIN agent a ON a.id=s.agent_id AND a.company_id=p.company_id
             WHERE b.project_id=$1 AND b.session_id=$2 AND b.binding_id>$3
               AND v.disabled_at IS NULL AND b.revoked_at IS NULL AND b.expires_at>clock_timestamp()
               AND p.archived_at IS NULL AND strpos(lower(v.name||' '||v.description),lower($4))>0
             ORDER BY b.binding_id LIMIT 21",&[&project,&session,&from,&query]).await?
    } else {
        if cursor.is_some()
            && tx
                .query_opt("SELECT 1 FROM skill_version WHERE skill_id=$1", &[&from])
                .await?
                .is_none()
        {
            return Err(Rejected("cursor_expired"));
        }
        tx.query(
            "SELECT to_jsonb(v)-'contracts' FROM skill_version v
            WHERE v.skill_id>$1 AND strpos(lower(v.name||' '||v.description),lower($2))>0
            ORDER BY v.skill_id LIMIT 21",
            &[&from, &query],
        )
        .await?
    };
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let key = if scope.is_some() {
        "binding_id"
    } else {
        "skill_id"
    };
    let next = (rows.len() > 20).then(|| &items[19][key]);
    Ok(json!({"items":items,"next_cursor":next}))
}

pub(super) async fn history(
    tx: &Transaction<'_>,
    skill: &str,
    before: Option<i64>,
) -> Result<Value, Failure> {
    if let Some(seq) = before
        && (!(1..=arch_runtime::MAX_MONEY).contains(&seq)
            || tx
                .query_opt(
                    "SELECT 1 FROM event WHERE (kind LIKE 'skill.%' OR kind LIKE 'tool.%')
            AND payload_json->>'skill_id'=$1 AND seq=$2",
                    &[&skill, &seq],
                )
                .await?
                .is_none())
    {
        return Err(Rejected("cursor_expired"));
    }
    let rows=tx.query("SELECT jsonb_build_object('seq',seq,'at',at,'event',kind,'actor',actor,'data',payload_json)
        FROM event WHERE (kind LIKE 'skill.%' OR kind LIKE 'tool.%') AND payload_json->>'skill_id'=$1 AND seq<$2
        ORDER BY seq DESC LIMIT 21",&[&skill,&before.unwrap_or(i64::MAX)]).await?;
    let items: Vec<Value> = rows.iter().take(20).map(|r| r.get(0)).collect();
    let next = (rows.len() > 20).then(|| &items[19]["seq"]);
    Ok(json!({"items":items,"next_before_seq":next}))
}
