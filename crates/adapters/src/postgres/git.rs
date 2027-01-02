//! Git operates exclusively on a Core-created private bare repository.
//! No checkout is ever reused or updated. Only committed SQL rows publish a revision.
use super::Failure::{self, Rejected};
use arch_runtime::workspace::{MAX_FILES, path_ok};
use std::{
    collections::BTreeMap,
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
    pub(super) fn executable() -> Option<PathBuf> {
        if let Some(root) = crate::bundled_runtime() {
            let git = if cfg!(windows) {
                "git/cmd/git.exe"
            } else {
                "git/bin/git"
            };
            let path = root.join(git);
            return path.is_file().then_some(path);
        }
        // Never search a project directory or the inherited PATH.
        #[cfg(windows)]
        let candidates = [r"C:\Program Files\Git\cmd\git.exe"];
        #[cfg(target_os = "macos")]
        let candidates = [
            "/opt/homebrew/bin/git",
            "/usr/local/bin/git",
            "/usr/bin/git",
        ];
        #[cfg(not(any(windows, target_os = "macos")))]
        let candidates = ["/usr/bin/git"];
        candidates
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
    }

    pub async fn open(root: &Path, name: &str, new: bool) -> Result<Self, Failure> {
        if Self::executable().is_none() {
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

    /// Ignores the caller's environment, hooks, and system and global Git settings.
    pub(super) fn command() -> Result<Command, Failure> {
        let executable = Self::executable().ok_or(Rejected("git_unavailable"))?;
        let mut cmd = Command::new(&executable);
        cmd.env_clear();
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000);
            for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
                if let Some(value) = std::env::var_os(key) {
                    cmd.env(key, value);
                }
            }
        }
        #[cfg(unix)]
        {
            let bin = executable.parent().ok_or(IO)?;
            cmd.env(
                "PATH",
                std::env::join_paths([bin, Path::new("/usr/bin"), Path::new("/bin")])
                    .map_err(|_| IO)?,
            );
            if crate::bundled_runtime().is_some() {
                cmd.env("GIT_EXEC_PATH", bin);
            }
        }
        cmd.env("GIT_CONFIG_NOSYSTEM", "1")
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
                "core.autocrlf=false",
                "-c",
                "gc.auto=0",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "user.name=Arch",
                "-c",
                "user.email=studio@arch.invalid",
            ]);
        Ok(cmd)
    }

    async fn run(
        &self,
        args: &[&str],
        input: Option<&str>,
        index: Option<&Path>,
        merge: bool,
    ) -> Result<(String, bool), Failure> {
        let mut cmd = Self::command()?;
        cmd.current_dir(&self.dir).kill_on_drop(true);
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
        Ok(self.inventory(head).await?.into_keys().collect())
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
        let tree = self.write_tree(id, base, [(path, Some(text))]).await?;
        self.publish_tree(id, base, &tree, kind, second.into_iter())
            .await
    }

    pub async fn inventory(&self, head: &str) -> Result<BTreeMap<String, String>, Failure> {
        if !oid(head) {
            return Err(BAD);
        }
        let mut result = BTreeMap::new();
        for entry in self
            .git(&["ls-tree", "-rz", head])
            .await?
            .split_terminator('\0')
        {
            let (info, path) = entry.split_once('\t').ok_or(BAD)?;
            let hash = info.strip_prefix("100644 blob ").ok_or(BAD)?;
            if !oid(hash) || !path_ok(path) || result.len() >= MAX_FILES {
                return Err(BAD);
            }
            result.insert(path.to_owned(), hash.to_owned());
        }
        Ok(result)
    }

    pub async fn restore_tree(
        &self,
        id: &str,
        base: &str,
        target: &str,
    ) -> Result<(String, String), Failure> {
        if !oid(target) {
            return Err(BAD);
        }
        let tree = self
            .git(&["rev-parse", &format!("{target}^{{tree}}")])
            .await?;
        self.publish_tree(id, base, tree.trim(), "restore", std::iter::empty())
            .await
    }

    pub async fn write_tree<'a>(
        &self,
        id: &str,
        base: &str,
        changes: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
    ) -> Result<String, Failure> {
        if !uuid(id) || (!base.is_empty() && !oid(base)) {
            return Err(BAD);
        }
        let index = self.dir.join(format!("index-{id}"));
        let result = async {
            let read = if base.is_empty() { "--empty" } else { base };
            self.run(&["read-tree", read], None, Some(&index), false)
                .await?;
            for (path, value) in changes {
                if !path_ok(path) {
                    return Err(BAD);
                }
                let Some(text) = value else {
                    self.run(
                        &["update-index", "-z", "--index-info"],
                        Some(&format!(
                            "0 0000000000000000000000000000000000000000\t{path}\0"
                        )),
                        Some(&index),
                        false,
                    )
                    .await?;
                    continue;
                };
                let blob = self
                    .run(&["hash-object", "-w", "--stdin"], Some(text), None, false)
                    .await?
                    .0;
                if !oid(blob.trim()) {
                    return Err(BAD);
                }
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
            }
            Ok(self
                .run(&["write-tree"], None, Some(&index), false)
                .await?
                .0
                .trim()
                .to_owned())
        }
        .await;
        let _ = fs::remove_file(&index);
        result
    }
    pub async fn publish_tree<'a>(
        &self,
        id: &str,
        base: &str,
        tree: &str,
        kind: &str,
        others: impl Iterator<Item = &'a str>,
    ) -> Result<(String, String), Failure> {
        if !uuid(id) || (!base.is_empty() && !oid(base)) || !oid(tree) {
            return Err(BAD);
        }
        let message = format!("Arch {kind} {id}");
        let mut args = vec!["commit-tree", tree.trim(), "-m", &message];
        if !base.is_empty() {
            args.extend(["-p", base]);
        }
        for other in others {
            if !oid(other) {
                return Err(BAD);
            }
            args.extend(["-p", other]);
        }
        let commit = self.git(&args).await?.trim().to_owned();
        if !oid(&commit) {
            return Err(BAD);
        }
        let role = match kind {
            "agent" => "agent",
            "deployment" => "deployment",
            "review" => "review",
            _ => "owner",
        };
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
