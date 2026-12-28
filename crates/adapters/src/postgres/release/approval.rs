//! GitHub returns review creation order, which can differ from submission order.
use serde_json::{Value, json};

const DENIED: &str = "release_reviews";
type Result<T> = std::result::Result<T, &'static str>;

fn login(user: &Value) -> Result<&str> {
    user["login"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(DENIED)
}

fn time(v: &Value) -> Result<&str> {
    let s = v.as_str().ok_or(DENIED)?;
    if s.len() != 20
        || !s.bytes().zip(b"0000-00-00T00:00:00Z").all(|(a, b)| {
            if *b == b'0' {
                a.is_ascii_digit()
            } else {
                a == *b
            }
        })
    {
        return Err(DENIED);
    }
    Ok(s)
}

pub(super) fn verify(request: &Value, pr: &Value, reviews: &Value, sha: &str) -> Result<Value> {
    let names = &request["handoff"];
    let lead = names["lead"].as_str().ok_or(DENIED)?;
    let manager = names["manager"].as_str().ok_or(DENIED)?;
    let author = login(&pr["user"])?;
    let merged = time(&pr["merged_at"])?;
    if !pr["head"]["repo"]["full_name"]
        .as_str()
        .ok_or(DENIED)?
        .eq_ignore_ascii_case(request["repository"].as_str().ok_or(DENIED)?)
        || lead.eq_ignore_ascii_case(manager)
        || lead.eq_ignore_ascii_case(author)
        || manager.eq_ignore_ascii_case(author)
    {
        return Err(DENIED);
    }
    // A full page might hide a later change request. Fail closed.
    let rows = reviews.as_array().filter(|a| a.len() < 100).ok_or(DENIED)?;
    let mut approvals = [None, None];
    let mut last_rejection = "";
    for r in rows {
        if r["commit_id"] != sha || r["state"] == "COMMENTED" || r["state"] == "PENDING" {
            continue;
        }
        let who = login(&r["user"])?;
        let Some(role) = [lead, manager]
            .iter()
            .position(|n| who.eq_ignore_ascii_case(n))
        else {
            continue;
        };
        let at = time(&r["submitted_at"])?;
        if at >= merged {
            return Err(DENIED);
        }
        match r["state"].as_str() {
            Some("APPROVED") => {
                let id = r["id"].as_u64().ok_or(DENIED)?;
                if approvals[role].is_none_or(|(prior, _)| at > prior) {
                    approvals[role] = Some((at, id));
                }
            }
            Some("CHANGES_REQUESTED" | "DISMISSED") => last_rejection = last_rejection.max(at),
            _ => return Err(DENIED),
        }
    }
    let [Some((first, a)), Some((second, b))] = approvals else {
        return Err(DENIED);
    };
    if a == b || first <= last_rejection || second <= first {
        return Err(DENIED);
    }
    Ok(
        json!({"commit":sha,"lead":{"login":lead,"review_id":a,"at":first},
        "manager":{"login":manager,"review_id":b,"at":second}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_ordered_distinct_approvals_on_latest_commit_before_merge() {
        let req = json!({"repository":"org/app","handoff":{"lead":"lead","manager":"gm"}});
        let mut pr = json!({"user":{"login":"bot"},"merged_at":"2026-01-01T00:10:00Z","head":{"repo":{"full_name":"org/app"}}});
        let review = |user: &str, id: u64| {
            json!({"user":{"login":user},"commit_id":"sha","id":id,"state":"APPROVED",
            "submitted_at":format!("2026-01-01T00:0{id}:00Z")})
        };
        let lead = review("Lead", 1);
        let gm = review("gm", 2);
        let valid = json!([gm, lead]);
        assert_eq!(
            verify(&req, &pr, &valid, "sha").unwrap()["lead"]["review_id"],
            1
        );
        let mut dismissed = lead.clone();
        dismissed["state"] = json!("DISMISSED");
        let mut changes = review("lead", 3);
        changes["state"] = json!("CHANGES_REQUESTED");
        for invalid in [
            json!([]),
            json!([lead]),
            json!([lead, dismissed, gm]),
            json!([lead, gm, changes]),
            json!([review("gm", 1), review("Lead", 2)]),
            json!([lead, review("Other", 2)]),
            json!([lead, gm, review("lead", 4)]),
            json!(vec![gm.clone(); 100]),
        ] {
            assert_eq!(verify(&req, &pr, &invalid, "sha"), Err(DENIED));
        }
        assert_eq!(verify(&req, &pr, &valid, "different"), Err(DENIED));
        pr["merged_at"] = json!("2026-01-01T00:01:30Z");
        assert_eq!(verify(&req, &pr, &valid, "sha"), Err(DENIED));
        pr["merged_at"] = json!("2026-01-01T00:10:00Z");
        pr["user"]["login"] = json!("GM");
        assert_eq!(verify(&req, &pr, &valid, "sha"), Err(DENIED));
    }
}
