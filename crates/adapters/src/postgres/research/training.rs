//! Department onboarding for an adopted, pinned local capability.
//! Reproduction tests exercise the installation, not the member's LLM.
use super::{Failure, INVALID, Rejected, Store, payload, recipes, results, sandbox, sensitive};
use arch_runtime::training::{Action, Decision, Query};
use serde_json::{Value, json};
use std::time::Instant;
use tokio::sync::watch;
use tokio_postgres::{Error, Transaction};

const DENIED: Failure = Rejected("training_denied");
const STALE: Failure = Rejected("training_stale");
const SUITE: &str = "handover-v1";

pub(crate) async fn list(tx: &Transaction<'_>, q: Query) -> Result<Value, Failure> {
    // Reject unrelated studies before planning or taking locks on the roster,
    // lessons and usage history. Recheck the scope in the detail query as well.
    tx.query_opt(
        "SELECT FROM rd_study t JOIN session s ON s.id=t.session_id
         WHERE s.project_id=$1 AND t.id=$2",
        &[&q.project_id, &q.study_id],
    )
    .await?
    .ok_or(DENIED)?;
    // This is an interactive, single-study lookup over several nested views.
    tx.batch_execute("SET LOCAL jit = off").await?;
    let data=tx.query_opt("SELECT jsonb_build_object(
        'revision',c.revision,'qa_available',EXISTS(SELECT FROM rd_team WHERE session_id=c.report->>'qa_session'),
        'departments',coalesce((SELECT jsonb_agg(jsonb_build_object(
            'department_id',d.id,'name',d.name,'course',coalesce(p.seq,0),'published',coalesce(p.action='publish',false),
            'members',coalesce((SELECT jsonb_agg(jsonb_build_object(
                'name',r.name,'session_id',r.session_id,'title',r.title,'state',r.state,'progress',r.progress,
                'uses',(SELECT count(*) FROM training_use WHERE grant_seq=r.progress),
                'report',(SELECT details FROM training_note WHERE course=r.course AND session_id=r.session_id
                   AND action IN ('passed','failed') ORDER BY seq DESC LIMIT 1)
            ) ORDER BY r.name) FROM training_roster r WHERE r.course=p.seq),'[]')
        ) ORDER BY p.action='publish' DESC NULLS LAST,d.name)
        FROM department d LEFT JOIN training_latest p ON p.department_id=d.id AND p.revision=c.revision
        WHERE p.seq IS NOT NULL OR EXISTS(SELECT FROM live_session l WHERE l.project_id=c.project_id
             AND l.department_id=d.id)),'[]'),
        'history',coalesce((SELECT jsonb_agg(x ORDER BY seq DESC) FROM (
             SELECT n.seq,n.action,n.created_at,n.revision,n.course,n.details->>'reason' AS reason,n.details->'score' AS score,
               n.details->>'qa' AS qa,n.details->>'suite' AS suite,n.details->>'error' AS error,
               d.name AS department,e.name AS employee
             FROM training_note n JOIN rd_history h ON h.revision=n.revision
             JOIN department d ON d.id=n.department_id LEFT JOIN assignment a USING(session_id)
             LEFT JOIN employee e ON e.agent_id=a.agent_id
             WHERE h.study_id=c.id ORDER BY n.seq DESC LIMIT 20
        ) x),'[]'))
        ,c.family FROM rd_current c WHERE c.project_id=$1 AND c.id=$2",
        &[&q.project_id,&q.study_id]).await?.ok_or(DENIED)?;
    let mut result: Value = data.get(0);
    let family: &str = data.get(1);
    if let Some(demo) = lesson(family).first() {
        result["example_output"] = json!(demo.expected);
    }
    Ok(result)
}

pub(crate) async fn decide(tx: &Transaction<'_>, d: Decision) -> Result<Value, Failure> {
    let reason = d.reason.trim();
    if reason.is_empty() || d.reason.len() > 512 || d.reason.contains('\0') {
        return Err(INVALID);
    }
    if sensitive(reason) {
        return Err(Rejected("sensitive_input"));
    }
    let row=tx.query_opt("SELECT c.revision,c.state,c.available,c.family,c.report->>'sha256',
        coalesce(p.seq,0),coalesce(p.action='publish',false),
        EXISTS(SELECT FROM live_session l WHERE l.project_id=c.project_id AND l.department_id=$3),
        EXISTS(SELECT FROM rd_team WHERE session_id=c.report->>'qa_session')
        FROM rd_current c LEFT JOIN training_latest p ON p.revision=c.revision AND p.department_id=$3
        WHERE c.project_id=$1 AND c.id=$2",&[&d.project_id,&d.study_id,&d.department_id]).await?.ok_or(DENIED)?;
    if row.get::<_, i64>(0) != d.revision || row.get::<_, i64>(5) != d.course {
        return Err(STALE);
    }
    if row.get::<_, &str>(1) != "adopt" {
        return Err(DENIED);
    }
    let hash = recipes::digest(row.get(3));
    let current = row.get::<_, bool>(2) && row.get::<_, Option<&str>>(4) == Some(hash.as_str());
    let published = row.get::<_, bool>(6);
    let action = match (&d.action, &d.session_id, d.progress) {
        (Action::Publish, None, None)
            if current && !published && row.get::<_, bool>(7) && row.get::<_, bool>(8) =>
        {
            "publish"
        }
        (Action::Withdraw, None, None) if published => "withdraw",
        (action, Some(s), Some(progress)) if published => {
            let member = tx
                .query_opt(
                    "SELECT state,progress,qa_available FROM training_roster
                WHERE course=$1 AND session_id=$2",
                    &[&d.course, s],
                )
                .await?
                .ok_or(DENIED)?;
            if member.get::<_, i64>(1) != progress {
                return Err(STALE);
            }
            match (action, member.get::<_, &str>(0)) {
                (Action::Grant, "passed") if current && member.get::<_, bool>(2) => "grant",
                (Action::Revoke, "grant" | "passed") => "revoke",
                (Action::Retry, "failed" | "revoke") if current => "retry",
                _ => return Err(DENIED),
            }
        }
        _ => return Err(DENIED),
    };
    let parent = published.then_some(d.course);
    let seq: i64 = tx
        .query_one(
            "INSERT INTO training_note(revision,department_id,course,session_id,action,details)
        VALUES($1,$2,$3,$4,$5,$6) RETURNING seq",
            &[
                &d.revision,
                &d.department_id,
                &parent,
                &d.session_id,
                &action,
                &json!({"reason":reason,"previous":d.progress.unwrap_or(d.course),"sha256":hash}),
            ],
        )
        .await?
        .get(0);
    Ok(
        json!({"action":action,"project_id":d.project_id,"department_id":d.department_id,
        "study_id":d.study_id,"revision":d.revision,"session_id":d.session_id,
        "course":parent.unwrap_or(seq),"progress":seq,"sha256":hash}),
    )
}

// Separate from R&D fixtures. Expected values are computed only in Core.
// Each member gets one demonstration and three new boundary/transfer tasks.
fn lesson(family: &str) -> Vec<recipes::Input> {
    let tasks = match family {
        "stock" => [
            "庫存檢查 8 12",
            "庫存檢查 57 56",
            "庫存檢查 0 0",
            "庫存檢查 23 24",
        ],
        "total" => [
            "批次加總 95 120 45",
            "批次加總 0 19",
            "批次加總 500000000 500000001",
            "批次加總 1 3 5 7 9 11",
        ],
        "monthly" => [
            "報價月均 TWD 1200 年繳",
            "報價月均 USD 122 年繳",
            "報價月均 TWD 0 月繳",
            "報價月均 USD 999999999 月繳",
        ],
        "compare" => [
            "比較報價 USD 1200 110",
            "比較報價 TWD 479 40",
            "比較報價 USD 480 40",
            "比較報價 USD 481 40",
        ],
        _ => return vec![],
    };
    tasks
        .iter()
        .map(|s| recipes::parse(s).expect("built-in lesson"))
        .collect()
}

pub(super) async fn pending(tx: &Transaction<'_>) -> Result<Option<tokio_postgres::Row>, Error> {
    if !tx
        .query_one(
            "SELECT EXISTS(SELECT FROM training_latest WHERE action='publish')",
            &[],
        )
        .await?
        .get::<_, bool>(0)
    {
        return Ok(None);
    }
    static HASHES: std::sync::LazyLock<[String; 4]> =
        std::sync::LazyLock::new(|| ["stock", "total", "monthly", "compare"].map(recipes::digest));
    tx.query_opt(
        "SELECT course,session_id,progress,family,qa_session,qa,study_id,revision,project_id
        FROM training_roster WHERE state IN ('queued','retry') AND qa_available AND digest=ANY($1)
        ORDER BY course,session_id LIMIT 1",
        &[&HASHES.as_slice()],
    )
    .await
}

fn grade(tasks: &[recipes::Input], out: &[Value]) -> (Vec<bool>, bool) {
    let checks: Vec<_> = tasks
        .iter()
        .enumerate()
        .map(|(i, t)| out.get(i).and_then(Value::as_str) == Some(t.expected.as_str()))
        .collect();
    let passed = checks.len() == 4 && out.len() == 4 && checks.iter().all(|v| *v);
    (checks, passed)
}

pub(super) async fn assess(
    store: &Store,
    row: tokio_postgres::Row,
    stop: watch::Receiver<()>,
) -> Result<(), Error> {
    let course: i64 = row.get(0);
    let session: &str = row.get(1);
    let previous: i64 = row.get(2);
    let family: &str = row.get(3);
    let qa: &str = row.get(4);
    let hash = recipes::digest(family);
    let start = Instant::now();
    let tasks = lesson(family);
    let input = payload(family, tasks.iter().map(|t| t.args.clone()).collect());
    let values = results(sandbox::product(&input, stop.clone()).await, tasks.len());
    let elapsed = start.elapsed().as_millis() as u64;
    let (checks, passed) = grade(&tasks, values.as_deref().unwrap_or_default());
    let action = if passed { "passed" } else { "failed" };
    let evidence = json!({"sha256":hash,"qa_session":qa,"qa":row.get::<_,&str>(5),"suite":SUITE,
        "elapsed_ms":elapsed,"practice":checks.first(),"score":checks.iter().skip(1).filter(|v|**v).count(),
        "tests":checks.get(1..),"error":values.err(),"tokens":0,"previous":previous});
    let mut client = store.client.lock().await;
    let tx = client.transaction().await?;
    if stop.has_changed().unwrap_or(true) || !store.research_slot_available(&tx).await? {
        return Ok(());
    }
    let Some(record) = tx
        .query_opt(
            "INSERT INTO training_note(revision,department_id,course,session_id,action,details)
        SELECT revision,department_id,course,session_id,$6,$7 FROM training_roster
        WHERE course=$1 AND session_id=$2 AND progress=$3 AND digest=$4 AND qa_session=$5
        AND qa_available AND state IN ('queued','retry') RETURNING seq",
            &[&course, &session, &previous, &hash, &qa, &action, &evidence],
        )
        .await?
    else {
        return Ok(());
    };
    let data = json!({"study_id":row.get::<_,&str>(6),"revision":row.get::<_,i64>(7),
        "project_id":row.get::<_,&str>(8),"course":course,"session_id":session,"sha256":hash,
        "action":action,"passed":passed,"progress":record.get::<_,i64>(0)});
    tx.query_one("SELECT rd_event('training.assessed',$1)", &[&data])
        .await?;
    tx.commit().await?;
    store.changed.send_replace(());
    store.wake.notify_one();
    Ok(())
}

#[test]
fn separate_transfer_cases() {
    for key in ["stock", "monthly", "compare", "total"] {
        let tasks = lesson(key);
        assert_eq!(tasks.len(), 4);
        for t in &tasks[1..] {
            assert_eq!(t.entry, key);
            assert!(
                t.args != tasks[0].args && recipes::cases(key).iter().all(|case| case.1 != t.args)
            );
        }
    }
    assert!(lesson("skill").is_empty());
}

#[test]
fn assessment_needs_practice_and_all_three_cases() {
    let tasks = lesson("monthly");
    let mut outputs: Vec<_> = tasks.iter().map(|t| json!(t.expected)).collect();
    assert!(grade(&tasks, &outputs).1);
    assert!(!grade(&tasks, &outputs[..3]).1);
    assert!(!grade(&tasks, &[]).1);
    outputs[0] = Value::Null;
    assert!(!grade(&tasks, &outputs).1);
    outputs[0] = json!(tasks[0].expected);
    outputs[3] = json!("wrong");
    assert!(!grade(&tasks, &outputs).1);
}
