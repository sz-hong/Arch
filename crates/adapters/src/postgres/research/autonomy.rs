//! Candidate generation and local QA happen on the idle worker. A comparison
//! pins their evidence before any outbound data can be approved.
use super::{Failure, INVALID, Rejected, holdout, recipes};
use crate::postgres::experiment;
use arch_runtime::{
    MAX_MONEY,
    experiment::Case,
    profile::Limits,
    research::{Comparison, Query, signals},
    skills,
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

const DENIED: Failure = Rejected("autonomy_denied");
const STALE: Failure = Rejected("autonomy_stale");

fn verified(a: &Value) -> Option<Vec<Case>> {
    let family = a["family"].as_str()?;
    let h = &a["report"]["holdout"];
    let cases = holdout::suite(family, a["id"].as_str()?, h["seed_revision"].as_i64()?);
    let (prompt, skill) = holdout::candidates(family);
    (cases.len() == 3
        && h["passed"] == true
        && h["checks"] == json!([true, true, true])
        && h["suite"] == holdout::VERSION
        && h["prompt"] == prompt
        && h["skill"] == skill
        && h["sha256"] == holdout::digest(family, &cases))
    .then_some(cases)
}

fn reserve(a: &Value, mode: &str, limit: i64) -> Option<i64> {
    let price = |key: &str| {
        serde_json::from_value::<Limits>(a[key].clone())
            .ok()?
            .reserve(limit)
    };
    let baseline = price("limits_json")?;
    let candidate = match mode {
        "model" => price("alternate_limits")?,
        "workflow" => 0,
        "prompt" | "skill" => baseline,
        _ => return None,
    };
    baseline
        .checked_add(candidate)?
        .checked_mul(3)
        .filter(|x| *x <= MAX_MONEY)
}

// Use a stable, completed, metered source. No old input or output is copied.
const SOURCE: &str = "SELECT r.id,r.max_output_tokens FROM rd_sample x JOIN run r ON r.id=x.run_id
    WHERE x.session_id=$1 AND x.profile_id=$2 AND x.family=$3 AND r.state='completed'
    ORDER BY r.created_at,r.id LIMIT 1";

pub(crate) async fn list(tx: &Transaction<'_>, q: Query) -> Result<Value, Failure> {
    if q.before.is_some_and(|v| v <= 0) {
        return Err(INVALID);
    }
    let rows=tx.query("SELECT to_jsonb(c),to_jsonb(m),coalesce((
        SELECT jsonb_object_agg(x.mode,x.branch_id) FROM rd_comparison x WHERE x.proof=c.proof_id),'{}'),
        (SELECT count(*) FROM rd_sample a JOIN run r ON r.id=a.run_id
         WHERE a.session_id=c.session_id AND a.profile_id=c.profile_id AND a.family=c.family
         AND r.state='completed' AND a.correct IS FALSE)
        FROM rd_authority c JOIN rd_metrics m USING(id) WHERE c.project_id=$1
        AND ($2::bigint IS NULL OR c.seq<$2) ORDER BY c.seq DESC LIMIT 21",&[&q.project_id,&q.before]).await?;
    let mut items = Vec::new();
    for row in rows.iter().take(20) {
        let a: Value = row.get(0);
        let metrics: Value = row.get(1);
        let family = a["family"].as_str().ok_or(DENIED)?;
        let paid = a["kind"] == "chat_completions";
        let proof = &a["report"]["holdout"];
        let fresh = verified(&a).is_some();
        let mut budgets = json!({});
        if fresh
            && paid
            && a["ready"] == true
            && let Some(source) = tx
                .query_opt(
                    SOURCE,
                    &[
                        &a["session_id"].as_str(),
                        &a["profile_id"].as_str(),
                        &family,
                    ],
                )
                .await?
        {
            for mode in ["workflow", "prompt", "skill", "model"] {
                budgets[mode] = json!(reserve(&a, mode, source.get(1)));
            }
        }
        let errors: i64 = row.get(3);
        let tags = signals(
            metrics["samples"].as_i64().unwrap_or(0),
            errors,
            0,
            metrics["cost"].as_i64().unwrap_or(0),
        );
        items.push(json!({"study_id":a["id"],"seq":a["seq"],"employee":a["employee"],"session_id":a["session_id"],
            "model":a["model"],"contract":recipes::contract(family),"state":a["state"],"revision":a["revision"],
            "generation":a["generation"],"signals":tags,"metrics":metrics,"mismatches":errors,"simulated":!paid,
            "author":a["report"]["author"],"qa":a["report"]["qa"],"holdout":proof,"fresh":fresh,
            "ready":a["ready"],"alternate_model":a["alternate_model"],"budgets":budgets,"branches":row.get::<_,Value>(2)}));
    }
    // Include non-numeric work. Group by assignment AND profile. Only latest
    // adjudications count; provider faults and pending invoices are excluded.
    let alerts:Vec<Value>=tx.query("SELECT jsonb_build_object('session_id',w.session_id,'employee',m.name,
        'profile_id',w.profile_id,'model',w.model,'cost',sum(w.actual),'returns',count(*) FILTER(WHERE
        w.verdict='return' AND w.causes && ARRAY['agent','model','knowledge','skill']),
        'units',count(*)) FROM perf_run w JOIN perf_member m ON m.session_id=w.session_id
        WHERE w.project_id=$1 AND m.active AND w.task='direct' AND w.state='completed'
        AND NOT w.simulated AND w.usage='settled' AND w.dispatched
        GROUP BY w.session_id,w.profile_id,w.model,m.name
        HAVING sum(w.actual)>=10000 OR count(*) FILTER(WHERE w.verdict='return' AND
          w.causes && ARRAY['agent','model','knowledge','skill'])>=2
        ORDER BY sum(w.actual) DESC,w.session_id,w.profile_id LIMIT 20",&[&q.project_id]).await?
        .iter().map(|r|{
            let mut v:Value=r.get(0);
            v["signals"]=json!(signals(0,0,v["returns"].as_i64().unwrap_or(0),v["cost"].as_i64().unwrap_or(0)));
            v
        }).collect();
    let available: i64 = tx
        .query_one(
            "SELECT coalesce((monthly_budget()->>'available')::bigint,0)",
            &[],
        )
        .await?
        .get(0);
    Ok(
        json!({"items":items,"alerts":alerts,"available":available,"before":(rows.len()>20).then(||&items[19]["seq"])}),
    )
}

pub(crate) async fn open(tx: &Transaction<'_>, d: Comparison) -> Result<Value, Failure> {
    if !(1..=MAX_MONEY).contains(&d.budget_usd_micro) {
        return Err(INVALID);
    }
    let a: Value = tx
        .query_opt(
            "SELECT to_jsonb(c) FROM rd_authority c JOIN company co ON co.id=1
        WHERE project_id=$1 AND c.id=$2 AND co.paused=0 AND c.ready AND c.kind='chat_completions'",
            &[&d.project_id, &d.study_id],
        )
        .await?
        .ok_or(DENIED)?
        .get(0);
    if a["revision"] != d.revision || a["generation"] != d.generation {
        return Err(STALE);
    }
    let cases = verified(&a).ok_or(STALE)?;
    let h = &a["report"]["holdout"];
    let mode = d.mode.as_str();
    let instruction = match mode {
        "prompt" => h["prompt"].as_str().ok_or(DENIED)?,
        "skill" => {
            skills::parse(h["skill"].as_str().ok_or(DENIED)?)
                .filter(|s| s.tools.is_empty())
                .ok_or(DENIED)?
                .body
        }
        "model" => a["alternate_model"].as_str().ok_or(DENIED)?,
        "workflow" => "本機驗證流程 · 格式檢查、數值運算、範圍外拒答",
        _ => return Err(INVALID),
    };
    if a["baseline"] == instruction {
        return Err(DENIED);
    }
    let source = tx
        .query_opt(
            SOURCE,
            &[
                &a["session_id"].as_str(),
                &a["profile_id"].as_str(),
                &a["family"].as_str(),
            ],
        )
        .await?
        .ok_or(DENIED)?;
    let cost = reserve(&a, mode, source.get(1)).ok_or(DENIED)?;
    if cost != d.budget_usd_micro {
        return Err(Rejected("experiment_budget"));
    }
    let available: bool = tx
        .query_one(
            "SELECT coalesce((monthly_budget()->>'available')::bigint,0)>=$1",
            &[&cost],
        )
        .await?
        .get(0);
    if !available {
        return Err(Rejected("budget_exceeded"));
    }
    let id:i64=tx.query_one("INSERT INTO experiment(source_run,research_session,base_revision,parent_id,instruction,cases,budget_usd_micro)
        VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",&[&source.get::<_,&str>(0),&a["author"].as_str(),
        &d.generation,&a["parent_id"].as_i64(),&instruction,&json!(cases),&cost]).await?.get(0);
    let alternate = if mode == "model" {
        a["alternate"].as_str()
    } else {
        None
    };
    if tx
        .execute(
            "INSERT INTO rd_comparison(branch_id,study_id,proof,mode,qa_session,alternate_profile)
        VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
            &[
                &id,
                &d.study_id,
                &a["proof_id"].as_i64(),
                &mode,
                &a["reviewer"].as_str(),
                &alternate,
            ],
        )
        .await?
        != 1
    {
        return Err(STALE);
    }
    let mut receipt = experiment::record(tx, id, "create", None, None, None).await?;
    receipt["study_id"] = json!(d.study_id);
    receipt["capability"] = json!(mode);
    receipt["sha256"] = h["sha256"].clone();
    Ok(receipt)
}
