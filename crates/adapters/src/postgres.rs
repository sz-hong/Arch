use arch_runtime::Operation;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};
mod acceptance;
mod agent;
mod agents;
mod backend;
mod budget;
mod bundle;
mod cloud;
mod collaboration;
mod context;
mod delivery;
mod deployment;
mod development;
mod embedding;
mod experiment;
mod git;
mod governance;
mod infra;
mod learning;
mod local_app;
mod local_repo;
mod management;
mod mcp;
mod memory;
mod metrics;
mod official;
mod operations;
mod organization;
mod oversight;
mod performance;
mod planning;
mod product;
mod profiles;
mod release;
mod remote;
mod research;
mod routing;
mod runs;
mod skills;
mod tools;
mod worker;
mod workflow;
mod workspace;
use tokio::sync::Mutex;
use tokio_postgres::{Client, Config, NoTls, Transaction};

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Store {
    embeddings: std::sync::OnceLock<embedding::Manager>,
    vector_enabled: bool,
    client: Mutex<Client>,
    web: Mutex<bundle::web::Sessions>,
    apps: Mutex<local_app::Sessions>,
    pg_endpoint: (String, u16),
    product_slot: Mutex<()>,
    stop_product: tokio::sync::watch::Sender<()>,
    root: std::path::PathBuf,
    stop_tool: tokio::sync::watch::Sender<()>,
    paused: AtomicBool,
    metrics: tokio::sync::watch::Receiver<arch_runtime::resources::Pressure>,
    mismatch: bool,
    wake: tokio::sync::Notify,
    changed: tokio::sync::watch::Sender<()>,
}

async fn connect(cfg: &Config) -> io::Result<Client> {
    let (client, connection) = cfg.connect(NoTls).await.map_err(io::Error::other)?;
    tokio::spawn(async move {
        if connection.await.is_err() {
            eprintln!("Arch database disconnected")
        }
    });
    Ok(client)
}

const SCHEMA_VERSION: i32 = 33;

impl Store {
    pub async fn open(
        host: &str,
        port: u16,
        password: &str,
        root: std::path::PathBuf,
    ) -> io::Result<Self> {
        let mut cfg = Config::new();
        cfg.host(host)
            .port(port)
            .dbname("postgres")
            .user("arch_admin")
            .password(password);
        let mut admin = connect(&cfg).await?;
        let tx = admin.transaction().await.map_err(io::Error::other)?;
        let app_secret = sha256(password.as_bytes());
        let exists: bool = tx
            .query_one(
                "SELECT to_regclass('public.schema_migration') IS NOT NULL",
                &[],
            )
            .await
            .map_err(io::Error::other)?
            .get(0);
        if !exists {
            // Share the executable v1 DDL with the schema and recovery checks.
            let sql = include_str!("../../../docs/v0.1.0/schema.sql")
                .split_once("BEGIN;")
                .unwrap()
                .1
                .trim_end()
                .strip_suffix("COMMIT;")
                .unwrap();
            tx.batch_execute(sql).await.map_err(io::Error::other)?;
            // Only a fixed-length hex digest enters the role statement.
            tx.batch_execute(&format!(
                "CREATE ROLE arch_app LOGIN PASSWORD '{app_secret}'"
            ))
            .await
            .map_err(io::Error::other)?;
            tx.batch_execute(include_str!("bootstrap.sql"))
                .await
                .map_err(io::Error::other)?;
        }
        let versions = tx
            .query("SELECT version FROM schema_migration", &[])
            .await
            .map_err(io::Error::other)?;
        if versions.len() != 1 || !matches!(versions[0].get::<_, i32>(0), 1..=SCHEMA_VERSION) {
            return Err(io::Error::other("unsupported Arch schema"));
        }
        let paused = tx
            .query_one(
                "SELECT paused=1 FROM company JOIN agent ON agent.company_id=company.id
             WHERE company.id=1 AND role='gm'",
                &[],
            )
            .await
            .map_err(io::Error::other)?
            .get(0);
        tx.execute(
            "INSERT INTO budget(period,limit_usd_micro)
             VALUES (to_char(now() AT TIME ZONE 'UTC','YYYY-MM'),0) ON CONFLICT DO NOTHING",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("runtime.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("tools.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("skills.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("intervention.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("organization.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("planning.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("collaboration.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("workspace.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("build.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("mcp.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("context.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("agent.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("oversight.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("research.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("training.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("memory.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("experiment.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("delivery.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("development.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("performance.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=11 WHERE version=10",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("autonomy.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("learning.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("operations.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("management.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("routing.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("governance.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=18 WHERE version=17",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=19 WHERE version=18",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("bundle.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=21 WHERE version=20",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=22 WHERE version=21",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=23 WHERE version=22",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.execute(
            "UPDATE schema_migration SET version=24 WHERE version=23",
            &[],
        )
        .await
        .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("deployment.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("release.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("cloud.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("infra.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("official.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("acceptance.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("roadmap.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("workflow.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("order_checks.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("local.sql"))
            .await
            .map_err(io::Error::other)?;
        tx.batch_execute(include_str!("agents.sql"))
            .await
            .map_err(io::Error::other)?;
        // Existing project histories must never be replaced by an empty repository.
        if git::Repo::executable().is_some() {
            for row in tx.query("SELECT id FROM project WHERE NOT EXISTS (SELECT FROM ws_repo WHERE project_id=project.id)",&[]).await.map_err(io::Error::other)?{
                workspace::repo(&tx,&root,row.get(0),true).await.map_err(|_|io::Error::other("project Git initialization failed"))?;
            }
        }
        let vector_enabled = embedding::initialize(&tx).await.map_err(io::Error::other)?;
        let mismatch = tx.query_one(
            "SELECT EXISTS(SELECT 1 FROM budget b LEFT JOIN (
                SELECT period,sum(reserved) FILTER(WHERE status IN ('held','pending')) AS held,
                       sum(actual) FILTER(WHERE status='settled') AS spent
                FROM run JOIN usage ON run.id=usage.run_id GROUP BY period
             ) t USING(period) WHERE b.held<>coalesce(t.held,0) OR b.spent<>coalesce(t.spent,0))
             OR EXISTS(SELECT 1 FROM run r LEFT JOIN usage u ON r.id=u.run_id WHERE u.run_id IS NULL)",
            &[],
        ).await.map_err(io::Error::other)?.get(0);
        tx.commit().await.map_err(io::Error::other)?;
        drop(admin);
        let client = connect(cfg.user("arch_app").password(app_secret)).await?;
        Ok(Self {
            client: Mutex::new(client),
            web: Mutex::default(),
            apps: Mutex::default(),
            pg_endpoint: (host.to_owned(), port),
            product_slot: Mutex::new(()),
            stop_product: tokio::sync::watch::channel(()).0,
            embeddings: Default::default(),
            vector_enabled,
            root,
            stop_tool: tokio::sync::watch::channel(()).0,
            paused: AtomicBool::new(paused),
            metrics: metrics::monitor(),
            mismatch,
            wake: tokio::sync::Notify::new(),
            changed: tokio::sync::watch::channel(()).0,
        })
    }

    /// Captured only after the listener and scheduler have stopped. A physical
    /// backup must additionally hold the account lock and check pg_controldata.
    pub async fn backup_inventory(&self) -> io::Result<Option<Value>> {
        let row = self.client.lock().await.query_opt(
            "SELECT jsonb_build_object('company',company_uuid,'event',coalesce((SELECT max(seq) FROM event),0),
             'postgres',current_setting('server_version_num'),
             'extensions',(SELECT jsonb_object_agg(extname,extversion) FROM pg_extension),
             'projects',coalesce((SELECT jsonb_object_agg(p.id,r.directory) FROM project p
                LEFT JOIN ws_repo r ON r.project_id=p.id),'{}'::jsonb))
             FROM company WHERE id=1 AND paused=1", &[]
        ).await.map_err(io::Error::other)?;
        Ok(row.map(|row| {
            let mut data: Value = row.get(0);
            data["schema"] = json!(SCHEMA_VERSION);
            data
        }))
    }

    pub fn changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub async fn execute(
        self: &std::sync::Arc<Self>,
        id: &str,
        op: Operation,
    ) -> Result<Value, &'static str> {
        let check = matches!(op, Operation::CheckKey { .. });
        let data = self.apply(id, op).await.map_err(|e| match e {
            Failure::Rejected(code) => code,
            Failure::Database => "storage_error",
        })?;
        if check {
            let account = crate::vault::binding(
                data["profile_id"].as_str().unwrap(),
                data["endpoint"].as_str().unwrap(),
                data["model"].as_str().unwrap(),
            );
            return Ok(json!({"available":crate::vault::load(account).await.is_ok()}));
        }
        Ok(data)
    }

    async fn apply(self: &std::sync::Arc<Self>, id: &str, op: Operation) -> Result<Value, Failure> {
        if matches!(
            op,
            Operation::DesignBackend { .. }
                | Operation::PlanBackend { .. }
                | Operation::StartBackend { .. }
                | Operation::StopBackend { .. }
                | Operation::BackendStatus { .. }
                | Operation::BackendToken { .. }
                | Operation::BackendCall { .. }
                | Operation::StartOrders { .. }
                | Operation::OrdersStatus { .. }
                | Operation::StopOrders { .. }
                | Operation::OrderTicket { .. }
        ) {
            return self.local_service(op).await;
        }
        if matches!(
            op,
            Operation::StartWeb { .. } | Operation::StopWeb { .. } | Operation::WebStatus { .. }
        ) {
            return self.preview_service(op).await;
        }
        if let Operation::AgentCall(call) = op {
            return self.agent_call(id, call).await;
        }
        if matches!(
            op,
            Operation::LocalStatus { .. }
                | Operation::LocalLink { .. }
                | Operation::LocalCreate { .. }
                | Operation::LocalUnlink { .. }
                | Operation::LocalOpen { .. }
                | Operation::LocalClose { .. }
        ) {
            return self.local_project(id, op).await;
        }
        if matches!(
            op,
            Operation::CheckProduct(_) | Operation::PreviewProduct(_)
        ) {
            return self.product(id, op).await;
        }
        if matches!(
            op,
            Operation::BuildProject(_)
                | Operation::RunProject(_)
                | Operation::PreviewFrontend { .. }
        ) {
            return self.bundle(id, op).await;
        }
        if let Operation::UseAsset(d) = &op {
            return self.use_asset(id, &op, d, None).await;
        }
        if let Operation::UseTraining { task, grant } = &op {
            return self.use_asset(id, &op, task, Some(*grant)).await;
        }
        if let Operation::CapabilityGraph {
            project_id,
            session_id,
            query,
        } = op
        {
            return performance::graph(self, &project_id, session_id, &query).await;
        }
        if let Operation::Search(q) = op {
            return self.search(q).await;
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(kind) = op.event() else {
            let result = match op {
                Operation::ReleaseInspect {
                    project_id,
                    revision,
                } => release::inspect(&tx, &self.root, &project_id, revision).await?,
                Operation::OfficialList { project_id } => official::list(&tx, &project_id).await?,
                Operation::InfraStatus { project_id } => infra::status(&tx, &project_id).await?,
                Operation::InfraPreview(r) => infra::preview(&tx, &r).await?,
                Operation::CloudCompare(r) => cloud::compare(&tx, &r).await?,
                Operation::CloudStatus { project_id } => {
                    cloud::status(&tx, &self.root, &project_id).await?
                }
                Operation::CloudExport {
                    project_id,
                    deployment,
                    head,
                } => cloud::export(&tx, &project_id, &deployment, &head).await?,
                Operation::ReleaseStatus { project_id } => {
                    release::status(&tx, &project_id).await?
                }
                Operation::ReleasePlan(d) => release::plan(&tx, &self.root, &d).await?,
                Operation::Staff { project_id, after } => {
                    performance::list(&tx, &project_id, after).await?
                }
                Operation::Opportunities(q) => research::autonomy::list(&tx, q).await?,
                Operation::Experiments {
                    project_id,
                    session_id,
                    before,
                } => experiment::list(&tx, &project_id, &session_id, before).await?,
                Operation::Experiment {
                    project_id,
                    branch_id,
                } => experiment::get(&tx, &project_id, branch_id).await?,
                Operation::TrialQuote(t) => experiment::preview(&tx, t).await?,
                Operation::Learning(q) => learning::get(&tx, &q).await?,
                Operation::Performance(q) => performance::get(&tx, q).await?,
                Operation::Training(q) => research::training::list(&tx, q).await?,
                Operation::Research(q) => research::list(&tx, q).await?,
                Operation::Decisions(q) => oversight::feed(&tx, q).await?,
                Operation::Evidence { seq } => oversight::detail(&tx, seq).await?,
                Operation::AgentDescribe { access_id } => agents::describe(&tx, &access_id).await?,
                Operation::Roles {} => agents::roles(&tx).await?,
                Operation::LocalLog {
                    project_id,
                    workspace_id,
                } => agents::log(&tx, &project_id, &workspace_id).await?,
                Operation::Workspace { project_id } => {
                    workspace::status(&tx, &self.root, &project_id).await?
                }
                Operation::ReadFile {
                    project_id,
                    head,
                    path,
                } => workspace::read(&tx, &self.root, &project_id, &head, &path).await?,
                Operation::CompareWorkspace(d) => {
                    bundle::restore(&tx, &self.root, &d, None).await?
                }
                Operation::ProposeDevelopment(d) => {
                    development::propose(&tx, &self.root, &d).await?
                }
                Operation::QuoteEdit(edit) => workspace::quote(&tx, &self.root, &edit).await?,
                Operation::ReviewEdit(task) => workspace::review(&tx, &self.root, &task).await?,
                Operation::Rooms { project_id, cursor } => {
                    collaboration::list(&tx, &project_id, cursor, false).await?
                }
                Operation::Cases { project_id, cursor } => {
                    collaboration::list(&tx, &project_id, cursor, true).await?
                }
                Operation::Room {
                    project_id,
                    room_id,
                } => collaboration::get(&tx, &project_id, &room_id).await?,
                Operation::QuoteTurn(request) => collaboration::quote(&tx, &request).await?,
                Operation::Governance {
                    project_id,
                    session_id,
                } => governance::get(&tx, &project_id, &session_id).await?,
                Operation::Routing {
                    project_id,
                    session_id,
                } => routing::get(&tx, &project_id, &session_id).await?,
                Operation::Management { project_id, before } => {
                    management::get(&tx, &project_id, before).await?
                }
                Operation::Portfolio { after } => operations::list(&tx, after).await?,
                Operation::Operations { project_id, after } => {
                    operations::get(&tx, &project_id, after).await?
                }
                Operation::WorkflowPreview(d) => {
                    workflow::dispatch(&tx, d, None, self.mismatch).await?
                }
                Operation::WorkflowGet { project_id } => workflow::get(&tx, &project_id).await?,
                Operation::PreviewPlan(goal) => planning::preview(&tx, &goal).await?,
                Operation::Plans { project_id, cursor } => {
                    planning::list(&tx, &project_id, cursor).await?
                }
                Operation::GetPlan(reference) => planning::get(&tx, &self.root, &reference).await?,
                Operation::QuotePlan {
                    project_id,
                    plan_id,
                    node,
                } => planning::quote(&tx, &project_id, &plan_id, &node).await?,
                Operation::Organization {} => organization::snapshot(&tx).await?,
                Operation::Oversight { before_seq } => organization::audit(&tx, before_seq).await?,
                Operation::ListMemory {
                    project_id,
                    session_id,
                    visibility,
                    cursor,
                } => memory::list(&tx, &project_id, &session_id, visibility, cursor).await?,
                Operation::IndexStatus {
                    project_id,
                    session_id,
                } => self.index_status(&tx, &project_id, &session_id).await?,
                Operation::GetMemory {
                    project_id,
                    session_id,
                    source_id,
                } => {
                    let source =
                        memory::get(&tx, &project_id, &session_id, &source_id, true).await?;
                    let record = json!({"project_id":project_id,"session_id":session_id,
                                        "source_id":source_id,"version":source["version"]});
                    tx.query_one("SELECT append_event('memory.read',$1)", &[&record])
                        .await?;
                    source
                }
                Operation::McpList {
                    project_id,
                    session_id,
                    cursor,
                } => mcp::list(&tx, &project_id, &session_id, cursor).await?,
                Operation::McpDescribe { mcp_id } => mcp::describe(&tx, &mcp_id).await?,
                Operation::SkillCatalog { query, cursor } => {
                    skills::list(&tx, None, query, cursor).await?
                }
                Operation::SkillList {
                    project_id,
                    session_id,
                    query,
                    cursor,
                } => skills::list(&tx, Some((&project_id, &session_id)), query, cursor).await?,
                Operation::SkillHistory {
                    skill_id,
                    before_seq,
                } => skills::history(&tx, &skill_id, before_seq).await?,
                Operation::ToolList {
                    project_id,
                    session_id,
                    cursor,
                } => tools::list(&tx, &project_id, &session_id, cursor).await?,
                Operation::ToolHistory {
                    project_id,
                    session_id,
                    before_seq,
                } => tools::history(&tx, &project_id, &session_id, before_seq).await?,
                Operation::Profiles { cursor, limit } => {
                    profiles::list(&tx, cursor, limit.unwrap_or(20)).await?
                }
                Operation::Profile { profile_id } | Operation::CheckKey { profile_id } => {
                    profiles::get(&tx, &profile_id).await?
                }
                Operation::Status {} => self.status(&tx).await?,
                Operation::Estimate {
                    context,
                    project_id,
                    session_id,
                    profile_id,
                    prompt,
                    max_output_tokens,
                } => {
                    let context =
                        experiment::direct(&tx, &session_id, &profile_id, context).await?;
                    let estimate = budget::estimate(
                        &tx,
                        &project_id,
                        &session_id,
                        &profile_id,
                        &prompt,
                        max_output_tokens,
                        &context.unwrap_or_default(),
                    )
                    .await?;
                    let mut result = json!({"context":estimate.manifest,"input_tokens":estimate.tokens,"max_output_tokens":max_output_tokens,
                        "reserved_usd_micro":estimate.cost,"approval":estimate.approval,
                        "input_bytes":estimate.text.len(),"messages":estimate.messages});
                    if estimate.approval.is_some() {
                        result["preview"] =
                            serde_json::from_str(&estimate.text).expect("serialized messages");
                    }
                    result
                }
                other => read(&tx, other).await?,
            };
            tx.commit().await?;
            return Ok(result);
        };
        let hash = sha256(&serde_json::to_vec(&op).expect("serializable operation"));
        tx.query_one(
            "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
            &[&id],
        )
        .await?;
        let previous = if let Some(row) = tx
            .query_opt(
                "SELECT request_hash,result_json FROM receipt WHERE request_id=$1",
                &[&id],
            )
            .await?
        {
            if row.get::<_, String>(0) != hash {
                return Err(Failure::Rejected("id_conflict"));
            }
            Some(row.get(1))
        } else {
            None
        };
        if let Some(row) = tx
            .query_opt(
                "SELECT record->>'request_hash' FROM tool_pending WHERE request_id=$1",
                &[&id],
            )
            .await?
        {
            return Err(Failure::Rejected(if row.get::<_, &str>(0) == hash {
                "in_progress"
            } else {
                "id_conflict"
            }));
        }
        if let Operation::ToolInvoke(call) = op {
            return match self.invoke_tool(tx, id, &hash, &call, previous).await? {
                tools::Outcome::Done(value) => Ok(value),
                tools::Outcome::Dispatch(job) => {
                    drop(client);
                    self.finish_worker(id, &call, job).await
                }
            };
        }
        if let Operation::SkillLoad {
            project_id,
            session_id,
            binding_id,
            max_bytes,
        } = op
        {
            // Recheck a prior load, never serialize its body into receipts or audit.
            if let Some(code) = previous.as_ref().and_then(|data| data["error"].as_str()) {
                return Err(Failure::Rejected(match code {
                    "integrity_error" => "integrity_error",
                    "output_limit" => "output_limit",
                    "invalid_request" => "invalid_request",
                    "sandbox_unavailable" => "sandbox_unavailable",
                    _ => "skill_denied",
                }));
            }
            let (mut metadata, body) = match skills::load(
                &tx,
                &project_id,
                &session_id,
                &binding_id,
                max_bytes,
            )
            .await
            {
                Ok(data) => data,
                Err(Failure::Rejected(code)) if previous.is_none() => {
                    if let Some(skill_id) =
                        skills::audit_scope(&tx, &project_id, &session_id, &binding_id).await?
                    {
                        let data = json!({"project_id":project_id,"session_id":session_id,"skill_id":skill_id,
                            "binding_id":binding_id,"error":code});
                        tx.execute(
                            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
                            &[&id, &hash, &data],
                        )
                        .await?;
                        tx.query_one("SELECT append_event('skill.denied',$1)", &[&data])
                            .await?;
                        tx.commit().await?;
                    }
                    return Err(Failure::Rejected(code));
                }
                Err(error) => return Err(error),
            };
            if let Some(prior) = previous {
                if prior != metadata {
                    return Err(Failure::Rejected("integrity_error"));
                }
            } else {
                tx.execute(
                    "INSERT INTO receipt VALUES ($1,$2,$3,now())",
                    &[&id, &hash, &metadata],
                )
                .await?;
                tx.query_one("SELECT append_event($1,$2)", &[&kind, &metadata])
                    .await?;
            }
            tx.commit().await?;
            metadata["body"] = json!(body);
            return Ok(metadata);
        }
        if let Some(receipt) = previous {
            return Ok(receipt);
        }
        if let Operation::Organize(d) = &op
            && organization::protected(&tx, &d.plan).await?
        {
            tx.commit().await?;
            return Err(Failure::Rejected("organization_denied"));
        }
        let pause = matches!(op, Operation::Pause { .. });
        let mut reindex = None;
        let mut settings = None;
        let result = match op {
            Operation::WorkflowQuotes {
                project_id,
                revision,
                task,
                grant_id,
                calls,
            } => workflow::quotes(&tx, &project_id, revision, &task, &grant_id, calls).await?,
            Operation::WorkflowStart(d) => {
                workflow::dispatch(&tx, d, Some((id, &hash)), self.mismatch).await?
            }
            Operation::WorkflowSubmit(d) => workflow::submit(&tx, d).await?,
            Operation::WorkflowChange(d) => workflow::change(&tx, d).await?,
            Operation::Compare(d) => research::autonomy::open(&tx, d).await?,
            Operation::RoleAttach { role, skill_id } => {
                agents::attach(&tx, &role, &skill_id).await?
            }
            Operation::RoleDetach { role, skill_id } => {
                agents::detach(&tx, &role, &skill_id).await?
            }
            Operation::LocalAssign(d) => agents::assign(&tx, d).await?,
            Operation::LocalTell(d) => agents::tell(&tx, d).await?,
            Operation::LocalReturn(d) => agents::send_back(&tx, d).await?,
            Operation::LocalRemember {
                project_id,
                note_id,
            } => agents::remember(&tx, &project_id, note_id).await?,
            Operation::Branch(d) => experiment::create(&tx, d).await?,
            Operation::Trial { target, approval } => {
                experiment::run(&tx, target, &approval, id, &hash, self.mismatch).await?
            }
            Operation::Release {
                target,
                action,
                reason,
            } => experiment::decide(&tx, target, action, &reason).await?,
            Operation::Learn(d) => learning::decide(&tx, d).await?,
            Operation::Assess(d) => learning::assess(&tx, d).await?,
            Operation::Evaluate(d) => performance::review(&tx, d).await?,
            Operation::Refer(d) => performance::refer(&tx, d).await?,
            Operation::Coach(d) => research::training::decide(&tx, d).await?,
            Operation::ReviewResearch(d) => research::decide(&tx, d).await?,
            Operation::Intervene(d) => oversight::change(&tx, d).await?,
            Operation::CheckOrders(d) => self.check_orders(&tx, &d).await?,
            Operation::LaunchDevelopment { request, approval } => {
                development::launch(&tx, &self.root, &request, &approval, self.mismatch).await?
            }
            Operation::CancelDevelopment {
                project_id,
                batch_id,
            } => development::cancel(&tx, &project_id, &batch_id).await?,
            Operation::RestoreWorkspace {
                request: d,
                approval,
            } => bundle::restore(&tx, &self.root, &d, Some(&approval)).await?,
            Operation::ReleaseOpen { request, approval } => {
                release::open(&tx, self, &request, &approval).await?
            }
            Operation::ReleaseAction(d) => release::act(&tx, self, d).await?,
            Operation::OfficialChange(c) => official::change(&tx, self, c).await?,
            Operation::InfraApply {
                request,
                approval,
                confirmation,
            } => {
                if request.mode == "live" && self.paused() {
                    return Err(Failure::Rejected("paused"));
                }
                infra::apply(&tx, request, approval, confirmation).await?
            }
            Operation::CloudConvene(c) => cloud::convene(&tx, c).await?,
            Operation::CloudApprove(c) => cloud::approve(&tx, &self.root, c).await?,
            Operation::CloudRecord(o) => cloud::record(&tx, o).await?,
            Operation::ConfirmDeployment(d) => {
                deployment::confirm(&tx, &self.root, d, Value::Null).await?
            }
            Operation::SaveFile(save) => workspace::save(&tx, &self.root, save).await?,
            Operation::StartEdit { request, approval } => {
                workspace::start(&tx, &self.root, request, &approval, self.mismatch).await?
            }
            Operation::StageEdit(task) => workspace::stage(&tx, &self.root, &task).await?,
            Operation::IntegrateEdit(edit) => workspace::integrate(&tx, &self.root, edit).await?,
            Operation::RejectEdit(task) => workspace::reject(&tx, &task).await?,
            Operation::Discuss {
                project_id,
                room_id,
                snapshot,
                question,
                minutes,
            } => {
                collaboration::discuss(&tx, &project_id, &room_id, &snapshot, question, minutes)
                    .await?
            }
            Operation::OpenRoom(room) => collaboration::open(&tx, room).await?,
            Operation::SendTurn { request, approval } => {
                collaboration::send(&tx, &request, &approval, self.mismatch).await?
            }
            Operation::Collect {
                project_id,
                room_id,
            } => collaboration::collect(&tx, &project_id, &room_id).await?,
            Operation::RoomDecision(d) => collaboration::decide(&tx, d).await?,
            Operation::CompleteRoom {
                project_id,
                room_id,
                result,
            } => collaboration::complete(&tx, &project_id, &room_id, &result).await?,
            Operation::Appeal { project_id, report } => {
                collaboration::file(&tx, &project_id, &report).await?
            }
            Operation::Ruling {
                project_id,
                case_id,
                reason,
            } => collaboration::resolve(&tx, &project_id, &case_id, &reason).await?,
            Operation::SetGovernance(d) => governance::set(&tx, d).await?,
            Operation::SetRouting(d) => routing::set(&tx, d).await?,
            Operation::SetGoal(d) => management::goal(&tx, d).await?,
            Operation::SetStrategy(d) => management::strategy(&tx, d).await?,
            Operation::InspectProject {
                project_id,
                revision,
            } => management::inspect(&tx, &project_id, revision, false).await?,
            Operation::ManagementDecision(d) => management::decide(&tx, d).await?,
            Operation::Prioritize(d) => operations::set(&tx, d).await?,
            Operation::Transfer(d) => operations::transfer(&tx, d).await?,
            Operation::CreatePlan {
                request,
                preview_hash,
            } => planning::create(&tx, request, &preview_hash).await?,
            Operation::DecidePlan(decision) => {
                if matches!(
                    decision.action,
                    arch_runtime::planning::Action::Accept { .. }
                ) && self.product_slot.try_lock().is_err()
                {
                    return Err(Failure::Rejected("busy"));
                }
                planning::decide(&tx, &self.root, decision, self.mismatch).await?
            }
            Operation::Organize(directive) => organization::change(&tx, directive).await?,
            Operation::ConfigureMemory {
                project_id,
                session_id,
                model_hash,
                idle_seconds,
                confirm_company,
            } => {
                memory::authorize(&tx, &project_id, &session_id).await?;
                if !confirm_company
                    || tx
                        .query_opt(
                            "SELECT 1 FROM live_session WHERE id=$1 AND department_id IS NULL",
                            &[&session_id],
                        )
                        .await?
                        .is_none()
                {
                    return Err(Failure::Rejected("memory_denied"));
                }
                let manager = self
                    .embeddings
                    .get()
                    .ok_or(Failure::Rejected("vector_unavailable"))?;
                settings = Some(manager.prepare(&model_hash, idle_seconds)?);
                json!({"project_id":project_id,"session_id":session_id,"model_hash":model_hash,"idle_seconds":idle_seconds})
            }
            Operation::Reindex {
                project_id,
                session_id,
                model_hash,
            } => {
                let status = self.index_status(&tx, &project_id, &session_id).await?;
                if model_hash.len() != 64 || !model_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(Failure::Rejected("invalid_request"));
                }
                if status["model_hash"] != model_hash {
                    return Err(Failure::Rejected("model_mismatch"));
                }
                match status["state"].as_str() {
                    Some("current") => (),
                    Some("pending") => {
                        reindex = Some(self.reserve_index(project_id.clone(), session_id.clone())?);
                    }
                    Some("busy") => return Err(Failure::Rejected("busy")),
                    _ => return Err(Failure::Rejected("vector_unavailable")),
                }
                json!({"project_id":project_id, "session_id":session_id,
                       "model_hash":model_hash, "queued":reindex.is_some()})
            }
            Operation::Publish(doc) => memory::publish(&tx, doc).await?,
            Operation::RevokeMemory {
                project_id,
                session_id,
                source_id,
            } => memory::revoke(&tx, &project_id, &session_id, &source_id).await?,
            Operation::McpRegister(r) => mcp::register(&tx, r).await?,
            Operation::McpDisable {
                project_id,
                session_id,
                mcp_id,
            } => mcp::disable(&tx, &project_id, &session_id, &mcp_id).await?,
            Operation::SkillInstall { markdown } => skills::install(&tx, &markdown).await?,
            Operation::SkillDisable { skill_id } => skills::disable(&tx, &skill_id).await?,
            Operation::SkillBind(b) => skills::bind(&tx, b).await?,
            Operation::SkillUnbind {
                project_id,
                session_id,
                binding_id,
            } => skills::unbind(&tx, &project_id, &session_id, &binding_id).await?,
            Operation::ToolGrant(grant) => tools::grant(&tx, grant).await?,
            Operation::ToolRevoke {
                project_id,
                session_id,
                grant_id,
            } => tools::revoke(&tx, &project_id, &session_id, &grant_id).await?,
            Operation::CreateProfile {
                kind,
                endpoint,
                model,
                limits,
            } => profiles::create(&tx, &kind, &endpoint, &model, limits).await?,
            Operation::DisableProfile { profile_id } => profiles::disable(&tx, &profile_id).await?,
            Operation::Start {
                context,
                approval,
                project_id,
                session_id,
                profile_id,
                prompt,
                max_output_tokens,
            } => {
                if self.mismatch || budget::overrun(&tx).await? {
                    return Err(Failure::Rejected("reconciliation_required"));
                }
                let context = experiment::direct(&tx, &session_id, &profile_id, context).await?;
                let decision = runs::start(
                    &tx,
                    (id, &hash, approval.as_deref(), context.as_ref()),
                    &project_id,
                    &session_id,
                    &profile_id,
                    &prompt,
                    max_output_tokens,
                )
                .await;
                if matches!(decision, Err(Failure::Rejected("budget_exceeded"))) {
                    tx.query_one(
                        "SELECT append_event('budget.rejected',$1)",
                        &[&json!({"request_id":id,"project_id":project_id,"session_id":session_id,"profile_id":profile_id})],
                    )
                    .await?;
                    tx.commit().await?;
                    return Err(Failure::Rejected("budget_exceeded"));
                }
                decision?
            }
            Operation::Cancel { project_id, run_id } => {
                runs::cancel(&tx, &project_id, &run_id).await?
            }
            Operation::Pause { reason } | Operation::Resume { reason } => {
                if reason.trim().is_empty() || reason.len() > 512 {
                    return Err(Failure::Rejected("invalid_request"));
                }
                if arch_runtime::context::sensitive(&reason) {
                    return Err(Failure::Rejected("sensitive_input"));
                }
                runs::pause(&tx, pause, &reason).await?
            }
            Operation::Resolve {
                run_id,
                actual_usd_micro,
                evidence_ref,
            } => budget::resolve(&tx, &run_id, actual_usd_micro, &evidence_ref).await?,
            Operation::Limits {
                period,
                limit_usd_micro,
                max_active,
                cpu_percent,
                ram_mib,
                gpu_percent,
            } => {
                let old = budget::Limits::get(&tx).await?;
                let next = budget::Limits {
                    max: i32::from(max_active),
                    cpu: cpu_percent.unwrap_or(old.cpu),
                    ram: ram_mib.unwrap_or(old.ram),
                    gpu: gpu_percent.unwrap_or(old.gpu),
                };
                next.set(&tx, &period, limit_usd_micro, self.pressure())
                    .await?
            }
            Operation::ProjectCreate { name } => {
                if name.trim().is_empty() || name.len() > 256 {
                    return Err(Failure::Rejected("invalid_request"));
                }
                let row = tx
                    .query_one(
                        "INSERT INTO project(id,company_id,name)
                     VALUES(gen_random_uuid()::text,1,$1) RETURNING id",
                        &[&name],
                    )
                    .await?;
                workspace::repo(&tx, &self.root, row.get(0), true).await?;
                json!({"project_id":row.get::<_,String>(0),"name":name})
            }
            Operation::ProjectArchive { project_id } => {
                if tx.query_opt("SELECT 1 FROM work_plan WHERE project_id=$1 AND state IN ('active','review') LIMIT 1",&[&project_id]).await?.is_some(){
                    return Err(Failure::Rejected("plan_active"))
                }
                let changed = tx
                    .execute(
                        "UPDATE project SET archived_at=now() WHERE id=$1 AND archived_at IS NULL",
                        &[&project_id],
                    )
                    .await?;
                if changed == 0 {
                    return Err(Failure::Rejected("not_found"));
                }
                organization::end_assignments(&tx, None, None, Some(&project_id)).await?;
                json!({"project_id":project_id,"archived":true})
            }
            Operation::SessionCreate { project_id } => {
                let row = tx
                    .query_opt(
                        "INSERT INTO session(id,project_id,agent_id,created_at)
                     SELECT gen_random_uuid()::text,p.id,a.id,now()
                     FROM project p JOIN agent a ON a.company_id=p.company_id
                     WHERE p.id=$1 AND a.role='gm' AND p.archived_at IS NULL
                     FOR UPDATE OF p RETURNING id,agent_id",
                        &[&project_id],
                    )
                    .await?
                    .ok_or(Failure::Rejected("not_found"))?;
                json!({"project_id":project_id,"session_id":row.get::<_,String>(0),"agent_id":row.get::<_,String>(1)})
            }
            _ => unreachable!(),
        };
        tx.execute(
            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
            &[&id, &hash, &result],
        )
        .await?;
        if kind.starts_with("skill.") || kind.starts_with("tool.") {
            tx.query_one("SELECT append_event($1,$2)", &[&kind, &result])
                .await?;
        } else if !matches!(kind, "system.paused" | "system.resumed" | "usage.resolved") {
            tx.query_one(
                "SELECT append_event($1,$2)",
                &[&kind, &json!({"request_id":id,"result":result})],
            )
            .await?;
        }
        let stop = match kind {
            "oversight.changed" => result["effects"]["workers"].as_u64().unwrap_or(0),
            "system.paused" | "limits.changed" => {
                tx.execute("UPDATE tool_pending SET cancelled=true", &[])
                    .await?
            }
            "tool.mcp.disabled" => {
                tx.execute("UPDATE tool_pending SET cancelled=true WHERE record->>'mcp_id'=$1",
                    &[&result["mcp_id"].as_str().unwrap()]).await?
            }
            "skill.disabled" => {
                tx.execute(
                    "UPDATE tool_pending SET cancelled=true WHERE record->>'skill_id'=$1",
                    &[&result["skill_id"].as_str().unwrap()],
                ).await?
            }
            "skill.unbound" => {
                tx.execute(
                    "UPDATE tool_pending SET cancelled=true WHERE record->>'skill_binding_id'=$1",
                    &[&result["binding_id"].as_str().unwrap()],
                ).await?
            }
            "tool.revoked" => {
                tx.execute(
                    "UPDATE tool_pending SET cancelled=true WHERE record->>'grant_id'=$1
                      OR EXISTS(SELECT 1 FROM skill_binding b WHERE b.binding_id=record->>'skill_binding_id'
                          AND $1=ANY(b.grant_ids))",
                    &[&result["grant_id"].as_str().unwrap()],
                )
                .await?
            }
            "project.archived" => {
                tx.execute(
                    "UPDATE tool_pending SET cancelled=true WHERE record->>'project_id'=$1",
                    &[&result["project_id"].as_str().unwrap()],
                )
                .await?
            }
            _ => 0,
        };
        tx.commit().await?;
        if kind == "official.changed" && result["pending"] == true {
            tokio::spawn(official::sync(
                self.clone(),
                result.clone(),
                self.stop_product.subscribe(),
            ));
        }
        if kind == "build.infra_requested" && result["pending"] == true {
            tokio::spawn(infra::dispatch(
                self.clone(),
                result.clone(),
                self.stop_product.subscribe(),
            ));
        }
        if matches!(kind, "build.release_opened" | "build.release_action")
            && result["pending"] == true
        {
            tokio::spawn(release::dispatch(
                self.clone(),
                result.clone(),
                self.stop_product.subscribe(),
            ));
        }
        if matches!(
            kind,
            "system.paused" | "limits.changed" | "project.archived"
        ) {
            self.stop_product.send_replace(());
        }
        if stop > 0 {
            self.stop_tool.send_replace(());
        }
        // Publish the reserved work only after its audit and receipt commit.
        if let Some(update) = settings {
            update.apply();
        }
        if let Some((permit, job)) = reindex {
            permit.send(job);
        }
        if kind == "memory.published"
            || (matches!(kind, "learning.decided" | "official.changed")
                && result["source_id"].is_string())
        {
            self.enqueue(
                result["project_id"].as_str().unwrap().to_owned(),
                result["session_id"].as_str().unwrap().to_owned(),
            );
        }
        if let Some(paused) = result["paused"].as_bool() {
            self.paused.store(paused, Ordering::Release);
        }
        self.changed.send_replace(());
        self.wake.notify_one();
        Ok(result)
    }
}

enum Failure {
    Rejected(&'static str),
    Database,
}
impl From<tokio_postgres::Error> for Failure {
    fn from(_: tokio_postgres::Error) -> Self {
        Self::Database
    }
}

async fn read(tx: &Transaction<'_>, op: Operation) -> Result<Value, Failure> {
    let (project, cursor, limit) = match op {
        Operation::Get { project_id, run_id } => return runs::get(tx, &project_id, &run_id).await,
        Operation::Source {
            project_id,
            run_id,
            source_run_id,
            field,
            offset,
        } => {
            return context::source(tx, &project_id, &run_id, &source_run_id, &field, offset).await;
        }
        Operation::Read {
            project_id,
            run_id,
            field,
            offset,
        } => return runs::read(tx, &project_id, &run_id, &field, offset).await,
        Operation::Runs {
            project_id,
            session_id,
            cursor,
            limit,
        } => return runs::list(tx, &project_id, &session_id, cursor, limit.unwrap_or(20)).await,
        Operation::Subscribe { .. } => return Err(Failure::Rejected("invalid_request")),
        Operation::SessionGet {
            project_id,
            session_id,
        } => {
            let row = tx
                .query_opt(
                    "SELECT agent_id FROM session WHERE project_id=$1 AND id=$2",
                    &[&project_id, &session_id],
                )
                .await?
                .ok_or(Failure::Rejected("not_found"))?;
            return Ok(
                json!({"project_id":project_id,"session_id":session_id,"agent_id":row.get::<_,String>(0)}),
            );
        }
        Operation::ProjectList { cursor, limit } => (None, cursor, limit),
        Operation::SessionList {
            project_id,
            cursor,
            limit,
        } => (Some(project_id), cursor, limit),
        _ => unreachable!(),
    };
    let limit = i64::from(limit.unwrap_or(20));
    if !(1..=100).contains(&limit) {
        return Err(Failure::Rejected("invalid_request"));
    }
    let rows = if let Some(project) = project {
        if tx
            .query_opt("SELECT 1 FROM project WHERE id=$1", &[&project])
            .await?
            .is_none()
        {
            return Err(Failure::Rejected("not_found"));
        }
        if cursor.is_some()
            && tx
                .query_opt(
                    "SELECT 1 FROM session WHERE project_id=$1 AND id=$2",
                    &[&project, &cursor],
                )
                .await?
                .is_none()
        {
            return Err(Failure::Rejected("cursor_expired"));
        }
        tx.query(
            "SELECT id,jsonb_build_object('session_id',id,'project_id',project_id,'agent_id',agent_id,
             'employee',(SELECT jsonb_build_object('name',e.name,'title',x.title,'profile_id',x.profile_id,
              'ended',x.ended_at IS NOT NULL) FROM assignment x JOIN employee e USING(agent_id) WHERE x.session_id=s.id),
             'title',(SELECT left(prompt,40) FROM run r WHERE r.session_id=s.id AND r.project_id=s.project_id
             AND NOT EXISTS(SELECT FROM collab_turn t WHERE t.run_id=r.id)
             AND NOT EXISTS(SELECT FROM experiment_log lab WHERE lab.run_id=r.id)
             AND NOT EXISTS(SELECT FROM code_run w WHERE w.run_id=r.id)
             ORDER BY r.created_at,r.id LIMIT 1))
             FROM session s WHERE project_id=$1 AND id>coalesce($2,'') ORDER BY id LIMIT $3",
            &[&project,&cursor,&(limit+1)]
        ).await?
    } else {
        if cursor.is_some()
            && tx
                .query_opt("SELECT 1 FROM project WHERE id=$1", &[&cursor])
                .await?
                .is_none()
        {
            return Err(Failure::Rejected("cursor_expired"));
        }
        tx.query(
            "SELECT id,jsonb_build_object('project_id',id,'name',name,'archived',archived_at IS NOT NULL)
             FROM project WHERE id>coalesce($1,'') ORDER BY id LIMIT $2",
            &[&cursor,&(limit+1)]
        ).await?
    };
    let end = limit as usize;
    let next = (rows.len() > end).then(|| rows[end - 1].get::<_, String>(0));
    let items: Vec<Value> = rows.iter().take(end).map(|r| r.get(1)).collect();
    Ok(json!({"items":items,"next_cursor":next}))
}
