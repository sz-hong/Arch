//! Git operates exclusively on a Core-created private bare repository.
//! No checkout is ever reused or updated. Only committed SQL rows publish a revision.
use super::Failure::{self, Rejected};
use arch_runtime::workspace::{MAX_FILES, path_ok};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

const IO: Failure = Rejected("workspace_io");
const BAD: Failure = Rejected("workspace_integrity");
fn uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}
fn oid(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn directory(path: &Path, create: bool) -> Result<(), Failure> {
    if create {
        match fs::create_dir(path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(_) => return Err(IO),
        }
    }
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err(BAD);
    }
    Ok(())
}
pub(super) struct Repo {
    dir: PathBuf,
}

impl Repo {
    pub async fn open(root: &Path, name: &str, new: bool) -> Result<Self, Failure> {
        if !cfg!(target_os = "linux") || !Path::new("/usr/bin/git").is_file() {
            return Err(Rejected("git_unavailable"));
        }
        if !uuid(name) {
            return Err(BAD);
        }
        let parent = root.join("studio");
        directory(&parent, new)?;
        let dir = parent.join(name);
        if new {
            fs::create_dir(&dir).map_err(|_| IO)?;
        }
        directory(&dir, false)?;
        let repo = Self { dir };
        if new {
            repo.run(
                &[
                    "init",
                    "--bare",
                    "--template=",
                    "--object-format=sha1",
                    "--initial-branch=main",
                    "repo.git",
                ],
                None,
                None,
                false,
            )
            .await?;
        }
        directory(&repo.dir.join("repo.git"), false)?;
        Ok(repo)
    }

    async fn run(
        &self,
        args: &[&str],
        input: Option<&str>,
        index: Option<&Path>,
        merge: bool,
    ) -> Result<(String, bool), Failure> {
        let mut cmd = Command::new("/usr/bin/git");
        cmd.env_clear()
            .current_dir(&self.dir)
            .kill_on_drop(true)
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "--no-pager",
                "--literal-pathspecs",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.attributesFile=/dev/null",
                "-c",
                "gc.auto=0",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "user.name=Arch",
                "-c",
                "user.email=studio@arch.invalid",
            ]);
        if args[0] != "init" {
            cmd.arg("--git-dir=repo.git");
        }
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let mut child = cmd
            .args(args)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| IO)?;
        let out = tokio::time::timeout(Duration::from_secs(5), async {
            if let Some(s) = input {
                child
                    .stdin
                    .take()
                    .ok_or(IO)?
                    .write_all(s.as_bytes())
                    .await
                    .map_err(|_| IO)?;
            }
            child.wait_with_output().await.map_err(|_| IO)
        })
        .await
        .map_err(|_| IO)??;
        let conflict = !out.status.success();
        if conflict
            && !(merge
                && matches!(out.status.code(), Some(1..=127))
                && out.stdout.windows(8).any(|w| w == b"<<<<<<< "))
        {
            return Err(IO);
        }
        if out.stdout.len() > 512 * 1024 {
            return Err(Rejected("output_limit"));
        }
        Ok((String::from_utf8(out.stdout).map_err(|_| BAD)?, conflict))
    }
    async fn git(&self, args: &[&str]) -> Result<String, Failure> {
        Ok(self.run(args, None, None, false).await?.0)
    }

    pub async fn files(&self, head: &str) -> Result<Vec<String>, Failure> {
        if head.is_empty() {
            return Ok(vec![]);
        }
        if !oid(head) {
            return Err(BAD);
        }
        let raw = self.git(&["ls-tree", "-rz", head]).await?;
        let mut paths = Vec::new();
        for entry in raw.split_terminator('\0') {
            let (info, path) = entry.split_once('\t').ok_or(BAD)?;
            if !info.starts_with("100644 blob ") || !path_ok(path) || paths.len() >= MAX_FILES {
                return Err(BAD);
            }
            paths.push(path.to_owned());
        }
        Ok(paths)
    }
    pub async fn read(&self, head: &str, path: &str) -> Result<String, Failure> {
        if !oid(head) || !path_ok(path) {
            return Err(Rejected("invalid_request"));
        }
        let text = self
            .git(&["cat-file", "blob", &format!("{head}:{path}")])
            .await?;
        arch_runtime::workspace::text_ok(&text).map_err(Rejected)?;
        Ok(text)
    }

    pub async fn commit(
        &self,
        id: &str,
        base: &str,
        path: &str,
        text: &str,
        kind: &str,
        second: Option<&str>,
    ) -> Result<(String, String), Failure> {
        if !uuid(id)
            || !path_ok(path)
            || (!base.is_empty() && !oid(base))
            || second.is_some_and(|v| !oid(v))
        {
            return Err(BAD);
        }
        let files = self.files(base).await?;
        if !files.iter().any(|p| p == path)
            && (files.len() >= MAX_FILES
                || files.iter().any(|p| {
                    p.starts_with(&format!("{path}/")) || path.starts_with(&format!("{p}/"))
                }))
        {
            return Err(Rejected("workspace_path"));
        }
        let index = self.dir.join(format!("index-{id}"));
        let blob = self
            .run(&["hash-object", "-w", "--stdin"], Some(text), None, false)
            .await?
            .0;
        if !oid(blob.trim()) {
            return Err(BAD);
        }
        let read = if base.is_empty() { "--empty" } else { base };
        self.run(&["read-tree", read], None, Some(&index), false)
            .await?;
        self.run(
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("100644,{},{}", blob.trim(), path),
            ],
            None,
            Some(&index),
            false,
        )
        .await?;
        let tree = self
            .run(&["write-tree"], None, Some(&index), false)
            .await?
            .0;
        fs::remove_file(&index).map_err(|_| IO)?;
        if !oid(tree.trim()) {
            return Err(BAD);
        }
        let message = format!("Arch {kind} {id}");
        let mut args = vec!["commit-tree", tree.trim(), "-m", &message];
        if !base.is_empty() {
            args.extend(["-p", base]);
        }
        if let Some(other) = second {
            args.extend(["-p", other]);
        }
        let commit = self.git(&args).await?.trim().to_owned();
        if !oid(&commit) {
            return Err(BAD);
        }
        let role = if kind == "agent" { "agent" } else { "owner" };
        let branch = format!("{role}/{id}");
        let target = self.dir.join(id);
        if target.symlink_metadata().is_ok() {
            return Err(BAD);
        }
        self.git(&[
            "worktree",
            "add",
            "--lock",
            "-b",
            &branch,
            target.to_str().ok_or(IO)?,
            &commit,
        ])
        .await?;
        Ok((commit, branch))
    }

    pub async fn diff(&self, base: &str, agent: &str, path: &str) -> Result<String, Failure> {
        if !oid(base) || !oid(agent) || !path_ok(path) {
            return Err(BAD);
        }
        self.git(&[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            base,
            agent,
            "--",
            path,
        ])
        .await
    }

    pub async fn merge(
        &self,
        id: &str,
        owner: &str,
        base: &str,
        agent: &str,
    ) -> Result<(String, bool), Failure> {
        if !uuid(id) {
            return Err(BAD);
        }
        if owner == base || owner == agent {
            return Ok((agent.to_owned(), false));
        }
        let temp = self.dir.join(format!("merge-{id}"));
        fs::create_dir(&temp).map_err(|_| IO)?;
        let result = async {
            for (name, body) in [("owner", owner), ("base", base), ("agent", agent)] {
                fs::write(temp.join(name), body).map_err(|_| IO)?;
            }
            self.run(
                &[
                    "merge-file",
                    "-p",
                    "--diff3",
                    "-L",
                    "Owner",
                    "-L",
                    "Base",
                    "-L",
                    "Agent",
                    &format!("merge-{id}/owner"),
                    &format!("merge-{id}/base"),
                    &format!("merge-{id}/agent"),
                ],
                None,
                None,
                true,
            )
            .await
        }
        .await;
        for name in ["owner", "base", "agent"] {
            let _ = fs::remove_file(temp.join(name));
        }
        let _ = fs::remove_dir(temp);
        result
    }
}
