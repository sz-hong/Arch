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
    pub(super) async fn before_send(
        &self,
        rid: &str,
        snapshot: &str,
        account: &str,
    ) -> Result<bool, Error> {
        loop {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            let enabled = tx
                .query_one(
                    "SELECT r.state='running' AND p.disabled_at IS NULL AND c.paused=0
                 AND NOT EXISTS(SELECT FROM experiment_log l JOIN experiment_branch b ON b.id=l.branch_id
                    LEFT JOIN rd_comparison_state x ON x.branch_id=b.id
                    WHERE l.run_id=r.id AND ((x.branch_id IS NOT NULL AND x.valid IS NOT TRUE) OR NOT b.eligible OR b.generation<>b.base_revision OR b.action<>'trial'))
                 AND NOT EXISTS(SELECT FROM blocked_collab_run b WHERE b.run_id=r.id)
                 AND (NOT EXISTS(SELECT FROM work_attempt w WHERE w.run_id=r.id) OR plan_hold(r.session_id) IS NULL)
                 AND dev_allowed(r.id) AND governance_allowed(r.id) AND j.archived_at IS NULL AND u.status='held'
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
                // A queued run may outlive a policy or profile change. Rebuild
                // from the same bounded source set and require the exact review.
                let Some(row)=tx.query_opt(
                    "SELECT r.project_id,r.session_id,r.profile_id,r.prompt,r.max_output_tokens,
                        x.policy,x.approval,u.reserved FROM run r JOIN run_context x ON x.run_id=r.id
                        JOIN usage u ON u.run_id=r.id JOIN profile p ON p.id=r.profile_id
                        WHERE r.id=$1 AND p.secret_ref=$2 AND r.input_snapshot=$3",
                    &[&rid,&account,&snapshot]).await? else{return Ok(false)};
                let Ok(policy) = serde_json::from_value(row.get(5)) else {
                    return Ok(false);
                };
                let Ok(estimate) = budget::estimate(
                    &tx,
                    row.get(0),
                    row.get(1),
                    row.get(2),
                    row.get(3),
                    row.get::<_, i64>(4) as u32,
                    &policy,
                )
                .await
                else {
                    return Ok(false);
                };
                let valid = estimate.approval.is_some()
                    && estimate.approval == row.get::<_, Option<String>>(6)
                    && estimate.text == snapshot
                    && estimate.cost == row.get::<_, i64>(7);
                tx.commit().await?;
                return Ok(valid);
            }
            tx.commit().await?;
            drop(client);
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    // Cancellation must work before headers arrive and while the stream is silent.
    pub(super) async fn guarded<T>(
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
                "SELECT p.id,p.endpoint,p.model,p.secret_ref,r.input_snapshot,
                    (SELECT policy->'agent' FROM run_context WHERE run_id=r.id),p.limits_json,
                    r.project_id,r.session_id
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
        if let Some(value) = row.get::<_, Option<Value>>(5) {
            let (Ok(plan), Ok(limits)) = (
                serde_json::from_value(value),
                serde_json::from_value(row.get(6)),
            ) else {
                return self
                    .end_remote(rid, Some("invalid_request"), None, true)
                    .await;
            };
            let run = super::agent::Execution {
                job: &job,
                project: row.get(7),
                session: row.get(8),
                snapshot: row.get(4),
                plan,
                limits,
                url,
                account,
                model,
            };
            return self.agent(run).await;
        }
        let key = match self.guarded(rid, vault::load(account.clone())).await? {
            Ok(k) => k,
            Err(e) => return self.end_remote(rid, Some(e), None, true).await,
        };
        let Ok(messages) = serde_json::from_str::<Value>(row.get(4)) else {
            return self
                .end_remote(rid, Some("invalid_request"), None, true)
                .await;
        };
        if messages.as_array().is_none_or(|list| {
            list.iter().any(|m| {
                m["content"]
                    .as_str()
                    .is_none_or(|s| s.contains(key.as_str()) || arch_runtime::context::sensitive(s))
            })
        }) {
            return self
                .end_remote(rid, Some("sensitive_input"), None, true)
                .await;
        }
        if !self.before_send(rid, row.get(4), &account).await? {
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

    pub(super) async fn end_remote(
        &self,
        rid: &str,
        error: Option<&str>,
        evidence: Option<Evidence>,
        unsent: bool,
    ) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        Self::settle_remote(&tx, rid, error, evidence.as_ref(), unsent).await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(())
    }

    pub(super) async fn settle_remote(
        tx: &tokio_postgres::Transaction<'_>,
        rid: &str,
        error: Option<&str>,
        evidence: Option<&Evidence>,
        unsent: bool,
    ) -> Result<(), Error> {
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
        let mut measured = evidence
            .and_then(|e| e.usage)
            .and_then(|(i, o)| limits.as_ref()?.price(i, o).map(|charge| (i, o, charge)));
        // Unrepresentable charges also need Owner review and must keep their hold.
        let mut over = evidence.is_some_and(|e| e.usage.is_some());
        // A multi-step run rounds each invoice independently. If any dispatch
        // lacks a trustworthy usage report, keep the full hold for reconciliation.
        let totals=tx.query_one(
            "SELECT count(*),count(o.step),sum(o.input_tokens)::bigint,sum(o.output_tokens)::bigint,
                CASE WHEN sum(o.cost_usd_micro)<=9007199254740991 THEN sum(o.cost_usd_micro)::bigint END
             FROM agent_call c LEFT JOIN agent_observation o USING(run_id,step) WHERE c.run_id=$1",
             &[&rid]).await?;
        let dispatched = totals.get::<_, i64>(0);
        let observed = totals.get::<_, i64>(1);
        if dispatched > 0 {
            let known = dispatched == observed;
            measured = if known {
                totals
                    .get::<_, Option<i64>>(4)
                    .map(|n| (totals.get(2), totals.get(3), n))
            } else {
                None
            };
            over = known;
        }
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
            let next = if unsent && dispatched == 0 {
                "released"
            } else {
                "pending"
            };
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
        let mut proof = json!({"requested_model":row.get::<_,&str>(1),
            "reported_model":evidence.and_then(|e|e.model.as_ref()),
            "price_version":limits.map(|l|l.price_version),"received_done":evidence.is_some(),
            "usage_status":status,"overrun":over});
        if dispatched > 0 {
            proof["received_done"] = json!(false); // Non-streaming requests have no SSE [DONE].
            proof["requested_steps"] = json!(dispatched);
            proof["observed_steps"] = json!(observed);
        }
        event(tx, rid, "provider", proof).await?;
        tx.execute(
            "UPDATE run SET state=$2,ended_at=now(),error_code=$3 WHERE id=$1",
            &[&rid, &state, &error],
        )
        .await?;
        if state == "completed" {
            super::collaboration::route_appeal(tx, rid).await?;
        }
        event(
            tx,
            rid,
            state,
            json!({"usage_status":status,"error_code":error}),
        )
        .await?;
        Ok(())
    }
}
