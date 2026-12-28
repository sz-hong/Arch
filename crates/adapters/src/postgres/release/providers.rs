//! Outbound destinations are constructed locally. Never follow provider links with credentials.
use super::Files;
use crate::vault;
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use zeroize::Zeroizing;

type Reply<T> = Result<T, &'static str>;
const BAD: &str = "release_provider";
struct Api {
    client: Client,
    base: String,
    key: Zeroizing<String>,
    gitlab: bool,
}

async fn bytes(request: RequestBuilder, max: usize) -> Reply<Vec<u8>> {
    let mut response = request.send().await.map_err(|_| BAD)?;
    if !response.status().is_success() {
        return Err(BAD);
    }
    let mut data = vec![];
    while let Some(chunk) = response.chunk().await.map_err(|_| BAD)? {
        if data.len() + chunk.len() > max {
            return Err(BAD);
        }
        data.extend_from_slice(&chunk)
    }
    Ok(data)
}
trait Transport {
    async fn call(&self, path: &str, body: Option<Value>) -> Reply<Value>;
    async fn probe(&self, host: &str) -> Reply<Vec<u8>>;
}
impl Transport for Api {
    async fn call(&self, path: &str, body: Option<Value>) -> Reply<Value> {
        let url = format!("{}{path}", self.base);
        let req = match body {
            Some(body) => self.client.post(url).json(&body),
            None => self.client.get(url),
        };
        let req = if self.gitlab {
            req.header("PRIVATE-TOKEN", self.key.as_str())
        } else {
            req.bearer_auth(self.key.as_str())
        };
        serde_json::from_slice(&bytes(req, 1024 * 1024).await?).map_err(|_| BAD)
    }
    async fn probe(&self, host: &str) -> Reply<Vec<u8>> {
        bytes(self.client.get(format!("https://{host}/")), 32768).await
    }
}

fn oid(v: &Value) -> Reply<&str> {
    v.as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(BAD)
}
fn identifier(v: &Value) -> Reply<&str> {
    v.as_str()
        .filter(|s| {
            (1..=128).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
        .ok_or(BAD)
}
fn host(v: &Value) -> Reply<&str> {
    v.as_str()
        .filter(|s| {
            s.strip_suffix(".vercel.app").is_some_and(|label| {
                (1..=63).contains(&label.len())
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        })
        .ok_or(BAD)
}

pub(super) async fn run(state: &Value, files: &Files) -> Reply<Value> {
    let r = &state["artifact"]["request"];
    let git = matches!(state["action"].as_str(), Some("open" | "approve"));
    let (provider, target) = if git {
        (
            r["provider"].as_str().ok_or(BAD)?,
            r["repository"].as_str().ok_or(BAD)?,
        )
    } else {
        ("vercel", r["vercel"].as_str().ok_or(BAD)?)
    };
    let account = vault::release_binding(
        r["project_id"].as_str().ok_or(BAD)?,
        state["environment"].as_str().ok_or(BAD)?,
        provider,
        target,
    )?;
    let key = vault::load(account).await?;
    let base = match provider {
        "github" => format!("https://api.github.com/repos/{target}"),
        "gitlab" => format!(
            "https://gitlab.com/api/v4/projects/{}",
            target.replace('/', "%2F")
        ),
        "vercel" => "https://api.vercel.com".to_owned(),
        _ => return Err(BAD),
    };
    let client = Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .user_agent("Arch-Release/1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|_| BAD)?;
    execute(
        &Api {
            client,
            base,
            key,
            gitlab: provider == "gitlab",
        },
        state,
        files,
    )
    .await
}

async fn execute(api: &impl Transport, s: &Value, files: &Files) -> Reply<Value> {
    let a = &s["artifact"];
    let request = &a["request"];
    let gitlab = request["provider"] == "gitlab";
    let project = &request["vercel"];
    let production = s["environment"] == "production";
    let employee =
        !gitlab && request["provider"] == "github" && request["head"] != request["source"];
    let handoff = &request["handoff"];
    if employee && (!handoff.is_object() || files.len() != 1) {
        return Err("release_reviews");
    }
    match s["action"].as_str() {
        Some("open") => {
            let id = identifier(&a["id"])?;
            let branch = format!("arch/{id}");
            let (title, body) = if employee {
                let meta: arch_runtime::release::Handoff =
                    serde_json::from_value(handoff.clone()).map_err(|_| BAD)?;
                if !meta.valid() {
                    return Err(BAD);
                }
                let title = format!("[{}] {}", meta.kind, meta.title);
                let body = format!(
                    "## 工作項目\n\n{} · Git {}\n\n## 變更範圍\n\n{}\n\n## 驗收條件\n\n{}\n\n## 測試證據\n\n{}\n\n## 風險與回復\n\n{}\n\n## 審查紀錄\n\n部門主管 {} 先審查，總經理 {} 再驗收。以此提交的 GitHub 核准紀錄為準。",
                    meta.title,
                    oid(&request["source"])?,
                    files[0].0,
                    meta.criteria,
                    meta.evidence,
                    meta.rollback,
                    meta.lead,
                    meta.manager
                );
                (title, body)
            } else {
                (format!("Arch snapshot {id}"), String::new())
            };
            let (commit, number) = if gitlab {
                let actions=files.iter().map(|(p,t)|json!({"action":"create","file_path":format!("{branch}/{p}"),"content":t})).collect::<Vec<_>>();
                let result=api.call("/repository/commits",Some(json!({"branch":branch,"start_branch":"main","commit_message":title,"actions":actions}))).await?;
                let sha = oid(&result["id"])?;
                let mr = api
                    .call(
                        "/merge_requests",
                        Some(json!({"title":title,"source_branch":branch,"target_branch":"main"})),
                    )
                    .await?;
                (sha.to_owned(), mr["iid"].as_u64().ok_or(BAD)?)
            } else {
                let head = api.call("/git/ref/heads/main", None).await?;
                let parent = oid(&head["object"]["sha"])?;
                let base = api.call(&format!("/git/commits/{parent}"), None).await?;
                let entries=files.iter().map(|(p,t)|json!({"path":format!("{branch}/{p}"),"mode":"100644","type":"blob","content":t})).collect::<Vec<_>>();
                let tree = api
                    .call(
                        "/git/trees",
                        Some(json!({"base_tree":oid(&base["tree"]["sha"])?,"tree":entries})),
                    )
                    .await?;
                let result = api
                    .call(
                        "/git/commits",
                        Some(json!({"message":title,"tree":oid(&tree["sha"])?,"parents":[parent]})),
                    )
                    .await?;
                let sha = oid(&result["sha"])?;
                api.call(
                    "/git/refs",
                    Some(json!({"ref":format!("refs/heads/{branch}"),"sha":sha})),
                )
                .await?;
                let pr = api
                    .call(
                        "/pulls",
                        Some(json!({"title":title,"head":branch,"base":"main","body":body})),
                    )
                    .await?;
                (sha.to_owned(), pr["number"].as_u64().ok_or(BAD)?)
            };
            Ok(json!({"phase":"review","remote":{"commit":commit,"number":number,"branch":branch}}))
        }
        Some("approve") => {
            let remote = &a["remote"];
            let n = remote["number"].as_u64().ok_or(BAD)?;
            let path = if gitlab { "merge_requests" } else { "pulls" };
            let result = api.call(&format!("/{path}/{n}"), None).await?;
            let ok = if gitlab {
                result["state"] == "merged"
                    && result["sha"] == remote["commit"]
                    && result["target_branch"] == "main"
                    && result["source_branch"] == remote["branch"]
            } else {
                result["merged"] == true
                    && result["head"]["sha"] == remote["commit"]
                    && result["base"]["ref"] == "main"
                    && result["head"]["ref"] == remote["branch"]
            };
            if !ok {
                return Err("release_unmerged");
            }
            if employee || !project.as_str().unwrap_or_default().is_empty() {
                let sha = oid(&remote["commit"])?;
                let passed = if gitlab {
                    let jobs = api
                        .call(
                            &format!("/pipelines?sha={sha}&order_by=id&sort=desc&per_page=1"),
                            None,
                        )
                        .await?;
                    jobs[0]["sha"] == sha && jobs[0]["status"] == "success"
                } else {
                    let report = api
                        .call(
                            &format!("/commits/{sha}/check-runs?filter=latest&per_page=100"),
                            None,
                        )
                        .await?;
                    report["check_runs"].as_array().is_some_and(|runs| {
                        !runs.is_empty()
                            && report["total_count"] == runs.len()
                            && runs.iter().all(|job| {
                                job["head_sha"] == sha
                                    && job["status"] == "completed"
                                    && job["conclusion"] == "success"
                            })
                    })
                };
                if !passed {
                    return Err("release_ci");
                }
                if employee {
                    let history = api
                        .call(&format!("/pulls/{n}/reviews?per_page=100"), None)
                        .await?;
                    let reviews = super::approval::verify(request, &result, &history, sha)?;
                    return Ok(json!({"phase":"approved","ci":sha,"reviews":reviews}));
                }
                return Ok(json!({"phase":"approved","ci":sha}));
            }
            Ok(json!({"phase":"approved"}))
        }
        Some("deploy" | "rollback") => {
            let info = api
                .call(&format!("/v9/projects/{}", identifier(project)?), None)
                .await?;
            if info["id"] != *project {
                return Err(BAD);
            }
            let entries = files
                .iter()
                .map(|(p, t)| json!({"file":&p[7..],"data":t}))
                .collect::<Vec<_>>();
            let mut body = json!({"name":identifier(&info["name"])?,"project":project,"files":entries,
               "projectSettings":{"framework":null,"buildCommand":"","installCommand":"","outputDirectory":null}});
            if production {
                body["target"] = json!("production")
            }
            let result = api.call("/v13/deployments", Some(body)).await?;
            let id = identifier(&result["id"])?;
            Ok(json!({"phase":"submitted","deployment_id":id}))
        }
        Some("check") => {
            let id = identifier(&s["deployment_id"])?;
            let result = api.call(&format!("/v13/deployments/{id}"), None).await?;
            if result["id"] != id
                || result["projectId"] != *project
                || production != (result["target"] == "production")
            {
                return Err(BAD);
            }
            if matches!(
                result["readyState"].as_str(),
                Some("QUEUED" | "INITIALIZING" | "BUILDING")
            ) {
                return Ok(json!({"phase":"submitted"}));
            }
            if result["readyState"] != "READY" {
                return Err("release_health");
            }
            let expected = &files
                .iter()
                .find(|(p, _)| p == "public/index.html")
                .ok_or(BAD)?
                .1;
            if api.probe(host(&result["url"])?).await? != expected.as_bytes() {
                return Err("release_health");
            }
            Ok(json!({"phase":"healthy"}))
        }
        _ => Err(BAD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<(String, Option<Value>)>>,
        replies: RefCell<Vec<Value>>,
    }
    impl Transport for Fake {
        async fn call(&self, path: &str, body: Option<Value>) -> Reply<Value> {
            self.calls.borrow_mut().push((path.to_owned(), body));
            Ok(self.replies.borrow_mut().remove(0))
        }
        async fn probe(&self, url: &str) -> Reply<Vec<u8>> {
            assert_eq!(url, "demo.vercel.app");
            Ok(b"sample".to_vec())
        }
    }
    fn data(provider: &str) -> (Fake, Value, Files) {
        (
            Fake::default(),
            json!({"action":"open","environment":"staging","artifact":{"id":"abc","request":{"provider":provider,"vercel":"prj_demo"}}}),
            vec![("public/index.html".to_owned(), "sample".to_owned())],
        )
    }

    #[tokio::test]
    async fn remote_snapshots_pin_merge_to_branch_and_commit() {
        for provider in ["github", "gitlab"] {
            let (api, mut s, files) = data(provider);
            let sha = "a".repeat(40);
            let lab = provider == "gitlab";
            let replies = if lab {
                vec![json!({"id":sha}), json!({"iid":7})]
            } else {
                vec![
                    json!({"object":{"sha":sha}}),
                    json!({"tree":{"sha":sha}}),
                    json!({"sha":sha}),
                    json!({"sha":sha}),
                    json!({}),
                    json!({"number":7}),
                ]
            };
            api.replies.replace(replies);
            let r = execute(&api, &s, &files).await.unwrap();
            assert_eq!(r["remote"]["number"], 7);
            let entry = if lab {
                api.calls.borrow()[0].1.clone().unwrap()["actions"][0]["file_path"].clone()
            } else {
                api.calls.borrow()[2].1.clone().unwrap()["tree"][0]["path"].clone()
            };
            assert_eq!(entry, "arch/abc/public/index.html");
            s["artifact"]["remote"] = r["remote"].clone();
            s["action"] = json!("approve");
            let merged = if lab {
                json!({"state":"merged","sha":sha,"target_branch":"main","source_branch":"arch/abc"})
            } else {
                json!({"merged":true,"head":{"sha":sha,"ref":"arch/abc"},"base":{"ref":"main"}})
            };
            let ci = if lab {
                json!([{"sha":sha,"status":"success"}])
            } else {
                json!({"total_count":1,"check_runs":[{"head_sha":sha,"status":"completed","conclusion":"success"}]})
            };
            api.replies
                .replace(vec![merged.clone(), json!([]), merged.clone(), ci, merged]);
            assert_eq!(execute(&api, &s, &files).await, Err("release_ci"));
            assert_eq!(
                execute(&api, &s, &files).await.unwrap()["phase"],
                "approved"
            );
            s["artifact"]["remote"]["commit"] = json!("b".repeat(40));
            assert_eq!(execute(&api, &s, &files).await, Err("release_unmerged"));
        }
    }

    #[tokio::test]
    async fn employee_github_pr_checks_ci_and_reviews_without_deployment() {
        let (api, mut s, files) = data("github");
        let sha = "a".repeat(40);
        s["artifact"]["request"] = json!({"provider":"github","repository":"org/app","head":"b".repeat(40),
            "source":"c".repeat(40),"vercel":"","handoff":{"kind":"fix","title":"Correct hint",
            "criteria":"Hint displayed","evidence":"Validated manually","rollback":"Revert",
            "lead":"Lead","manager":"GM"}});
        api.replies.replace(vec![
            json!({"object":{"sha":sha}}),
            json!({"tree":{"sha":sha}}),
            json!({"sha":sha}),
            json!({"sha":sha}),
            json!({}),
            json!({"number":7}),
        ]);
        let opened = execute(&api, &s, &files).await.unwrap();
        let post = api.calls.borrow().last().unwrap().1.clone().unwrap();
        assert_eq!(post["title"], "[fix] Correct hint");
        assert!(post["body"].as_str().unwrap().contains("## 審查紀錄"));
        s["artifact"]["remote"] = opened["remote"].clone();
        s["action"] = json!("approve");
        let merged = json!({"merged":true,"head":{"sha":sha,"ref":"arch/abc","repo":{"full_name":"org/app"}},
            "base":{"ref":"main"},"merged_at":"2026-01-01T01:00:00Z","user":{"login":"author"}});
        let ci = json!({"total_count":1,"check_runs":[{"head_sha":sha,"status":"completed","conclusion":"success"}]});
        let reviews = json!([
            {"id":8,"user":{"login":"Lead"},"submitted_at":"2026-01-01T00:01:00Z","commit_id":sha,"state":"APPROVED"},
            {"id":9,"user":{"login":"GM"},"submitted_at":"2026-01-01T00:02:00Z","commit_id":sha,"state":"APPROVED"}
        ]);
        api.replies.replace(vec![
            merged.clone(),
            json!({}),
            merged.clone(),
            ci.clone(),
            json!([]),
            merged,
            ci,
            reviews,
        ]);
        assert_eq!(execute(&api, &s, &files).await, Err("release_ci"));
        assert_eq!(execute(&api, &s, &files).await, Err("release_reviews"));
        let approved = execute(&api, &s, &files).await.unwrap();
        assert_eq!(approved["reviews"]["manager"]["review_id"], 9);
        assert_eq!(approved["ci"], sha);
        assert_eq!(
            api.calls.borrow().last().unwrap().0,
            "/pulls/7/reviews?per_page=100"
        );
    }

    #[tokio::test]
    async fn vercel_preview_production_and_health() {
        for env in ["development", "staging", "production"] {
            let (api, mut s, mut files) = data("github");
            s["action"] = json!("deploy");
            s["environment"] = json!(env);
            let info = json!({"id":"dpl_demo","url":"demo.vercel.app","projectId":"prj_demo","readyState":"READY","target":env});
            api.replies.replace(vec![
                json!({"id":"prj_demo","name":"demo"}),
                json!({"id":"dpl_demo"}),
                info.clone(),
                info,
            ]);
            let r = execute(&api, &s, &files).await.unwrap();
            let body = api.calls.borrow()[1].1.clone().unwrap();
            assert_eq!(body["target"] == "production", env == "production");
            assert_eq!(
                body["files"],
                json!([{"file":"index.html","data":"sample"}])
            );
            s["deployment_id"] = r["deployment_id"].clone();
            s["action"] = json!("check");
            assert_eq!(execute(&api, &s, &files).await.unwrap()["phase"], "healthy");
            files[0].1.push('x');
            assert_eq!(execute(&api, &s, &files).await, Err("release_health"));
        }
        for bad in [
            "localhost",
            "foo.vercel.app@localhost",
            "x.vercel.app/",
            "x.vercel.app.other",
            "a.b.vercel.app",
        ] {
            assert!(host(&json!(bad)).is_err())
        }
    }
}
