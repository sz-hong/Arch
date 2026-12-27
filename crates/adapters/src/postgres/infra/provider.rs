//! Fixed provider endpoints and allowlisted projections. Never persist a provider body.
use super::{Failure, INVALID, Rejected};
use arch_runtime::infra::{identifier, repository};
use serde_json::{Value, json};
use std::time::Duration;

const BAD: Failure = Rejected("infra_response");

pub(super) fn plan(s: &Value, action: &str) -> Result<Value, Failure> {
    let name = s["resource"].as_str().ok_or(INVALID)?;
    let a = s["account"].as_str().ok_or(INVALID)?;
    let env = &s["environment"];
    let id = s["id"].as_str().unwrap_or("");
    let mut body = Value::Null;
    let url = match (s["target"].as_str().ok_or(INVALID)?, action) {
        ("Render Postgres", "create") => {
            body = json!({"name":name,"ownerId":a,"plan":"0.1c-256mb","region":"oregon","version":"16","ipAllowList":[]});
            "https://api.render.com/v1/postgres".into()
        }
        ("Render Postgres", "check") => format!("https://api.render.com/v1/postgres/{id}"),
        ("Render Web Service", "create") => {
            body = json!({"name":name,"ownerId":a,"type":"web_service","image":{"ownerId":a,"imagePath":s["image"]},
                "envVars":[{"key":"ARCH_ENVIRONMENT","value":env}],"autoDeployTrigger":"off",
                "serviceDetails":{"runtime":"image","region":"oregon","plan":"starter","healthCheckPath":"/health"}});
            "https://api.render.com/v1/services".into()
        }
        ("Render Web Service", "deploy" | "rollback") => {
            let image = s["image"].as_str().ok_or(INVALID)?;
            if repository(image).is_none() || repository(image) != s["source"].as_str() {
                return Err(INVALID);
            }
            body = json!({"imageUrl":image});
            format!("https://api.render.com/v1/services/{id}/deploys")
        }
        ("Render Web Service", "check") => {
            let dep = s["deploy"].as_str().ok_or(INVALID)?;
            format!("https://api.render.com/v1/services/{id}/deploys/{dep}")
        }
        ("Cloudflare Pages", op) => {
            let root = format!("https://api.cloudflare.com/client/v4/accounts/{a}/pages/projects");
            match op {
                "create" => {
                    body = json!({"name":name,"production_branch":"main","deployment_configs":{"production":{"env_vars":{"ARCH_ENVIRONMENT":{"type":"plain_text","value":env}}}}});
                    root
                }
                "check" => format!("{root}/{name}"),
                "rollback" => {
                    let prev = s["previous"].as_str().ok_or(INVALID)?;
                    format!("{root}/{name}/deployments/{prev}/rollback")
                }
                _ => return Err(INVALID),
            }
        }
        ("Vercel", "create") => {
            body = json!({"name":name,"framework":null,"environmentVariables":[{"key":"ARCH_ENVIRONMENT","value":env,"type":"plain","target":["production","preview","development"]}]});
            format!("https://api.vercel.com/v11/projects?teamId={a}")
        }
        ("Vercel", "check") => format!("https://api.vercel.com/v9/projects/{id}?teamId={a}"),
        ("Vercel", "billing") => {
            let from = s["period"].as_str().ok_or(INVALID)?;
            let to = s["tomorrow"].as_str().ok_or(INVALID)?;
            format!(
                "https://api.vercel.com/v1/billing/charges?teamId={a}&from={from}-01T00:00:00Z&to={to}T00:00:00Z"
            )
        }
        _ => return Err(INVALID),
    };
    Ok(
        json!({"method":if matches!(action,"check"|"billing"){"GET"}else{"POST"},"url":url,"body":body}),
    )
}

fn remote_id(v: &Value, prefix: &str) -> Result<Value, Failure> {
    if v.as_str().is_some_and(|id| identifier(id, prefix)) {
        Ok(v.clone())
    } else {
        Err(BAD)
    }
}

fn charges(s: &mut Value, bytes: &[u8]) -> Result<(), Failure> {
    let mut sum = 0.0;
    let mut rows = 0;
    for line in std::str::from_utf8(bytes)
        .map_err(|_| BAD)?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let v: Value = serde_json::from_str(line).map_err(|_| BAD)?;
        if v["SubAccountId"] != s["account"] || v["Tags"]["ProjectId"] != s["id"] {
            continue;
        }
        if v["BillingCurrency"] != "USD" {
            return Err(BAD);
        }
        sum += v["BilledCost"].as_f64().ok_or(BAD)?;
        rows += 1;
    }
    if rows == 0 {
        return Err(Rejected("infra_no_charges"));
    }
    if !(-1e9..=1e9).contains(&sum) {
        return Err(BAD);
    }
    let days = s["days"].as_f64().ok_or(BAD)?;
    let elapsed = s["elapsed"].as_f64().ok_or(BAD)?;
    s["bill"] = json!({"period":s["period"],"spent":(100.0*sum).round() as i64,"rows":rows,
        "forecast":(100.0*sum*days/elapsed).round() as i64,"through":elapsed as u32});
    s["phase"] = json!("synced");
    Ok(())
}

pub(super) fn receive(s: &mut Value, action: &str, bytes: &[u8]) -> Result<(), Failure> {
    if action == "billing" {
        return charges(s, bytes);
    }
    let v: Value = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    let phase = match (s["target"].as_str().ok_or(BAD)?, action) {
        ("Render Web Service", "create") => {
            let srv = &v["service"];
            if srv["name"] != s["resource"] || srv["ownerId"] != s["account"] {
                return Err(BAD);
            }
            s["id"] = remote_id(&srv["id"], "srv-")?;
            s["deploy"] = remote_id(&v["deployId"], "dep-")?;
            "building"
        }
        ("Render Web Service", "deploy" | "rollback") => {
            s["deploy"] = remote_id(&v["id"], "dep-")?;
            "building"
        }
        ("Render Web Service", "check") => {
            if v["id"] != s["deploy"] {
                return Err(BAD);
            }
            match v["status"].as_str() {
                Some("live") => {
                    if s["healthy"] != s["image"] {
                        s["previous"] = s["healthy"].clone();
                        s["healthy"] = s["image"].clone();
                    }
                    "ready"
                }
                Some(
                    "created"
                    | "queued"
                    | "build_in_progress"
                    | "update_in_progress"
                    | "pre_deploy_in_progress",
                ) => "building",
                Some(
                    "deactivated" | "build_failed" | "update_failed" | "pre_deploy_failed"
                    | "canceled",
                ) => "failed",
                _ => return Err(BAD),
            }
        }
        ("Render Postgres", _) => {
            if v["name"] != s["resource"] || v["owner"]["id"] != s["account"] {
                return Err(BAD);
            }
            if action == "create" {
                s["id"] = remote_id(&v["id"], "dpg-")?
            }
            if v["id"] != s["id"] {
                return Err(BAD);
            }
            match v["status"].as_str() {
                Some("available") => "ready",
                Some(
                    "creating" | "updating_instance" | "recovery_in_progress" | "config_restart",
                ) => "building",
                Some("unavailable" | "recovery_failed" | "suspended") => "failed",
                _ => "unknown",
            }
        }
        ("Cloudflare Pages", _) => {
            if v["success"] != true {
                return Err(BAD);
            }
            let p = &v["result"];
            if action == "rollback" {
                if p["id"] != s["previous"] {
                    return Err(BAD);
                }
                "building"
            } else {
                if p["name"] != s["resource"] {
                    return Err(BAD);
                }
                if action == "create" {
                    s["id"] = remote_id(&p["id"], "")?
                }
                if p["id"] != s["id"] {
                    return Err(BAD);
                }
                let dep = &p["canonical_deployment"];
                if dep.is_null() {
                    "empty"
                } else if dep["environment"] == "production"
                    && dep["latest_stage"]["status"] == "success"
                {
                    let id = remote_id(&dep["id"], "")?;
                    if s["healthy"] != id {
                        s["previous"] = s["healthy"].clone();
                        s["healthy"] = id;
                    }
                    "ready"
                } else {
                    "unknown"
                }
            }
        }
        ("Vercel", _) => {
            if v["accountId"] != s["account"] || v["name"] != s["resource"] {
                return Err(BAD);
            }
            if action == "create" {
                s["id"] = remote_id(&v["id"], "prj_")?
            }
            if v["id"] != s["id"] {
                return Err(BAD);
            }
            let dep = &v["latestDeployments"][0];
            if dep.is_null() {
                "empty"
            } else {
                match dep["readyState"].as_str() {
                    Some("READY") => "ready",
                    Some("ERROR" | "CANCELED") => "failed",
                    Some("BUILDING" | "QUEUED" | "INITIALIZING") => "building",
                    _ => "unknown",
                }
            }
        }
        _ => return Err(BAD),
    };
    s["phase"] = json!(phase);
    Ok(())
}

pub(super) fn simulate(s: &mut Value, action: &str) -> Result<(), Failure> {
    let name = &s["resource"];
    let a = &s["account"];
    let response = match (s["target"].as_str(), action) {
        (Some("Vercel"), "billing") => {
            json!({"SubAccountId":a,"Tags":{"ProjectId":s["id"]},"BillingCurrency":"USD","BilledCost":3.25})
        }
        (Some("Vercel"), _) => json!({"accountId":a,"id":"prj_demo","name":name}),
        (Some("Cloudflare Pages"), _) => json!({"success":true,"result":{"id":"demo","name":name}}),
        (Some("Render Postgres"), _) => {
            json!({"owner":{"id":a},"id":"dpg-demo","name":name,"status":"available"})
        }
        (_, "create") => {
            json!({"service":{"id":"srv-demo","name":name,"ownerId":a},"deployId":"dep-demo"})
        }
        (_, "check") => json!({"id":s["deploy"],"status":"live"}),
        _ => json!({"id":"dep-demo"}),
    };
    receive(s, action, response.to_string().as_bytes())?;
    if s["phase"] == "building" {
        simulate(s, "check")?
    }
    Ok(())
}

pub(super) async fn send(plan: &Value, key: &str) -> Result<Vec<u8>, Failure> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| BAD)?;
    let url = plan["url"].as_str().ok_or(INVALID)?;
    let req = if plan["method"] == "GET" {
        client.get(url)
    } else if plan["body"].is_null() {
        client.post(url)
    } else {
        client.post(url).json(&plan["body"])
    };
    let mut res = req
        .bearer_auth(key)
        .send()
        .await
        .map_err(|_| Rejected("infra_network"))?;
    if !res.status().is_success() {
        return Err(Rejected(match res.status().as_u16() {
            401 | 403 => "infra_access",
            429 => "infra_rate",
            _ => "infra_remote",
        }));
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| BAD)? {
        if data.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err(BAD);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_are_project_and_team_scoped() {
        let mut s =
            json!({"account":"team_x","id":"prj_z","period":"2026-02","days":28,"elapsed":7});
        let rows=br#"{"SubAccountId":"team_other","Tags":{"ProjectId":"prj_z"},"BilledCost":5}
{"SubAccountId":"team_x","Tags":{},"BilledCost":10}
{"SubAccountId":"team_x","Tags":{"ProjectId":"prj_z"},"BilledCost":1.23,"BillingCurrency":"USD","private":"discard"}
{"SubAccountId":"team_x","Tags":{"ProjectId":"prj_z"},"BilledCost":-0.2,"BillingCurrency":"USD"}"#;
        assert!(charges(&mut s, rows).is_ok());
        assert_eq!(
            s["bill"],
            json!({"spent":103,"rows":2,"forecast":412,"through":7,"period":"2026-02"})
        );
        assert!(!s.to_string().contains("discard"));
        assert!(charges(&mut s, b"").is_err());
        assert!(charges(&mut s,br#"{"SubAccountId":"team_x","Tags":{"ProjectId":"prj_z"},"BilledCost":1,"BillingCurrency":"EUR"}"#).is_err());
    }

    #[test]
    fn pages_rollback_uses_only_observed_successful_production_ids() {
        let mut s = json!({"target":"Cloudflare Pages","account":"demo","resource":"arch-demo","id":"ours"});
        for (id, env) in [
            ("one", "production"),
            ("two", "preview"),
            ("three", "production"),
        ] {
            let response = json!({"success":true,"result":{"id":"ours","name":"arch-demo","canonical_deployment":{"id":id,"environment":env,"latest_stage":{"status":"success"}}}});
            assert!(receive(&mut s, "check", response.to_string().as_bytes()).is_ok());
        }
        assert_eq!(s["healthy"], "three");
        assert!(
            plan(&s, "rollback").unwrap_or_default()["url"]
                .as_str()
                .unwrap()
                .ends_with("/one/rollback")
        );
        assert!(
            receive(
                &mut s,
                "check",
                br#"{"success":true,"result":{"name":"arch-demo","id":"other"}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn reject_malformed_ids_and_mismatched_deploys() {
        let mut s = json!({"target":"Render Web Service","deploy":"dep-old"});
        assert!(receive(&mut s, "deploy", br#"{"id":"dep-../evil"}"#).is_err());
        assert!(receive(&mut s, "check", br#"{"id":"dep-x","status":"live"}"#).is_err());
        assert!(repository("docker.io/author/service:latest").is_none());
    }
}
