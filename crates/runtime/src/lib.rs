//! Ports are owned by the application, implemented in adapters.
pub mod agent;
pub mod agents;
pub mod backend;
pub mod bundle;
pub mod cloud;
pub mod collaboration;
pub mod context;
pub mod delivery;
pub mod experiment;
pub mod governance;
pub mod infra;
pub mod learning;
pub mod management;
pub mod mcp;
pub mod memory;
pub mod official;
pub mod operations;
pub mod organization;
pub mod oversight;
pub mod performance;
pub mod planning;
pub mod product;
pub mod profile;
pub mod release;
pub mod research;
pub mod resources;
pub mod routing;
pub mod scheduler;
pub mod skills;
pub mod tools;
pub mod training;
pub mod workflow;
pub mod workspace;
pub use arch_domain::{MAX_MONEY, ServiceState, quote};

pub trait ServiceControl {
    fn state(&self) -> ServiceState;
}

pub fn is_paused(control: &impl ServiceControl) -> bool {
    control.state() == ServiceState::Paused
}

use serde::{Deserialize, Serialize};

// Missing means preserve the previous cap, explicit JSON null clears it.
fn cap<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i32>>, D::Error> {
    Option::<i32>::deserialize(d).map(Some)
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "method", content = "params", deny_unknown_fields)]
pub enum Operation {
    #[serde(rename = "autonomy.list")]
    Opportunities(research::Query),
    #[serde(rename = "autonomy.open")]
    Compare(research::Comparison),
    #[serde(rename = "experiment.list")]
    Experiments {
        project_id: String,
        session_id: String,
        before: Option<i64>,
    },
    #[serde(rename = "experiment.get")]
    Experiment { project_id: String, branch_id: i64 },
    #[serde(rename = "experiment.create")]
    Branch(experiment::Draft),
    #[serde(rename = "experiment.preview")]
    TrialQuote(experiment::Target),
    #[serde(rename = "experiment.run")]
    Trial {
        target: experiment::Target,
        approval: String,
    },
    #[serde(rename = "experiment.decide")]
    Release {
        target: experiment::Target,
        action: experiment::Action,
        reason: String,
    },
    #[serde(rename = "learning.get")]
    Learning(learning::Scope),
    #[serde(rename = "learning.decide")]
    Learn(learning::Decision),
    #[serde(rename = "learning.assess")]
    Assess(learning::Assessment),
    #[serde(rename = "performance.list")]
    Staff {
        project_id: String,
        after: Option<String>,
    },
    #[serde(rename = "performance.get")]
    Performance(performance::Query),
    #[serde(rename = "performance.graph")]
    CapabilityGraph {
        project_id: String,
        session_id: Option<String>,
        query: String,
    },
    #[serde(rename = "performance.review")]
    Evaluate(performance::Review),
    #[serde(rename = "performance.refer")]
    Refer(performance::Referral),
    #[serde(rename = "training.list")]
    Training(training::Query),
    #[serde(rename = "training.change")]
    Coach(training::Decision),
    #[serde(rename = "training.use")]
    UseTraining {
        task: research::Invocation,
        grant: i64,
    },
    #[serde(rename = "research.list")]
    Research(research::Query),
    #[serde(rename = "research.change")]
    ReviewResearch(research::Decision),
    #[serde(rename = "research.use")]
    UseAsset(research::Invocation),
    #[serde(rename = "oversight.list")]
    Decisions(oversight::Feed),
    #[serde(rename = "oversight.get")]
    Evidence { seq: i64 },
    #[serde(rename = "oversight.change")]
    Intervene(oversight::Directive),
    #[serde(rename = "web.start")]
    StartWeb {
        project_id: String,
        head: String,
        report_id: String,
    },
    #[serde(rename = "web.status")]
    WebStatus { project_id: String },
    #[serde(rename = "web.stop")]
    StopWeb {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "backend.design")]
    DesignBackend { project_id: String, input: String },
    #[serde(rename = "backend.plan")]
    PlanBackend { project_id: String, head: String },
    #[serde(rename = "backend.start")]
    StartBackend {
        project_id: String,
        head: String,
        approval: String,
    },
    #[serde(rename = "backend.stop")]
    StopBackend {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "backend.status")]
    BackendStatus { project_id: String },
    #[serde(rename = "backend.token")]
    BackendToken {
        project_id: String,
        session_id: String,
        role: String,
    },
    #[serde(rename = "backend.call")]
    BackendCall {
        project_id: String,
        session_id: String,
        token: String,
        path: String,
        body: Option<serde_json::Value>,
    },
    #[serde(rename = "orders.check")]
    CheckOrders(product::Development),
    #[serde(rename = "orders.start")]
    StartOrders { project_id: String, head: String },
    #[serde(rename = "orders.status")]
    OrdersStatus { project_id: String },
    #[serde(rename = "orders.stop")]
    StopOrders {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "orders.ticket")]
    OrderTicket {
        project_id: String,
        session_id: String,
        account: String,
    },
    #[serde(rename = "frontend.preview")]
    PreviewFrontend {
        build: bundle::ProjectBuild,
        actions: Vec<String>,
    },
    #[serde(rename = "build.project")]
    BuildProject(bundle::ProjectBuild),
    #[serde(rename = "build.run")]
    RunProject(bundle::RunProject),
    #[serde(rename = "workspace.compare")]
    CompareWorkspace(bundle::Restore),
    #[serde(rename = "workspace.restore")]
    RestoreWorkspace {
        request: bundle::Restore,
        approval: String,
    },
    #[serde(rename = "build.propose")]
    ProposeDevelopment(product::Development),
    #[serde(rename = "build.launch")]
    LaunchDevelopment {
        request: product::Development,
        approval: String,
    },
    #[serde(rename = "build.cancel")]
    CancelDevelopment {
        project_id: String,
        batch_id: String,
    },
    #[serde(rename = "build.check")]
    CheckProduct(product::Build),
    #[serde(rename = "build.preview")]
    PreviewProduct(product::Preview),
    #[serde(rename = "release.inspect")]
    ReleaseInspect { project_id: String, revision: i64 },
    #[serde(rename = "release.status")]
    ReleaseStatus { project_id: String },
    #[serde(rename = "release.plan")]
    ReleasePlan(release::Plan),
    #[serde(rename = "release.open")]
    ReleaseOpen {
        request: release::Plan,
        approval: String,
    },
    #[serde(rename = "release.act")]
    ReleaseAction(release::Action),
    #[serde(rename = "official.list")]
    OfficialList { project_id: String },
    #[serde(rename = "official.change")]
    OfficialChange(official::Change),
    #[serde(rename = "infra.status")]
    InfraStatus { project_id: String },
    #[serde(rename = "infra.preview")]
    InfraPreview(infra::Request),
    #[serde(rename = "infra.apply")]
    InfraApply {
        request: infra::Request,
        approval: String,
        confirmation: String,
    },
    #[serde(rename = "cloud.compare")]
    CloudCompare(cloud::Request),
    #[serde(rename = "cloud.convene")]
    CloudConvene(cloud::Choice),
    #[serde(rename = "cloud.approve")]
    CloudApprove(cloud::Choice),
    #[serde(rename = "cloud.status")]
    CloudStatus { project_id: String },
    #[serde(rename = "cloud.record")]
    CloudRecord(cloud::Observation),
    #[serde(rename = "cloud.export")]
    CloudExport {
        project_id: String,
        deployment: String,
        head: String,
    },
    #[serde(rename = "deployment.confirm")]
    ConfirmDeployment(workspace::Deployment),
    /// Only `arch-core --agent-serve` sends these. Studio cannot.
    #[serde(rename = "agent.describe")]
    AgentDescribe { access_id: String },
    #[serde(rename = "agent.call")]
    AgentCall(agents::Call),
    #[serde(rename = "role.list")]
    Roles {},
    #[serde(rename = "role.attach")]
    RoleAttach { role: String, skill_id: String },
    #[serde(rename = "role.detach")]
    RoleDetach { role: String, skill_id: String },
    #[serde(rename = "local.assign")]
    LocalAssign(agents::Assign),
    #[serde(rename = "local.tell")]
    LocalTell(agents::Message),
    #[serde(rename = "local.return")]
    LocalReturn(agents::Message),
    #[serde(rename = "local.remember")]
    LocalRemember { project_id: String, note_id: i64 },
    #[serde(rename = "local.log")]
    LocalLog {
        project_id: String,
        workspace_id: String,
    },
    #[serde(rename = "local.status")]
    LocalStatus { project_id: String },
    #[serde(rename = "local.link")]
    LocalLink { project_id: String, path: String },
    #[serde(rename = "local.create")]
    LocalCreate {
        project_id: String,
        parent: String,
        name: String,
    },
    #[serde(rename = "local.unlink")]
    LocalUnlink { project_id: String },
    #[serde(rename = "local.open")]
    LocalOpen { project_id: String, title: String },
    #[serde(rename = "local.close")]
    LocalClose {
        project_id: String,
        workspace_id: String,
    },
    #[serde(rename = "workspace.status")]
    Workspace { project_id: String },
    #[serde(rename = "workspace.read")]
    ReadFile {
        project_id: String,
        head: String,
        path: String,
    },
    #[serde(rename = "workspace.save")]
    SaveFile(workspace::Save),
    #[serde(rename = "workspace.quote")]
    QuoteEdit(workspace::Edit),
    #[serde(rename = "workspace.start")]
    StartEdit {
        request: workspace::Edit,
        approval: String,
    },
    #[serde(rename = "workspace.stage")]
    StageEdit(workspace::Task),
    #[serde(rename = "workspace.review")]
    ReviewEdit(workspace::Task),
    #[serde(rename = "workspace.integrate")]
    IntegrateEdit(workspace::Integration),
    #[serde(rename = "workspace.reject")]
    RejectEdit(workspace::Task),
    #[serde(rename = "collab.open")]
    OpenRoom(collaboration::Open),
    #[serde(rename = "collab.discuss")]
    Discuss {
        project_id: String,
        room_id: String,
        snapshot: String,
        question: String,
        minutes: u32,
    },
    #[serde(rename = "collab.list")]
    Rooms {
        project_id: String,
        cursor: Option<String>,
    },
    #[serde(rename = "collab.get")]
    Room { project_id: String, room_id: String },
    #[serde(rename = "collab.quote")]
    QuoteTurn(collaboration::Dispatch),
    #[serde(rename = "collab.send")]
    SendTurn {
        request: collaboration::Dispatch,
        approval: String,
    },
    #[serde(rename = "collab.collect")]
    Collect { project_id: String, room_id: String },
    #[serde(rename = "collab.decide")]
    RoomDecision(collaboration::Decision),
    #[serde(rename = "collab.complete")]
    CompleteRoom {
        project_id: String,
        room_id: String,
        result: String,
    },
    #[serde(rename = "appeal.file")]
    Appeal { project_id: String, report: String },
    #[serde(rename = "appeal.list")]
    Cases {
        project_id: String,
        cursor: Option<String>,
    },
    #[serde(rename = "appeal.resolve")]
    Ruling {
        project_id: String,
        case_id: String,
        reason: String,
    },
    #[serde(rename = "governance.get")]
    Governance {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "governance.set")]
    SetGovernance(governance::Policy),
    #[serde(rename = "routing.get")]
    Routing {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "routing.set")]
    SetRouting(routing::Policy),
    #[serde(rename = "management.get")]
    Management {
        project_id: String,
        before: Option<i64>,
    },
    #[serde(rename = "management.goal")]
    SetGoal(management::Goal),
    #[serde(rename = "management.strategy")]
    SetStrategy(management::Strategy),
    #[serde(rename = "management.run")]
    InspectProject { project_id: String, revision: i64 },
    #[serde(rename = "management.decide")]
    ManagementDecision(management::Decision),
    #[serde(rename = "operations.list")]
    Portfolio { after: Option<String> },
    #[serde(rename = "operations.get")]
    Operations {
        project_id: String,
        after: Option<String>,
    },
    #[serde(rename = "operations.set")]
    Prioritize(operations::Policy),
    #[serde(rename = "operations.transfer")]
    Transfer(operations::Transfer),
    #[serde(rename = "plan.preview")]
    PreviewPlan(planning::Goal),
    #[serde(rename = "workflow.preview")]
    WorkflowPreview(workflow::Dispatch),
    #[serde(rename = "workflow.start")]
    WorkflowStart(workflow::Dispatch),
    #[serde(rename = "workflow.submit")]
    WorkflowSubmit(workflow::Submission),
    #[serde(rename = "workflow.quotes")]
    WorkflowQuotes {
        project_id: String,
        revision: u64,
        task: String,
        grant_id: String,
        calls: Vec<tools::Args>,
    },
    #[serde(rename = "workflow.get")]
    WorkflowGet { project_id: String },
    #[serde(rename = "workflow.change")]
    WorkflowChange(workflow::Change),
    #[serde(rename = "plan.create")]
    CreatePlan {
        request: planning::Goal,
        preview_hash: String,
    },
    #[serde(rename = "plan.list")]
    Plans {
        project_id: String,
        cursor: Option<String>,
    },
    #[serde(rename = "plan.get")]
    GetPlan(planning::Reference),
    #[serde(rename = "plan.quote")]
    QuotePlan {
        project_id: String,
        plan_id: String,
        node: String,
    },
    #[serde(rename = "plan.decide")]
    DecidePlan(planning::Decision),
    #[serde(rename = "org.snapshot")]
    Organization {},
    #[serde(rename = "org.change")]
    Organize(organization::Directive),
    #[serde(rename = "org.audit")]
    Oversight { before_seq: Option<i64> },
    #[serde(rename = "memory.list")]
    ListMemory {
        project_id: String,
        session_id: String,
        visibility: Option<memory::Visibility>,
        cursor: Option<String>,
    },
    #[serde(rename = "memory.configure")]
    ConfigureMemory {
        project_id: String,
        session_id: String,
        model_hash: String,
        idle_seconds: u64,
        confirm_company: bool,
    },
    #[serde(rename = "memory.publish")]
    Publish(memory::Publication),
    #[serde(rename = "memory.revoke")]
    RevokeMemory {
        project_id: String,
        session_id: String,
        source_id: String,
    },
    #[serde(rename = "memory.get")]
    GetMemory {
        project_id: String,
        session_id: String,
        source_id: String,
    },
    #[serde(rename = "memory.index_status")]
    IndexStatus {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "memory.reindex")]
    Reindex {
        project_id: String,
        session_id: String,
        model_hash: String,
    },
    #[serde(rename = "memory.search")]
    Search(memory::Search),
    #[serde(rename = "mcp.register")]
    McpRegister(mcp::Registration),
    #[serde(rename = "mcp.disable")]
    McpDisable {
        project_id: String,
        session_id: String,
        mcp_id: String,
    },
    #[serde(rename = "mcp.list")]
    McpList {
        project_id: String,
        session_id: String,
        cursor: Option<String>,
    },
    #[serde(rename = "mcp.describe")]
    McpDescribe { mcp_id: String },
    #[serde(rename = "skill.install")]
    SkillInstall { markdown: String },
    #[serde(rename = "skill.catalog")]
    SkillCatalog {
        query: Option<String>,
        cursor: Option<String>,
    },
    #[serde(rename = "skill.disable")]
    SkillDisable { skill_id: String },
    #[serde(rename = "skill.bind")]
    SkillBind(skills::Binding),
    #[serde(rename = "skill.unbind")]
    SkillUnbind {
        project_id: String,
        session_id: String,
        binding_id: String,
    },
    #[serde(rename = "skill.list")]
    SkillList {
        project_id: String,
        session_id: String,
        query: Option<String>,
        cursor: Option<String>,
    },
    #[serde(rename = "skill.load")]
    SkillLoad {
        project_id: String,
        session_id: String,
        binding_id: String,
        max_bytes: usize,
    },
    #[serde(rename = "skill.history")]
    SkillHistory {
        skill_id: String,
        before_seq: Option<i64>,
    },
    #[serde(rename = "tool.grant")]
    ToolGrant(tools::Grant),
    #[serde(rename = "tool.revoke")]
    ToolRevoke {
        project_id: String,
        session_id: String,
        grant_id: String,
    },
    #[serde(rename = "tool.list")]
    ToolList {
        project_id: String,
        session_id: String,
        cursor: Option<String>,
    },
    #[serde(rename = "tool.history")]
    ToolHistory {
        project_id: String,
        session_id: String,
        before_seq: Option<i64>,
    },
    #[serde(rename = "tool.invoke")]
    ToolInvoke(tools::Call),
    #[serde(rename = "profile.create")]
    CreateProfile {
        kind: String,
        endpoint: String,
        model: String,
        limits: profile::Limits,
    },
    #[serde(rename = "profile.list")]
    Profiles {
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "profile.get")]
    Profile { profile_id: String },
    #[serde(rename = "profile.check")]
    CheckKey { profile_id: String },
    #[serde(rename = "profile.disable")]
    DisableProfile { profile_id: String },

    #[serde(rename = "system.status")]
    Status {},
    #[serde(rename = "usage.resolve")]
    Resolve {
        run_id: String,
        actual_usd_micro: i64,
        evidence_ref: String,
    },
    #[serde(rename = "run.estimate")]
    Estimate {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<context::Policy>,
        project_id: String,
        session_id: String,
        profile_id: String,
        prompt: String,
        max_output_tokens: u32,
    },
    #[serde(rename = "system.resume")]
    Resume { reason: String },
    #[serde(rename = "system.pause")]
    Pause { reason: String },
    #[serde(rename = "limits.set")]
    Limits {
        period: String,
        limit_usd_micro: u64,
        max_active: u8,
        #[serde(
            default,
            deserialize_with = "cap",
            skip_serializing_if = "Option::is_none"
        )]
        cpu_percent: Option<Option<i32>>,
        #[serde(
            default,
            deserialize_with = "cap",
            skip_serializing_if = "Option::is_none"
        )]
        ram_mib: Option<Option<i32>>,
        #[serde(
            default,
            deserialize_with = "cap",
            skip_serializing_if = "Option::is_none"
        )]
        gpu_percent: Option<Option<i32>>,
    },
    #[serde(rename = "run.start")]
    Start {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<context::Policy>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approval: Option<String>,
        project_id: String,
        session_id: String,
        profile_id: String,
        prompt: String,
        max_output_tokens: u32,
    },
    #[serde(rename = "run.cancel")]
    Cancel { project_id: String, run_id: String },
    #[serde(rename = "run.get")]
    Get { project_id: String, run_id: String },
    #[serde(rename = "run.source")]
    Source {
        project_id: String,
        run_id: String,
        source_run_id: String,
        field: String,
        offset: usize,
    },
    #[serde(rename = "run.read")]
    Read {
        project_id: String,
        run_id: String,
        field: String,
        offset: usize,
    },
    #[serde(rename = "run.list")]
    Runs {
        project_id: String,
        session_id: String,
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "events.subscribe")]
    Subscribe {
        project_id: String,
        run_id: String,
        after_seq: u64,
    },
    #[serde(rename = "project.create")]
    ProjectCreate { name: String },
    #[serde(rename = "project.archive")]
    ProjectArchive { project_id: String },
    #[serde(rename = "project.list")]
    ProjectList {
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "session.create")]
    SessionCreate { project_id: String },
    #[serde(rename = "session.get")]
    SessionGet {
        project_id: String,
        session_id: String,
    },
    #[serde(rename = "session.list")]
    SessionList {
        project_id: String,
        cursor: Option<String>,
        limit: Option<u16>,
    },
}

impl Operation {
    pub fn event(&self) -> Option<&'static str> {
        match self {
            Self::Compare(_) => Some("autonomy.opened"),
            Self::Branch(_) => Some("experiment.created"),
            Self::Trial { .. } => Some("experiment.queued"),
            Self::Release { .. } => Some("experiment.decided"),
            Self::Learn(_) => Some("learning.decided"),
            Self::Assess(_) => Some("learning.assessed"),
            Self::Evaluate(_) => Some("performance.reviewed"),
            Self::Refer(_) => Some("performance.referred"),
            Self::Coach(_) => Some("training.changed"),
            Self::UseTraining { .. } => Some("training.used"),
            Self::ReviewResearch(_) => Some("research.changed"),
            Self::UseAsset(_) => Some("research.used"),
            Self::Intervene(_) => Some("oversight.changed"),
            Self::LaunchDevelopment { .. } => Some("build.launched"),
            Self::CancelDevelopment { .. } => Some("build.cancelled"),
            Self::CheckProduct(_) | Self::CheckOrders(_) => Some("build.checked"),
            Self::BuildProject(_) => Some("build.checked"),
            Self::RestoreWorkspace { .. } => Some("workspace.restored"),
            Self::ReleaseOpen { .. } => Some("build.release_opened"),
            Self::ReleaseAction(_) => Some("build.release_action"),
            Self::OfficialChange(_) => Some("official.changed"),
            Self::InfraApply { .. } => Some("build.infra_requested"),
            Self::CloudConvene(_) => Some("build.cloud_meeting"),
            Self::CloudApprove(_) => Some("workspace.deployment_confirmed"),
            Self::CloudRecord(_) => Some("build.cloud_recorded"),
            Self::ConfirmDeployment(_) => Some("workspace.deployment_confirmed"),
            Self::AgentCall(_) => Some("agent.called"),
            Self::RoleAttach { .. } => Some("role.attached"),
            Self::RoleDetach { .. } => Some("role.detached"),
            Self::LocalAssign(_) => Some("local.assigned"),
            Self::LocalTell(_) => Some("local.told"),
            Self::LocalReturn(_) => Some("local.returned"),
            Self::LocalRemember { .. } => Some("local.remembered"),
            Self::LocalLink { .. } => Some("local.linked"),
            Self::LocalCreate { .. } => Some("local.created"),
            Self::LocalUnlink { .. } => Some("local.unlinked"),
            Self::LocalOpen { .. } => Some("local.opened"),
            Self::LocalClose { .. } => Some("local.closed"),
            Self::SaveFile(_) => Some("workspace.saved"),
            Self::StartEdit { .. } => Some("workspace.started"),
            Self::StageEdit(_) => Some("workspace.staged"),
            Self::IntegrateEdit(_) => Some("workspace.integrated"),
            Self::RejectEdit(_) => Some("workspace.rejected"),
            Self::Discuss { .. } => Some("collab.discussed"),
            Self::OpenRoom(_) => Some("collab.opened"),
            Self::SendTurn { .. } => Some("collab.sent"),
            Self::Collect { .. } => Some("collab.collected"),
            Self::RoomDecision(_) => Some("collab.decided"),
            Self::CompleteRoom { .. } => Some("collab.completed"),
            Self::Appeal { .. } => Some("appeal.filed"),
            Self::Ruling { .. } => Some("appeal.resolved"),
            Self::SetGovernance(_) => Some("governance.changed"),
            Self::SetRouting(_) => Some("routing.changed"),
            Self::SetGoal(_) => Some("management.goal"),
            Self::SetStrategy(_) => Some("management.strategy"),
            Self::InspectProject { .. } => Some("management.requested"),
            Self::ManagementDecision(_) => Some("management.decided"),
            Self::Prioritize(_) => Some("operations.changed"),
            Self::Transfer(_) => Some("operations.transferred"),
            Self::WorkflowQuotes { .. } => Some("workflow.quoted"),
            Self::WorkflowStart(_) => Some("workflow.started"),
            Self::WorkflowSubmit(_) => Some("workflow.submitted"),
            Self::WorkflowChange(_) => Some("workflow.changed"),
            Self::CreatePlan { .. } => Some("plan.created"),
            Self::DecidePlan(_) => Some("plan.decided"),
            Self::Organize(_) => Some("org.changed"),
            Self::ConfigureMemory { .. } => Some("memory.configured"),
            Self::Reindex { .. } => Some("memory.reindex_requested"),
            Self::Publish(_) => Some("memory.published"),
            Self::RevokeMemory { .. } => Some("memory.revoked"),
            Self::McpRegister(_) => Some("tool.mcp.registered"),
            Self::McpDisable { .. } => Some("tool.mcp.disabled"),
            Self::SkillInstall { .. } => Some("skill.installed"),
            Self::SkillBind(_) => Some("skill.bound"),
            Self::SkillUnbind { .. } => Some("skill.unbound"),
            Self::SkillDisable { .. } => Some("skill.disabled"),
            Self::SkillLoad { .. } => Some("skill.loaded"),
            Self::ToolGrant(_) => Some("tool.granted"),
            Self::ToolRevoke { .. } => Some("tool.revoked"),
            Self::ToolInvoke(_) => Some("tool.completed"),
            Self::CreateProfile { .. } => Some("profile.created"),
            Self::DisableProfile { .. } => Some("profile.disabled"),
            Self::Resolve { .. } => Some("usage.resolved"),
            Self::Start { .. } => Some("run.accepted"),
            Self::Cancel { .. } => Some("run.cancel_requested"),
            Self::Resume { .. } => Some("system.resumed"),
            Self::Pause { .. } => Some("system.paused"),
            Self::Limits { .. } => Some("limits.changed"),
            Self::ProjectCreate { .. } => Some("project.created"),
            Self::ProjectArchive { .. } => Some("project.archived"),
            Self::SessionCreate { .. } => Some("session.created"),
            _ => None,
        }
    }
}
