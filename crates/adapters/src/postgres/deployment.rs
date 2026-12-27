//! Owner-confirmed destinations, kept separately from the application's source tree.
use super::{Failure, Failure::Rejected, workspace};
use arch_runtime::workspace::Deployment;
use serde_json::{Value, json};
use std::path::Path;
use tokio_postgres::Transaction;

fn options() -> Value {
    json!({
        "environment":["development","staging","production"],
        "frontend":["Vercel","Cloudflare Pages","Render Static Site","Google Cloud Firebase Hosting","AWS Amplify","Azure Static Web Apps","Netlify","none"],
        "mobile":["Expo EAS","none"],
        "backend":["Render Web Service","Google Cloud Run","AWS ECS","AWS Lambda","Cloudflare Workers","Vercel Functions","Azure Container Apps","none"],
        "database":["Render Postgres","Google Cloud SQL PostgreSQL","AWS RDS PostgreSQL","Supabase Postgres","Neon Postgres","Cloudflare D1","MongoDB Atlas","none"],
        "model":["Google Cloud Vertex AI","AWS Bedrock","AWS SageMaker","Cloudflare Workers AI","Hugging Face","OpenAI API","Anthropic API","Render Web Service","none"]
    })
}
fn validate(targets: &Value) -> Result<(), Failure> {
    let choices = options();
    let fields = choices.as_object().unwrap();
    if targets.as_object().is_none_or(|t| t.len() != fields.len())
        || fields
            .iter()
            .any(|(k, v)| !v.as_array().unwrap().contains(&targets[k]))
        || fields
            .keys()
            .filter(|k| *k != "environment")
            .all(|k| targets[k] == "none")
    {
        return Err(Rejected("invalid_deployment"));
    }
    Ok(())
}
pub(super) async fn state(tx: &Transaction<'_>, project: &str) -> Result<Value, Failure> {
    let current=tx.query_opt("SELECT to_jsonb(d) FROM ws_deployment d WHERE project_id=$1 ORDER BY revision DESC LIMIT 1",&[&project]).await?.map(|r|r.get::<_,Value>(0));
    Ok(json!({"current":current,"options":options()}))
}
pub(super) async fn required(
    tx: &Transaction<'_>,
    project: &str,
) -> Result<(String, Value), Failure> {
    let row=tx.query_opt("SELECT oid,targets,roadmap IS NOT NULL FROM ws_deployment WHERE project_id=$1 ORDER BY revision DESC LIMIT 1",&[&project]).await?.ok_or(Rejected("deployment_required"))?;
    if !row.get::<_, bool>(2) {
        return Err(Rejected("roadmap_required"));
    }
    Ok((row.get(0), row.get(1)))
}
pub(super) async fn postgres(tx: &Transaction<'_>, project: &str) -> Result<String, Failure> {
    let (oid, targets) = required(tx, project).await?;
    if targets["backend"] == "none"
        || !targets["database"]
            .as_str()
            .is_some_and(|s| s.contains("Postgre"))
    {
        return Err(Rejected("deployment_postgres"));
    }
    Ok(oid)
}
pub(super) async fn confirm(
    tx: &Transaction<'_>,
    root: &Path,
    d: Deployment,
    assessment: Value,
) -> Result<Value, Failure> {
    validate(&d.targets)?;
    if let Some(b) = &d.budget
        && arch_runtime::release::estimate(b.costs, &d.targets)
            .is_none_or(|v| v > u64::from(b.limit))
    {
        return Err(Rejected("release_budget"));
    }
    if tx.query_opt("SELECT FROM (SELECT state FROM release_log WHERE project_id=$1 ORDER BY revision DESC LIMIT 1) l WHERE state->>'pending'='true'", &[&d.project_id]).await?.is_some(){
        return Err(Rejected("release_step"));
    }
    if tx.query_opt("SELECT FROM (SELECT DISTINCT ON(resource,mode) state FROM infra_log WHERE project_id=$1 ORDER BY resource,mode,revision DESC) l WHERE state->>'pending'='true'", &[&d.project_id]).await?.is_some(){
        return Err(Rejected("infra_pending"));
    }
    let budget = json!(d.budget);
    let p = &d.project_id;
    let source = workspace::head(tx, p, false).await?;
    if source != d.head {
        return Err(Rejected("workspace_stale"));
    }
    if tx
        .query_opt(
            "SELECT FROM project WHERE id=$1 AND archived_at IS NULL",
            &[p],
        )
        .await?
        .is_none()
    {
        return Err(Rejected("workspace_denied"));
    }
    let current = state(tx, p).await?;
    let current = &current["current"];
    if current["oid"].as_str().unwrap_or("") != d.previous {
        return Err(Rejected("deployment_stale"));
    }
    if !current.is_null()&&tx.query_opt("SELECT FROM dev_batch WHERE project_id=$1 AND state='running' UNION ALL
        SELECT FROM ws_edit w JOIN run r ON r.id=w.run_id WHERE w.project_id=$1 AND r.state IN ('queued','running','cancelling') LIMIT 1",&[p]).await?.is_some(){
        return Err(Rejected("development_active"))
    }
    // Omitted fields can reuse only a decision pinned by the previous Git OID.
    let roadmap = match d.roadmap {
        Some(r) if r.valid(current["roadmap"]["major"].as_u64()) => json!(r),
        Some(_) => return Err(Rejected("invalid_roadmap")),
        None if !current["roadmap"].is_null() => current["roadmap"].clone(),
        None => return Err(Rejected("roadmap_required")),
    };
    let revision = current["revision"].as_i64().unwrap_or(0) as i32 + 1;
    let repo = workspace::repo(tx, root, p, false).await?;
    let file = serde_json::to_string_pretty(
        &json!({"project_id":p,"revision":revision,"source_head":source,"roadmap":roadmap,"targets":d.targets,"budget":budget,"assessment":assessment}),
    )
    .unwrap()
        + "\n";
    let (oid, branch) = repo
        .commit(
            &workspace::uid(tx).await?,
            &d.previous,
            "deployment.json",
            &file,
            "deployment",
            None,
        )
        .await?;
    tx.execute("INSERT INTO ws_deployment(project_id,revision,oid,branch,source_head,targets,budget,assessment,roadmap) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",&[p,&revision,&oid,&branch,&source,&d.targets,&budget,&assessment,&roadmap]).await?;
    Ok(
        json!({"project_id":p,"oid":oid,"branch":branch,"revision":revision,"major":roadmap["major"],"targets":d.targets,"budget":budget,"assessment":assessment}),
    )
}
