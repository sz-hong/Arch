use super::{Failure, Failure::Rejected, runs};
use crate::{gateway, vault};
use arch_runtime::profile::{Limits, identifier};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub async fn create(
    tx: &Transaction<'_>,
    kind: &str,
    endpoint: &str,
    model: &str,
    limits: Limits,
) -> Result<Value, Failure> {
    if !matches!(kind, "chat_completions" | "responses") || !identifier(model, 160) {
        return Err(Rejected("invalid_request"));
    }
    let url = gateway::endpoint(endpoint).ok_or(Rejected("invalid_endpoint"))?;
    if (kind == "responses") != url.path().ends_with("/responses") {
        return Err(Rejected("invalid_endpoint"));
    }
    limits
        .reserve(limits.max_output_tokens)
        .ok_or(Rejected("price_unknown"))?;
    let id: String = tx
        .query_one("SELECT gen_random_uuid()::text", &[])
        .await?
        .get(0);
    let account = vault::binding(&id, url.as_str(), model);
    tx.execute(
        "INSERT INTO profile(id,kind,model,endpoint,secret_ref,limits_json)
         VALUES($1,$6,$2,$3,$4,$5)",
        &[&id, &model, &url.as_str(), &account, &json!(limits), &kind],
    )
    .await?;
    Ok(json!({"profile_id":id}))
}
pub async fn get(tx: &Transaction<'_>, id: &str) -> Result<Value, Failure> {
    let row = tx.query_opt(
        "SELECT endpoint,model,disabled_at IS NOT NULL FROM profile WHERE id=$1 AND kind IN ('chat_completions','responses')",
        &[&id],
    ).await?
    .ok_or(Rejected("not_found"))?;
    Ok(
        json!({"profile_id":id,"vault_scope":vault::scope(),"endpoint":row.get::<_,&str>(0),"model":row.get::<_,&str>(1),"disabled":row.get::<_,bool>(2)}),
    )
}
pub async fn list(
    tx: &Transaction<'_>,
    cursor: Option<String>,
    limit: u16,
) -> Result<Value, Failure> {
    if !(1..=100).contains(&limit) {
        return Err(Rejected("invalid_request"));
    }
    let rows = tx
        .query(
            "SELECT id,kind,model,endpoint,limits_json,disabled_at IS NOT NULL
         FROM profile WHERE kind IN ('chat_completions','responses') AND id>coalesce($1,'') ORDER BY id LIMIT $2",
            &[&cursor, &(i64::from(limit) + 1)],
        )
        .await?;
    let mut items = Vec::new();
    for r in rows.iter().take(limit.into()) {
        let origin = r
            .get::<_, Option<&str>>(3)
            .and_then(gateway::endpoint)
            .map(|url| url.origin().ascii_serialization());
        items.push(json!({"profile_id":r.get::<_,&str>(0),"kind":r.get::<_,&str>(1),
            "model":r.get::<_,&str>(2),"origin":origin,"limits":r.get::<_,Value>(4),"disabled":r.get::<_,bool>(5)}));
    }
    let next = (rows.len() > limit as usize).then(|| items.last().unwrap()["profile_id"].clone());
    Ok(json!({"items":items,"next_cursor":next}))
}
pub async fn disable(tx: &Transaction<'_>, id: &str) -> Result<Value, Failure> {
    if tx
        .execute(
            "UPDATE profile SET disabled_at=coalesce(disabled_at,now())
         WHERE id=$1 AND kind IN ('chat_completions','responses')",
            &[&id],
        )
        .await?
        == 0
    {
        return Err(Rejected("not_found"));
    }
    let rows = tx
        .query(
            "SELECT project_id,id FROM run WHERE profile_id=$1
         AND state IN ('running','queued') ORDER BY id FOR UPDATE",
            &[&id],
        )
        .await?;
    for r in rows {
        runs::cancel(tx, r.get(0), r.get(1)).await?;
    }
    Ok(json!({"profile_id":id,"disabled":true}))
}
