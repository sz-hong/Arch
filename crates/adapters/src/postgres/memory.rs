//! One immutable passage per owner publication. Resolve scope from Core at
//! every read, including each endpoint on each graph hop.
use super::{Failure, Store, embedding, sha256};
use Failure::Rejected;
use arch_runtime::memory::{Publication, Search, Visibility, terms};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use tokio_postgres::Transaction;

pub(super) async fn authorize(tx: &Transaction<'_>, p: &str, s: &str) -> Result<(), Failure> {
    tx.query_opt(
        "SELECT 1 FROM project p JOIN live_session s ON s.project_id=p.id
        JOIN agent a ON a.id=s.agent_id AND a.company_id=p.company_id
        WHERE p.id=$1 AND s.id=$2 AND p.archived_at IS NULL FOR SHARE OF p",
        &[&p, &s],
    )
    .await?
    .ok_or(Rejected("memory_denied"))?;
    Ok(())
}

pub(super) async fn publish(tx: &Transaction<'_>, doc: Publication) -> Result<Value, Failure> {
    doc.validate().map_err(Rejected)?;
    let (p, s, v) = (&doc.project_id, &doc.session_id, doc.visibility.name());
    authorize(tx, p, s).await?;
    let staff: bool = tx
        .query_one(
            "SELECT department_id IS NOT NULL FROM live_session WHERE id=$1",
            &[s],
        )
        .await?
        .get(0);
    if v != "session" && staff != (v == "department") {
        return Err(Rejected("memory_denied"));
    }
    if let Some(run) = &doc.run_id {
        tx.query_opt(
            "SELECT 1 FROM run r LEFT JOIN run_context c ON c.run_id=r.id
            WHERE r.project_id=$1 AND r.session_id=$2 AND r.id=$3 AND r.state='completed'
            AND NOT coalesce((c.manifest->>'local_only')::boolean,false)",
            &[p, s, run],
        )
        .await?
        .ok_or(Rejected("memory_denied"))?;
    }
    let mut version = 1;
    for id in doc
        .supersedes
        .iter()
        .chain(doc.links.iter().map(|l| &l.target_id))
    {
        // Cross-scope edges could reveal the existence or origin of a restricted source.
        let row = tx
            .query_opt(
                "SELECT version,session_id FROM memory_visible($1,$2)
            WHERE id=$3 AND visibility=$4 AND project_id=$1",
                &[p, s, id, &v],
            )
            .await?
            .ok_or(Rejected("memory_denied"))?;
        if Some(id) == doc.supersedes.as_ref() {
            if row.get::<_, &str>(1) != s {
                return Err(Rejected("memory_denied"));
            }
            version = row.get::<_, i32>(0) + 1;
        }
    }
    let words = terms(&doc.text).into_iter().collect::<Vec<_>>().join(" ");
    let digest = sha256(doc.text.as_bytes());
    let id: String = tx.query_one(
        "INSERT INTO memory_source(project_id,session_id,visibility,body,sha256,keywords,run_id,supersedes,version)
        VALUES($1,$2,$3,$4,$5,to_tsvector('simple',$6),$7,$8,$9) RETURNING id",
        &[p,s,&v,&doc.text,&digest,&words,&doc.run_id,&doc.supersedes,&version]).await?.get(0);
    for link in &doc.links {
        tx.execute(
            "INSERT INTO memory_edge VALUES($1,$2,$3)",
            &[&id, &link.target_id, &link.relation.name()],
        )
        .await?;
    }
    Ok(json!({
        "source_id":id, "version":version, "sha256":digest, "visibility":v,
        "project_id":p, "session_id":s, "supersedes":doc.supersedes,
        "run_id":doc.run_id, "links":doc.links
    }))
}

pub(super) async fn revoke(
    tx: &Transaction<'_>,
    p: &str,
    s: &str,
    id: &str,
) -> Result<Value, Failure> {
    // Permit revocation even after archival or while paused.
    tx.query_opt(
        "UPDATE memory_source SET revoked_at=clock_timestamp()
        WHERE project_id=$1 AND session_id=$2 AND id=$3 AND revoked_at IS NULL RETURNING id",
        &[&p, &s, &id],
    )
    .await?
    .ok_or(Rejected("memory_denied"))?;
    Ok(json!({"source_id":id,"project_id":p,"session_id":s}))
}

pub(super) async fn get(
    tx: &Transaction<'_>,
    p: &str,
    s: &str,
    id: &str,
    history: bool,
) -> Result<Value, Failure> {
    let row = tx
        .query_opt(
            "SELECT m.body,m.sha256,jsonb_build_object('source_id',m.id,'version',m.version,
        'can_manage',m.session_id=$2 AND m.project_id=$1,'can_link',m.project_id=$1,
        'visibility',m.visibility,'run_id',m.run_id,'published_at',m.published_at,
        'supersedes',(SELECT id FROM memory_visible($1,$2,true) WHERE id=m.supersedes),
        'superseded',EXISTS(SELECT FROM memory_source next WHERE next.supersedes=m.id))
        FROM memory_visible($1,$2,$4) m WHERE m.id=$3",
            &[&p, &s, &id, &history],
        )
        .await?
        .ok_or(Rejected("memory_denied"))?;
    let body: &str = row.get(0);
    let hash: &str = row.get(1);
    if sha256(body.as_bytes()) != hash {
        return Err(Rejected("integrity_error"));
    }
    let mut data: Value = row.get(2);
    data["text"] = json!(body);
    data["sha256"] = json!(hash);
    Ok(data)
}

// The cursor must itself be visible and match the current filter. Never
// resolve positions against a private, archived or superseded source.
pub(super) async fn list(
    tx: &Transaction<'_>,
    p: &str,
    s: &str,
    visibility: Option<Visibility>,
    cursor: Option<String>,
) -> Result<Value, Failure> {
    authorize(tx, p, s).await?;
    let filter = visibility.map(Visibility::name);
    let rows = tx
        .query(
            "SELECT m.id FROM memory_visible($1,$2) m
       WHERE ($3::text IS NULL OR m.visibility=$3)
       AND ($4::text IS NULL OR (m.published_at,m.id) < (
         SELECT published_at,id FROM memory_visible($1,$2)
         WHERE id=$4 AND ($3 IS NULL OR visibility=$3)))
       ORDER BY m.published_at DESC,m.id DESC LIMIT 21",
            &[&p, &s, &filter, &cursor],
        )
        .await?;
    let mut items = Vec::new();
    let mut ids = Vec::new();
    for row in rows.iter().take(20) {
        let id: &str = row.get(0);
        items.push(get(tx, p, s, id, false).await?);
        ids.push(id);
    }
    let next = if rows.len() > 20 {
        ids.last().copied()
    } else {
        None
    };
    tx.query_one(
        "SELECT append_event('memory.listed',$1)",
        &[&json!({"project_id":p,"session_id":s,"sources":ids})],
    )
    .await?;
    Ok(json!({"items":items,"next_cursor":next}))
}

pub(super) async fn attachments(
    tx: &Transaction<'_>,
    p: &str,
    s: &str,
    ids: &[String],
) -> Result<Vec<Value>, Failure> {
    let mut sources = Vec::new();
    for id in ids {
        sources.push(get(tx, p, s, id, false).await?)
    }
    Ok(sources)
}

const CANDIDATES: i64 = 16;
const MAX_NODES: usize = 32;
const FANOUT: usize = 8;

#[derive(Default)]
struct Rank {
    score: f64,
    reasons: Vec<&'static str>,
}

fn merge(
    ranks: &mut BTreeMap<String, Rank>,
    ids: Vec<tokio_postgres::Row>,
    kind: &'static str,
    partial: &mut bool,
) {
    *partial |= ids.len() > CANDIDATES as usize;
    for (rank, row) in ids.into_iter().take(CANDIDATES as usize).enumerate() {
        let entry = ranks.entry(row.get(0)).or_default();
        entry.score += 1.0 / (61 + rank) as f64;
        entry.reasons.push(kind);
    }
}

// Keep the optional index isolated. A timeout or incompatible vector
// operator must not invalidate the lexical search or its audit event.
async fn vector_candidates(
    tx: &Transaction<'_>,
    q: &Search,
    hash: &str,
    vector: &str,
) -> Result<(Vec<tokio_postgres::Row>, bool), tokio_postgres::Error> {
    let (p, s) = (&q.project_id, &q.session_id);
    let rows = tx
        .query(
            "SELECT m.id FROM memory_visible($1,$2) m
         JOIN memory_embedding e ON e.source_id=m.id AND e.model_hash=$3
         WHERE (e.embedding <=> $4::text::vector)<0.6 AND ($6::text IS NULL OR m.visibility=$6)
         ORDER BY e.embedding <=> $4::text::vector,m.id LIMIT $5",
            &[
                p,
                s,
                &hash,
                &vector,
                &(CANDIDATES + 1),
                &q.visibility.map(Visibility::name),
            ],
        )
        .await?;
    let pending = tx.query_one(
        "SELECT EXISTS(SELECT FROM memory_visible($1,$2) m
         WHERE NOT EXISTS(SELECT FROM memory_embedding e WHERE e.source_id=m.id AND e.model_hash=$3))",
        &[p,s,&hash],
    ).await?.get(0);
    Ok((rows, pending))
}

async fn retrieve(
    tx: &mut Transaction<'_>,
    q: &Search,
    semantic: embedding::ResultSet,
) -> Result<Value, Failure> {
    let (p, s) = (&q.project_id, &q.session_id);
    authorize(tx, p, s).await?;
    let expression = terms(&q.query).into_iter().collect::<Vec<_>>().join(" | ");
    let mut ranks = BTreeMap::new();
    let mut partial = false;
    let bound = CANDIDATES + 1;
    let lexical = tx
        .query(
            "WITH query AS (SELECT to_tsquery('simple',nullif($4,'')) AS terms)
        SELECT m.id FROM memory_visible($1,$2) m,query q
        WHERE (m.keywords @@ q.terms OR strpos(lower(m.body),lower($3))>0 OR m.id=$3)
        AND ($6::text IS NULL OR m.visibility=$6)
        ORDER BY (m.id=$3) DESC,(strpos(lower(m.body),lower($3))>0) DESC,
        ts_rank(m.keywords,q.terms) DESC,m.published_at DESC,m.id LIMIT $5",
            &[
                p,
                s,
                &q.query.trim(),
                &expression,
                &bound,
                &q.visibility.map(Visibility::name),
            ],
        )
        .await?;
    merge(&mut ranks, lexical, "lexical", &mut partial);
    let status = match semantic {
        Ok((hash, vector)) => {
            let sub = tx.transaction().await?;
            match vector_candidates(&sub, q, &hash, &vector).await {
                Ok((rows, pending)) => {
                    sub.commit().await?;
                    merge(&mut ranks, rows, "semantic", &mut partial);
                    if pending { "indexing" } else { "ready" }
                }
                Err(_) => {
                    sub.rollback().await?;
                    "vector_unavailable"
                }
            }
        }
        Err(reason) => reason,
    };
    let limit = q.limit.unwrap_or(8) as usize;
    let mut ranked: Vec<_> = ranks.into_iter().collect();
    ranked.sort_by(|(a, x), (b, y)| {
        (b == q.query.trim())
            .cmp(&(a == q.query.trim()))
            .then(y.score.total_cmp(&x.score))
            .then(a.cmp(b))
    });
    partial |= ranked.len() > limit;
    let mut nodes: Vec<_> = ranked
        .into_iter()
        .take(limit)
        .map(|(id, r)| (id, 0, r.reasons))
        .collect();
    let mut visited: HashSet<String> = nodes.iter().map(|(id, _, _)| id.clone()).collect();
    let mut edges = BTreeMap::new();
    let mut i = 0;
    while i < nodes.len() {
        let (id, depth) = (nodes[i].0.clone(), nodes[i].1);
        i += 1;
        if depth >= q.hops.unwrap_or(2) {
            continue;
        }
        let links = tx.query(
            "SELECT e.source_id,e.target_id,e.relation FROM memory_edge e
            JOIN memory_visible($1,$2) a ON a.id=e.source_id JOIN memory_visible($1,$2) b ON b.id=e.target_id
            WHERE e.source_id=$3 OR e.target_id=$3 ORDER BY e.source_id,e.target_id LIMIT $4",
            &[p,s,&id,&((FANOUT+1) as i64)]).await?;
        partial |= links.len() > FANOUT;
        for row in links.iter().take(FANOUT) {
            let (from, to, kind): (&str, &str, &str) = (row.get(0), row.get(1), row.get(2));
            let other = if from == id { to } else { from };
            if !visited.contains(other) {
                if nodes.len() == MAX_NODES {
                    partial = true;
                    continue;
                }
                visited.insert(other.to_owned());
                nodes.push((other.to_owned(), depth + 1, vec!["graph"]));
            }
            edges.insert(
                (from.to_owned(), to.to_owned()),
                json!({"source_id":from,"target_id":to,"relation":kind}),
            );
        }
    }
    let mut items = Vec::new();
    for (id, depth, reasons) in nodes {
        let mut item = get(tx, p, s, &id, false).await?;
        item["depth"] = json!(depth);
        item["reasons"] = json!(reasons);
        items.push(item);
    }
    let edges: Vec<_> = edges.into_values().collect();
    let conflict = edges.iter().any(|e| e["relation"] == "contradicts");
    let ids: Vec<_> = items.iter().map(|v| &v["source_id"]).collect();
    tx.query_one("SELECT append_event('memory.searched',$1)",
        &[&json!({"project_id":p,"session_id":s,"sources":ids,"semantic":status,"partial":partial})]).await?;
    Ok(json!({"items":items,"edges":edges,"conflict":conflict,"partial":partial,"semantic":status}))
}

impl Store {
    pub(super) async fn search(&self, q: Search) -> Result<Value, Failure> {
        q.validate().map_err(Rejected)?;
        let semantic = if q.semantic == Some(false) {
            Err("disabled")
        } else {
            self.semantic(&q).await
        };
        let mut client = self.client.lock().await;
        let semantic = match semantic {
            Ok((hash, _)) if self.active_model().as_ref() != Some(&hash) => Err("model_changed"),
            other => other,
        };
        let mut tx = client.transaction().await?;
        tx.batch_execute("SET LOCAL statement_timeout='500ms'")
            .await?;
        let data = tokio::time::timeout(
            std::time::Duration::from_millis(1200),
            retrieve(&mut tx, &q, semantic),
        )
        .await
        .map_err(|_| Rejected("memory_timeout"))??;
        tx.commit().await?;
        Ok(data)
    }
}
