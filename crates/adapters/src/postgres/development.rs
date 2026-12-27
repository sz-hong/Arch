//! A plan-bound engineering batch. A quote contains the exact messages for each
//! assignee. Only the local QA worker may publish these isolated proposals.
use super::{Failure, Store, budget, governance, oversight, product, runs, sha256, workspace};
use Failure::Rejected;
use arch_runtime::{
    context::Policy,
    product::{Build, Development, Link, Recipe},
    workspace::{resolved, text_ok},
};
use serde_json::{Value, json};
use std::path::Path;
use tokio_postgres::{Error, Transaction};

const STALE: Failure = Rejected("workspace_stale");
const DENIED: Failure = Rejected("development_denied");
const ACTIVE: Failure = Rejected("development_active");

pub(super) async fn active(tx: &Transaction<'_>, plan: &str) -> Result<bool, Error> {
    Ok(tx
        .query_opt(
            "SELECT FROM dev_batch WHERE plan_id=$1 AND state IN ('running','failed')",
            &[&plan],
        )
        .await?
        .is_some())
}
pub(super) async fn unlocked(tx: &Transaction<'_>, plan: &str) -> Result<(), Failure> {
    if active(tx, plan).await? {
        return Err(ACTIVE);
    }
    Ok(())
}
pub(super) async fn status(tx: &Transaction<'_>, project: &str) -> Result<Vec<Value>, Error> {
    Ok(tx.query("SELECT to_jsonb(b)||jsonb_build_object('qa',qa.name,'goal',left(p.goal,80),
        'jobs',(SELECT jsonb_agg(jsonb_build_object('recipe',j.recipe,'attempt',j.attempt,
          'run_id',r.id,'name',e.name,'session_id',r.session_id,'profile_id',r.profile_id,'model',m.model,
          'state',r.state,'reason',r.error_code,'actual',u.actual,'reserved',u.reserved,'usage',u.status,
          'proposal',j.proposal,'report',j.report) ORDER BY j.recipe,j.attempt)
        FROM dev_job j JOIN run r ON r.id=j.run_id JOIN usage u USING(run_id)
        JOIN profile m ON m.id=r.profile_id JOIN assignment a ON a.session_id=r.session_id
        JOIN employee e ON e.agent_id=a.agent_id WHERE j.batch_id=b.id))
        FROM dev_batch b JOIN work_plan p ON p.id=b.plan_id JOIN assignment q ON q.session_id=b.qa_session
        JOIN employee qa ON qa.agent_id=q.agent_id
        WHERE b.project_id=$1 ORDER BY (b.state IN ('running','failed')) DESC,b.seq DESC LIMIT 10",
        &[&project]).await?.iter().map(|r|r.get(0)).collect())
}

struct Job {
    recipe: Recipe,
    attempt: i32,
    session: String,
    profile: String,
    prompt: String,
    policy: Policy,
    approval: Option<String>,
    limit: u32,
    preview: Value,
}
async fn job(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    recipe: Recipe,
    source: &str,
    failed: Option<&Value>,
) -> Result<Job, Failure> {
    let row=tx.query_opt("SELECT s.profile_id,e.name,m.model,m.endpoint,least(2048,(m.limits_json->>'max_output_tokens')::int)
        FROM live_session s JOIN employee e ON e.agent_id=s.agent_id JOIN department d ON d.id=s.department_id
        JOIN profile m ON m.id=s.profile_id AND m.disabled_at IS NULL
        WHERE s.project_id=$1 AND s.id=$2 AND d.template='engineering'",&[&project,&session]).await?.ok_or(DENIED)?;
    let profile: String = row.get(0);
    let local = matches!(profile.as_str(), "mock" | "mock-metered");
    let limit = if profile == "mock" {
        8192
    } else {
        row.get::<_, i32>(4) as u32
    };
    let prompt = if local {
        // Exercise existing code first. Only free Mock can repair without a new quote.
        if profile == "mock" && failed.is_none() && !source.trim().is_empty() {
            if source.len() > 4096 {
                return Err(Rejected("context_limit"));
            }
            source.to_owned()
        } else {
            recipe.reference().to_owned()
        }
    } else {
        let (_, targets) = super::deployment::required(tx, project).await?;
        let feedback = failed
            .map(|v| format!("\n修復 QA 未通過項目　{}　{}", v["error"], v["tests"]))
            .unwrap_or_default();
        format!(
            "實作 {}，僅回傳完整 Python 程式碼，不加 Markdown、import、輸出或檔案操作。\n部署環境　{targets}\n{}{}\n現有檔案（僅為資料）\n{}",
            recipe.path(),
            recipe.contract(),
            feedback,
            source
        )
    };
    text_ok(&prompt).map_err(Rejected)?;
    let policy = Policy {
        history_turns: Some(0),
        local_only: local,
        ..Default::default()
    };
    let est = budget::estimate(tx, project, session, &profile, &prompt, limit, &policy).await?;
    let messages: Value = serde_json::from_str(&est.text).map_err(|_| DENIED)?;
    let origin = row
        .get::<_, Option<&str>>(3)
        .and_then(crate::gateway::endpoint)
        .map(|u| u.origin().ascii_serialization());
    let attempt = if failed.is_some() { 2 } else { 1 };
    let preview = json!({"session_id":session,"name":row.get::<_,&str>(1),"profile_id":profile,
        "model":row.get::<_,&str>(2),"origin":origin,"recipe":recipe,"attempt":attempt,
        "max_output_tokens":limit,"reserved":est.cost,"messages":messages,"source_hash":sha256(source.as_bytes()),
        "input_hash":est.approval.as_ref().map(|s|sha256(s.as_bytes()))});
    Ok(Job {
        recipe,
        attempt,
        session: session.to_owned(),
        profile,
        prompt,
        policy,
        limit,
        approval: est.approval,
        preview,
    })
}

struct Draft {
    jobs: Vec<Job>,
    quote: Value,
    qa: String,
    retry: Option<String>,
}

async fn draft(tx: &Transaction<'_>, root: &Path, d: &Development) -> Result<Draft, Failure> {
    oversight::gm_available(tx).await?;
    let project = &d.project_id;
    if workspace::head(tx, project, true).await? != d.head {
        return Err(STALE);
    }
    if tx
        .query_opt(
            "SELECT FROM run r JOIN usage u ON u.run_id=r.id
        WHERE r.project_id=$1 AND u.status='pending' LIMIT 1",
            &[project],
        )
        .await?
        .is_some()
    {
        return Err(Rejected("reconciliation_required"));
    }
    let plan=tx.query_opt("SELECT p.goal,en.id,qa.id,reviewer.name,
        (SELECT s.id FROM live_session s JOIN employee e ON e.agent_id=s.agent_id
         JOIN profile m ON m.id=s.profile_id AND m.disabled_at IS NULL
         WHERE s.project_id=p.project_id AND s.department_id=en.department_id AND s.agent_id<>en.agent_id
         ORDER BY e.is_lead,s.id LIMIT 1)
        FROM work_plan p JOIN work_node a ON a.plan_id=p.id AND a.key='engineering'
        JOIN live_session en ON en.id=a.session_id JOIN work_node q ON q.plan_id=p.id AND q.key='qa'
        JOIN live_session qa ON qa.id=q.session_id JOIN employee reviewer ON reviewer.agent_id=qa.agent_id
        JOIN department dept ON dept.id=qa.department_id AND dept.template='qa'
        WHERE p.project_id=$1 AND p.id=$2 AND p.revision=$3 AND p.state='review' AND p.template='product.v1'
        AND en.agent_id<>qa.agent_id AND 5=(SELECT count(*) FROM work_node n WHERE n.plan_id=p.id
            AND n.state='verified' AND n.digest IS NOT NULL)",&[project,&d.plan_id,&d.revision]).await?.ok_or(Rejected("plan_stale"))?;
    let qa: String = plan.get(2);
    let recipes = Recipe::for_goal(plan.get(0));
    if recipes.is_empty() {
        return Err(Rejected("unsupported_goal"));
    }
    let current=tx.query_opt("SELECT b.id,b.plan_id,b.state,v.id IS NOT NULL FROM dev_batch b LEFT JOIN dev_valid v ON v.id=b.id
        WHERE b.project_id=$1 AND b.state IN ('running','failed')",&[project]).await?;
    let retry = if let Some(b) = current {
        if b.get::<_, &str>(1) != d.plan_id || b.get::<_, &str>(2) != "failed" {
            return Err(ACTIVE);
        }
        if !b.get::<_, bool>(3) {
            return Err(STALE);
        }
        Some(b.get::<_, String>(0))
    } else {
        None
    };
    let files = if d.head.is_empty() {
        vec![]
    } else {
        workspace::repo(tx, root, project, false)
            .await?
            .files(&d.head)
            .await?
    };
    let mut jobs = Vec::new();
    for (i, recipe) in recipes.into_iter().enumerate() {
        let (session, base, failed) = if let Some(batch) = &retry {
            let prior=tx.query_one("SELECT r.session_id,j.proposal,j.report,j.attempt FROM dev_latest j JOIN run r ON r.id=j.run_id
                WHERE batch_id=$1 AND recipe=$2",&[batch,&recipe.entry()]).await?;
            let report: Option<Value> = prior.get(2);
            if report.as_ref().is_some_and(|v| v["passed"] == true) {
                continue;
            }
            if prior.get::<_, i32>(3) >= 2 {
                return Err(Rejected("rework_limit"));
            }
            (
                prior.get::<_, String>(0),
                prior.get::<_, Option<String>>(1),
                Some(report.unwrap_or(json!({"error":"run_failed"}))),
            )
        } else {
            let session = if i == 0 {
                plan.get(1)
            } else {
                plan.get::<_, Option<String>>(4).ok_or(DENIED)?
            };
            (session, None, None)
        };
        let content = if base.is_some() || files.iter().any(|p| p == recipe.path()) {
            let f = workspace::read(
                tx,
                root,
                project,
                base.as_deref().unwrap_or(&d.head),
                recipe.path(),
            )
            .await?;
            f["content"].as_str().ok_or(STALE)?.to_owned()
        } else {
            String::new()
        };
        jobs.push(job(tx, project, &session, recipe, &content, failed.as_ref()).await?);
    }
    if jobs.is_empty() {
        return Err(DENIED);
    }
    let mut quote = json!({"request":d,"qa_session":qa,"qa":plan.get::<_,&str>(3),"retry":retry,
        "period":runs::period(tx).await?,"jobs":jobs.iter().map(|j|&j.preview).collect::<Vec<_>>()});
    quote["deployment_oid"] = json!(super::deployment::required(tx, project).await?.0);
    quote["approval"] = json!(sha256(quote.to_string().as_bytes()));
    Ok(Draft {
        jobs,
        quote,
        qa,
        retry,
    })
}
pub(super) async fn propose(
    tx: &Transaction<'_>,
    root: &Path,
    d: &Development,
) -> Result<Value, Failure> {
    Ok(draft(tx, root, d).await?.quote)
}
async fn enqueue(
    tx: &Transaction<'_>,
    project: &str,
    batch: &str,
    j: Job,
    approval: &str,
) -> Result<String, Failure> {
    governance::admit(
        tx,
        project,
        &j.session,
        j.preview["reserved"].as_i64().ok_or(DENIED)?,
    )
    .await?;
    let id = workspace::uid(tx).await?;
    let run = runs::start(
        tx,
        (
            &id,
            &sha256(id.as_bytes()),
            j.approval.as_deref(),
            Some(&j.policy),
        ),
        project,
        &j.session,
        &j.profile,
        &j.prompt,
        j.limit,
    )
    .await?;
    let rid = run["run_id"].as_str().ok_or(DENIED)?;
    tx.execute(
        "INSERT INTO dev_job(batch_id,recipe,attempt,run_id,approval) VALUES($1,$2,$3,$4,$5)",
        &[&batch, &j.recipe.entry(), &j.attempt, &rid, &approval],
    )
    .await?;
    Ok(rid.to_owned())
}
pub(super) async fn launch(
    tx: &Transaction<'_>,
    root: &Path,
    d: &Development,
    token: &str,
    mismatch: bool,
) -> Result<Value, Failure> {
    if mismatch || budget::overrun(tx).await? {
        return Err(Rejected("reconciliation_required"));
    }
    let Draft {
        jobs,
        quote,
        qa,
        retry,
    } = draft(tx, root, d).await?;
    if quote["approval"] != token {
        return Err(Rejected("approval_required"));
    }
    let rev = d.revision + 1;
    let id = if let Some(id) = retry {
        tx.execute(
            "UPDATE dev_batch SET state='running',reason=NULL,revision=$2 WHERE id=$1",
            &[&id, &rev],
        )
        .await?;
        id
    } else {
        tx.query_one(
            "INSERT INTO dev_batch(project_id,plan_id,revision,head,qa_session,state)
            VALUES($1,$2,$3,$4,$5,'running') RETURNING id",
            &[&d.project_id, &d.plan_id, &rev, &d.head, &qa],
        )
        .await?
        .get(0)
    };
    tx.execute(
        "UPDATE work_plan SET revision=$2 WHERE id=$1",
        &[&d.plan_id, &rev],
    )
    .await?;
    let mut tasks = Vec::new();
    for j in jobs {
        let recipe = j.recipe;
        let run = enqueue(tx, &d.project_id, &id, j, token).await?;
        tasks.push(json!({"run_id":run,"recipe":recipe}));
    }
    Ok(
        json!({"batch_id":id,"plan_id":d.plan_id,"project_id":d.project_id,"revision":rev,"jobs":tasks,"qa_session":qa,"approval":token}),
    )
}

pub(super) async fn cancel(
    tx: &Transaction<'_>,
    project: &str,
    batch: &str,
) -> Result<Value, Failure> {
    let row=tx.query_opt("UPDATE dev_batch SET state='cancelled' WHERE project_id=$1 AND id=$2 AND state IN ('running','failed') RETURNING plan_id",
        &[&project,&batch]).await?.ok_or(STALE)?;
    let plan: &str = row.get(0);
    for r in tx
        .query(
            "SELECT j.run_id FROM dev_job j JOIN run r ON r.id=j.run_id
        WHERE j.batch_id=$1 AND r.state IN ('queued','running')",
            &[&batch],
        )
        .await?
    {
        runs::cancel(tx, project, r.get(0)).await?;
    }
    tx.execute(
        "UPDATE work_plan SET revision=revision+1 WHERE id=$1",
        &[&plan],
    )
    .await?;
    Ok(json!({"project_id":project,"plan_id":plan,"batch_id":batch}))
}

async fn event(tx: &Transaction<'_>, id: &str, action: &str, data: Value) -> Result<(), Error> {
    tx.query_one("SELECT dev_event($1,$2,$3)", &[&id, &action, &data])
        .await?;
    Ok(())
}
async fn finish(
    tx: &Transaction<'_>,
    id: &str,
    reason: Option<&str>,
    oid: Option<&str>,
) -> Result<(), Error> {
    let state = if reason.is_some() {
        "failed"
    } else {
        "integrated"
    };
    tx.execute("WITH done AS (UPDATE dev_batch SET state=$2,reason=$3,final_oid=$4,revision=revision+1
        WHERE id=$1 AND state='running' RETURNING plan_id) UPDATE work_plan p SET revision=revision+1
        FROM done WHERE p.id=done.plan_id",&[&id,&state,&reason,&oid]).await?;
    event(tx, id, state, json!({"reason":reason,"oid":oid})).await
}
fn recipe(key: &str) -> Recipe {
    match key {
        "login" => Recipe::Login,
        "todo" => Recipe::Todo,
        _ => unreachable!("database recipe constraint"),
    }
}
struct Candidate {
    run: String,
    session: String,
    profile: String,
    recipe: Recipe,
    attempt: i32,
    approval: String,
    source: Option<String>,
}
impl Candidate {
    fn from_row(row: &tokio_postgres::Row) -> Self {
        let profile: String = row.get(2);
        let output: &str = row.get(4);
        let source = if row.get::<_, &str>(5) != "completed" || row.get::<_, &str>(6) != "settled" {
            None
        } else if matches!(profile.as_str(), "mock" | "mock-metered") {
            output
                .strip_prefix("Mock · ")
                .filter(|s| *s == row.get::<_, &str>(7))
        } else {
            Some(output)
        };
        Self {
            run: row.get(0),
            session: row.get(1),
            profile,
            recipe: recipe(row.get(3)),
            attempt: row.get(8),
            approval: row.get(9),
            source: source
                .filter(|s| !s.trim().is_empty() && resolved(s) && text_ok(s).is_ok())
                .map(str::to_owned),
        }
    }
}
struct Batch {
    id: String,
    project: String,
    plan: String,
    head: String,
    revision: i32,
    reworks: i32,
}
impl Batch {
    async fn apply(
        &self,
        tx: &Transaction<'_>,
        root: &Path,
        c: &Candidate,
        report: &Value,
    ) -> Result<(), Failure> {
        let mut proposal = None;
        if let Some(text) = &c.source {
            let repo = workspace::repo(tx, root, &self.project, self.head.is_empty()).await?;
            let branch = workspace::publish(
                tx,
                &repo,
                workspace::Version {
                    project: &self.project,
                    base: &self.head,
                    path: c.recipe.path(),
                    text,
                    kind: "agent",
                    source: Some(&c.run),
                    second: None,
                },
            )
            .await?;
            proposal = Some(branch["oid"].as_str().ok_or(STALE)?.to_owned());
        }
        tx.execute(
            "UPDATE dev_job SET proposal=$2,report=$3 WHERE run_id=$1 AND report IS NULL",
            &[&c.run, &proposal, &report],
        )
        .await?;
        event(
            tx,
            &self.id,
            "tested",
            json!({"run_id":c.run,"oid":proposal,"passed":report["passed"],
            "recipe":c.recipe,"sha256":report["sha256"],"attempt":c.attempt}),
        )
        .await?;
        if report["passed"] != true && c.profile == "mock" && c.attempt == 1 && c.source.is_some() {
            let fix = job(tx, &self.project, &c.session, c.recipe, "", Some(report)).await?;
            if fix.profile != "mock" {
                return Err(DENIED);
            }
            let run = enqueue(tx, &self.project, &self.id, fix, &c.approval).await?;
            event(
                tx,
                &self.id,
                "repair",
                json!({"run_id":run,"recipe":c.recipe}),
            )
            .await?;
            return Ok(());
        }
        let rows=tx.query("SELECT recipe,run_id,proposal,report FROM dev_latest WHERE batch_id=$1 ORDER BY recipe",&[&self.id]).await?;
        if rows.iter().any(|r| r.get::<_, Option<Value>>(3).is_none()) {
            return Ok(());
        }
        if rows.iter().any(|r| r.get::<_, Value>(3)["passed"] != true) {
            finish(tx, &self.id, Some("qa_failed"), None).await?;
            return Ok(());
        }
        // Each contract executes only one blob. Publish all or none, then bind
        // every report to that exact blob in the final combined tree.
        let repo = workspace::repo(tx, root, &self.project, false).await?;
        let mut head = self.head.clone();
        for row in &rows {
            let path = recipe(row.get(0)).path();
            let oid: &str = row.get(2);
            let text = repo.read(oid, path).await?;
            let merged = workspace::publish(
                tx,
                &repo,
                workspace::Version {
                    project: &self.project,
                    base: &head,
                    path,
                    text: &text,
                    kind: "integrate",
                    source: Some(row.get(1)),
                    second: Some(oid),
                },
            )
            .await?;
            head = merged["oid"].as_str().ok_or(STALE)?.to_owned();
        }
        for row in &rows {
            let target = recipe(row.get(0));
            let mut report: Value = row.get(3);
            if report["sha256"] != sha256(repo.read(&head, target.path()).await?.as_bytes()) {
                return Err(STALE);
            }
            report["oid"] = json!(head);
            report["project_id"] = json!(self.project);
            report["plan_id"] = json!(self.plan);
            report["batch_id"] = json!(self.id);
            let build = Build {
                project_id: self.project.clone(),
                head: head.clone(),
                recipe: target,
                plan: Some(Link {
                    plan_id: self.plan.clone(),
                    revision: self.revision,
                }),
            };
            let checked = product::insert_report(tx, &build, Some(self.reworks), report).await?;
            event(tx, &self.id, "checked", checked).await?;
        }
        finish(tx, &self.id, None, Some(&head)).await?;
        Ok(())
    }
}

impl Store {
    // Run a single bounded suite on idle capacity. The product slot prevents a
    // second claim. A crash before commit leaves the candidate ready for QA.
    pub(super) async fn development_idle(&self) -> Result<bool, Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(b)=tx.query_opt("SELECT b.id,b.project_id,b.plan_id,b.head,b.revision,p.reworks,v.id IS NOT NULL
            FROM dev_batch b JOIN work_plan p ON p.id=b.plan_id JOIN operations_current o ON o.project_id=b.project_id
            LEFT JOIN dev_valid v ON v.id=b.id WHERE b.state='running' AND NOT o.suspended AND EXISTS(SELECT FROM ws_deployment WHERE project_id=b.project_id AND roadmap IS NOT NULL)
            AND NOT EXISTS(SELECT FROM dev_job j JOIN run r ON r.id=j.run_id WHERE j.batch_id=b.id
                AND r.state IN ('queued','running','cancelling'))
            ORDER BY b.seq LIMIT 1",&[]).await? else{return Ok(false)};
        if !self.research_slot_available(&tx).await? {
            return Ok(false);
        }
        let Ok(_slot) = self.product_slot.try_lock() else {
            return Ok(false);
        };
        let batch = Batch {
            id: b.get(0),
            project: b.get(1),
            plan: b.get(2),
            head: b.get(3),
            revision: b.get(4),
            reworks: b.get(5),
        };
        if !b.get::<_, bool>(6) {
            finish(&tx, &batch.id, Some("workspace_stale"), None).await?;
            tx.commit().await?;
            self.changed.send_replace(());
            return Ok(true);
        }
        let row=tx.query_one("SELECT r.id,r.session_id,r.profile_id,j.recipe,r.output,r.state,u.status,r.prompt,j.attempt,j.approval
            FROM dev_latest j JOIN run r ON r.id=j.run_id JOIN usage u USING(run_id)
            WHERE j.batch_id=$1 AND j.report IS NULL ORDER BY j.recipe LIMIT 1",&[&batch.id]).await?;
        let candidate = Candidate::from_row(&row);
        let stop = self.stop_product.subscribe();
        tx.commit().await?;
        drop(client);
        let result = if let Some(source) = &candidate.source {
            product::test_candidate(candidate.recipe, source, stop.clone()).await
        } else {
            Ok(json!({"passed":false,"error":"invalid_candidate","tests":[]}))
        };
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if stop.has_changed().unwrap_or(true) || !self.research_slot_available(&tx).await? {
            return Ok(true);
        }
        let Some(valid) = tx
            .query_opt(
                "SELECT v.id IS NOT NULL FROM dev_batch b LEFT JOIN dev_valid v ON v.id=b.id
            JOIN operations_current o ON o.project_id=b.project_id
            WHERE b.id=$1 AND b.state='running' AND NOT o.suspended",
                &[&batch.id],
            )
            .await?
        else {
            return Ok(true);
        };
        tx.batch_execute("SAVEPOINT qa_publish").await?;
        let applied = match result {
            Ok(report) if valid.get::<_, bool>(0) => {
                batch.apply(&tx, &self.root, &candidate, &report).await
            }
            Ok(_) => Err(STALE),
            Err(error) => Err(error),
        };
        if let Err(error) = applied {
            tx.batch_execute("ROLLBACK TO qa_publish").await?;
            let code = match error {
                Rejected(code) => code,
                Failure::Database => "storage_error",
            };
            finish(&tx, &batch.id, Some(code), None).await?;
        }
        tx.commit().await?;
        self.changed.send_replace(());
        self.wake.notify_one();
        Ok(true)
    }
}
