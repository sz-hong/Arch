//! Links an Owner folder and prepares isolated clones for external agents.
//! Arch only reads the Owner folder. A clone shares no objects, refs, config or hooks with it.
use super::{Failure, Store, git::Repo, sha256};
use Failure::Rejected;
use arch_runtime::Operation;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio_postgres::Transaction;

const FAILED: Failure = Rejected("repo_failed");
const MAX_OPEN: i64 = 8;
/// Local calls must finish inside the IPC deadline.
const QUICK: Duration = Duration::from_millis(1200);
const COPY: Duration = Duration::from_secs(1800);

/// `None` means Git ran and refused.
async fn git(dir: &Path, args: &[&str], limit: Duration) -> Result<Option<String>, Failure> {
    let out = Repo::command()?
        .current_dir(dir)
        .kill_on_drop(true)
        // Even `git status` may otherwise rewrite the Owner's index.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["-c", "core.longpaths=true"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let out = tokio::time::timeout(limit, out)
        .await
        .map_err(|_| Rejected("repo_timeout"))?
        .map_err(|_| FAILED)?;
    if !out.status.success() {
        return Ok(None);
    }
    String::from_utf8(out.stdout).map(Some).map_err(|_| FAILED)
}

/// Git and Studio cannot use the `\\?\` form that Windows returns.
fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows)
        && let Some(s) = path.to_str()
        && let Some(s) = s.strip_prefix(r"\\?\")
    {
        return match s.strip_prefix(r"UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None => PathBuf::from(s),
        };
    }
    path
}

fn folder(path: &str) -> Result<PathBuf, Failure> {
    let path = Path::new(path.trim());
    if !path.is_absolute() {
        return Err(Rejected("repo_path"));
    }
    let path = plain(fs::canonicalize(path).map_err(|_| Rejected("repo_missing"))?);
    if !path.is_dir() {
        return Err(Rejected("repo_missing"));
    }
    if path.to_str().is_none() {
        return Err(Rejected("repo_path"));
    }
    Ok(path)
}

struct Source {
    branch: String,
    head: String,
    subject: String,
}

async fn inspect(path: &Path) -> Result<Source, Failure> {
    let top = git(path, &["rev-parse", "--show-toplevel"], QUICK)
        .await?
        .ok_or(Rejected("repo_not_git"))?;
    let top = fs::canonicalize(top.trim_end_matches(['\r', '\n'])).map_err(|_| FAILED)?;
    if plain(top) != path {
        return Err(Rejected("repo_not_root"));
    }
    let branch = git(path, &["symbolic-ref", "--short", "HEAD"], QUICK)
        .await?
        .ok_or(Rejected("repo_detached"))?;
    let log = git(path, &["log", "-1", "--format=%H%n%s"], QUICK)
        .await?
        .ok_or(Rejected("repo_empty"))?;
    let (head, subject) = log.split_once('\n').ok_or(FAILED)?;
    Ok(Source {
        branch: branch.trim().to_owned(),
        head: head.trim().to_owned(),
        subject: subject.trim().chars().take(200).collect(),
    })
}

/// Uncommitted work never reaches a clone, so Studio shows how much is left out.
async fn uncommitted(path: &Path) -> Option<usize> {
    let args = ["status", "--porcelain", "-z", "--no-renames"];
    let out = git(path, &args, QUICK).await.ok()??;
    Some(out.split_terminator('\0').count())
}

fn notes(path: &Path) -> Vec<&'static str> {
    let mut notes = vec![];
    if path.join(".gitmodules").is_file() {
        notes.push("submodules");
    }
    if fs::read_to_string(path.join(".gitattributes")).is_ok_and(|s| s.contains("filter=lfs")) {
        notes.push("lfs");
    }
    notes
}

fn name_ok(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    (1..=100).contains(&name.chars().count())
        && name.trim() == name
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        // Windows reserves these names in every folder.
        && !["CON", "PRN", "AUX", "NUL"]
            .iter()
            .any(|s| s.eq_ignore_ascii_case(stem))
        && !(stem.len() == 4
            && stem.is_ascii()
            && ["COM", "LPT"].iter().any(|s| s.eq_ignore_ascii_case(&stem[..3]))
            && stem.as_bytes()[3].is_ascii_digit())
}

async fn create(parent: &Path, name: &str) -> Result<PathBuf, Failure> {
    let path = parent.join(name);
    fs::create_dir(&path).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => Rejected("repo_exists"),
        io::ErrorKind::PermissionDenied => Rejected("repo_denied"),
        _ => FAILED,
    })?;
    let done = async {
        let init = ["init", "--template=", "--initial-branch=main"];
        git(&path, &init, QUICK).await?.ok_or(FAILED)?;
        let commit = ["commit", "--allow-empty", "--quiet", "-m", "建立專案"];
        git(&path, &commit, QUICK).await?.ok_or(FAILED)?;
        Ok(())
    }
    .await;
    if let Err(error) = done {
        let _ = fs::remove_dir_all(&path); // Created above, so nothing of the Owner's is inside.
        return Err(error);
    }
    Ok(plain(fs::canonicalize(&path).map_err(|_| FAILED)?))
}

async fn copy(source: &Path, target: &Path, from: &str, branch: &str) -> Result<String, Failure> {
    let parent = target.parent().ok_or(FAILED)?;
    let (source, folder) = (
        source.to_str().ok_or(FAILED)?,
        target.to_str().ok_or(FAILED)?,
    );
    // --no-local transfers only reachable history instead of copying the object store.
    let clone = [
        "clone",
        "--quiet",
        "--no-local",
        "--single-branch",
        "--template=",
        &format!("--branch={from}"),
        "--",
        source,
        folder,
    ];
    git(parent, &clone, COPY).await?.ok_or(FAILED)?;
    // Without a remote, a stray push cannot reach the Owner folder.
    for args in [
        &["remote", "remove", "origin"][..],
        &["switch", "--quiet", "-c", branch],
    ] {
        git(target, args, COPY).await?.ok_or(FAILED)?;
    }
    let head = git(target, &["rev-parse", "HEAD"], COPY).await?;
    Ok(head.ok_or(FAILED)?.trim().to_owned())
}

/// Clones of a stopped Core are incomplete. A half-deleted one can be closed again.
pub(super) async fn interrupt(tx: &Transaction<'_>) -> Result<(), tokio_postgres::Error> {
    tx.batch_execute(
        "UPDATE local_workspace SET state='failed',error='interrupted'
         WHERE state IN ('preparing','closing')",
    )
    .await
}

pub(super) async fn previous(
    tx: &Transaction<'_>,
    id: &str,
    hash: &str,
) -> Result<Option<Value>, Failure> {
    tx.query_one(
        "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
        &[&id],
    )
    .await?;
    if tx
        .query_opt("SELECT FROM tool_pending WHERE request_id=$1", &[&id])
        .await?
        .is_some()
    {
        return Err(Rejected("id_conflict"));
    }
    let row = tx
        .query_opt(
            "SELECT request_hash,result_json FROM receipt WHERE request_id=$1",
            &[&id],
        )
        .await?;
    match row {
        Some(row) if row.get::<_, &str>(0) != hash => Err(Rejected("id_conflict")),
        row => Ok(row.map(|r| r.get(1))),
    }
}

async fn linked(tx: &Transaction<'_>, project: &str) -> Result<Option<PathBuf>, Failure> {
    Ok(tx
        .query_opt(
            "SELECT path FROM local_repo WHERE project_id=$1",
            &[&project],
        )
        .await?
        .map(|r| PathBuf::from(r.get::<_, &str>(0))))
}

async fn writable(tx: &Transaction<'_>, project: &str) -> Result<(), Failure> {
    tx.query_opt(
        "SELECT FROM project WHERE id=$1 AND archived_at IS NULL FOR UPDATE",
        &[&project],
    )
    .await?
    .ok_or(Rejected("not_found"))?;
    Ok(())
}

impl Store {
    /// Kept beside the company data, which holds the database and its password.
    fn workspaces(&self) -> Result<PathBuf, Failure> {
        let mut name = self.root.file_name().ok_or(FAILED)?.to_owned();
        name.push("-workspaces");
        Ok(self.root.with_file_name(name))
    }

    pub(super) async fn local_project(
        self: &Arc<Self>,
        id: &str,
        op: Operation,
    ) -> Result<Value, Failure> {
        let Some(kind) = op.event() else {
            let Operation::LocalStatus { project_id } = op else {
                return Err(Rejected("invalid_request"));
            };
            return self.local_status(&project_id).await;
        };
        let hash = sha256(&serde_json::to_vec(&op).map_err(|_| Rejected("invalid_request"))?);
        let (Operation::LocalLink { project_id, .. }
        | Operation::LocalCreate { project_id, .. }
        | Operation::LocalUnlink { project_id }
        | Operation::LocalOpen { project_id, .. }
        | Operation::LocalClose { project_id, .. }) = &op
        else {
            return Err(Rejected("invalid_request"));
        };
        let project = project_id.clone();

        // Git never runs while the shared database connection is held.
        let current = {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            if let Some(result) = previous(&tx, id, &hash).await? {
                return Ok(result);
            }
            if !matches!(op, Operation::LocalClose { .. }) {
                writable(&tx, &project).await?;
            }
            linked(&tx, &project).await?
        };
        let mut made = None;
        let prepared = match &op {
            Operation::LocalLink { path, .. } => {
                if current.is_some() {
                    return Err(Rejected("repo_linked"));
                }
                let path = folder(path)?;
                let (root, copies) = (
                    folder(self.root.to_str().ok_or(FAILED)?)?,
                    self.workspaces()?,
                );
                if path.starts_with(&root) || root.starts_with(&path) || path.starts_with(copies) {
                    return Err(Rejected("repo_reserved"));
                }
                inspect(&path).await?;
                Some((path, None))
            }
            Operation::LocalCreate { parent, name, .. } => {
                if current.is_some() {
                    return Err(Rejected("repo_linked"));
                }
                if !name_ok(name) {
                    return Err(Rejected("repo_name"));
                }
                let (parent, root) = (folder(parent)?, folder(self.root.to_str().ok_or(FAILED)?)?);
                if parent.starts_with(&root) || parent.starts_with(self.workspaces()?) {
                    return Err(Rejected("repo_reserved"));
                }
                let path = create(&parent, name).await?;
                made = Some(path.clone());
                Some((path, None))
            }
            Operation::LocalOpen { title, .. } => {
                if !(1..=120).contains(&title.chars().count())
                    || title.trim() != title
                    || title.chars().any(char::is_control)
                {
                    return Err(Rejected("invalid_request"));
                }
                let path = current.ok_or(Rejected("repo_unlinked"))?;
                let source = inspect(&folder(path.to_str().ok_or(FAILED)?)?).await?;
                Some((path, Some(source)))
            }
            _ => None,
        };

        let saved = self.record(id, &hash, kind, &project, &op, prepared).await;
        if let (Err(_), Some(path)) = (&saved, made) {
            let _ = fs::remove_dir_all(path); // Created by this request and never shown.
        }
        let (result, job) = saved?;
        if let Some(job) = job {
            let store = self.clone();
            tokio::spawn(async move { store.finish_workspace(job).await });
        }
        self.changed.send_replace(());
        Ok(result)
    }

    async fn record(
        &self,
        id: &str,
        hash: &str,
        kind: &str,
        project: &str,
        op: &Operation,
        prepared: Option<(PathBuf, Option<Source>)>,
    ) -> Result<(Value, Option<Job>), Failure> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if previous(&tx, id, hash).await?.is_some() {
            return Err(Rejected("in_progress"));
        }
        let mut job = None;
        let mut result = json!({"project_id":project});
        match (op, prepared) {
            (Operation::LocalLink { .. } | Operation::LocalCreate { .. }, Some((path, None))) => {
                writable(&tx, project).await?;
                let created = matches!(op, Operation::LocalCreate { .. });
                let added = tx
                    .execute(
                        "INSERT INTO local_repo(project_id,path,created) VALUES($1,$2,$3)
                         ON CONFLICT DO NOTHING",
                        &[&project, &path.to_str().ok_or(FAILED)?, &created],
                    )
                    .await?;
                if added == 0 {
                    return Err(Rejected("repo_linked"));
                }
            }
            (Operation::LocalUnlink { .. }, _) => {
                writable(&tx, project).await?;
                if tx
                    .query_opt(
                        "SELECT FROM local_workspace WHERE project_id=$1 AND state<>'closed' LIMIT 1",
                        &[&project],
                    )
                    .await?
                    .is_some()
                {
                    return Err(Rejected("local_open"));
                }
                // Forgets the folder. Its contents stay as they are.
                if tx
                    .execute("DELETE FROM local_repo WHERE project_id=$1", &[&project])
                    .await?
                    == 0
                {
                    return Err(Rejected("repo_unlinked"));
                }
            }
            (Operation::LocalOpen { title, .. }, Some((path, Some(source)))) => {
                writable(&tx, project).await?;
                if linked(&tx, project).await? != Some(path.clone()) {
                    return Err(Rejected("repo_unlinked"));
                }
                let open: i64 = tx
                    .query_one(
                        "SELECT count(*) FROM local_workspace WHERE project_id=$1 AND state<>'closed'",
                        &[&project],
                    )
                    .await?
                    .get(0);
                if open >= MAX_OPEN {
                    return Err(Rejected("local_limit"));
                }
                let workspace = super::workspace::uid(&tx).await?;
                let branch = format!("arch/{}", &workspace[..8]);
                tx.execute(
                    "INSERT INTO local_workspace(id,project_id,title,source_branch,branch)
                     VALUES($1,$2,$3,$4,$5)",
                    &[&workspace, &project, title, &source.branch, &branch],
                )
                .await?;
                result["workspace_id"] = json!(workspace);
                job = Some(Job::Copy {
                    target: self.workspaces()?.join(&workspace),
                    workspace,
                    source: path,
                    from: source.branch,
                    branch,
                });
            }
            (Operation::LocalClose { workspace_id, .. }, _) => {
                let workspace: String = tx
                    .query_opt(
                        "UPDATE local_workspace SET state='closing',error=NULL
                         WHERE project_id=$1 AND id=$2 AND state IN ('open','failed') RETURNING id",
                        &[&project, workspace_id],
                    )
                    .await?
                    .ok_or(Rejected("local_busy"))?
                    .get(0);
                result["workspace_id"] = json!(workspace);
                job = Some(Job::Remove {
                    target: self.workspaces()?.join(&workspace),
                    workspace,
                });
            }
            _ => return Err(Rejected("invalid_request")),
        }
        tx.execute(
            "INSERT INTO receipt VALUES ($1,$2,$3,now())",
            &[&id, &hash, &result],
        )
        .await?;
        tx.query_one("SELECT append_event($1,$2)", &[&kind, &result])
            .await?;
        tx.commit().await?;
        Ok((result, job))
    }

    async fn finish_workspace(&self, job: Job) {
        let (workspace, done) = match job {
            Job::Copy {
                workspace,
                source,
                target,
                from,
                branch,
            } => {
                let done = async {
                    private(target.parent().ok_or(FAILED)?)?;
                    copy(&source, &target, &from, &branch).await
                }
                .await;
                if done.is_err() {
                    let _ = remove(target).await;
                }
                (workspace, done.map(Some))
            }
            Job::Remove { workspace, target } => (workspace, remove(target).await.map(|()| None)),
        };
        let (state, oid, error) = match done {
            Ok(Some(oid)) => ("open", Some(oid), None),
            Ok(None) => ("closed", None, None),
            Err(Rejected(code)) => ("failed", None, Some(code)),
            Err(Failure::Database) => ("failed", None, Some("storage_error")),
        };
        let saved = self
            .client
            .lock()
            .await
            .execute(
                "UPDATE local_workspace SET state=$2,base_oid=coalesce($3,base_oid),error=$4
                 WHERE id=$1 AND state IN ('preparing','closing')",
                &[&workspace, &state, &oid, &error],
            )
            .await;
        if saved.is_err() {
            eprintln!("Arch could not record a workspace change");
        }
        self.changed.send_replace(());
    }

    async fn local_status(&self, project: &str) -> Result<Value, Failure> {
        let root = self.workspaces()?;
        let (path, created, mut workspaces) = {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            tx.query_opt("SELECT FROM project WHERE id=$1", &[&project])
                .await?
                .ok_or(Rejected("not_found"))?;
            let repo = tx
                .query_opt(
                    "SELECT path,created FROM local_repo WHERE project_id=$1",
                    &[&project],
                )
                .await?;
            let workspaces: Vec<Value> = tx
                .query(
                    "SELECT jsonb_build_object('workspace_id',id,'title',title,'state',state,'error',error,
                     'branch',branch,'source_branch',source_branch,'base',base_oid,'created_at',created_at,
                     'job',(SELECT jsonb_build_object('state',j.state,'attempt',j.attempt) FROM local_job j
                       WHERE j.workspace_id=w.id))
                     FROM local_workspace w WHERE project_id=$1 AND state<>'closed' ORDER BY created_at DESC",
                    &[&project],
                )
                .await?
                .iter()
                .map(|r| r.get(0))
                .collect();
            let created = repo.as_ref().is_some_and(|r| r.get(1));
            (repo.map(|r| r.get::<_, String>(0)), created, workspaces)
        };
        for w in &mut workspaces {
            let path = root.join(w["workspace_id"].as_str().ok_or(FAILED)?);
            w["missing"] = json!(w["state"] == "open" && !path.is_dir());
            w["path"] = json!(path.to_string_lossy());
        }
        let repo = match path {
            None => Value::Null,
            Some(path) => {
                let found = async {
                    let dir = folder(&path)?;
                    let source = inspect(&dir).await?;
                    Ok::<_, Failure>((uncommitted(&dir).await, notes(&dir), source))
                }
                .await;
                match found {
                    Ok((changes, notes, s)) => json!({"path":path,"created":created,"error":null,
                        "branch":s.branch,"head":s.head,"subject":s.subject,"changes":changes,"notes":notes}),
                    Err(Rejected(code)) => json!({"path":path,"created":created,"error":code}),
                    Err(error) => return Err(error),
                }
            }
        };
        Ok(json!({"available":Repo::executable().is_some(),"repo":repo,"workspaces":workspaces}))
    }
}

enum Job {
    Copy {
        workspace: String,
        source: PathBuf,
        target: PathBuf,
        from: String,
        branch: String,
    },
    Remove {
        workspace: String,
        target: PathBuf,
    },
}

fn private(dir: &Path) -> Result<(), Failure> {
    let builder = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
    match builder.create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(FAILED),
        _ if fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) => Ok(()),
        _ => Err(FAILED),
    }
}

async fn remove(target: PathBuf) -> Result<(), Failure> {
    // Symbolic links inside the clone are removed, never followed.
    tokio::task::spawn_blocking(move || match fs::remove_dir_all(target) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(Rejected("local_remove")),
        _ => Ok(()),
    })
    .await
    .map_err(|_| FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn snapshot(dir: &Path, all: &mut BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let time = fs::symlink_metadata(&path).unwrap().modified().unwrap();
            if path.is_dir() {
                all.insert(path.clone(), (vec![], time));
                snapshot(&path, all);
            } else {
                all.insert(path.clone(), (fs::read(&path).unwrap(), time));
            }
        }
    }

    #[tokio::test]
    async fn isolates_work_from_the_owner_folder() {
        if Repo::executable().is_none() {
            return;
        }
        let base = std::env::temp_dir().join(format!("arch-local-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let base = plain(fs::canonicalize(base).unwrap());
        let ok = |r: Result<Option<String>, Failure>| r.ok().flatten().expect("git");

        let Ok(shop) = create(&base, "點餐 系統").await else {
            panic!("create")
        };
        assert!(matches!(
            create(&base, "點餐 系統").await,
            Err(Rejected("repo_exists"))
        ));
        fs::write(shop.join("menu.txt"), "noodles\n").unwrap();
        ok(git(&shop, &["add", "."], QUICK).await);
        ok(git(&shop, &["commit", "-qm", "菜單"], QUICK).await);
        fs::write(shop.join("menu.txt"), "draft\n").unwrap();
        fs::write(shop.join("note.txt"), "private\n").unwrap();
        fs::create_dir(shop.join("src")).unwrap();
        assert!(matches!(
            inspect(&shop.join("src")).await,
            Err(Rejected("repo_not_root"))
        ));
        assert!(matches!(
            inspect(&base).await,
            Err(Rejected("repo_not_git"))
        ));

        let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
        snapshot(&shop, &mut before);
        let Ok(source) = inspect(&shop).await else {
            panic!("inspect")
        };
        assert_eq!((&*source.branch, &*source.subject), ("main", "菜單"));
        assert_eq!(uncommitted(&shop).await, Some(2));
        let target = base.join("copy");
        let Ok(oid) = copy(&shop, &target, "main", "arch/test").await else {
            panic!("copy")
        };
        assert_eq!(oid, source.head);
        // Only committed work is copied, and nothing points back to the source.
        assert_eq!(fs::read(target.join("menu.txt")).unwrap(), b"noodles\n");
        assert!(!target.join("note.txt").exists());
        assert_eq!(ok(git(&target, &["remote"], QUICK).await), "");
        fs::write(target.join("menu.txt"), "rice\n").unwrap();
        ok(git(&target, &["commit", "-qam", "agent"], QUICK).await);
        assert!(remove(target.clone()).await.is_ok() && !target.exists());
        snapshot(&shop, &mut after);
        assert!(before == after, "the Owner folder changed");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_unsafe_folder_names() {
        for name in ["點餐系統", "shop-1", "my shop.v2", "console"] {
            assert!(name_ok(name), "{name}");
        }
        for name in [
            "", ".git", "-x", "a/b", r"a\b", "..", "a.", " a", "nul", "COM1.txt", "a:b",
        ] {
            assert!(!name_ok(name), "{name}");
        }
    }
}
