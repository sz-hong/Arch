//! Evidence comes only from settled, dispatched direct work. An idle slot
//! can run a bounded synthetic trial. Only the Owner can release a version.
pub(super) mod autonomy;
mod holdout;
mod recipes;
pub(super) mod training;
use super::{Failure, Store, budget, sha256};
use crate::sandbox;
use Failure::Rejected;
use arch_runtime::{
    Operation,
    context::sensitive,
    research::{Action, Decision, Invocation, Query},
};
use serde_json::{Value, json};
use std::time::Instant;
use tokio_postgres::{Error, Transaction};

const INVALID: Failure = Rejected("invalid_request");
const STALE: Failure = Rejected("research_stale");
const DENIED: Failure = Rejected("research_denied");

// Keep research work out of the transaction settling the model invoice.
// Read at most one small page per scheduler tick, including after an upgrade.
pub(super) async fn discover(tx: &Transaction<'_>) -> Result<bool, Error> {
    let rows = tx
        .query(
            "WITH page AS MATERIALIZED (
            SELECT seq,run_id FROM event WHERE seq>(SELECT last_seq FROM rd_cursor)
            AND kind IN ('run.completed','run.failed') AND payload_json->>'usage_status'='settled'
            ORDER BY seq LIMIT 16
        )
        SELECT r.prompt,r.session_id,r.profile_id,r.project_id,r.state,left(r.output,257),r.id,p.seq
        FROM page p LEFT JOIN run r ON r.id=p.run_id AND r.dispatch_at IS NOT NULL
         AND EXISTS(SELECT FROM live_session WHERE id=r.session_id)
         AND octet_length(r.prompt)<=512 AND EXISTS(SELECT FROM usage WHERE run_id=r.id
           AND status='settled' AND input_tokens IS NOT NULL AND output_tokens IS NOT NULL) AND NOT EXISTS(SELECT FROM work_attempt WHERE run_id=r.id)
         AND NOT EXISTS(SELECT FROM collab_turn WHERE run_id=r.id)
         AND NOT EXISTS(SELECT FROM experiment_log lab WHERE lab.run_id=r.id)
         AND NOT EXISTS(SELECT FROM code_run WHERE run_id=r.id)
         AND NOT EXISTS(SELECT FROM run_context WHERE run_id=r.id AND policy->>'agent' IS NOT NULL)
        ORDER BY p.seq",
            &[],
        )
        .await?;
    for row in &rows {
        if let Some(rid) = row.get::<_, Option<&str>>(6) {
            observe(tx, rid, row).await?;
        }
    }
    if let Some(last) = rows.last() {
        tx.execute(
            "UPDATE rd_cursor SET last_seq=$1",
            &[&last.get::<_, i64>(7)],
        )
        .await?;
    }
    Ok(rows.len() == 16)
}

async fn observe(tx: &Transaction<'_>, rid: &str, row: &tokio_postgres::Row) -> Result<(), Error> {
    let prompt = row.get::<_, &str>(0).trim();
    if sensitive(prompt) {
        return Ok(());
    }
    let (session, profile, project): (&str, &str, &str) = (row.get(1), row.get(2), row.get(3));
    let (family, key, correct) = if let Some(input) = recipes::parse(prompt) {
        let ok =
            row.get::<_, &str>(4) == "completed" && row.get::<_, &str>(5).trim() == input.expected;
        (input.entry.to_string(), input.args.to_string(), Some(ok))
    } else if let Some(shape) = recipes::template(prompt) {
        (shape, prompt.to_owned(), None)
    } else {
        return Ok(());
    };
    let fingerprint = sha256(format!("{session}/{key}").as_bytes());
    tx.execute(
        "INSERT INTO rd_sample VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
        &[&rid, &session, &profile, &family, &fingerprint, &correct],
    )
    .await?;
    if let Some(study)=tx.query_opt(
        "INSERT INTO rd_study(session_id,profile_id,family)
         SELECT $1,$2,$3 WHERE NOT EXISTS(SELECT FROM rd_study WHERE session_id=$1 AND profile_id=$2 AND family=$3)
         AND EXISTS(SELECT DISTINCT fingerprint FROM rd_sample WHERE session_id=$1 AND profile_id=$2 AND family=$3 OFFSET 2)
         ON CONFLICT DO NOTHING RETURNING id", &[&session,&profile,&family]).await?{
        let data=json!({"study_id":study.get::<_,&str>(0),"project_id":project,"session_id":session,
            "profile_id":profile,"capability":recipes::contract(&family)["kind"],"run_id":rid});
        tx.query_one("SELECT rd_event('research.opened',$1)",&[&data]).await?;
    }
    Ok(())
}

pub(super) async fn list(tx: &Transaction<'_>, q: Query) -> Result<Value, Failure> {
    if q.before.is_some_and(|v| v <= 0) {
        return Err(INVALID);
    }
    let team: Value = tx
        .query_opt(
            "SELECT jsonb_build_object('archived',p.archived_at IS NOT NULL,
          'research',(SELECT count(*) FROM rd_team WHERE project_id=p.id AND template='research'),
          'qa',(SELECT count(*) FROM rd_team WHERE project_id=p.id AND template='qa'))
         FROM project p WHERE p.id=$1",
            &[&q.project_id],
        )
        .await?
        .ok_or(DENIED)?
        .get(0);
    let rows=tx.query(
        "SELECT to_jsonb(c)-'family' || jsonb_build_object(
           'metrics',to_jsonb(m)-'id',
           'uses',(SELECT count(*) FROM rd_use u JOIN rd_history h USING(revision) WHERE h.study_id=c.id),
           'last_ms',(SELECT elapsed_ms FROM rd_use u JOIN rd_history h USING(revision)
               JOIN receipt r USING(request_id) WHERE h.study_id=c.id ORDER BY r.created_at DESC LIMIT 1),
           'history',coalesce((SELECT jsonb_agg(t ORDER BY revision DESC) FROM
             (SELECT action,revision,created_at,details->>'reason' AS reason FROM rd_history
              WHERE study_id=c.id ORDER BY revision DESC LIMIT 10) t),'[]'),
           'sources',(SELECT jsonb_agg(x.run_id) FROM (SELECT r.id AS run_id FROM rd_sample a
              JOIN run r ON r.id=a.run_id WHERE a.session_id=c.session_id AND a.profile_id=c.profile_id
              AND a.family=c.family ORDER BY r.created_at DESC LIMIT 5) x)
         ),c.family FROM rd_current c JOIN rd_metrics m USING(id)
         WHERE c.project_id=$1 AND ($2::bigint IS NULL OR c.seq<$2)
         ORDER BY c.seq DESC LIMIT 21",&[&q.project_id,&q.before]).await?;
    let items: Vec<Value> = rows
        .iter()
        .take(20)
        .map(|r| {
            let mut item: Value = r.get(0);
            let family = r.get::<_, &str>(1);
            item["contract"] = recipes::contract(family);
            item["current"] = json!(item["report"]["sha256"] == recipes::digest(family));
            item
        })
        .collect();
    let before = if rows.len() > 20 {
        items[19]["seq"].clone()
    } else {
        Value::Null
    };
    Ok(json!({"team":team,"items":items,"before":before}))
}

pub(super) async fn decide(tx: &Transaction<'_>, d: Decision) -> Result<Value, Failure> {
    if d.reason.trim().is_empty() || d.reason.len() > 512 || d.reason.contains('\0') {
        return Err(INVALID);
    }
    if sensitive(&d.reason) {
        return Err(Rejected("sensitive_input"));
    }
    let row = tx
        .query_opt(
            "SELECT state,revision,available,report,session_id,family,profile_id FROM rd_current
        WHERE project_id=$1 AND id=$2",
            &[&d.project_id, &d.study_id],
        )
        .await?
        .ok_or(DENIED)?;
    if d.revision != row.get::<_, i64>(1) {
        return Err(STALE);
    }
    let report: Option<Value> = row.get(3);
    let family: &str = row.get(5);
    let available: bool = row.get(2);
    let action = match (d.action, row.get::<_, &str>(0)) {
        (Action::Adopt, "verified") if available => {
            let proof = report.as_ref().ok_or(DENIED)?;
            if proof["sha256"] != recipes::digest(family) || proof["passed"] != true {
                return Err(STALE);
            }
            if !tx
                .query_one(
                    "SELECT EXISTS(SELECT FROM rd_team WHERE session_id=$1 AND template='research')
                AND EXISTS(SELECT FROM rd_team WHERE session_id=$2 AND template='qa')",
                    &[
                        &proof["author_session"].as_str(),
                        &proof["qa_session"].as_str(),
                    ],
                )
                .await?
                .get::<_, bool>(0)
            {
                return Err(DENIED);
            }
            "adopt"
        }
        (Action::Dismiss, "queued" | "manual" | "verified" | "failed" | "retry") => "dismiss",
        (Action::Retire, "adopt") => "retire",
        (Action::Retry, "retire" | "failed" | "verified" | "dismiss")
            if available && !family.starts_with("skill-") =>
        {
            "retry"
        }
        _ => return Err(DENIED),
    };
    let hash = report.as_ref().and_then(|p| p["sha256"].as_str());
    let revision: i64 = tx
        .query_one(
            "INSERT INTO rd_history(study_id,action,details) VALUES($1,$2,$3) RETURNING revision",
            &[
                &d.study_id,
                &action,
                &json!({"reason":d.reason.trim(),"sha256":hash,"previous":d.revision}),
            ],
        )
        .await?
        .get(0);
    Ok(
        json!({"project_id":d.project_id,"session_id":row.get::<_,&str>(4),"study_id":d.study_id,
        "profile_id":row.get::<_,&str>(6),"action":action,"revision":revision,"sha256":hash}),
    )
}

fn payload(entry: &str, inputs: Vec<Value>) -> String {
    json!({"entry":entry,"source":recipes::SOURCE,"inputs":inputs}).to_string()
}

fn results(output: Result<String, &'static str>, size: usize) -> Result<Vec<Value>, &'static str> {
    let data: Value = serde_json::from_str(&output?).map_err(|_| "invalid_result")?;
    data["values"]
        .as_array()
        .filter(|v| v.len() == size)
        .cloned()
        .ok_or("invalid_result")
}

impl Store {
    pub(super) async fn research_slot_available(
        &self,
        tx: &Transaction<'_>,
    ) -> Result<bool, Error> {
        Ok(!self.paused()
            && !self.mismatch
            && budget::Limits::get(tx)
                .await?
                .gate(self.pressure())
                .is_none()
            && !budget::overrun(tx).await?
            && tx
                .query_one(
                    "SELECT NOT EXISTS(SELECT FROM tool_pending)
            AND NOT EXISTS(SELECT FROM run WHERE state IN ('running','cancelling'))",
                    &[],
                )
                .await?
                .get::<_, bool>(0))
    }

    // Called only after the regular queue has had first refusal. Nothing
    // durable is claimed before the trial, so a crash needs no lease cleanup.
    pub(super) async fn research_idle(&self) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row=tx.query_opt("SELECT id,project_id,session_id,profile_id,family,revision,author_session,author,qa_session,qa
            FROM rd_pending ORDER BY seq LIMIT 1",&[]).await?;
        let exam = if row.is_none() {
            training::pending(&tx).await?
        } else {
            None
        };
        if row.is_none() && exam.is_none() {
            return Ok(());
        }
        if !self.research_slot_available(&tx).await? {
            return Ok(());
        }
        // Do not make an idle poll look like a running build. Reserve only
        // after finding eligible work, under the same writer lock as builds.
        let Ok(_slot) = self.product_slot.try_lock() else {
            return Ok(());
        };
        if let Some(exam) = exam {
            let stop = self.stop_product.subscribe();
            tx.commit().await?;
            drop(client);
            return training::assess(self, exam, stop).await;
        }
        let Some(row) = row else { return Ok(()) };
        let id: &str = row.get(0);
        let family: &str = row.get(4);
        let revision: i64 = row.get(5);
        let author: &str = row.get(6);
        let qa: &str = row.get(8);
        let cases = recipes::cases(family);
        let extra = holdout::suite(family, id, revision);
        let stop = self.stop_product.subscribe();
        tx.commit().await?;
        drop(client);
        let start = Instant::now();
        let inputs = cases
            .iter()
            .map(|c| c.1.clone())
            .chain(
                extra
                    .iter()
                    .filter_map(|c| recipes::parse(&c.input).map(|v| v.args)),
            )
            .collect();
        let values = results(
            sandbox::product(&payload(family, inputs), stop.clone()).await,
            cases.len() + 2,
        );
        let elapsed = start.elapsed().as_millis() as u64;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if stop.has_changed().unwrap_or(true) || !self.research_slot_available(&tx).await? {
            return Ok(());
        }
        let Some(metrics) = tx
            .query_opt(
                "SELECT to_jsonb(m)-'id' FROM rd_pending p JOIN rd_metrics m USING(id)
             WHERE p.id=$1 AND revision=$2 AND author_session=$3 AND qa_session=$4",
                &[&id, &revision, &author, &qa],
            )
            .await?
        else {
            return Ok(());
        };
        let tests: Vec<Value> = cases
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"name":c.0,"passed":values.as_ref().is_ok_and(|v|v[i]==c.2)}))
            .collect();
        let transfer = holdout::evidence(
            family,
            revision,
            &extra,
            values.as_ref().map_or(&[][..], |v| &v[cases.len()..]),
        );
        let passed = transfer["passed"] == true
            && !tests.is_empty()
            && tests.iter().all(|v| v["passed"] == true);
        let hash = recipes::digest(family);
        let details = json!({"holdout":transfer,"suite":recipes::SUITE,"version":"1.0.0","sha256":hash,"author_session":author,
            "author":row.get::<_,&str>(7),"qa_session":qa,"qa":row.get::<_,&str>(9),
            "baseline":metrics.get::<_,Value>(0),"elapsed_ms":elapsed,"tests":tests,
            "passed":passed,"error":values.err(),"tokens":0,"cost":0});
        let action = if passed { "verified" } else { "failed" };
        let rev:i64=tx.query_one("INSERT INTO rd_history(study_id,action,details) VALUES($1,$2,$3) RETURNING revision",
            &[&id,&action,&details]).await?.get(0);
        let data = json!({"project_id":row.get::<_,&str>(1),"session_id":row.get::<_,&str>(2),
            "profile_id":row.get::<_,&str>(3),"study_id":id,"revision":rev,"action":action,
            "sha256":hash,"passed":passed,"capability":recipes::contract(family)["kind"]});
        tx.query_one("SELECT rd_event('research.checked',$1)", &[&data])
            .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        self.wake.notify_one();
        Ok(())
    }

    pub(super) async fn use_asset(
        &self,
        id: &str,
        op: &Operation,
        d: &Invocation,
        grant: Option<i64>,
    ) -> Result<Value, Failure> {
        let input = recipes::parse(&d.input).ok_or(Rejected("outside_contract"))?;
        let hash = sha256(&serde_json::to_vec(op).map_err(|_| INVALID)?);
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        validate(&tx, d, input.entry, grant).await?;
        if self.paused() {
            return Err(Rejected("paused"));
        }
        if let Some(row) = tx
            .query_opt(
                "SELECT request_hash,result_json FROM receipt WHERE request_id=$1",
                &[&id],
            )
            .await?
        {
            let mut data: Value = row.get(1);
            if row.get::<_, &str>(0) != hash
                || data["result_hash"] != sha256(input.expected.as_bytes())
            {
                return Err(Rejected("id_conflict"));
            }
            data["output"] = json!(input.expected);
            return Ok(data);
        }
        let _slot = self.product_slot.try_lock().map_err(|_| Rejected("busy"))?;
        if !self.research_slot_available(&tx).await? {
            return Err(Rejected("busy"));
        }
        let stop = self.stop_product.subscribe();
        tx.commit().await?;
        drop(client);
        let start = Instant::now();
        let body = payload(input.entry, vec![input.args]);
        let values = results(sandbox::product(&body, stop.clone()).await, 1).map_err(Rejected)?;
        let elapsed = start.elapsed().as_millis() as i64;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if stop.has_changed().unwrap_or(true) || self.paused() {
            return Err(Rejected("worker_interrupted"));
        }
        validate(&tx, d, input.entry, grant).await?;
        if values[0] != input.expected {
            return Err(Rejected("invalid_result"));
        }
        let mut data = json!({"project_id":d.project_id,"session_id":d.session_id,"study_id":d.study_id,
            "revision":d.revision,"sha256":recipes::digest(input.entry),"elapsed_ms":elapsed,
            "result_hash":sha256(input.expected.as_bytes()),"cost_usd_micro":0,"tokens":0,
            "capability":recipes::contract(input.entry)["kind"]});
        if let Some(grant) = grant {
            data["grant_id"] = json!(grant);
        }
        if tx
            .execute(
                "INSERT INTO receipt VALUES($1,$2,$3,now()) ON CONFLICT DO NOTHING",
                &[&id, &hash, &data],
            )
            .await?
            != 1
        {
            return Err(Rejected("id_conflict"));
        }
        let event = if let Some(grant) = grant {
            tx.execute(
                "INSERT INTO training_use VALUES($1,$2,$3)",
                &[&id, &grant, &elapsed],
            )
            .await?;
            "training.used"
        } else {
            tx.execute(
                "INSERT INTO rd_use VALUES($1,$2,$3)",
                &[&id, &d.revision, &elapsed],
            )
            .await?;
            "research.used"
        };
        tx.query_one("SELECT append_event($1,$2)", &[&event, &data])
            .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        data["output"] = json!(input.expected);
        Ok(data)
    }
}

async fn validate(
    tx: &Transaction<'_>,
    d: &Invocation,
    entry: &str,
    grant: Option<i64>,
) -> Result<(), Failure> {
    if let Some(grant) = grant {
        tx.query_opt(
            "SELECT FROM training_roster WHERE study_id=$1 AND project_id=$2 AND session_id=$3
               AND revision=$4 AND family=$5 AND digest=$6 AND state='grant' AND progress=$7",
            &[
                &d.study_id,
                &d.project_id,
                &d.session_id,
                &d.revision,
                &entry,
                &recipes::digest(entry),
                &grant,
            ],
        )
        .await?
        .ok_or(Rejected("training_denied"))?;
        return Ok(());
    }
    tx.query_opt(
        "SELECT FROM rd_current WHERE id=$1 AND project_id=$2 AND session_id=$3
        AND revision=$4 AND state='adopt' AND available AND family=$5 AND report->>'sha256'=$6",
        &[
            &d.study_id,
            &d.project_id,
            &d.session_id,
            &d.revision,
            &entry,
            &recipes::digest(entry),
        ],
    )
    .await?
    .ok_or(DENIED)?;
    Ok(())
}
