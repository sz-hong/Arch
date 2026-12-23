//! Owner analytics scoped to a single project. Never return prompt, output,
//! secrets or complete model configuration. Only reviews and referrals write.
use super::Failure;
use Failure::Rejected;
use arch_runtime::{
    context::sensitive,
    performance::{Query, Referral, Review, diagnostic, gaps, policy},
};
use serde_json::{Value, json};
use tokio_postgres::Transaction;
const DENIED: Failure = Rejected("performance_denied");
const INVALID: Failure = Rejected("invalid_request");

pub(super) async fn list(
    tx: &Transaction<'_>,
    project: &str,
    after: Option<String>,
) -> Result<Value, Failure> {
    let rows = tx
        .query(
            "SELECT to_jsonb(m),session_id FROM perf_member m WHERE project_id=$1
      AND session_id>coalesce($2,'') ORDER BY session_id LIMIT 41",
            &[&project, &after],
        )
        .await?;
    let items: Vec<Value> = rows.iter().take(40).map(|r| r.get(0)).collect();
    let after = (rows.len() > 40).then(|| rows[39].get::<_, &str>(1));
    Ok(json!({"items":items,"after":after}))
}

pub(super) async fn get(tx: &Transaction<'_>, q: Query) -> Result<Value, Failure> {
    if q.before.is_some_and(|v| v <= 0) {
        return Err(INVALID);
    }
    let scope: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&q.project_id, &q.session_id];
    let row=tx.query_opt("SELECT to_jsonb(m),template,
        (SELECT to_jsonb(a) FROM perf_stats a WHERE a.session_id=m.session_id AND NOT simulated),
        (SELECT to_jsonb(a) FROM perf_stats a WHERE a.session_id=m.session_id AND simulated),
        (SELECT coalesce(jsonb_agg(x),'[]') FROM (SELECT session_id,name FROM rd_team
         WHERE project_id=m.project_id AND template='research' AND agent_id<>m.agent_id ORDER BY name) x)
        FROM perf_member m WHERE project_id=$1 AND session_id=$2",scope).await?.ok_or(DENIED)?;
    let member: Value = row.get(0);
    let role: &str = row.get(1);
    let (focus, next) = policy(role);
    // Only count evidence the department actually owns. Project outcomes
    // are explicitly labelled and never promoted to personal qualifications.
    let evidence=match role{
      "market"=> "SELECT count(*) FROM performance_review v JOIN perf_run r ON r.run_id=v.run_id AND r.revision=v.revision
          WHERE r.project_id=$1 AND r.session_id=$2 AND NOT simulated AND 'knowledge'=ANY(v.causes)",
      "marketing"=> "SELECT count(*) FROM perf_run WHERE project_id=$1 AND session_id=$2 AND NOT simulated AND outcome='pass'",
      "engineering"=> "SELECT count(*) FROM ws_version w JOIN run r ON r.id=w.source_run
          WHERE w.project_id=$1 AND r.session_id=$2 AND w.kind='integrate'",
      "product"=> "SELECT count(*) FROM work_node WHERE project_id=$1 AND session_id=$2 AND key='product' AND state='verified'",
      "research"=> "SELECT count(*) FROM perf_asset WHERE project_id=$1 AND session_id=$2 AND action='author'",
      "qa"=> "SELECT count(*) FROM perf_asset WHERE project_id=$1 AND session_id=$2 AND action='qa'",
      "hr"=> "SELECT count(*) FROM perf_asset WHERE project_id=$1 AND session_id=$2 AND action='passed'",
      _=> "SELECT count(*) FROM work_plan p JOIN session s ON s.project_id=p.project_id
            WHERE p.project_id=$1 AND s.id=$2 AND p.state='accepted'"
    };
    let count: i64 = tx.query_one(evidence, scope).await?.get(0);
    let indicator = match role {
        "market" => "涉及知識缺口的實務退回",
        "marketing" => "已驗收交付，商業成效待查",
        "engineering" => "程式版本已整合，含模擬",
        "product" => "已驗證產品節點，含模擬",
        "research" => "通過技術驗證的版本",
        "qa" => "獨立驗證通過的研發版本",
        "hr" => "本派任合成考核通過紀錄",
        _ => "本案已驗收計畫，含模擬",
    };
    let real = row.get::<_, Option<Value>>(2).unwrap_or(Value::Null);
    let mock: Option<Value> = row.get(3);
    let research: Value = row.get(4);
    let advice = gaps(|k| real[k].as_u64().unwrap_or(0));
    let rows = tx
        .query(
            "SELECT to_jsonb(p),seq FROM perf_run p WHERE project_id=$1 AND session_id=$2
        AND ($3::bigint IS NULL OR seq<$3) ORDER BY seq DESC LIMIT 21",
            &[&q.project_id, &q.session_id, &q.before],
        )
        .await?;
    let history: Vec<Value> = rows
        .iter()
        .take(20)
        .map(|r| {
            let mut item: Value = r.get(0);
            if let Some(code) = item["error_code"].as_str() {
                item["diagnostic"] = json!(diagnostic(code));
            }
            item
        })
        .collect();
    let before = (rows.len() > 20).then(|| rows[19].get::<_, i64>(1));
    let groups:Value=tx.query_one("SELECT coalesce(jsonb_agg(x),'[]') FROM (SELECT config,profile_id,model,reported,task,simulated,skill,skill_version,
        count(*) AS attempts,count(*) FILTER(WHERE outcome='pass') AS passed,
        count(*) FILTER(WHERE outcome='return') AS returned,sum(actual) AS spend,
        count(*) FILTER(WHERE usage IN ('held','pending')) AS unsettled,max(seq) AS seq
        FROM perf_run WHERE project_id=$1 AND session_id=$2
        GROUP BY config,profile_id,model,reported,task,simulated,skill,skill_version
        ORDER BY max(seq) DESC LIMIT 24) x",scope).await?.get(0);
    let assets: Value = tx
        .query_one(
            "SELECT coalesce(jsonb_agg(x),'[]') FROM
        (SELECT * FROM perf_asset WHERE project_id=$1 AND session_id=$2
        ORDER BY created_at DESC,evidence DESC LIMIT 30) x",
            scope,
        )
        .await?
        .get(0);
    let reviews: Value = tx
        .query_one(
            "SELECT coalesce(jsonb_agg(x),'[]') FROM
        (SELECT v.* FROM performance_review v JOIN run r ON r.id=v.run_id
        WHERE r.project_id=$1 AND r.session_id=$2 ORDER BY revision DESC LIMIT 20) x",
            scope,
        )
        .await?
        .get(0);
    let inbox:Value=tx.query_one("SELECT coalesce(jsonb_agg(x),'[]') FROM
        (SELECT f.run_id,f.reason,f.created_at,p.proposal,p.config,p.model,m.name,u.reserved FROM performance_referral f JOIN usage u ON u.run_id=f.run_id
         JOIN perf_run p ON p.run_id=f.run_id JOIN perf_member m ON m.session_id=p.session_id
         WHERE p.project_id=$1 AND f.research_session=$2 ORDER BY f.created_at DESC LIMIT 20)x",scope).await?.get(0);
    Ok(
        json!({"inbox":inbox,"member":member,"policy":{"version":"evidence-v1","focus":focus,"next":next,"indicator":indicator,"count":count},
        "real":real,"mock":mock,"advice":advice,"history":history,"before":before,
        "assets":assets,"groups":groups,"research":research,"reviews":reviews}),
    )
}

pub(super) fn reason(s: &str) -> Result<&str, Failure> {
    if s.trim().is_empty() || s.len() > 512 || s.contains('\0') {
        return Err(INVALID);
    }
    if sensitive(s) {
        return Err(Rejected("sensitive_input"));
    }
    Ok(s.trim())
}

pub(super) async fn review(tx: &Transaction<'_>, d: Review) -> Result<Value, Failure> {
    if !d.valid() {
        return Err(INVALID);
    }
    let note = reason(&d.reason)?;
    let row = tx
        .query_opt(
            "SELECT revision,state,simulated FROM perf_run WHERE project_id=$1 AND session_id=$2
        AND run_id=$3 AND state IN ('completed','failed') AND dispatched",
            &[&d.project_id, &d.session_id, &d.run_id],
        )
        .await?
        .ok_or(DENIED)?;
    if d.revision != row.get::<_, i64>(0) {
        return Err(Rejected("performance_stale"));
    }
    if d.verdict != "unknown" && row.get::<_, &str>(1) != "completed" {
        return Err(DENIED);
    }
    let revision: i64 = tx
        .query_one(
            "INSERT INTO performance_review(run_id,verdict,causes,reason)
        VALUES($1,$2,$3,$4) RETURNING revision",
            &[&d.run_id, &d.verdict, &d.causes, &note],
        )
        .await?
        .get(0);
    Ok(
        json!({"revision":revision,"project_id":d.project_id,"session_id":d.session_id,
        "run_id":d.run_id,"action":d.verdict,"simulated":row.get::<_,bool>(2),"causes":d.causes}),
    )
}

pub(super) async fn refer(tx: &Transaction<'_>, d: Referral) -> Result<Value, Failure> {
    let note = reason(&d.reason)?;
    // This is only a referral. It never creates a branch, work item or grant.
    let row=tx.query_opt("INSERT INTO performance_referral(run_id,research_session,reason)
        SELECT p.run_id,r.session_id,$5 FROM perf_run p JOIN live_session l ON l.id=p.session_id
        JOIN rd_team r ON r.project_id=p.project_id AND r.template='research' AND r.agent_id<>l.agent_id
        WHERE p.project_id=$1 AND p.session_id=$2 AND p.run_id=$3 AND r.session_id=$4
        AND p.proposal IS NOT NULL ON CONFLICT DO NOTHING RETURNING run_id",
        &[&d.project_id,&d.session_id,&d.run_id,&d.research_session,&note]).await?;
    row.ok_or(DENIED)?;
    Ok(
        json!({"project_id":d.project_id,"session_id":d.session_id,"run_id":d.run_id,
        "research_session":d.research_session,"action":"refer"}),
    )
}

// Expand typed evidence edges first, then return bounded, source-linked paths.
// A model completion alone cannot qualify as a successful delivery.
pub(super) async fn graph(
    store: &super::Store,
    project: &str,
    session: Option<String>,
    query: &str,
) -> Result<Value, Failure> {
    if query.len() > 128 || query.contains('\0') || query.split_whitespace().count() > 5 {
        return Err(INVALID);
    }
    if sensitive(query) {
        return Err(Rejected("sensitive_input"));
    }
    if let Some(session_id) = session {
        // The existing retriever enforces reader scope, vector fallback and
        // graph traversal limits. Recheck both ends after its transaction.
        let search = store
            .search(arch_runtime::memory::Search {
                project_id: project.to_owned(),
                session_id: session_id.clone(),
                query: query.to_owned(),
                visibility: None,
                limit: Some(16),
                hops: Some(2),
                semantic: None,
            })
            .await?;
        let ids: Vec<_> = search["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["source_id"].as_str())
            .collect();
        let client = store.client.lock().await;
        let data:Value=client.query_one("WITH visible AS MATERIALIZED (
              SELECT id FROM memory_visible($1,$2) WHERE project_id=$1 AND id=ANY($3)
            )
            SELECT coalesce(jsonb_agg(x),'[]') FROM (
              SELECT m.session_id,m.name,m.department,m.agent_id,'memory' AS kind,p.run_id AS evidence,
                concat_ws(' · ',p.task,edge.relation,coalesce(dst.id,src.id)) AS capability,
                p.config,p.created_at,NULL::bigint AS cost
              FROM perf_member m JOIN perf_run p USING(session_id)
              CROSS JOIN LATERAL jsonb_array_elements(p.attachments) attachment
              JOIN visible src ON src.id=attachment->>'source_id'
              LEFT JOIN memory_edge edge ON edge.source_id=src.id AND edge.target_id IN (SELECT id FROM visible)
              LEFT JOIN visible dst ON dst.id=edge.target_id
              WHERE m.project_id=$1 AND m.session_id=$2 AND m.active AND attachment->>'kind'='memory'
              ORDER BY p.seq DESC,src.id,dst.id LIMIT 40
            ) x",&[&project,&session_id,&ids]).await?.get(0);
        return Ok(json!({"paths":data,"semantic":search["semantic"],"partial":search["partial"]}));
    }
    let mut client = store.client.lock().await;
    let tx = client.transaction().await?;
    let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    let data: Value = tx
        .query_one(
            "WITH members AS MATERIALIZED (
        SELECT * FROM perf_member WHERE project_id=$1 AND active
    ), paths AS (
        SELECT m.session_id,m.name,m.department,m.agent_id,'delivery' AS kind,p.run_id AS evidence,
          concat_ws(' · ',p.task,p.skill,p.skill_version,p.tool,p.reported,p.model) AS capability,
          p.config,p.created_at,p.actual AS cost
        FROM members m JOIN perf_run p ON p.session_id=m.session_id
        WHERE p.project_id=$1 AND NOT p.simulated AND p.outcome='pass'
        UNION ALL
        SELECT m.session_id,m.name,m.department,m.agent_id,a.action,a.study_id,
          CASE a.family WHEN 'monthly' THEN '報價月均' WHEN 'compare' THEN '比較報價'
            WHEN 'stock' THEN '庫存檢查' WHEN 'total' THEN '批次加總' END,
          NULL,a.created_at,NULL
        FROM members m JOIN perf_asset a ON a.session_id=m.session_id AND a.project_id=$1
        WHERE a.action IN ('passed','author','qa','source','adopt')
        UNION ALL
        SELECT m.session_id,m.name,m.department,m.agent_id,'memory',p.run_id,
            concat_ws(' · ',p.task,edge.relation,visible.id),p.config,p.created_at,NULL
        FROM members m JOIN perf_run p ON p.session_id=m.session_id
        CROSS JOIN LATERAL jsonb_array_elements(p.attachments) attachment
        JOIN LATERAL memory_visible($1,m.session_id) src ON src.id=attachment->>'source_id'
        JOIN memory_edge edge ON edge.source_id=src.id
        JOIN LATERAL memory_visible($1,m.session_id) visible ON visible.id=edge.target_id
        WHERE p.project_id=$1 AND attachment->>'kind'='memory'
          AND src.project_id=$1 AND visible.project_id=$1
    )
    SELECT coalesce(jsonb_agg(x),'[]') FROM (SELECT * FROM paths p
      WHERE NOT EXISTS(SELECT FROM unnest($2::text[]) term
        WHERE strpos(lower(concat_ws(' ',p.name,p.department,p.capability,p.kind)),term)=0)
      ORDER BY created_at DESC,evidence,kind LIMIT 40) x",
            &[&project, &terms],
        )
        .await?
        .get(0);
    Ok(json!({"paths":data}))
}
