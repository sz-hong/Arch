//! The webview never receives the IPC key, filesystem access or lifecycle commands.
use serde_json::{Value, json};
use std::collections::HashMap;
use tauri::{State, ipc::Channel};
use tokio::sync::{Mutex, oneshot};

type Reply<T> = Result<T, &'static str>;
#[derive(Default)]
pub struct Streams(Mutex<HashMap<String, oneshot::Sender<()>>>);

pub(crate) fn uuid(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 36
            && s.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
    })
}

fn run_allowed(params: &Value) -> bool {
    let remote = uuid(&params["profile_id"]);
    if !remote {
        return false;
    }
    let Some(context) = params.get("context") else {
        return true;
    };
    let Some(fields) = context.as_object() else {
        return false;
    };
    if let Some(ids) = fields.get("memory_ids") {
        return !remote
            && fields.len() == 1
            && ids
                .as_array()
                .is_some_and(|a| (1..=4).contains(&a.len()) && a.iter().all(uuid));
    }
    fields
        .keys()
        .all(|k| matches!(k.as_str(), "history_turns" | "agent"))
        && fields.get("agent").is_none_or(|plan| {
            remote
                && uuid(&plan["grant_id"])
                && plan["allow_quote_result"] == true
                && plan.as_object().is_some_and(|p| p.len() == 6)
                && [
                    "max_steps",
                    "max_total_tokens",
                    "max_cost_usd_micro",
                    "timeout_seconds",
                ]
                .iter()
                .all(|key| plan[key].is_u64())
        })
}

// Core owns scope, expiry, schema validation and billing. Keep the webview
// subset explicit, including the only synthetic input allowed for MCP probes.
fn roadmap(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.len() == 4)
        && v["major"].as_u64().is_some_and(|n| (1..=999).contains(&n))
        && ["priority", "acceptance", "next_goal"].iter().all(|k| {
            v[k].as_str().is_some_and(|s| {
                (1..=512).contains(&s.len()) && s.trim() == s && !s.chars().any(char::is_control)
            })
        })
}
fn release_budget(p: &Value) -> bool {
    let cents = |v: &Value| v.as_u64().is_some_and(|c| u32::try_from(c).is_ok());
    cents(&p["limit"])
        && p["costs"]
            .as_array()
            .is_some_and(|a| a.len() == 5 && a.iter().all(cents))
}
fn release_plan(p: &Value) -> bool {
    p.as_object().is_some_and(|m| {
        if let Some(handoff) = m.get("handoff") {
            m.len() == 10
                && p["provider"] == "github"
                && p["source"] != p["head"]
                && handoff.as_object().is_some_and(|o| o.len() == 7)
                && [
                    "kind", "title", "criteria", "evidence", "rollback", "lead", "manager",
                ]
                .iter()
                .all(|k| {
                    handoff[*k]
                        .as_str()
                        .is_some_and(|s| (1..=512).contains(&s.len()))
                })
        } else if m.contains_key("plan_id") {
            m.len() == 10 && uuid(&p["plan_id"])
        } else {
            m.len() == 9
        }
    }) && uuid(&p["project_id"])
        && release_budget(p)
        && ["head", "source"].iter().all(|k| {
            p[k].as_str()
                .is_some_and(|v| v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        })
        && matches!(p["provider"].as_str(), Some("local" | "github" | "gitlab"))
        && ["repository", "vercel"].iter().all(|k| {
            p[k].as_str().is_some_and(|v| {
                v.len() <= 201
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
            })
        })
        && p["files"].as_array().is_some_and(|files| {
            (1..=16).contains(&files.len())
                && files
                    .iter()
                    .all(|v| v.as_str().is_some_and(|s| (1..=240).contains(&s.len())))
        })
}

fn cloud_oid(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.is_empty() || s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn infra_request(p: &Value) -> bool {
    p.as_object().is_some_and(|o| o.len() == 9)
        && uuid(&p["project_id"])
        && cloud_oid(&p["head"])
        && cloud_oid(&p["deployment"])
        && p["revision"].is_u64()
        && matches!(p["mode"].as_str(), Some("simulate" | "live"))
        && matches!(
            p["action"].as_str(),
            Some("create" | "check" | "deploy" | "rollback" | "watch" | "billing")
        )
        && matches!(
            p["service"].as_str(),
            Some("frontend" | "backend" | "database")
        )
        && p["image"].as_str().is_some_and(|s| s.len() <= 256)
        && p["account"].as_str().is_some_and(|s| s.len() <= 80)
}
fn cloud_request(p: &Value) -> bool {
    p.as_object().is_some_and(|o| o.len() == 7)
        && uuid(&p["project_id"])
        && cloud_oid(&p["head"])
        && cloud_oid(&p["previous"])
        && matches!(
            p["environment"].as_str(),
            Some("development" | "staging" | "production")
        )
        && matches!(
            p["workload"].as_str(),
            Some("site" | "fullstack" | "ai" | "mobile" | "mobile_ai")
        )
        && p["limit"].is_u64()
        && p["quotes"].as_array().is_some_and(|a| {
            a.len() == 4
                && a.iter()
                    .all(|q| q.is_null() || release_budget(&json!({"costs":q,"limit":p["limit"]})))
        })
}

fn allowed(method: &str, params: &Value) -> bool {
    if !params.is_object() {
        return false;
    }
    let scope = uuid(&params["project_id"]) && uuid(&params["session_id"]);
    let grant = scope && uuid(&params["grant_id"]);
    let only = |keys: &[&str]| {
        scope
            && params.as_object().unwrap().keys().all(|k| {
                matches!(k.as_str(), "project_id" | "session_id") || keys.contains(&k.as_str())
            })
    };
    let hash = || {
        params["model_hash"]
            .as_str()
            .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let visibility = || {
        params.get("visibility").is_none_or(|v| {
            matches!(
                v.as_str(),
                Some("session" | "department" | "project" | "company")
            )
        })
    };
    match method {
        "profile.create" | "profile.list" | "profile.disable" | "profile.check"
        | "project.list" | "project.create" | "project.archive" | "session.list"
        | "session.create" | "run.source" | "run.list" | "run.get" | "run.read" | "run.cancel"
        | "system.status" | "usage.resolve" | "system.resume" | "system.pause" => true,
        "run.start" | "run.estimate" => run_allowed(params),
        "frontend.preview" => {
            params.as_object().is_some_and(|p| p.len() == 2)
                && workspace_allowed("build.project", &params["build"])
                && params["build"].get("plan").is_none()
                && params["actions"].as_array().is_some_and(|a| {
                    a.len() <= 32
                        && a.iter().all(|s| {
                            s.as_str().is_some_and(|t| {
                                (1..=48).contains(&t.len())
                                    && t.bytes()
                                        .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                            })
                        })
                })
        }
        "release.inspect" => {
            uuid(&params["project_id"])
                && params.as_object().unwrap().len() == 2
                && params["revision"].is_i64()
        }
        "official.list" => params.as_object().unwrap().len() == 1 && uuid(&params["project_id"]),
        "official.change" => {
            params.as_object().unwrap().len() == 6
                && uuid(&params["project_id"])
                && params["revision"].is_u64()
                && params["key"].as_str().is_some_and(|v| {
                    v.len() <= 32 && v.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
                })
                && (params["session_id"] == "" || uuid(&params["session_id"]))
                && params["approval"].as_str().is_some_and(|v| {
                    v.is_empty() || v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())
                })
                && matches!(
                    params["action"].as_str(),
                    Some("review" | "publish" | "withdraw" | "sync")
                )
        }
        "infra.preview" => infra_request(params),
        "infra.apply" => {
            params.as_object().unwrap().len() == 3
                && infra_request(&params["request"])
                && params["approval"]
                    .as_str()
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                && params["confirmation"]
                    .as_str()
                    .is_some_and(|s| s.len() <= 96)
        }
        "infra.status" | "cloud.status" => {
            uuid(&params["project_id"]) && params.as_object().unwrap().len() == 1
        }
        "cloud.compare" => cloud_request(params),
        "cloud.approve" | "cloud.convene" => {
            params.as_object().unwrap().len() == 3 + usize::from(params.get("roadmap").is_some())
                && params
                    .get("roadmap")
                    .is_none_or(|r| method == "cloud.approve" && roadmap(r))
                && cloud_request(&params["request"])
                && params["option"].as_u64().is_some_and(|i| i < 4)
                && params["approval"]
                    .as_str()
                    .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        }
        "cloud.export" | "cloud.record" => {
            uuid(&params["project_id"])
                && cloud_oid(&params["deployment"])
                && cloud_oid(&params["head"])
                && if method == "cloud.export" {
                    params.as_object().unwrap().len() == 3
                } else {
                    params.as_object().unwrap().len() == 8
                        && params["revision"].is_i64()
                        && params["spent"].is_u64()
                        && params["period"].as_str().is_some_and(|s| s.len() == 7)
                        && matches!(
                            params["service"].as_str(),
                            Some("database" | "frontend" | "backend" | "model" | "mobile")
                        )
                        && matches!(
                            params["status"].as_str(),
                            Some("pending" | "ready" | "failed")
                        )
                }
        }
        "release.status" => uuid(&params["project_id"]) && params.as_object().unwrap().len() == 1,
        "release.plan" => release_plan(params),
        "release.open" => {
            params.as_object().unwrap().len() == 2
                && release_plan(&params["request"])
                && params["approval"]
                    .as_str()
                    .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        }
        "release.act" => {
            params.as_object().unwrap().len() == 4
                && uuid(&params["project_id"])
                && params["revision"].is_i64()
                && matches!(
                    params["action"].as_str(),
                    Some("approve" | "reject" | "deploy" | "check" | "rollback")
                )
                && params["confirmation"]
                    .as_str()
                    .is_some_and(|s| s.len() <= 64)
        }
        "deployment.confirm" => {
            params.as_object().is_some_and(|o| {
                o.len()
                    == 4 + usize::from(o.contains_key("budget"))
                        + usize::from(o.contains_key("roadmap"))
            }) && params.get("roadmap").is_none_or(roadmap)
                && params.get("budget").is_none_or(|b| {
                    b.as_object().is_some_and(|o| o.len() == 2) && release_budget(b)
                })
                && uuid(&params["project_id"])
                && ["head", "previous"].iter().all(|key| {
                    params[key].as_str().is_some_and(|s| {
                        s.is_empty() || s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())
                    })
                })
                && params["targets"].as_object().is_some_and(|o| {
                    o.len() == 6
                        && [
                            "environment",
                            "frontend",
                            "mobile",
                            "backend",
                            "database",
                            "model",
                        ]
                        .iter()
                        .all(|k| {
                            params["targets"][k]
                                .as_str()
                                .is_some_and(|s| (1..=48).contains(&s.len()))
                        })
                })
        }
        "backend.design" => {
            uuid(&params["project_id"])
                && params.as_object().is_some_and(|o| o.len() == 2)
                && params["input"]
                    .as_str()
                    .is_some_and(|s| (1..=2048).contains(&s.len()))
        }
        "backend.plan"
        | "backend.start"
        | "backend.status"
        | "backend.stop"
        | "backend.token"
        | "backend.call"
        | "orders.check"
        | "orders.start"
        | "orders.status"
        | "orders.stop"
        | "orders.ticket"
        | "web.start"
        | "web.status"
        | "web.stop"
        | "build.project"
        | "build.run"
        | "workspace.compare"
        | "workspace.restore"
        | "build.propose"
        | "build.launch"
        | "build.cancel"
        | "build.check"
        | "build.preview"
        | "local.assign"
        | "local.tell"
        | "local.return"
        | "local.remember"
        | "local.log"
        | "local.status"
        | "local.link"
        | "local.create"
        | "local.unlink"
        | "local.open"
        | "local.close"
        | "workspace.status"
        | "workspace.read"
        | "workspace.save"
        | "workspace.quote"
        | "workspace.start"
        | "workspace.stage"
        | "workspace.review"
        | "workspace.integrate"
        | "workspace.reject" => workspace_allowed(method, params),
        "collab.open" | "collab.list" | "collab.get" | "collab.quote" | "collab.send"
        | "collab.collect" | "collab.decide" | "collab.complete" | "appeal.file"
        | "appeal.list" | "appeal.resolve" => collaboration_allowed(method, params),
        "governance.get" => scope && params.as_object().is_some_and(|o| o.len() == 2),
        "governance.set" => {
            scope
                && params.as_object().is_some_and(|o| o.len() == 8)
                && params["revision"].is_u64()
                && params["auto_limit"].is_u64()
                && params["route_revision"].is_u64()
                && params.get("cap").is_some_and(|v| v.is_null() || v.is_u64())
                && params["period"].as_str().is_some_and(|s| s.len() == 7)
                && params["reason"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 512)
        }
        "routing.get" | "routing.set" => routing_allowed(method, params),
        "management.get"
        | "management.goal"
        | "management.strategy"
        | "management.run"
        | "management.decide" => management_allowed(method, params),
        "operations.list" | "operations.get" | "operations.set" | "operations.transfer" => {
            operations_allowed(method, params)
        }
        "workflow.get" => {
            uuid(&params["project_id"]) && params.as_object().is_some_and(|o| o.len() == 1)
        }
        "workflow.change" | "workflow.preview" | "workflow.start" | "workflow.submit" => {
            workflow_allowed(method, params)
        }
        "plan.preview" | "plan.create" | "plan.list" | "plan.get" | "plan.quote"
        | "plan.decide" => plan_allowed(method, params),
        "autonomy.list" => {
            uuid(&params["project_id"])
                && params
                    .as_object()
                    .is_some_and(|o| o.len() == 1 || o.len() == 2 && params["before"].is_u64())
        }
        "autonomy.open" => {
            uuid(&params["project_id"])
                && uuid(&params["study_id"])
                && params.as_object().is_some_and(|o| o.len() == 6)
                && params["revision"].is_u64()
                && params["generation"].is_u64()
                && matches!(
                    params["mode"].as_str(),
                    Some("workflow" | "skill" | "model" | "prompt")
                )
                && params["budget_usd_micro"].is_u64()
        }
        "experiment.list" | "experiment.get" | "experiment.create" | "experiment.preview"
        | "experiment.run" | "experiment.decide" => experiment_allowed(method, params),
        "learning.get" => learning_scope(params),
        "learning.decide" => {
            learning_scope(&params["scope"])
                && params.as_object().is_some_and(|o| o.len() == 5)
                && ["config", "stamp"].iter().all(|k| {
                    params[*k]
                        .as_str()
                        .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                })
                && params["note"]
                    .as_str()
                    .is_some_and(|v| (1..=512).contains(&v.len()))
                && matches!(
                    params["action"].as_str(),
                    Some("start" | "cancel" | "complete" | "share")
                )
        }
        "learning.assess" => {
            learning_scope(&params["scope"])
                && params.as_object().is_some_and(|o| o.len() == 5)
                && params["seq"].is_u64()
                && params["revision"].is_u64()
                && params["reason"]
                    .as_str()
                    .is_some_and(|v| (1..=512).contains(&v.len()))
                && matches!(
                    params["verdict"].as_str(),
                    Some("pass" | "return" | "unknown")
                )
        }
        "performance.get" | "performance.list" | "performance.graph" | "performance.review"
        | "performance.refer" => performance_allowed(method, params),
        "training.use" => {
            params.as_object().is_some_and(|o| o.len() == 2)
                && params["grant"].is_u64()
                && research_allowed("research.use", &params["task"])
        }
        "training.list" | "training.change" => training_allowed(method, params),
        "research.list" | "research.change" | "research.use" => research_allowed(method, params),
        "oversight.list" | "oversight.get" | "oversight.change" => {
            oversight_allowed(method, params)
        }
        "org.snapshot" => params == &json!({}),
        "org.audit" => {
            params == &json!({})
                || (params["before_seq"].is_u64() && params.as_object().unwrap().len() == 1)
        }
        "org.change" => organization_allowed(params),
        "memory.index_status" => only(&[]),
        "memory.reindex" => only(&["model_hash"]) && hash(),
        "memory.configure" => {
            only(&["model_hash", "idle_seconds", "confirm_company"])
                && (hash() || params["model_hash"] == "off")
                && params["confirm_company"] == true
                && params["idle_seconds"]
                    .as_u64()
                    .is_some_and(|s| (1..=600).contains(&s))
        }
        "memory.list" => {
            only(&["cursor", "visibility"]) && visibility() && params.get("cursor").is_none_or(uuid)
        }
        "memory.get" | "memory.revoke" => only(&["source_id"]) && uuid(&params["source_id"]),
        "memory.search" => {
            only(&["query", "semantic", "hops", "limit", "visibility"])
                && visibility()
                && params["query"]
                    .as_str()
                    .is_some_and(|q| (1..=256).contains(&q.len()))
        }
        "memory.publish" => {
            only(&[
                "text",
                "visibility",
                "confirm_company_share",
                "run_id",
                "supersedes",
                "links",
            ]) && visibility()
                && (params["visibility"] == "company") == (params["confirm_company_share"] == true)
                && params["text"]
                    .as_str()
                    .is_some_and(|v| (1..=1024).contains(&v.len()))
                && params.get("run_id").is_none_or(uuid)
                && params.get("supersedes").is_none_or(uuid)
                && params.get("links").is_none_or(|v| {
                    v.as_array().is_some_and(|a| {
                        a.len() <= 8
                            && a.iter().all(|l| {
                                uuid(&l["target_id"])
                                    && matches!(
                                        l["relation"].as_str(),
                                        Some("related" | "supports" | "contradicts")
                                    )
                            })
                    })
                })
        }
        "tool.list" | "tool.history" | "skill.list" | "mcp.list" => scope,
        "tool.grant" => {
            scope
                && params["version"] == "1.0.0"
                && params.get("relative_path").is_none()
                && params.get("sha256").is_none()
                && match params["capability"].as_str() {
                    Some("cost.quote") => params.get("snapshot").is_none(),
                    Some("workspace.read") => params["snapshot"].is_string(),
                    _ => false,
                }
        }
        "tool.revoke" => grant,
        "tool.invoke" => {
            grant
                && params["capability"] == "cost.quote"
                && params["version"] == "1.0.0"
                && params.get("mcp_server_id").is_none()
                && params.get("skill_binding_id").is_none()
                && params.get("mcp_client_id").is_none_or(uuid)
                && params["args"]
                    == json!({"input_tokens":80,"output_tokens":50,
                "input_micro_per_million":250000,"output_micro_per_million":1000000})
        }
        "skill.install" => params["markdown"]
            .as_str()
            .is_some_and(|s| (1..=65536).contains(&s.len())),
        "skill.catalog" => true,
        "role.list" => params.as_object().is_some_and(|p| p.is_empty()),
        "role.attach" | "role.detach" => {
            params.as_object().is_some_and(|p| p.len() == 2)
                && uuid(&params["skill_id"])
                && params["role"].as_str().is_some_and(|s| s.len() <= 32)
        }
        "skill.disable" | "skill.history" => uuid(&params["skill_id"]),
        "skill.bind" => {
            scope
                && uuid(&params["skill_id"])
                && params["grant_ids"]
                    .as_array()
                    .is_some_and(|ids| ids.len() <= 3 && ids.iter().all(uuid))
        }
        "skill.load" | "skill.unbind" => scope && uuid(&params["binding_id"]),
        "mcp.register" => {
            grant
                && params["channel"].as_object().is_some_and(|channel| {
                    match params["channel"]["transport"].as_str() {
                        Some("client_stdio" | "server_stdio") => channel.len() == 1,
                        Some("client_http") => {
                            channel.len() == 2
                                && params["channel"]["port"]
                                    .as_u64()
                                    .is_some_and(|n| (1024..=65535).contains(&n))
                        }
                        _ => false,
                    }
                })
        }
        "mcp.disable" => scope && uuid(&params["mcp_id"]),
        "limits.set" => params["limit_usd_micro"]
            .as_u64()
            .is_some_and(|n| n <= 9_007_199_254_740_991),
        _ => false,
    }
}

fn experiment_allowed(method: &str, p: &Value) -> bool {
    let size = |v: &Value| v.as_object().map_or(0, |m| m.len());
    let text = |v: &Value, max| v.as_str().is_some_and(|s| (1..=max).contains(&s.len()));
    let target = |v: &Value| {
        size(v) == 4
            && uuid(&v["project_id"])
            && v["branch_id"].is_u64()
            && v["revision"].is_u64()
            && v["generation"].is_u64()
    };
    match method {
        "experiment.list" => {
            uuid(&p["project_id"])
                && uuid(&p["session_id"])
                && (size(p) == 2 || size(p) == 3 && p["before"].is_u64())
        }
        "experiment.get" => size(p) == 2 && uuid(&p["project_id"]) && p["branch_id"].is_u64(),
        "experiment.create" => {
            size(p) == 6
                && uuid(&p["project_id"])
                && uuid(&p["research_session"])
                && uuid(&p["source_run"])
                && text(&p["instruction"], 1024)
                && p["budget_usd_micro"].is_u64()
                && p["cases"].as_array().is_some_and(|a| {
                    (2..=4).contains(&a.len())
                        && a.iter().all(|v| {
                            size(v) == 3
                                && text(&v["input"], 512)
                                && text(&v["expected"], 256)
                                && v["safety"].is_boolean()
                        })
                })
        }
        "experiment.preview" => target(p),
        "experiment.run" => {
            size(p) == 2
                && target(&p["target"])
                && p["approval"]
                    .as_str()
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        }
        "experiment.decide" => {
            size(p) == 3
                && target(&p["target"])
                && text(&p["reason"], 512)
                && matches!(
                    p["action"].as_str(),
                    Some("submit" | "deploy" | "reject" | "rollback" | "endorse")
                )
        }
        _ => false,
    }
}

#[test]
fn experiment_consent_is_scoped() {
    let t = json!({"project_id":"01234567-89ab-cdef-0123-456789abcdef","branch_id":1,"revision":2,"generation":0});
    assert!(allowed("experiment.preview", &t));
    assert!(!allowed("experiment.run", &t));
    let mut run = json!({"target":t,"approval":"a".repeat(64)});
    assert!(allowed("experiment.run", &run));
    run["target"]["session_id"] = json!("other");
    assert!(!allowed("experiment.run", &run));
    assert!(!allowed(
        "experiment.decide",
        &json!({"target":t,"action":"auto","reason":"test"})
    ));
}

#[test]
fn learning_evidence_is_core_owned() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let scope = json!({"project_id":id,"session_id":id});
    let mut d = json!({"scope":scope,"action":"start","note":"test","stamp":"b".repeat(64),"config":"a".repeat(64)});
    assert!(allowed("learning.get", &scope));
    assert!(allowed("learning.decide", &d));
    d["score"] = json!(5);
    assert!(!allowed("learning.decide", &d));
    let mut a = json!({"scope":scope,"seq":7,"revision":0,"verdict":"pass","reason":"test"});
    assert!(allowed("learning.assess", &a));
    a["scope"]["actor"] = json!("agent");
    assert!(!allowed("learning.assess", &a));
}

fn learning_scope(p: &Value) -> bool {
    uuid(&p["project_id"]) && uuid(&p["session_id"]) && p.as_object().is_some_and(|o| o.len() == 2)
}

fn performance_allowed(method: &str, p: &Value) -> bool {
    if !uuid(&p["project_id"]) {
        return false;
    }
    let n = p.as_object().map_or(0, |o| o.len());
    let session = uuid(&p["session_id"]);
    let write = session
        && uuid(&p["run_id"])
        && p["reason"]
            .as_str()
            .is_some_and(|s| (1..=512).contains(&s.len()));
    match method {
        "performance.list" => n == 1 || (n == 2 && uuid(&p["after"])),
        "performance.get" => session && (n == 2 || (n == 3 && p["before"].is_u64())),
        "performance.graph" => {
            (n == 2 || (n == 3 && session)) && p["query"].as_str().is_some_and(|s| s.len() <= 128)
        }
        "performance.review" => {
            write
                && n == 7
                && p["revision"].is_u64()
                && matches!(p["verdict"].as_str(), Some("pass" | "return" | "unknown"))
                && p["causes"]
                    .as_array()
                    .is_some_and(|a| a.len() <= 7 && a.iter().all(Value::is_string))
        }
        "performance.refer" => write && n == 5 && uuid(&p["research_session"]),
        _ => false,
    }
}

#[test]
fn no_performance_mutation_shortcuts() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut d = json!({"project_id":id,"session_id":id,"run_id":id,"research_session":id,"reason":"review"});
    assert!(allowed("performance.refer", &d));
    d["apply"] = json!(true);
    assert!(!allowed("performance.refer", &d));
    assert!(!allowed("performance.branch", &d));
    assert!(!allowed("performance.review", &d));
    assert!(!allowed(
        "performance.graph",
        &json!({"project_id":id,"query":"test","raw":true})
    ));
    assert!(allowed(
        "performance.review",
        &json!({"project_id":id,"session_id":id,"run_id":id,"reason":"ok","verdict":"pass","revision":0,"causes":[]})
    ));
}

fn training_allowed(method: &str, p: &Value) -> bool {
    let n = p.as_object().map_or(0, |m| m.len());
    if !uuid(&p["project_id"]) || !uuid(&p["study_id"]) {
        return false;
    }
    if method == "training.list" {
        return n == 2;
    }
    uuid(&p["department_id"])
        && p["revision"].is_u64()
        && p["course"].is_u64()
        && p["reason"]
            .as_str()
            .is_some_and(|s| (1..=512).contains(&s.len()))
        && match p["action"].as_str() {
            Some("publish" | "withdraw") => n == 7,
            Some("grant" | "revoke" | "retry") => {
                n == 9 && uuid(&p["session_id"]) && p["progress"].is_u64()
            }
            _ => false,
        }
}

#[test]
fn training_requires_a_specific_assessment() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut d = json!({"project_id":id,"study_id":id,"department_id":id,"course":5,"revision":3,"action":"grant","reason":"review"});
    assert!(!allowed("training.change", &d));
    d["session_id"] = json!(id);
    d["progress"] = json!(2);
    assert!(allowed("training.change", &d));
    d["passed"] = json!(true);
    assert!(!allowed("training.change", &d));
    let task =
        json!({"project_id":id,"session_id":id,"study_id":id,"revision":3,"input":"庫存檢查 1 3"});
    assert!(allowed("training.use", &json!({"task":task,"grant":6})));
    assert!(!allowed("training.use", &json!({"task":task})));
}

fn research_allowed(method: &str, p: &Value) -> bool {
    if !uuid(&p["project_id"]) {
        return false;
    }
    let n = p.as_object().map_or(0, |m| m.len());
    let valid = uuid(&p["study_id"]) && p["revision"].is_u64();
    match method {
        "research.list" => n == 1 || (n == 2 && p["before"].is_u64()),
        "research.change" => {
            valid
                && n == 5
                && matches!(
                    p["action"].as_str(),
                    Some("adopt" | "dismiss" | "retire" | "retry")
                )
                && p["reason"]
                    .as_str()
                    .is_some_and(|s| (1..=512).contains(&s.len()))
        }
        "research.use" => {
            valid
                && n == 5
                && uuid(&p["session_id"])
                && p["input"]
                    .as_str()
                    .is_some_and(|s| (1..=256).contains(&s.len()))
        }
        _ => false,
    }
}

#[test]
fn research_scopes() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut p = json!({"project_id":id,"session_id":id,"study_id":id,"revision":12,"input":"批次加總 12 45"});
    assert!(allowed("research.use", &p));
    p["source"] = json!("override");
    assert!(!allowed("research.use", &p));
    assert!(!allowed(
        "research.change",
        &json!({"project_id":id,"study_id":id,"revision":1,"action":"verify","reason":"x"})
    ));
    assert!(!allowed(
        "research.list",
        &json!({"project_id":id,"raw":true})
    ));
}

fn oversight_allowed(method: &str, p: &Value) -> bool {
    let count = |v: &Value, n| v.as_object().is_some_and(|m| m.len() == n);
    match method {
        "oversight.list" => p.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| match k.as_str() {
                "before_seq" => v.is_u64(),
                "scope" => matches!(
                    v.as_str(),
                    Some(
                        "all" | "open" | "alerts" | "gm" | "active" | "controls" | "cost" | "build"
                    )
                ),
                "project_id" | "department_id" | "agent_id" => uuid(v),
                "profile_id" => uuid(v),
                _ => false,
            })
        }),
        "oversight.get" => count(p, 1) && p["seq"].is_u64(),
        "oversight.change" => {
            let a = &p["action"];
            count(p, 3)
                && p["revision"].is_u64()
                && p["reason"]
                    .as_str()
                    .is_some_and(|s| (1..=512).contains(&s.len()))
                && match a["kind"].as_str() {
                    Some("freeze" | "restore") => count(a, 2) && uuid(&a["agent_id"]),
                    Some("hold" | "release" | "stop") => count(a, 2) && uuid(&a["run_id"]),
                    Some("request" | "respond" | "close") => count(a, 2) && a["seq"].is_u64(),
                    Some("enable" | "disable") => count(a, 1),
                    _ => false,
                }
        }
        _ => false,
    }
}
#[test]
fn owner_oversight_scopes() {
    let mut p = json!({"revision":0,"action":{"kind":"enable"},"reason":"test"});
    assert!(allowed("oversight.change", &p));
    p["actor"] = json!("gm");
    assert!(!allowed("oversight.change", &p));
    assert!(!allowed("oversight.list", &json!({"include_prompt":true})));
    assert!(!allowed("oversight.delete", &json!({"seq":1})));
}
fn workspace_allowed(method: &str, p: &Value) -> bool {
    let count = |n| p.as_object().is_some_and(|o| o.len() == n);
    let digest = |v: &Value, n| {
        v.as_str()
            .is_some_and(|s| s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit()))
    };
    if method == "workspace.restore" {
        return count(2)
            && digest(&p["approval"], 64)
            && workspace_allowed("workspace.compare", &p["request"]);
    }
    if method == "build.launch" {
        return count(2)
            && digest(&p["approval"], 64)
            && workspace_allowed("build.propose", &p["request"]);
    }
    if method == "workspace.start" {
        return count(2)
            && digest(&p["approval"], 64)
            && workspace_allowed("workspace.quote", &p["request"]);
    }
    if !uuid(&p["project_id"]) {
        return false;
    }
    let task = uuid(&p["task_id"]);
    let valid_path = |value: &Value| {
        value.as_str().is_some_and(|s| {
            (1..=240).contains(&s.len())
                && s.split('/').all(|part| {
                    !part.is_empty()
                        && !part.starts_with(['.', '-'])
                        && part
                            .chars()
                            .all(|c| c.is_alphanumeric() || "_-. ".contains(c))
                })
        })
    };
    let path = valid_path(&p["path"]);
    let head = digest(&p["head"], 40);
    let content = p["content"].as_str().is_some_and(|s| s.len() <= 32768);
    let text = |v: &Value, max| v.as_str().is_some_and(|s| (1..=max).contains(&s.len()));
    match method {
        "backend.plan" => count(2) && head,
        "backend.start" => count(3) && head && digest(&p["approval"], 64),
        "backend.status" => count(1),
        "backend.stop" => count(2) && uuid(&p["session_id"]),
        "backend.token" => {
            count(3)
                && uuid(&p["session_id"])
                && p["role"].as_str().is_some_and(|s| {
                    (1..=32).contains(&s.len())
                        && s.bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                })
        }
        "backend.call" => {
            uuid(&p["session_id"])
                && digest(&p["token"], 48)
                && p["path"].as_str().is_some_and(|s| {
                    (1..=64).contains(&s.len())
                        && s.bytes().all(|c| {
                            c.is_ascii_lowercase() || c.is_ascii_digit() || b"_/".contains(&c)
                        })
                })
                && (count(4)
                    || (count(5) && p["body"].is_object() && p["body"].to_string().len() <= 8192))
        }
        "orders.check" => count(4) && head && uuid(&p["plan_id"]) && p["revision"].is_u64(),
        "orders.start" => count(2) && head,
        "orders.status" => count(1),
        "orders.stop" => count(2) && uuid(&p["session_id"]),
        "orders.ticket" => {
            count(3)
                && uuid(&p["session_id"])
                && matches!(
                    p["account"].as_str(),
                    Some("customer" | "guest" | "manager")
                )
        }
        "web.start" => count(3) && head && uuid(&p["report_id"]),
        "web.stop" => count(2) && uuid(&p["session_id"]),
        "web.status" => count(1),
        "workspace.compare" => count(3) && head && digest(&p["target"], 40),
        "build.run" => {
            count(4)
                && head
                && uuid(&p["report_id"])
                && p["input"].as_str().is_some_and(|s| s.len() <= 8192)
        }
        "build.project" => {
            (head || p["head"] == "")
                && (count(3)
                    || count(4)
                        && p["plan"].as_object().is_some_and(|m| m.len() == 2)
                        && uuid(&p["plan"]["plan_id"])
                        && p["plan"]["revision"].is_u64())
                && p["changes"].as_array().is_some_and(|changes| {
                    changes.len() <= 24
                        && changes.iter().all(|c| {
                            c.as_object().is_some_and(|m| {
                                m.keys().all(|k| {
                                    matches!(
                                        k.as_str(),
                                        "path" | "original" | "content" | "remove" | "proposal"
                                    )
                                })
                            }) && valid_path(&c["path"])
                                && c["content"].as_str().is_some_and(|v| v.len() <= 32768)
                                && (c["original"].is_null()
                                    || c["original"].as_str().is_some_and(|v| v.len() <= 32768))
                                && c.get("remove").is_none_or(Value::is_boolean)
                                && c.get("proposal").is_none_or(|a| {
                                    a.as_object().is_some_and(|m| m.len() == 2)
                                        && uuid(&a["task_id"])
                                        && digest(&a["review_hash"], 64)
                                })
                        })
                })
        }
        "build.propose" => {
            count(4) && uuid(&p["plan_id"]) && p["revision"].is_u64() && (head || p["head"] == "")
        }
        "build.cancel" => count(2) && uuid(&p["batch_id"]),
        "build.check" => {
            head && matches!(p["recipe"].as_str(), Some("login" | "todo"))
                && (count(3)
                    || count(4)
                        && p["plan"].as_object().is_some_and(|m| m.len() == 2)
                        && uuid(&p["plan"]["plan_id"])
                        && p["plan"]["revision"].is_u64())
        }
        "build.preview" => {
            let input = &p["input"];
            let fields = |n| input.as_object().is_some_and(|m| m.len() == n);
            count(4)
                && head
                && uuid(&p["report_id"])
                && match input["kind"].as_str() {
                    Some("login") => {
                        fields(3)
                            && matches!(
                                input["account"].as_str(),
                                Some("guest@example.test" | "other@example.test")
                            )
                            && input["code"].as_str().is_some_and(|s| {
                                s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())
                            })
                    }
                    Some("todo") => {
                        fields(4)
                            && matches!(input["action"].as_str(), Some("add" | "toggle" | "remove"))
                            && input["value"].as_str().is_some_and(|s| s.len() <= 120)
                            && input["items"].as_array().is_some_and(|rows| {
                                rows.len() <= 20
                                    && rows.iter().all(|row| {
                                        row.as_array().is_some_and(|a| {
                                            a.len() == 2
                                                && a[0].as_str().is_some_and(|s| s.len() <= 120)
                                                && a[1].is_boolean()
                                        })
                                    })
                            })
                    }
                    _ => false,
                }
        }
        // Core resolves the folder and decides whether it can be used.
        "local.status" | "local.unlink" => count(1),
        "local.link" => count(2) && text(&p["path"], 4096),
        "local.create" => count(3) && text(&p["parent"], 4096) && text(&p["name"], 400),
        "local.open" => count(2) && text(&p["title"], 480),
        "local.close" | "local.log" => count(2) && uuid(&p["workspace_id"]),
        "local.assign" => {
            count(7)
                && uuid(&p["workspace_id"])
                && uuid(&p["session_id"])
                && text(&p["goal"], 8192)
                && text(&p["acceptance"], 8192)
                && p["needs"]
                    .as_array()
                    .is_some_and(|a| a.len() <= 8 && a.iter().all(uuid))
                && p["reworks"].as_u64().is_some_and(|n| n <= 5)
        }
        "local.tell" | "local.return" => {
            count(3) && uuid(&p["workspace_id"]) && text(&p["text"], 8192)
        }
        "local.remember" => count(2) && p["note_id"].is_u64(),
        "workspace.status" => count(1),
        "workspace.read" => count(3) && head && path,
        "workspace.save" => count(4) && path && (head || p["head"] == "") && content,
        "workspace.quote" => {
            count(7)
                && path
                && head
                && uuid(&p["session_id"])
                && p["instruction"]
                    .as_str()
                    .is_some_and(|s| (1..=4096).contains(&s.len()))
                && matches!((p["start"].as_u64(),p["end"].as_u64()),(Some(a),Some(b)) if a<b && b<=32768)
        }
        "workspace.stage" | "workspace.review" | "workspace.reject" => count(2) && task,
        "workspace.integrate" => count(4) && task && digest(&p["review_hash"], 64) && content,
        _ => false,
    }
}

#[test]
fn restrict_web() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut web = json!({"project_id":id,"head":"a".repeat(40),"report_id":id});
    assert!(allowed("web.start", &web));
    web["port"] = json!(8080);
    assert!(!allowed("web.start", &web));
    assert!(allowed("web.status", &json!({"project_id":id})));
    assert!(!allowed("web.stop", &json!({"project_id":id})));
    assert!(allowed(
        "web.stop",
        &json!({"project_id":id,"session_id":id})
    ));
}

#[test]
fn restrict_project_build() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut body = json!({"project_id":id,"head":"","changes":[{"path":"src/main.py","content":"","original":null}]});
    assert!(allowed("build.project", &body));
    body["changes"][0]["path"] = json!("../lib.py");
    assert!(!allowed("build.project", &body));
    body["changes"][0]["path"] = json!("arch.json");
    body["changes"][0]["command"] = json!("build");
    assert!(!allowed("build.project", &body));
    let request = json!({"project_id":id,"head":"a".repeat(40),"target":"b".repeat(40)});
    assert!(allowed("workspace.compare", &request));
    assert!(!allowed("workspace.restore", &request));
    assert!(allowed(
        "workspace.restore",
        &json!({"request":request,"approval":"1".repeat(64)})
    ));
    assert!(allowed(
        "build.run",
        &json!({"project_id":id,"head":"a".repeat(40),"report_id":id,"input":"{}"})
    ));
}

#[test]
fn restrict_backend() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut p = json!({"project_id":id,"head":"a".repeat(40)});
    assert!(allowed("backend.plan", &p));
    assert!(!allowed("backend.start", &p));
    p["approval"] = json!("a".repeat(64));
    assert!(allowed("backend.start", &p));
    p["sql"] = json!("anything");
    assert!(!allowed("backend.start", &p));
    let mut req = json!({"project_id":id,"session_id":id,"token":"e".repeat(48),"path":"ticket/1","body":{"title":"hello"}});
    assert!(allowed("backend.call", &req));
    req["path"] = json!("https://example.invalid");
    assert!(!allowed("backend.call", &req));
    assert!(!allowed("backend.sql", &req));
}
#[test]
fn restrict_orders() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut p = json!({"project_id": id, "session_id": id, "account": "manager"});
    assert!(allowed("orders.ticket", &p));
    p["account"] = json!("owner");
    assert!(!allowed("orders.ticket", &p));
    assert!(!allowed(
        "orders.ticket",
        &json!({"project_id":id,"account":"customer"})
    ));
    let mut args = json!({"project_id":id,"head":"a".repeat(40)});
    assert!(allowed("orders.start", &args));
    args["url"] = json!("https://example.invalid");
    assert!(!allowed("orders.start", &args));
    assert!(!allowed("orders.sql", &json!({"project_id":id})));
}

#[test]
fn restrict_development() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let request = json!({"project_id":id,"head":"","plan_id":id,"revision":3});
    assert!(allowed("build.propose", &request));
    let mut launch = json!({"request":request,"approval":"f".repeat(64)});
    assert!(allowed("build.launch", &launch));
    launch["request"]["path"] = json!("other.py");
    assert!(!allowed("build.launch", &launch));
    assert!(!allowed("build.launch", &json!({"request":request})));
    assert!(allowed(
        "build.cancel",
        &json!({"project_id":id,"batch_id":id})
    ));
    assert!(!allowed("build.cancel", &json!({"batch_id":id})));
}

#[test]
fn restrict_build() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut build = json!({"project_id":id,"head":"b".repeat(40),"recipe":"todo","plan":{"plan_id":id,"revision":3}});
    assert!(allowed("build.check", &build));
    build["command"] = json!("other");
    assert!(!allowed("build.check", &build));
    let mut preview = json!({"project_id":id,"head":"b".repeat(40),"report_id":id,"input":{"kind":"todo","items":[],"action":"add","value":"A"}});
    assert!(allowed("build.preview", &preview));
    preview["input"]["script"] = json!("other");
    assert!(!allowed("build.preview", &preview));
}

#[test]
fn restrict_workspace() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut file = json!({"project_id":id,"path":"src/login.ts","content":"x","head":""});
    assert!(allowed("workspace.save", &file));
    file["path"] = json!("../outside");
    assert!(!allowed("workspace.save", &file));
    let mut edit = json!({"project_id":id,"session_id":id,"head":"a".repeat(40),"path":"src/a.ts","start":0,"end":1,"instruction":"x"});
    assert!(allowed(
        "workspace.start",
        &json!({"request":edit,"approval":"a".repeat(64)})
    ));
    assert!(allowed(
        "local.link",
        &json!({"project_id":id,"path":"/home/a/shop"})
    ));
    assert!(!allowed(
        "local.link",
        &json!({"project_id":id,"path":"/a","force":true})
    ));
    assert!(!allowed(
        "local.close",
        &json!({"project_id":id,"workspace_id":"../.."})
    ));
    assert!(!allowed(
        "agent.call",
        &json!({"access_id":id,"tool":"task_submit","arguments":{}})
    ));
    assert!(!allowed("agent.describe", &json!({"access_id":id})));
    edit["shell"] = json!("test");
    assert!(!allowed("workspace.quote", &edit));
    assert!(!allowed("workspace.exec", &edit));
}

fn collaboration_allowed(method: &str, p: &Value) -> bool {
    let count = |v: &Value, n| v.as_object().is_some_and(|o| o.len() == n);
    let text = |v: &Value| v.as_str().is_some_and(|s| (1..=2048).contains(&s.len()));
    let digest = |v: &Value| {
        v.as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
    };
    if method == "collab.send" {
        return count(p, 2)
            && digest(&p["approval"])
            && collaboration_allowed("collab.quote", &p["request"]);
    }
    if !uuid(&p["project_id"]) {
        return false;
    }
    let room = uuid(&p["room_id"]);
    match method {
        "collab.list" | "appeal.list" => count(p, 1) || count(p, 2) && uuid(&p["cursor"]),
        "collab.get" | "collab.collect" => room && count(p, 2),
        "collab.quote" => room && count(p, 3) && uuid(&p["session_id"]),
        "collab.open" => {
            (count(p, 5) || count(p, 6) && text(&p["guest_brief"]))
                && text(&p["agenda"])
                && matches!(p["kind"].as_str(), Some("meeting" | "direct" | "request"))
                && p["members"]
                    .as_array()
                    .is_some_and(|a| (2..=8).contains(&a.len()) && a.iter().all(uuid))
                && matches!(p["minutes"].as_u64(), Some(1..=1440))
        }
        "collab.decide" => {
            room && digest(&p["snapshot"])
                && text(&p["reason"])
                && matches!(
                    p["outcome"].as_str(),
                    Some("adopt" | "revise" | "defer" | "cancel")
                )
                && (count(p, 5)
                    || count(p, 6)
                        && count(&p["follow_up"], 2)
                        && uuid(&p["follow_up"]["session_id"])
                        && text(&p["follow_up"]["task"]))
        }
        "collab.complete" => room && count(p, 3) && text(&p["result"]),
        "appeal.file" => count(p, 2) && text(&p["report"]),
        "appeal.resolve" => count(p, 3) && uuid(&p["case_id"]) && text(&p["reason"]),
        _ => false,
    }
}

#[test]
fn restrict_collaboration() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut p = json!({"project_id":id,"report":"test"});
    assert!(allowed("appeal.file", &p));
    p["author"] = json!("gm");
    assert!(!allowed("appeal.file", &p));
    let mut request = json!({"project_id":id,"room_id":id,"session_id":id});
    assert!(allowed(
        "collab.send",
        &json!({"request":request,"approval":"a".repeat(64)})
    ));
    request["prompt"] = json!("override");
    assert!(!allowed("collab.quote", &request));
    assert!(!allowed("collab.invite", &request));
}

fn routing_allowed(method: &str, p: &Value) -> bool {
    let n = p.as_object().map_or(0, |o| o.len());
    uuid(&p["project_id"])
        && uuid(&p["session_id"])
        && if method == "routing.get" {
            n == 2
        } else {
            n == 6
                && p["revision"].is_u64()
                && p["reason"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 512)
                && matches!(
                    p["mode"].as_str(),
                    Some("fixed" | "locked" | "economy" | "quality")
                )
                && p["candidates"].as_array().is_some_and(|v| {
                    v.len() <= 6
                        && v.iter().all(|c| {
                            c.as_object().is_some_and(|o| o.len() == 2)
                                && uuid(&c["profile_id"])
                                && matches!(c["tier"].as_u64(), Some(1 | 2))
                        })
                })
        }
}

#[test]
fn routing_only_accepts_owner_parameters() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut d = json!({"project_id":id,"session_id":id,"mode":"locked","candidates":[{"profile_id":id,"tier":1}],"revision":0,"reason":"測試"});
    assert!(allowed("routing.set", &d));
    d["candidates"][0]["score"] = json!(900);
    assert!(!allowed("routing.set", &d));
    assert!(!allowed(
        "run.start",
        &json!({"profile_id":id,"context":{"route_revision":1}})
    ));
}

fn management_allowed(method: &str, p: &Value) -> bool {
    let n = p.as_object().map_or(0, |obj| obj.len());
    let scoped = uuid(&p["project_id"]);
    let text = |key: &str| {
        p[key]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 512)
    };
    let positive = |key: &str| p[key].as_u64().is_some_and(|v| v > 0);
    match method {
        "management.get" => scoped && (n == 1 || n == 2 && positive("before")),
        "management.goal" => n == 3 && p["revision"].is_u64() && text("goal") && text("reason"),
        "management.strategy" => {
            scoped
                && n == 7
                && p["revision"].is_u64()
                && positive("goal_revision")
                && text("objective")
                && text("reason")
                && p["auto_balance"].is_boolean()
                && matches!(p["interval_hours"].as_u64(), Some(0 | 1 | 6 | 24))
        }
        "management.run" => scoped && n == 2 && positive("revision"),
        "management.decide" => {
            scoped && n == 4 && positive("report_id") && p["approve"].is_boolean() && text("reason")
        }
        _ => false,
    }
}

#[test]
fn management_does_not_accept_client_verdicts_or_assignments() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut d = json!({"project_id":id,"report_id":1,"approve":true,"reason":"確認"});
    assert!(allowed("management.decide", &d));
    d["session_id"] = json!(id);
    assert!(!allowed("management.decide", &d));
    assert!(!allowed(
        "management.run",
        &json!({"project_id":id,"revision":1,"scheduled":true})
    ));
    assert!(!allowed(
        "management.strategy",
        &json!({"project_id":id,"revision":0,"goal_revision":1,"objective":"x","interval_hours":1,"auto_balance":true,"reason":"x","review":"cleared"})
    ));
}

fn operations_allowed(method: &str, p: &Value) -> bool {
    let n = p.as_object().map_or(0, |o| o.len());
    let scoped = uuid(&p["project_id"]);
    let change = scoped
        && p["revision"].is_u64()
        && p["reason"]
            .as_str()
            .is_some_and(|s| (1..=512).contains(&s.len()));
    match method {
        "operations.list" => n == 0 || n == 1 && uuid(&p["after"]),
        "operations.get" => scoped && (n == 1 || n == 2 && uuid(&p["after"])),
        "operations.set" => {
            change
                && n == 6
                && p["priority"].as_u64().is_some_and(|v| v <= 2)
                && p["suspended"].is_boolean()
                && p.get("cap").is_some_and(|v| v.is_null() || v.is_u64())
        }
        "operations.transfer" => {
            change
                && n == 6
                && uuid(&p["plan_id"])
                && uuid(&p["session_id"])
                && matches!(
                    p["node"].as_str(),
                    Some("market" | "research" | "product" | "engineering" | "marketing" | "qa")
                )
        }
        _ => false,
    }
}

#[test]
fn operations_cannot_grant_or_start_work() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut p = json!({"project_id":id,"priority":2,"revision":0,"suspended":false,"cap":null,"reason":"test"});
    assert!(allowed("operations.list", &json!({})));
    assert!(allowed("operations.set", &p));
    p["approval"] = json!("x");
    assert!(!allowed("operations.set", &p));
    let mut d = json!({"project_id":id,"revision":1,"plan_id":id,"node":"market","session_id":id,"reason":"test"});
    assert!(allowed("operations.transfer", &d));
    d["profile_id"] = json!("mock");
    assert!(!allowed("operations.transfer", &d));
}

#[test]
fn authority_requires_explicit_scope() {
    let id = "01234567-89ab-cdef-0123-456789abcdef";
    let mut p = json!({"project_id":id,"session_id":id,"revision":0,"cap":900,"auto_limit":100,"route_revision":3,"period":"2026-12","reason":"核准"});
    assert!(allowed("governance.set", &p));
    p["approval"] = json!("fake");
    assert!(!allowed("governance.set", &p));
    assert!(allowed(
        "plan.preview",
        &json!({"project_id":id,"goal":"x","public_goal":true})
    ));
    let mut goal = json!({"project_id":id,"goal":"x","public_goal":false,"team_review":true});
    assert!(allowed("plan.preview", &goal));
    goal["outcome"] = json!("pass");
    assert!(!allowed("plan.preview", &goal));
    assert!(!allowed(
        "plan.preview",
        &json!({"project_id":id,"goal":"x","public_goal":1})
    ));
}

fn plan_allowed(method: &str, p: &Value) -> bool {
    let count = |v: &Value, n| v.as_object().is_some_and(|o| o.len() == n);
    let label = |v: &Value, max| v.as_str().is_some_and(|s| (1..=max).contains(&s.len()));
    let hash = |v: &Value| {
        v.as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let goal = |v: &Value| {
        v.as_object().is_some_and(|o| {
            o.iter().all(|(k, val)| {
                matches!(k.as_str(), "project_id" | "goal")
                    || (k == "deliverable"
                        && matches!(
                            val.as_str(),
                            Some("software" | "report" | "site" | "orders")
                        ))
                    || (k == "site_title" && label(val, 120))
                    || (matches!(k.as_str(), "public_goal" | "team_review") && val.is_boolean())
            })
        }) && uuid(&v["project_id"])
            && label(&v["goal"], 1024)
    };
    let node = |v: &Value| {
        matches!(
            v.as_str(),
            Some("market" | "research" | "product" | "engineering" | "marketing" | "qa")
        )
    };
    let reference = uuid(&p["project_id"]) && uuid(&p["plan_id"]);
    match method {
        "plan.preview" => goal(p),
        "plan.create" => count(p, 2) && goal(&p["request"]) && hash(&p["preview_hash"]),
        "plan.list" => uuid(&p["project_id"]) && (count(p, 1) || count(p, 2) && uuid(&p["cursor"])),
        "plan.get" => reference && count(p, 2),
        "plan.quote" => reference && count(p, 3) && node(&p["node"]),
        "plan.decide" if reference && count(p, 4) && p["revision"].is_u64() => {
            let a = &p["action"];
            match a["kind"].as_str() {
                Some("accept") => count(a, 1) || (count(a, 2) && hash(&a["approval"])),
                Some("cancel") => count(a, 1),
                Some("authorize") => count(a, 3) && node(&a["node"]) && hash(&a["approval"]),
                Some("verify") => count(a, 2) && node(&a["node"]),
                Some("rework") => {
                    count(a, 4)
                        && node(&a["node"])
                        && label(&a["reason"], 512)
                        && a["replace"].is_boolean()
                }
                _ => false,
            }
        }
        _ => false,
    }
}

#[test]
fn restrict_plan_actions() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut p = json!({"project_id":id,"plan_id":id,"revision":1,"action":{"kind":"accept"}});
    assert!(allowed("plan.decide", &p));
    p["action"]["role"] = json!("owner");
    assert!(!allowed("plan.decide", &p));
    p["action"] = json!({"kind":"authorize","node":"qa","approval":"yes"});
    assert!(!allowed("plan.decide", &p));
    p["action"]["approval"] = json!("a".repeat(64));
    assert!(allowed("plan.decide", &p));
    assert!(!allowed(
        "plan.create",
        &json!({"project_id":id,"goal":"x"})
    ));
    assert!(!allowed("plan.assign", &p));
}

fn organization_allowed(params: &Value) -> bool {
    let p = &params["plan"];
    let Some(plan) = p.as_object() else {
        return false;
    };
    if !params["revision"].is_u64() || params.as_object().is_none_or(|a| a.len() != 2) {
        return false;
    }
    let only = |keys: &[&str]| {
        plan.keys()
            .all(|k| k == "action" || keys.contains(&k.as_str()))
    };
    let person = uuid(&p["agent_id"]);
    let confirmed = p["confirm_revoke"] == true;
    let label = |s: &Value| s.as_str().is_some_and(|v| (1..=96).contains(&v.len()));
    let job = &p["placement"];
    let placement = uuid(&job["project_id"])
        && job.as_object().is_some_and(|v| {
            v.keys()
                .all(|k| matches!(k.as_str(), "profile_id" | "project_id"))
        })
        && job.get("profile_id").is_none_or(uuid);
    match p["action"].as_str() {
        Some("establish") => {
            placement
                && label(&p["name"])
                && p["template"].is_string()
                && p.get("parent_id").is_none_or(uuid)
                && only(&["name", "template", "parent_id", "placement"])
        }
        Some("hire") => {
            placement
                && label(&p["name"])
                && uuid(&p["department_id"])
                && only(&["name", "department_id", "placement"])
        }
        Some("assign") => placement && person && only(&["agent_id", "placement"]),
        Some("transfer") => {
            placement
                && person
                && confirmed
                && uuid(&p["department_id"])
                && only(&["agent_id", "department_id", "confirm_revoke", "placement"])
        }
        Some("release") => uuid(&p["session_id"]) && only(&["session_id"]),
        Some("archive") => {
            person
                && confirmed
                && label(&p["handover"])
                && only(&["agent_id", "confirm_revoke", "handover"])
        }
        _ => false,
    }
}

#[test]
fn restrict_staff_changes() {
    let id = "12345678-1234-1234-1234-123456789abc";
    let mut request =
        json!({"revision":1,"plan":{"action":"archive","agent_id":id,"handover":"完成"}});
    assert!(!allowed("org.change", &request));
    request["plan"]["confirm_revoke"] = json!(true);
    assert!(allowed("org.change", &request));
    request["plan"]["actor"] = json!("owner");
    assert!(!allowed("org.change", &request));
    assert!(!allowed("org.audit", &json!({"employee":id})));
    assert!(allowed(
        "org.change",
        &json!({"revision":0,"plan":{"action":"establish","template":"research","name":"A","placement":{"project_id":id}}})
    ));
}

fn envelope(id: &str, method: &str, params: Value) -> Value {
    json!({"v":arch_protocol::VERSION,"id":id,"method":method,"params":params})
}

#[tauri::command]
pub async fn studio_call(id: String, method: String, params: Value) -> Reply<Value> {
    if !allowed(&method, &params) {
        return Err("invalid_request");
    }
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    arch_ipc::request(&dir, &envelope(&id, &method, params))
        .await
        .map_err(|_| "connection_failed")
}

#[tauri::command]
pub async fn studio_watch(
    streams: State<'_, Streams>,
    id: String,
    params: Value,
    events: Channel<Value>,
) -> Reply<()> {
    let dir = arch_ipc::directory().map_err(|_| "authentication_failed")?;
    let (stop, closed) = oneshot::channel();
    {
        let mut active = streams.0.lock().await;
        if active.len() >= 6 || active.contains_key(&id) {
            return Err("busy");
        }
        active.insert(id.clone(), stop);
    }
    let req = envelope(&id, "events.subscribe", params);
    let result = tokio::select! {
        _=closed=>Ok(()),
        result=arch_ipc::watch(&dir,&req,|frame|{let _=events.send(frame);})=>result.map_err(|_|"connection_failed"),
    };
    streams.0.lock().await.remove(&id);
    result
}

#[tauri::command]
pub async fn studio_detach(streams: State<'_, Streams>, id: String) -> Reply<()> {
    if let Some(tx) = streams.0.lock().await.remove(&id) {
        let _ = tx.send(());
    }
    Ok(())
}

#[test]
fn restrict_studio_commands() {
    for method in [
        "memory.configure",
        "memory.list",
        "memory.index_status",
        "memory.reindex",
        "memory.publish",
        "memory.search",
        "memory.get",
        "memory.revoke",
    ] {
        assert!(!allowed(method, &json!({})));
    }
    assert!(!allowed(
        "run.start",
        &json!({"profile_id":"mock","context":{"memory_ids":["source"]}})
    ));
    assert!(!allowed("run.start", &json!({"profile_id":"mock"})));
    for method in ["run.estimate", "run.start"] {
        assert!(!allowed(
            method,
            &json!({"profile_id":"mock","context":{"agent":{}}})
        ));
    }
    assert!(!allowed(
        "run.estimate",
        &json!({"profile_id":"mock-metered"})
    ));
    assert!(allowed("limits.set", &json!({"limit_usd_micro":100})));
    assert!(!allowed(
        "limits.set",
        &json!({"limit_usd_micro":9007199254740992u64})
    ));
    assert!(!allowed("run.start", &json!({"profile_id":"paid"})));
    assert!(!allowed(
        "run.start",
        &json!({"profile_id":"mock","context":{"skill_binding_id":"id"}})
    ));
    assert!(!allowed(
        "run.estimate",
        &json!({"profile_id":"mock","context":{"history_turns":0}})
    ));
    assert!(!allowed("limits.set", &json!({"limit_usd_micro":-1})));
    assert!(!allowed("system.shutdown", &json!({})));
    assert!(!allowed("profile.get", &json!({})));
    for method in [
        "skill.install",
        "skill.bind",
        "skill.list",
        "skill.load",
        "skill.unbind",
        "skill.disable",
        "skill.history",
        "mcp.register",
        "mcp.describe",
        "mcp.list",
        "mcp.disable",
        "tool.grant",
        "tool.invoke",
        "tool.list",
        "tool.history",
        "tool.revoke",
    ] {
        assert!(!allowed(method, &json!({})));
    }
}

#[test]
fn studio_owner_scope_and_probes() {
    let id = "abcde000-0000-0000-0000-000000000000";
    let mut p = json!({"project_id":id,"session_id":id,"capability":"cost.quote","version":"1.0.0","ttl_seconds":300});
    assert!(allowed("tool.grant", &p));
    p["capability"] = json!("workspace.file.read");
    assert!(!allowed("tool.grant", &p));
    p["capability"] = json!("workspace.read");
    p["snapshot"] = json!("sample");
    assert!(allowed("tool.grant", &p));
    p["relative_path"] = json!("file");
    assert!(!allowed("tool.grant", &p));
    let mut test = json!({"project_id":id,"session_id":id,"grant_id":id,"capability":"cost.quote","version":"1.0.0",
        "args":{"input_tokens":80,"output_tokens":50,"input_micro_per_million":250000,"output_micro_per_million":1000000}});
    assert!(allowed("tool.invoke", &test));
    test["mcp_client_id"] = json!(id);
    assert!(allowed("tool.invoke", &test));
    test["args"]["input_tokens"] = json!(81);
    assert!(!allowed("tool.invoke", &test));
    test["capability"] = json!("workspace.read");
    test["args"] = json!({"max_bytes":10});
    assert!(!allowed("tool.invoke", &test));
    let mut channel = json!({"project_id":id,"session_id":id,"grant_id":id,"channel":{"transport":"client_http","port":8080}});
    assert!(allowed("mcp.register", &channel));
    channel["channel"]["port"] = json!(80);
    assert!(!allowed("mcp.register", &channel));
    channel["channel"] = json!({"transport":"client_stdio","command":"script"});
    assert!(!allowed("mcp.register", &channel));
    let mut run = json!({"profile_id":id,"context":{"history_turns":0,"agent":{
        "grant_id":id,"allow_quote_result":true,"max_steps":3,"max_total_tokens":30000,"max_cost_usd_micro":7000,"timeout_seconds":60}}});
    assert!(allowed("run.start", &run));
    run["context"]["agent"]["allow_quote_result"] = json!(false);
    assert!(!allowed("run.start", &run));
    run["context"]["agent"]["allow_quote_result"] = json!(true);
    run["context"]["mcp_client_id"] = json!(id);
    assert!(!allowed("run.estimate", &run));
}

#[test]
fn restrict_memory_controls() {
    let id = "134f7b69-b772-4b26-b818-afdd04152149";
    let mut cfg = json!({"project_id":id,"session_id":id,"model_hash":"off","idle_seconds":60,"confirm_company":true});
    assert!(allowed("memory.configure", &cfg));
    cfg["python"] = json!("/tmp/not-allowed");
    assert!(!allowed("memory.configure", &cfg));
    let mut doc = json!({"project_id":id,"session_id":id,"visibility":"company","text":"test"});
    assert!(!allowed("memory.publish", &doc));
    doc["confirm_company_share"] = json!(true);
    assert!(allowed("memory.publish", &doc));
    let mut local = json!({"profile_id":"mock","context":{"memory_ids":[id]}});
    assert!(!allowed("run.start", &local));
    local["profile_id"] = json!(id);
    assert!(!allowed("run.start", &local));
}

#[test]
fn restrict_frontend_draft() {
    let mut p = json!({"build":{"project_id":"12345678-1234-1234-1234-123456789abc","head":"","changes":[]},"actions":["bag"]});
    assert!(allowed("frontend.preview", &p));
    p["actions"] = json!(["script()"]);
    assert!(!allowed("frontend.preview", &p));
    p["actions"] = json!([]);
    p["url"] = json!("file:///tmp");
    assert!(!allowed("frontend.preview", &p));
}

#[test]
fn release_approval_is_bounded() {
    let p = "aaaaa000-0000-0000-0000-000000000000";
    let mut plan = json!({"project_id":p,"provider":"github","repository":"arch/demo","vercel":"","files":["index.html"],"head":"a".repeat(40),"source":"a".repeat(40),"costs":[0,0,0,0,0],"limit":100});
    assert!(allowed("release.plan", &plan));
    assert!(allowed(
        "release.open",
        &json!({"request":plan,"approval":"0".repeat(64)})
    ));
    let mut employee = plan.clone();
    employee["source"] = json!("b".repeat(40));
    employee["handoff"] = json!({"kind":"fix","title":"Hint","criteria":"Valid","evidence":"Test","rollback":"Revert","lead":"Lead","manager":"GM"});
    assert!(allowed("release.plan", &employee));
    employee["handoff"]["token"] = json!("forbidden");
    assert!(!allowed("release.plan", &employee));
    plan["token"] = json!("forbidden");
    assert!(!allowed("release.plan", &plan));
    let mut op = json!({"project_id":p,"revision":1,"action":"deploy","confirmation":""});
    assert!(allowed("release.act", &op));
    op["action"] = json!("merge");
    assert!(!allowed("release.act", &op));
}

#[test]
fn restrict_cloud_decisions() {
    let mut r = json!({"project_id":"12345678-1234-1234-1234-123456789abc","head":"","previous":"","environment":"staging","workload":"site","limit":100,"quotes":[[99,0,0,0,0],null,null,null]});
    assert!(allowed("cloud.compare", &r));
    assert!(allowed(
        "cloud.approve",
        &json!({"request":r,"option":0,"approval":"b".repeat(64)})
    ));
    r["override"] = json!(true);
    assert!(!allowed("cloud.compare", &r));
    assert!(!allowed(
        "cloud.convene",
        &json!({"request":r,"option":0,"approval":"b".repeat(64)})
    ));
}

#[test]
fn restrict_infrastructure() {
    let mut r = json!({"project_id":"134f7b69-b772-4b26-b818-afdd04152149","head":"a".repeat(40),"deployment":"b".repeat(40),"service":"frontend","mode":"simulate","account":"","image":"","action":"create","revision":0});
    assert!(allowed("infra.preview", &r));
    assert!(allowed(
        "infra.apply",
        &json!({"request":r,"approval":"b".repeat(64),"confirmation":""})
    ));
    r["url"] = json!("https://example.org");
    assert!(!allowed("infra.preview", &r));
}

#[test]
fn official_catalog_only_allows_bounded_decisions() {
    let mut p = json!({"project_id":"134f7b69-b772-4b26-b818-afdd04152149","session_id":"","key":"render-api","action":"sync","revision":0,"approval":""});
    assert!(allowed("official.change", &p));
    p["url"] = json!("https://example.invalid");
    assert!(!allowed("official.change", &p));
}

fn workflow_allowed(method: &str, p: &Value) -> bool {
    if !uuid(&p["project_id"]) || !p["revision"].is_u64() {
        return false;
    }
    let count = |v: &Value, n| v.as_object().is_some_and(|o| o.len() == n);
    let label = |v: &Value| {
        v.as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 96)
    };
    if method == "workflow.submit" {
        return count(p, 4) && label(&p["task"]) && uuid(&p["run_id"]);
    }
    if method == "workflow.preview" || method == "workflow.start" {
        return label(&p["task"])
            && p["max_output_tokens"]
                .as_u64()
                .is_some_and(|n| (1..=4096).contains(&n))
            && (count(p, 4)
                || method == "workflow.start"
                    && count(p, 5)
                    && p["approval"].as_str().is_some_and(|s| {
                        s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
                    }));
    }
    let c = &p["command"];
    if !count(p, 3) || !label(&c["id"]) {
        return false;
    }
    match c["kind"].as_str() {
        Some("launch") => {
            count(c, 5)
                && uuid(&c["session"])
                && label(&c["goal"])
                && c.get("template").is_some_and(|v| v.is_null() || label(v))
        }
        Some("authorize") => {
            count(c, 4)
                && uuid(&c["profile_id"])
                && c["limit_usd_micro"]
                    .as_u64()
                    .is_some_and(|n| (1..=9_007_199_254_740_991).contains(&n))
        }
        Some("automate") => count(c, 3) && c["enabled"].is_boolean(),
        Some("review") => count(c, 4) && c["accept"].is_boolean() && label(&c["reason"]),
        Some("complete_task" | "resume" | "cancel") => count(c, 2),
        Some("extend") => count(c, 3) && label(&c["reason"]),
        _ => false,
    }
}
#[test]
fn workflow_owner_boundary() {
    let mut p = json!({"project_id":"12345678-1234-1234-1234-123456789abc","revision":1,
    "command":{"kind":"automate","id":"job","enabled":true}});
    assert!(allowed("workflow.change", &p));
    p["command"]["actor"] = json!("owner");
    assert!(!allowed("workflow.change", &p));
    p["command"] = json!({"kind":"submit_stage","id":"job"});
    assert!(!allowed("workflow.change", &p));
}
