//! Test a bounded, in-memory project before publishing one Git tree.
//! Expected values stay in Core. The child receives only declared modules and inputs.
mod frontend;
pub(super) mod web;
use super::{Failure, Store, product, sha256, workspace};
use crate::sandbox;
use Failure::Rejected;
use arch_runtime::{
    Operation,
    bundle::{ProjectBuild, Restore},
    workspace::{MAX_FILES, Task, path_ok, resolved, text_ok},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tokio_postgres::Transaction;

pub(super) const SUITE: &str = "python-json-v1";
const STALE: Failure = Rejected("workspace_stale");
const MANIFEST: Failure = Rejected("invalid_manifest");
const DENIED: Failure = Rejected("workspace_denied");
const INVALID: Failure = Rejected("invalid_request");

pub(super) async fn current(tx: &Transaction<'_>, p: &str, head: &str) -> Result<(), Failure> {
    if workspace::head(tx, p, true).await? != head {
        return Err(STALE);
    }
    if tx
        .query_opt(
            "SELECT FROM operations_current WHERE project_id=$1 AND suspended",
            &[&p],
        )
        .await?
        .is_some()
    {
        return Err(Rejected("project_suspended"));
    }
    if tx
        .query_opt(
            "SELECT FROM dev_batch WHERE project_id=$1 AND state IN ('running','failed')",
            &[&p],
        )
        .await?
        .is_some()
    {
        return Err(Rejected("development_active"));
    }
    Ok(())
}

pub(super) async fn restore(
    tx: &Transaction<'_>,
    root: &Path,
    d: &Restore,
    approval: Option<&str>,
) -> Result<Value, Failure> {
    let p = &d.project_id;
    current(tx, p, &d.head).await?;
    if d.head == d.target || d.head.is_empty() {
        return Err(INVALID);
    }
    tx.query_opt(
        "SELECT FROM ws_version WHERE project_id=$1 AND oid=$2 AND kind<>'agent'",
        &[p, &d.target],
    )
    .await?
    .ok_or(DENIED)?;
    let repo = workspace::repo(tx, root, p, false).await?;
    let before = repo.inventory(&d.head).await?;
    let after = repo.inventory(&d.target).await?;
    let mut changes = BTreeMap::new();
    for path in before.keys().chain(after.keys()) {
        let action = match (before.get(path), after.get(path)) {
            (None, Some(_)) => "add",
            (Some(_), None) => "remove",
            (a, b) if a != b => "modify",
            _ => continue,
        };
        changes.insert(path, action);
    }
    if changes.is_empty() {
        return Err(Rejected("unchanged"));
    }
    let hash = sha256(json!([d, changes]).to_string().as_bytes());
    let Some(token) = approval else {
        return Ok(json!({"request":d,"approval":hash,"changes":changes}));
    };
    if token != hash {
        return Err(Rejected("approval_required"));
    }
    let (oid, branch) = repo
        .restore_tree(&workspace::uid(tx).await?, &d.head, &d.target)
        .await?;
    let path = after
        .keys()
        .find(|path| changes.contains_key(*path))
        .or_else(|| after.keys().next())
        .ok_or(DENIED)?;
    tx.execute(
        "INSERT INTO ws_version(project_id,oid,branch,path,kind) VALUES($1,$2,$3,$4,'save')",
        &[p, &oid, &branch, &path],
    )
    .await?;
    Ok(
        json!({"project_id":p,"oid":oid,"target":d.target,"previous":d.head,"count":changes.len(),"approval":hash}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    runtime: String,
    entry: String,
    modules: Vec<String>,
    dependencies: Vec<Dependency>,
    tests: Vec<Example>,
    web: Option<Web>,
    style: Option<String>,
    #[serde(default)]
    npm: BTreeMap<String, String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dependency {
    path: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    name: String,
    input: Value,
    expected: Value,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Web {
    title: String,
    description: String,
    submit: String,
    highlight: Option<String>,
    fields: Vec<Field>,
}
#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Field {
    key: String,
    label: String,
    value: Value,
}
impl Web {
    fn valid(&self) -> bool {
        let label = |s: &str| !s.trim().is_empty() && s.len() <= 240 && text_ok(s).is_ok();
        let mut keys = BTreeSet::new();
        label(&self.title)
            && label(&self.description)
            && label(&self.submit)
            && self.highlight.as_deref().is_none_or(label)
            && (1..=12).contains(&self.fields.len())
            && self.fields.iter().all(|f| {
                label(&f.label)
                    && f.key.len() <= 48
                    && f.key.starts_with(|c: char| c.is_ascii_alphabetic())
                    && f.key
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    && keys.insert(&f.key)
                    && (f.value.is_number()
                        || f.value
                            .as_str()
                            .is_some_and(|v| v.len() <= 256 && text_ok(v).is_ok()))
            })
    }
}

fn module_name(path: &str) -> Result<&str, Failure> {
    let name = path
        .rsplit('/')
        .next()
        .and_then(|s| s.rsplit_once('.').map(|v| v.0))
        .ok_or(MANIFEST)?;
    if !path_ok(path)
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || name.len() > 64
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(MANIFEST);
    }
    Ok(name)
}

impl Manifest {
    fn parse(text: &str) -> Result<Self, Failure> {
        let m: Self = serde_json::from_str(text).map_err(|_| MANIFEST)?;
        m.check_frontend()?;
        let mut names = BTreeSet::new();
        let extension = match m.runtime.as_str() {
            frontend::ENGINE => ".tsx",
            SUITE => ".py",
            "node-json-v1" => ".js",
            "typescript-json-v1" => ".ts",
            _ => return Err(MANIFEST),
        };
        if m.web.as_ref().is_some_and(|w| !w.valid())
            || !(1..=16).contains(&m.tests.len())
            || m.modules.is_empty()
            || m.modules.len() + m.dependencies.len() > 24
            || m.tests.iter().any(|t| {
                t.name.trim().is_empty()
                    || t.name.len() > 96
                    || text_ok(&t.name).is_err()
                    || !names.insert(&t.name)
            })
        {
            return Err(MANIFEST);
        }
        let mut seen = BTreeSet::new();
        for path in &m.modules {
            if !(path.ends_with(extension)
                || m.runtime == frontend::ENGINE && path.ends_with(".ts"))
                || path.starts_with("vendor/")
                || !seen.insert(module_name(path)?)
            {
                return Err(MANIFEST);
            }
        }
        if !seen.contains(m.entry.as_str()) {
            return Err(MANIFEST);
        }
        for dep in &m.dependencies {
            if !dep.path.ends_with(extension)
                || !dep.path.starts_with("vendor/")
                || !seen.insert(module_name(&dep.path)?)
            {
                return Err(MANIFEST);
            }
        }
        Ok(m)
    }
}

struct Bundle {
    manifest: Manifest,
    css: String,
    modules: Vec<Value>,
    digest: String,
    parents: Vec<String>,
}
async fn proposals(
    tx: &Transaction<'_>,
    root: &Path,
    d: &ProjectBuild,
) -> Result<Vec<String>, Failure> {
    let mut parents = Vec::new();
    for c in &d.changes {
        if let Some(proposal) = &c.proposal {
            if c.remove || c.path == "arch.json" || c.path.starts_with("vendor/") {
                return Err(DENIED);
            }
            let t = Task {
                project_id: d.project_id.clone(),
                task_id: proposal.task_id.clone(),
            };
            let review = workspace::review(tx, root, &t).await?;
            if review["path"] != c.path
                || review["review_hash"] != proposal.review_hash
                || review["head"] != d.head
            {
                return Err(STALE);
            }
            parents.push(review["proposal"].as_str().ok_or(STALE)?.to_owned());
        }
    }
    Ok(parents)
}

async fn prepare(tx: &Transaction<'_>, root: &Path, d: &ProjectBuild) -> Result<Bundle, Failure> {
    if d.changes.len() > 24 || d.changes.iter().map(|c| c.content.len()).sum::<usize>() > 131072 {
        return Err(Rejected("workspace_limit"));
    }
    let repo = if d.head.is_empty() {
        None
    } else {
        Some(workspace::repo(tx, root, &d.project_id, false).await?)
    };
    let mut paths = if let Some(r) = &repo {
        r.files(&d.head).await?.into_iter().collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };
    let mut patch = BTreeMap::new();
    for c in &d.changes {
        if !path_ok(&c.path) || patch.insert(&c.path, &c.content).is_some() {
            return Err(Rejected("workspace_path"));
        }
        text_ok(&c.content).map_err(Rejected)?;
        if !resolved(&c.content) {
            return Err(Rejected("merge_conflict"));
        }
        if paths.contains(&c.path) != c.original.is_some() {
            return Err(STALE);
        }
        if let Some(old) = &c.original
            && repo.as_ref().ok_or(STALE)?.read(&d.head, &c.path).await? != *old
        {
            return Err(STALE);
        }
        if c.remove {
            if !c.content.is_empty() || !paths.remove(&c.path) {
                return Err(INVALID);
            }
        } else {
            paths.insert(c.path.clone());
        }
    }
    if paths.len() > MAX_FILES
        || paths
            .iter()
            .any(|p| p.match_indices('/').any(|(i, _)| paths.contains(&p[..i])))
    {
        return Err(Rejected("workspace_path"));
    }
    let parents = proposals(tx, root, d).await?;
    let read = |path: &str| {
        let path = path.to_owned();
        let repo = repo.as_ref();
        let present = paths.contains(&path);
        let cached = patch.get(&path).map(|s| s.to_string());
        async move {
            if !present {
                return Err(Rejected("missing_module"));
            }
            if let Some(text) = cached {
                return Ok(text);
            }
            repo.ok_or(STALE)?.read(&d.head, &path).await
        }
    };
    let source = read("arch.json").await?;
    let manifest = Manifest::parse(&source)?;
    let mut modules = Vec::new();
    let css = if let Some(style) = &manifest.style {
        let css = read(style).await?;
        if !frontend::style_ok(&css) {
            return Err(Rejected("frontend_style"));
        }
        css
    } else {
        String::new()
    };
    let mut size = source.len() + css.len();
    let ordered: Vec<_> = manifest
        .modules
        .iter()
        .map(|p| (p, None))
        .chain(
            manifest
                .dependencies
                .iter()
                .map(|d| (&d.path, Some(&d.sha256))),
        )
        .collect();
    for (path, expected) in ordered {
        let body = read(path).await?;
        size += body.len();
        if size > 131072 {
            return Err(Rejected("workspace_limit"));
        }
        if expected.is_some_and(|hash| sha256(body.as_bytes()) != *hash) {
            return Err(Rejected("dependency_mismatch"));
        }
        modules.push(json!({"name":module_name(path)?,"source":body}));
    }
    let snapshot = if manifest.runtime == frontend::ENGINE {
        json!([source, modules, css])
    } else {
        json!([source, modules])
    };
    let digest = sha256(snapshot.to_string().as_bytes());
    Ok(Bundle {
        manifest,
        css,
        modules,
        digest,
        parents,
    })
}

impl Bundle {
    async fn execute(
        &self,
        input: &str,
        stop: tokio::sync::watch::Receiver<()>,
    ) -> Result<String, &'static str> {
        match self.manifest.runtime.as_str() {
            SUITE => sandbox::product(input, stop).await,
            "node-json-v1" => sandbox::node(input, "js", stop).await,
            "typescript-json-v1" => sandbox::node(input, "ts", stop).await,
            frontend::ENGINE => sandbox::node(input, "react", stop).await,
            _ => Err("sandbox_unavailable"),
        }
    }
    // Try a single, deterministic entry-point fix. Never alter the submitted
    // snapshot, vendor code or expected answers. The Owner reviews a new draft.
    async fn diagnose(&self, stop: tokio::sync::watch::Receiver<()>) -> Option<Value> {
        let index = self
            .modules
            .iter()
            .position(|m| m["name"] == self.manifest.entry)?;
        let source = self.modules[index]["source"].as_str()?;
        let fixes: &[(&str, &str)] = if self.frontend() {
            &[("export function App(", "export default function App(")]
        } else if self.manifest.runtime == SUITE {
            &[("def Run(", "def run("), ("def main(", "def run(")]
        } else {
            &[
                ("module.export.run", "module.exports.run"),
                ("exports.Run", "exports.run"),
                ("exports.main", "exports.run"),
            ]
        };
        let (from, to) = fixes.iter().find(|(from, _)| {
            source.matches(from).count() == 1 && source.lines().any(|l| l.starts_with(from))
        })?;
        let corrected = source.replacen(from, to, 1);
        text_ok(&corrected).ok()?;
        let mut request: Value = serde_json::from_str(&self.input(None).ok()?).ok()?;
        request["modules"][index]["source"] = json!(corrected);
        let input = request.to_string();
        if input.len() > 262144 {
            return None;
        }
        let ret = self.execute(&input, stop).await;
        (self.result(ret, false).ok()?["passed"] == true)
            .then(|| json!({"index":index,"from":from,"to":to,"verified":true}))
    }

    fn input(&self, preview: Option<Value>) -> Result<String, Failure> {
        let inputs: Vec<_> = match preview {
            Some(value) => vec![json!([value])],
            None => self
                .manifest
                .tests
                .iter()
                .map(|t| json!([t.input]))
                .collect(),
        };
        let request =
            json!({"modules":self.modules,"entry":self.manifest.entry,"inputs":inputs,"classes":self.manifest.npm.contains_key("clsx")}).to_string();
        if request.len() > 262144 {
            return Err(Rejected("workspace_limit"));
        }
        Ok(request)
    }

    fn result(
        &self,
        output: Result<String, &'static str>,
        preview: bool,
    ) -> Result<Value, Failure> {
        let fail = |code: &str| {
            if preview {
                Err(Rejected("preview_failed"))
            } else {
                Ok(json!({"passed":false,"error":code,"tests":[]}))
            }
        };
        let body = match output {
            Err(
                e @ ("frontend_unavailable"
                | "node_unavailable"
                | "sandbox_unavailable"
                | "worker_interrupted"),
            ) => {
                return Err(Rejected(e));
            }
            Err(e) => return fail(e),
            Ok(body) => body,
        };
        let Ok(data) = serde_json::from_str::<Value>(&body) else {
            return fail("invalid_output");
        };
        if let Some(e @ ("compile" | "runtime")) = data["error"].as_str() {
            let mut result = fail(e)?;
            result["line"] = json!(data["line"].as_u64().unwrap_or(0).min(32769));
            result["module"] = json!(
                self.modules
                    .iter()
                    .position(|m| m["name"] == data["module"])
            );
            return Ok(result);
        }
        let Some(values) = data["values"].as_array() else {
            return fail("invalid_output");
        };
        let visible = if self.frontend() {
            let Some(screens) = values
                .iter()
                .map(frontend::inspect)
                .collect::<Option<Vec<_>>>()
            else {
                return fail("frontend_tree");
            };
            Some(screens)
        } else {
            None
        };
        if preview {
            if values.len() != 1 || text_ok(&values[0].to_string()).is_err() {
                return fail("invalid_output");
            }
            if self.frontend() {
                return Ok(json!({"tree":values[0],"css":self.css,"sha256":self.digest}));
            }
            return Ok(json!({"value":values[0]}));
        }
        if values.len() != self.manifest.tests.len() {
            return fail("invalid_output");
        }
        let tests: Vec<_> = self
            .manifest
            .tests
            .iter()
            .zip(values)
            .enumerate()
            .map(|(i, (test, value))| {
                let passed = match &visible {
                    Some(screens) => test
                        .expected
                        .as_str()
                        .is_some_and(|s| screens[i].contains(s)),
                    None => test.expected == *value,
                };
                json!({"index":i,"name":format!("案例 {}",i+1),"passed":passed})
            })
            .collect();
        Ok(json!({"passed":tests.iter().all(|t|t["passed"]==true),"tests":tests}))
    }
}

async fn publish(
    tx: &Transaction<'_>,
    root: &Path,
    d: &ProjectBuild,
    parents: &[String],
) -> Result<String, Failure> {
    let p = &d.project_id;
    let repo = workspace::repo(tx, root, p, d.head.is_empty()).await?;
    let id = workspace::uid(tx).await?;
    let edits = d
        .changes
        .iter()
        .filter(|c| c.remove)
        .chain(d.changes.iter().filter(|c| !c.remove));
    let tree = repo
        .write_tree(
            &id,
            &d.head,
            edits
                .map(|c| (c.path.as_str(), (!c.remove).then_some(c.content.as_str())))
                .collect::<Vec<_>>(),
        )
        .await?;
    let (oid, branch) = repo
        .publish_tree(
            &id,
            &d.head,
            &tree,
            "project",
            parents.iter().map(String::as_str),
        )
        .await?;
    let kind = if parents.is_empty() {
        "save"
    } else {
        "integrate"
    };
    tx.execute(
        "INSERT INTO ws_version(project_id,oid,branch,path,kind) VALUES($1,$2,$3,'arch.json',$4)",
        &[p, &oid, &branch, &kind],
    )
    .await?;
    for change in &d.changes {
        let Some(proposal) = &change.proposal else {
            continue;
        };
        tx.execute(
            "INSERT INTO ws_inclusion VALUES($1,$2,$3)",
            &[&proposal.task_id, p, &oid],
        )
        .await?;
    }
    Ok(oid)
}

async fn check_preview(
    tx: &Transaction<'_>,
    d: &ProjectBuild,
    report: &str,
    digest: &str,
) -> Result<(), Failure> {
    tx.query_opt("SELECT FROM product_check c WHERE project_id=$1 AND oid=$2 AND id=$3 AND recipe='project'
        AND report->>'suite' IN ($4,'node-json-v1','typescript-json-v1') AND report->>'passed'='true' AND report->>'sha256'=$5
        AND NOT EXISTS(SELECT FROM product_check f WHERE f.project_id=c.project_id AND f.recipe=c.recipe AND f.seq>c.seq)",
        &[&d.project_id,&d.head,&report,&SUITE,&digest]).await?.ok_or(Rejected("build_required"))?;
    Ok(())
}

impl Store {
    pub(super) async fn bundle(&self, id: &str, op: Operation) -> Result<Value, Failure> {
        // Cap the optional retry including time already spent reading the
        // workspace. Reserve 600 ms of the IPC deadline for rechecks and commit.
        let repair_deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(2400);
        let hash = sha256(&serde_json::to_vec(&op).map_err(|_| INVALID)?);
        let draft = matches!(op, Operation::PreviewFrontend { .. });
        let (d, preview) = match op {
            Operation::PreviewFrontend { build, actions } => {
                if build.plan.is_some()
                    || actions.len() > 32
                    || !actions.iter().all(|s| frontend::action(s))
                {
                    return Err(INVALID);
                }
                (build, Some((String::new(), json!(actions))))
            }
            Operation::BuildProject(d) => (d, None),
            Operation::RunProject(r) => {
                text_ok(&r.input).map_err(Rejected)?;
                if r.input.len() > 8192 {
                    return Err(INVALID);
                }
                let input = serde_json::from_str::<Value>(&r.input).map_err(|_| INVALID)?;
                (
                    ProjectBuild {
                        project_id: r.project_id,
                        head: r.head,
                        changes: vec![],
                        plan: None,
                    },
                    Some((r.report_id, input)),
                )
            }
            _ => return Err(INVALID),
        };
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if preview.is_none() {
            if let Some(row) = tx
                .query_opt(
                    "SELECT request_hash,result_json FROM receipt WHERE request_id=$1",
                    &[&id],
                )
                .await?
            {
                if row.get::<_, &str>(0) != hash {
                    return Err(Rejected("id_conflict"));
                }
                return Ok(row.get(1));
            }
            if tx
                .query_opt("SELECT FROM tool_pending WHERE request_id=$1", &[&id])
                .await?
                .is_some()
            {
                return Err(Rejected("id_conflict"));
            }
        }
        let _slot = self.product_slot.try_lock().map_err(|_| Rejected("busy"))?;
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if !self.research_slot_available(&tx).await? {
            return Err(Rejected("busy"));
        }
        let p = &d.project_id;
        current(&tx, p, &d.head).await?;
        product::check_plan(&tx, p, d.plan.as_ref(), true).await?;
        let target = super::deployment::required(&tx, p).await?.0;
        let bundle = prepare(&tx, &self.root, &d).await?;
        if preview.is_some() && draft != bundle.frontend() {
            return Err(INVALID);
        }
        if !draft && let Some((report, _)) = &preview {
            check_preview(&tx, &d, report, &bundle.digest).await?
        }
        let input = bundle.input(preview.as_ref().map(|(_, v)| v.clone()))?;
        let stop = self.stop_product.subscribe();
        tx.commit().await?;
        drop(client);
        let start = std::time::Instant::now();
        let output = bundle.execute(&input, stop.clone()).await;
        let mut report = bundle.result(output, preview.is_some())?;
        if preview.is_none()
            && report["error"] == "runtime"
            && !stop.has_changed().unwrap_or(true)
            && let Ok(Some(repair)) =
                tokio::time::timeout_at(repair_deadline, bundle.diagnose(stop.clone())).await
        {
            report["repair"] = repair;
        }
        let elapsed = start.elapsed().as_millis() as u64;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if stop.has_changed().unwrap_or(true) || !self.research_slot_available(&tx).await? {
            return Err(Rejected("worker_interrupted"));
        }
        current(&tx, p, &d.head).await?;
        if super::deployment::required(&tx, p).await?.0 != target {
            return Err(STALE);
        }
        if let Some((report_id, _)) = preview {
            if !draft {
                check_preview(&tx, &d, &report_id, &bundle.digest).await?;
            } else if proposals(&tx, &self.root, &d).await? != bundle.parents {
                return Err(STALE);
            }
            return Ok(report);
        }
        if tx.query_opt(
            "SELECT FROM receipt WHERE request_id=$1 UNION ALL SELECT FROM tool_pending WHERE request_id=$1",
            &[&id],
        ).await?.is_some(){
            return Err(Rejected("id_conflict"));
        }
        let reworks = product::check_plan(&tx, p, d.plan.as_ref(), true).await?;
        if proposals(&tx, &self.root, &d).await? != bundle.parents {
            return Err(STALE);
        }
        let plan = d.plan.as_ref().map(|p| p.plan_id.as_str());
        let applied = !d.changes.is_empty() && report["passed"] == true;
        let oid = if applied {
            publish(&tx, &self.root, &d, &bundle.parents).await?
        } else {
            d.head.clone()
        };
        let attempts: Vec<_> = d
            .changes
            .iter()
            .filter_map(|c| c.proposal.as_ref().map(|a| &a.task_id))
            .collect();
        let Value::Object(metadata) = json!({
            "project_id":p,"oid":oid,"base":d.head,"plan_id":plan,
            "recipe":"project","suite":bundle.manifest.runtime,"sha256":bundle.digest,"elapsed_ms":elapsed,
            "modules":bundle.manifest.modules.len(),"dependencies":bundle.manifest.dependencies.len()+bundle.manifest.npm.len(),
            "applied":applied,"changes":d.changes.len(),"tasks":attempts
        }) else {
            return Err(INVALID);
        };
        report.as_object_mut().ok_or(INVALID)?.extend(metadata);
        // A failed unpublished candidate must not certify or invalidate the current tree.
        if d.changes.is_empty() || applied {
            report = product::save_report(&tx, p, &oid, "project", plan, reworks, report).await?;
            if let Some(plan) = plan {
                tx.execute(
                    "UPDATE work_plan SET revision=revision+1 WHERE id=$1",
                    &[&plan],
                )
                .await?;
            }
        }
        tx.execute(
            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
            &[&id, &hash, &report],
        )
        .await?;
        tx.query_one(
            "SELECT append_event('build.checked',$1)",
            &[&json!({"request_id":id,"result":report})],
        )
        .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(report)
    }
}

#[test]
fn manifest_rejects_ambiguous_or_external_modules() {
    let sample = include_str!("../../../../examples/quote/arch.json");
    assert!(Manifest::parse(sample).is_ok());
    for path in [
        "other/main.py",
        "../outside.py",
        "/tmp/test.py",
        "vendor/lib.py",
        "src/a.b.py",
        "src/__init__.py",
    ] {
        assert!(Manifest::parse(&sample.replace("src/pricing.py", path)).is_err());
    }
    assert!(Manifest::parse(&sample.replace("python-json-v1", "shell")).is_err());
}

#[test]
fn web_manifest_locks_language_and_form_schema() {
    let sample = include_str!("../../../../examples/web/arch.json");
    assert!(Manifest::parse(sample).is_ok());
    for (before, after) in [
        ("main.ts", "main.js"),
        ("delivery.ts", "delivery.py"),
        ("quantity", "price"),
        ("price", "__proto__"),
        ("320", "false"),
        (
            "\"submit\":",
            "\"action\":\"https://example.invalid\",\"submit\":",
        ),
    ] {
        let changed = sample.replacen(before, after, 1);
        assert!(Manifest::parse(&changed).is_err(), "{after}");
    }
}
