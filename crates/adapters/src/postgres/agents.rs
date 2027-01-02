//! Jobs for external agents. An access ID names one attempt at one job, so an agent
//! never supplies a project, session or role. Everything is checked again on each call.
use super::{Failure, Store, deployment, local_repo, memory, sha256, skills};
use Failure::Rejected;
use arch_runtime::{
    Operation,
    agents::{self, Assign, Call, Message},
    memory::{Publication, Search, Visibility, terms},
    organization::{TEMPLATES, template},
    skills as format,
    tools::{Args, Capability, Output},
};
use serde_json::{Value, json};
use tokio_postgres::{Row, Transaction};

const DENIED: Failure = Rejected("agent_denied");
const INVALID: Failure = Rejected("invalid_request");
const MAX_NOTES: i64 = 500;

/// Written by Arch and always available to the role.
fn guide(role: &str) -> &'static str {
    match role {
        "engineering" => include_str!("../roles/engineering.md"),
        "research" => include_str!("../roles/research.md"),
        "market" => include_str!("../roles/market.md"),
        "marketing" => include_str!("../roles/marketing.md"),
        "product" => include_str!("../roles/product.md"),
        "qa" => include_str!("../roles/qa.md"),
        "devops" => include_str!("../roles/devops.md"),
        "finance" => include_str!("../roles/finance.md"),
        "hr" => include_str!("../roles/hr.md"),
        _ => "",
    }
}

async fn role_skills(tx: &Transaction<'_>, role: &str) -> Result<Vec<Value>, Failure> {
    let doc = format::parse(guide(role)).ok_or(Rejected("integrity_error"))?;
    let mut items = vec![json!({"name":doc.name,"description":doc.description,
        "version":doc.version,"skill_id":null})];
    for row in tx
        .query(
            "SELECT jsonb_build_object('name',v.name,'description',v.description,'version',v.version,
             'skill_id',v.skill_id) FROM role_skill r JOIN skill_version v USING(skill_id)
             WHERE r.role=$1 AND v.disabled_at IS NULL ORDER BY v.name",
            &[&role],
        )
        .await?
    {
        items.push(row.get(0));
    }
    Ok(items)
}

pub(super) async fn roles(tx: &Transaction<'_>) -> Result<Value, Failure> {
    let mut items = vec![];
    for t in TEMPLATES {
        let tools: Vec<_> = agents::tools(t.id)
            .map(|t| json!({"name":t.name,"description":t.description}))
            .collect();
        items.push(
            json!({"role":t.id,"department":t.department,"title":t.specialist,"focus":t.focus,
            "tools":tools,"skills":role_skills(tx, t.id).await?}),
        );
    }
    Ok(json!({"items":items}))
}

pub(super) async fn attach(
    tx: &Transaction<'_>,
    role: &str,
    skill: &str,
) -> Result<Value, Failure> {
    template(role).map_err(Rejected)?;
    // Guides from the official library are published per project with an expiry.
    let row = tx
        .query_opt(
            "SELECT name FROM skill_version WHERE skill_id=$1 AND disabled_at IS NULL
             AND NOT EXISTS(SELECT FROM official_grant WHERE skill_id=$1) FOR SHARE",
            &[&skill],
        )
        .await?
        .ok_or(Rejected("skill_denied"))?;
    let name: &str = row.get(0);
    if TEMPLATES.iter().any(|t| name == format!("arch-{}", t.id)) {
        return Err(Rejected("skill_denied"));
    }
    tx.query_one("SELECT pg_advisory_xact_lock(hashtext('role_skill'))", &[])
        .await?;
    let count: i64 = tx
        .query_one(
            "SELECT count(*) FROM role_skill WHERE role=$1 AND name<>$2",
            &[&role, &name],
        )
        .await?
        .get(0);
    if count >= 16 {
        return Err(Rejected("role_limit"));
    }
    // A newer version takes the place of the one in use.
    tx.execute(
        "INSERT INTO role_skill VALUES($1,$2,$3)
         ON CONFLICT(role,name) DO UPDATE SET skill_id=excluded.skill_id",
        &[&role, &name, &skill],
    )
    .await?;
    Ok(json!({"role":role,"skill_id":skill}))
}

pub(super) async fn detach(
    tx: &Transaction<'_>,
    role: &str,
    skill: &str,
) -> Result<Value, Failure> {
    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&role, &skill];
    if tx
        .execute("DELETE FROM role_skill WHERE role=$1 AND skill_id=$2", args)
        .await?
        == 0
    {
        return Err(Rejected("not_found"));
    }
    Ok(json!({"role":role,"skill_id":skill}))
}

pub(super) async fn assign(tx: &Transaction<'_>, d: Assign) -> Result<Value, Failure> {
    agents::text_ok(&d.goal).map_err(Rejected)?;
    agents::text_ok(&d.acceptance).map_err(Rejected)?;
    let mut needs = d.needs.clone();
    needs.sort();
    needs.dedup();
    if !(0..=5).contains(&d.reworks) || needs.len() != d.needs.len() || needs.len() > 8 {
        return Err(INVALID);
    }
    tx.query_opt(
        "SELECT FROM local_workspace w JOIN project p ON p.id=w.project_id AND p.archived_at IS NULL
         WHERE w.project_id=$1 AND w.id=$2 AND w.state='open' FOR UPDATE OF w",
        &[&d.project_id, &d.workspace_id],
    )
    .await?
    .ok_or(Rejected("local_busy"))?;
    tx.query_opt(
        "SELECT FROM live_session WHERE project_id=$1 AND id=$2 AND department_id IS NOT NULL",
        &[&d.project_id, &d.session_id],
    )
    .await?
    .ok_or(Rejected("assignment_expired"))?;
    let ready: i64 = tx
        .query_one(
            "SELECT count(*) FROM local_job j JOIN local_workspace w ON w.id=j.workspace_id
             WHERE w.project_id=$1 AND w.id=ANY($2) AND j.state='submitted'",
            &[&d.project_id, &needs],
        )
        .await?
        .get(0);
    if ready != needs.len() as i64 {
        return Err(Rejected("needs_pending"));
    }
    let added = tx
        .execute(
            "INSERT INTO local_job(workspace_id,session_id,goal,acceptance,needs,reworks)
             VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
            &[
                &d.workspace_id,
                &d.session_id,
                &d.goal,
                &d.acceptance,
                &needs,
                &d.reworks,
            ],
        )
        .await?;
    if added == 0 {
        return Err(Rejected("local_assigned"));
    }
    Ok(json!({"project_id":d.project_id,"workspace_id":d.workspace_id,"session_id":d.session_id}))
}

async fn note(
    tx: &Transaction<'_>,
    workspace: &str,
    attempt: i32,
    kind: &str,
    body: Value,
) -> Result<i64, Failure> {
    Ok(tx
        .query_opt(
            "INSERT INTO local_note(workspace_id,attempt,kind,body) SELECT $1,$2,$3,$4
             WHERE (SELECT count(*) FROM local_note WHERE workspace_id=$1)<$5 RETURNING id",
            &[&workspace, &attempt, &kind, &body, &MAX_NOTES],
        )
        .await?
        .ok_or(Rejected("note_limit"))?
        .get(0))
}

/// Locks the job so a return, a message and an agent call cannot interleave.
async fn owned(tx: &Transaction<'_>, project: &str, workspace: &str) -> Result<Row, Failure> {
    tx.query_opt(
        "SELECT j.* FROM local_job j JOIN local_workspace w ON w.id=j.workspace_id
         JOIN project p ON p.id=w.project_id AND p.archived_at IS NULL
         WHERE w.project_id=$1 AND w.id=$2 AND w.state='open' FOR UPDATE OF j",
        &[&project, &workspace],
    )
    .await?
    .ok_or(Rejected("not_found"))
}

pub(super) async fn tell(tx: &Transaction<'_>, d: Message) -> Result<Value, Failure> {
    agents::text_ok(&d.text).map_err(Rejected)?;
    let job = owned(tx, &d.project_id, &d.workspace_id).await?;
    if job.get::<_, &str>("state") == "submitted" {
        return Err(Rejected("local_submitted"));
    }
    let body = json!({"text":d.text});
    let id = note(tx, &d.workspace_id, job.get("attempt"), "message", body).await?;
    // A reply lets the waiting agent continue.
    tx.execute(
        "UPDATE local_job SET state='assigned' WHERE workspace_id=$1 AND state='waiting'",
        &[&d.workspace_id],
    )
    .await?;
    Ok(json!({"project_id":d.project_id,"workspace_id":d.workspace_id,"note_id":id}))
}

pub(super) async fn send_back(tx: &Transaction<'_>, d: Message) -> Result<Value, Failure> {
    agents::text_ok(&d.text).map_err(Rejected)?;
    let job = owned(tx, &d.project_id, &d.workspace_id).await?;
    let attempt: i32 = job.get("attempt");
    if job.get::<_, &str>("state") != "submitted" {
        return Err(Rejected("local_unsubmitted"));
    }
    if attempt > job.get::<_, i32>("reworks") {
        return Err(Rejected("rework_limit"));
    }
    let body = json!({"text":d.text});
    let id = note(tx, &d.workspace_id, attempt, "return", body).await?;
    tx.execute(
        "UPDATE local_job SET state='assigned',attempt=attempt+1,access_id=gen_random_uuid()::text
         WHERE workspace_id=$1",
        &[&d.workspace_id],
    )
    .await?;
    Ok(
        json!({"project_id":d.project_id,"workspace_id":d.workspace_id,"note_id":id,"attempt":attempt+1}),
    )
}

/// The Owner turns a proposal into department memory. The agent cannot.
pub(super) async fn remember(
    tx: &Transaction<'_>,
    project: &str,
    id: i64,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "SELECT n.body->>'text',j.session_id FROM local_note n JOIN local_job j USING(workspace_id)
             JOIN local_workspace w ON w.id=n.workspace_id
             WHERE w.project_id=$1 AND n.id=$2 AND n.kind='finding' AND n.memory_id IS NULL
             FOR UPDATE OF n",
            &[&project, &id],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    let saved = memory::publish(
        tx,
        Publication {
            project_id: project.to_owned(),
            session_id: row.get(1),
            text: row.get(0),
            visibility: Visibility::Department,
            confirm_company_share: false,
            run_id: None,
            supersedes: None,
            links: vec![],
        },
    )
    .await?;
    tx.execute(
        "UPDATE local_note SET memory_id=$2 WHERE id=$1",
        &[&id, &saved["source_id"].as_str()],
    )
    .await?;
    Ok(json!({"project_id":project,"note_id":id,"source_id":saved["source_id"]}))
}

async fn notes(tx: &Transaction<'_>, workspace: &str) -> Result<Vec<Value>, Failure> {
    let rows = tx
        .query(
            "SELECT jsonb_build_object('id',id,'attempt',attempt,'kind',kind,'body',body,
             'remembered',memory_id IS NOT NULL,'at',created_at)
             FROM local_note WHERE workspace_id=$1 ORDER BY id DESC LIMIT 60",
            &[&workspace],
        )
        .await?;
    Ok(rows.iter().rev().map(|r| r.get(0)).collect())
}

pub(super) async fn log(
    tx: &Transaction<'_>,
    project: &str,
    workspace: &str,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "SELECT to_jsonb(j)-'seen'-'access_id' || jsonb_build_object('name',e.name,'title',x.title,
             'role',d.template,'live',s.id IS NOT NULL)
             FROM local_job j JOIN local_workspace w ON w.id=j.workspace_id AND w.project_id=$1
             JOIN assignment x ON x.session_id=j.session_id JOIN employee e ON e.agent_id=x.agent_id
             JOIN department d ON d.id=x.department_id LEFT JOIN live_session s ON s.id=j.session_id
             WHERE j.workspace_id=$2",
            &[&project, &workspace],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    Ok(json!({"job":row.get::<_,Value>(0),"notes":notes(tx, workspace).await?}))
}

struct Access {
    project: String,
    workspace: String,
    session: String,
    role: String,
    title: String,
    job: Row,
}

async fn access(tx: &Transaction<'_>, id: &str) -> Result<Access, Failure> {
    let row = tx
        .query_opt(
            "SELECT j.*,w.project_id,w.title AS name,w.branch,w.source_branch,w.base_oid,d.template,s.title,
             c.paused FROM local_job j JOIN local_workspace w ON w.id=j.workspace_id AND w.state='open'
             JOIN live_session s ON s.id=j.session_id AND s.project_id=w.project_id
             JOIN department d ON d.id=s.department_id JOIN company c ON c.id=1
             WHERE j.access_id=$1 AND plan_hold(s.id) IS NULL FOR UPDATE OF j",
            &[&id],
        )
        .await?
        .ok_or(DENIED)?;
    if row.get::<_, i32>("paused") != 0 {
        return Err(Rejected("paused"));
    }
    Ok(Access {
        project: row.get("project_id"),
        workspace: row.get("workspace_id"),
        session: row.get("session_id"),
        role: row.get("template"),
        title: row.get("title"),
        job: row,
    })
}

pub(super) async fn describe(tx: &Transaction<'_>, id: &str) -> Result<Value, Failure> {
    let a = access(tx, id).await?;
    let tools: Vec<_> = agents::tools(&a.role).map(|t| t.describe()).collect();
    Ok(json!({"role":a.role,"title":a.title,"tools":tools}))
}

/// Owner messages the agent has not received yet.
async fn unseen(tx: &Transaction<'_>, a: &Access) -> Result<Vec<Value>, Failure> {
    let rows = tx
        .query(
            "SELECT id,body->>'text' FROM local_note WHERE workspace_id=$1 AND kind='message' AND id>$2
             ORDER BY id",
            &[&a.workspace, &a.job.get::<_, i64>("seen")],
        )
        .await?;
    if let Some(last) = rows.last() {
        tx.execute(
            "UPDATE local_job SET seen=$2 WHERE workspace_id=$1",
            &[&a.workspace, &last.get::<_, i64>(0)],
        )
        .await?;
    }
    Ok(rows.iter().map(|r| json!(r.get::<_, &str>(1))).collect())
}

async fn state(tx: &Transaction<'_>, a: &Access, state: &str) -> Result<(), Failure> {
    tx.execute(
        "UPDATE local_job SET state=$2,access_id=CASE WHEN $2='submitted' THEN NULL ELSE access_id END
         WHERE workspace_id=$1",
        &[&a.workspace, &state],
    )
    .await?;
    Ok(())
}

async fn task(tx: &Transaction<'_>, a: &Access) -> Result<Value, Failure> {
    if a.job.get::<_, &str>("state") == "assigned" {
        state(tx, a, "working").await?;
    }
    let needs: Vec<Value> = tx
        .query(
            "SELECT jsonb_build_object('title',w.title,'result',(SELECT body FROM local_note n
               WHERE n.workspace_id=w.id AND n.kind='submission' ORDER BY id DESC LIMIT 1))
             FROM local_workspace w WHERE w.project_id=$1 AND w.id=ANY($2) ORDER BY w.created_at",
            &[&a.project, &a.job.get::<_, Vec<String>>("needs")],
        )
        .await?
        .iter()
        .map(|r| r.get(0))
        .collect();
    let history = notes(tx, &a.workspace).await?;
    let returned = history.iter().rev().find(|n| n["kind"] == "return");
    let attempt: i32 = a.job.get("attempt");
    unseen(tx, a).await?; // Included in the history below.
    let role = template(&a.role).map_err(Rejected)?;
    Ok(json!({
        "title":a.job.get::<_,&str>("name"),
        "goal":a.job.get::<_,&str>("goal"),
        "acceptance":a.job.get::<_,&str>("acceptance"),
        "role":{"title":a.title,"department":role.department,"focus":role.focus},
        "branch":a.job.get::<_,&str>("branch"),
        "base":a.job.get::<_,Option<&str>>("base_oid"),
        "attempt":attempt,
        "reworks_left":a.job.get::<_,i32>("reworks") + 1 - attempt,
        "returned_because":returned.map(|n| &n["body"]["text"]),
        "previous_work":needs,
        "history":history,
        "skills":role_skills(tx, &a.role).await?.iter()
            .map(|s| json!({"name":s["name"],"description":s["description"]})).collect::<Vec<_>>(),
    }))
}

async fn skill(tx: &Transaction<'_>, role: &str, name: &str) -> Result<Value, Failure> {
    let own = format::parse(guide(role)).ok_or(Rejected("integrity_error"))?;
    if own.name == name {
        return Ok(json!({"name":name,"body":own.body}));
    }
    let row = tx
        .query_opt(
            "SELECT v.*,d.markdown FROM role_skill r JOIN skill_version v USING(skill_id)
             JOIN skill_source d USING(skill_id)
             WHERE r.role=$1 AND r.name=$2 AND v.disabled_at IS NULL",
            &[&role, &name],
        )
        .await?
        .ok_or(Rejected("skill_denied"))?;
    Ok(json!({"name":name,"body":skills::verified(&row)?.body}))
}

async fn problems(tx: &Transaction<'_>, project: &str, query: &str) -> Result<Value, Failure> {
    if query.len() > 256 {
        return Err(INVALID);
    }
    let words: Vec<String> = terms(query).into_iter().collect();
    let rows = tx
        .query(
            "SELECT jsonb_build_object('task',w.title,'kind',n.kind,'text',n.body->>'text','at',n.created_at)
             FROM local_note n JOIN local_workspace w ON w.id=n.workspace_id,
             LATERAL (SELECT count(*) AS hits FROM unnest($2::text[]) t
               WHERE strpos(lower(n.body->>'text'),t)>0) m
             WHERE w.project_id=$1 AND n.kind IN ('return','finding') AND m.hits>0
             ORDER BY m.hits DESC,n.id DESC LIMIT 10",
            &[&project, &words],
        )
        .await?;
    Ok(json!({"items":rows.iter().map(|r| r.get(0)).collect::<Vec<Value>>()}))
}

impl Store {
    pub(super) async fn agent_call(&self, id: &str, call: Call) -> Result<Value, Failure> {
        let op = Operation::AgentCall(call);
        let hash = sha256(&serde_json::to_vec(&op).map_err(|_| INVALID)?);
        let Operation::AgentCall(call) = op else {
            return Err(INVALID);
        };
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // A repeated submission still gets its answer after the access has ended.
        if let Some(result) = local_repo::previous(&tx, id, &hash).await? {
            return Ok(result);
        }
        let a = access(&tx, &call.access_id).await?;
        let tool = agents::tools(&a.role)
            .find(|t| t.name == call.tool)
            .ok_or(DENIED)?;
        if tool.name == "cost_quote" {
            let args: Args = serde_json::from_value(call.arguments).map_err(|_| INVALID)?;
            return match args.execute(Capability::Quote, None).map_err(Rejected)? {
                Output::Price(n) => Ok(json!({"quoted_usd_micro":n})),
                _ => Err(INVALID),
            };
        }
        let text = tool.read(&call.arguments).map_err(Rejected)?;
        let attempt: i32 = a.job.get("attempt");
        let add =
            async |kind: &str, body: Value| note(&tx, &a.workspace, attempt, kind, body).await;
        let result = match tool.name {
            "memory_search" => {
                drop(tx);
                drop(client);
                return self
                    .search(Search {
                        project_id: a.project,
                        session_id: a.session,
                        query: text[0].to_owned(),
                        visibility: None,
                        hops: Some(1),
                        limit: Some(8),
                        semantic: None,
                    })
                    .await
                    .map(|found| {
                        let items = found["items"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                        json!({"items":items.iter().map(|m| json!({"text":m["text"],
                            "published_at":m["published_at"]})).collect::<Vec<_>>(),
                            "conflict":found["conflict"]})
                    });
            }
            "skill_read" => return skill(&tx, &a.role, text[0]).await,
            "history_search" => return problems(&tx, &a.project, text[0]).await,
            "deployment_get" => {
                let current = deployment::state(&tx, &a.project).await?["current"].take();
                return Ok(json!({"targets":current["targets"],"roadmap":current["roadmap"]}));
            }
            "task_get" => {
                let data = task(&tx, &a).await?;
                tx.commit().await?;
                self.changed.send_replace(());
                return Ok(data);
            }
            "task_report" => {
                add("progress", json!({"text":text[0]})).await?;
                json!({"messages":unseen(&tx, &a).await?})
            }
            "task_ask" => {
                add("question", json!({"text":text[0]})).await?;
                state(&tx, &a, "waiting").await?;
                json!({"next":"問題已送出。請結束這次工作，使用者回覆後會再通知你。"})
            }
            "memory_propose" => {
                if text[0].len() > 1024 {
                    return Err(INVALID);
                }
                add("finding", json!({"text":text[0]})).await?;
                json!({"next":"已送交使用者審核。"})
            }
            "task_submit" => {
                // Instructions that arrived meanwhile come first.
                let waiting = unseen(&tx, &a).await?;
                if !waiting.is_empty() {
                    tx.commit().await?;
                    return Ok(json!({"submitted":false,"messages":waiting,
                        "next":"使用者有新的指示。請處理後再交付。"}));
                }
                let body = json!({"summary":text[0],"tests":text[1],"risks":text[2]});
                add("submission", body).await?;
                state(&tx, &a, "submitted").await?;
                json!({"submitted":true})
            }
            _ => return Err(DENIED),
        };
        tx.execute(
            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
            &[&id, &hash, &result],
        )
        .await?;
        // Events are kept forever, so they carry references and no text.
        tx.query_one(
            "SELECT append_event('agent.called',$1)",
            &[
                &json!({"project_id":a.project,"workspace_id":a.workspace,"session_id":a.session,
                "attempt":attempt,"tool":tool.name}),
            ],
        )
        .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_has_its_own_guide() {
        for t in TEMPLATES {
            let doc = format::parse(guide(t.id)).expect(t.id);
            assert_eq!(doc.name, format!("arch-{}", t.id));
            assert!(doc.tools.is_empty());
        }
    }
}
