use super::{Store, budget, runs::event};
use crate::{
    gateway::{self, Evidence, Stream},
    vault,
};
use arch_runtime::{
    profile::Limits,
    scheduler::{Job, RunStore, Update},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_postgres::Error;

impl Store {
    async fn running(&self, rid: &str) -> Result<bool, Error> {
        Ok(self
            .client
            .lock()
            .await
            .query_one(
                "SELECT r.state='running' AND p.disabled_at IS NULL AND c.paused=0
             FROM run r JOIN profile p ON r.profile_id=p.id CROSS JOIN company c WHERE r.id=$1",
                &[&rid],
            )
            .await?
            .get(0))
    }

    // The Owner may lower a ceiling or revoke access during credential lookup.
    async fn before_send(&self, rid: &str) -> Result<bool, Error> {
        loop {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            let enabled = tx
                .query_one(
                    "SELECT r.state='running' AND p.disabled_at IS NULL AND c.paused=0
                 AND j.archived_at IS NULL AND u.status='held'
                 FROM run r JOIN profile p ON r.profile_id=p.id JOIN project j ON j.id=r.project_id
                 JOIN company c ON j.company_id=c.id JOIN usage u ON r.id=u.run_id WHERE r.id=$1",
                    &[&rid],
                )
                .await?
                .get::<_, bool>(0);
            if !enabled || self.mismatch || budget::overrun(&tx).await? {
                return Ok(false);
            }
            if budget::Limits::get(&tx)
                .await?
                .gate(self.pressure())
                .is_none()
            {
                tx.commit().await?;
                return Ok(true);
            }
            tx.commit().await?;
            drop(client);
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    // Cancellation must work before headers arrive and while the stream is silent.
    async fn guarded<T>(
        &self,
        rid: &str,
        work: impl Future<Output = Result<T, &'static str>>,
    ) -> Result<Result<T, &'static str>, Error> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                result=&mut work=>return Ok(result),
                _=tokio::time::sleep(Duration::from_millis(150))=>{
                    if !self.running(rid).await?{return Ok(Err("cancelled"))}
                }
            }
        }
    }

    pub(super) async fn remote(&self, job: Job) -> Result<(), Error> {
        let rid = &job.id;
        let row = self
            .client
            .lock()
            .await
            .query_one(
                "SELECT p.id,p.endpoint,p.model,p.secret_ref,r.input_snapshot
             FROM run r JOIN profile p ON r.profile_id=p.id WHERE r.id=$1",
                &[&rid],
            )
            .await?;
        let endpoint: &str = row.get(1);
        let model: &str = row.get(2);
        let account = vault::binding(row.get(0), endpoint, model);
        let Some(url) = gateway::endpoint(endpoint).filter(|_| account == row.get::<_, &str>(3))
        else {
            return self
                .end_remote(rid, Some("invalid_endpoint"), None, true)
                .await;
        };
        let key = match self.guarded(rid, vault::load(account)).await? {
            Ok(k) => k,
            Err(e) => return self.end_remote(rid, Some(e), None, true).await,
        };
        let Ok(messages) = serde_json::from_str::<Value>(row.get(4)) else {
            return self
                .end_remote(rid, Some("invalid_request"), None, true)
                .await;
        };
        if !self.before_send(rid).await? {
            return self.end_remote(rid, Some("unavailable"), None, true).await;
        }
        let mut stream = match self
            .guarded(rid, Stream::open(url, model, messages, job.limit, key))
            .await?
        {
            Ok(s) => s,
            Err(e) => return self.end_remote(rid, Some(e), None, false).await,
        };
        loop {
            match self.guarded(rid, stream.next()).await? {
                Ok(Some(text)) => {
                    if !self.advance(rid, Update::Delta(text)).await? {
                        return Ok(());
                    }
                }
                Ok(None) => {
                    let evidence = stream.evidence();
                    let error = evidence.limited.then_some("output_limit");
                    return self.end_remote(rid, error, Some(evidence), false).await;
                }
                Err(e) => return self.end_remote(rid, Some(e), None, false).await,
            }
        }
    }

    async fn end_remote(
        &self,
        rid: &str,
        error: Option<&str>,
        evidence: Option<Evidence>,
        unsent: bool,
    ) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row = tx.query_one(
            "SELECT r.state,p.model,p.limits_json,u.reserved FROM run r JOIN profile p ON p.id=r.profile_id
             JOIN usage u ON u.run_id=r.id WHERE r.id=$1 FOR UPDATE OF r",
            &[&rid],
        ).await?;
        let state = match row.get::<_, &str>(0) {
            "cancelling" => "cancelled",
            "running" if error.is_some() => "failed",
            "running" => "completed",
            _ => return Ok(()),
        };
        let error = if state == "cancelled" { None } else { error };
        let limits = serde_json::from_value::<Limits>(row.get(2)).ok();
        let measured = evidence
            .as_ref()
            .and_then(|e| e.usage)
            .and_then(|(i, o)| limits.as_ref()?.price(i, o).map(|charge| (i, o, charge)));
        // Unrepresentable charges also need Owner review and must keep their hold.
        let mut over = evidence.as_ref().is_some_and(|e| e.usage.is_some());
        let status = if let Some((input, output, actual)) = measured
            && tx
                .query_one(
                    "SELECT settle_provider($1,$2,$3,$4)",
                    &[&rid, &actual, &input, &output],
                )
                .await?
                .get::<_, bool>(0)
        {
            over = actual > row.get::<_, i64>(3);
            "settled"
        } else {
            let next = if unsent { "released" } else { "pending" };
            tx.query_one(
                "SELECT 1 WHERE settle_cost($1,'held',$2,NULL)",
                &[&rid, &next],
            )
            .await?;
            next
        };
        if over {
            tx.query_one(
                "SELECT append_event('usage.overrun',$1)",
                &[&json!({"run_id":rid})],
            )
            .await?;
        }
        let proof = json!({"requested_model":row.get::<_,&str>(1),
            "reported_model":evidence.as_ref().and_then(|e|e.model.as_ref()),
            "price_version":limits.map(|l|l.price_version),"received_done":evidence.is_some(),
            "usage_status":status,"overrun":over});
        event(&tx, rid, "provider", proof).await?;
        tx.execute(
            "UPDATE run SET state=$2,ended_at=now(),error_code=$3 WHERE id=$1",
            &[&rid, &state, &error],
        )
        .await?;
        event(
            &tx,
            rid,
            state,
            json!({"usage_status":status,"error_code":error}),
        )
        .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(())
    }
}
