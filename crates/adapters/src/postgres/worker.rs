use super::{
    Failure, Store, budget, context,
    runs::{event, finish},
};
use arch_runtime::scheduler::{Job, RunStore, Update};
use serde_json::json;
use tokio_postgres::Error;

impl Store {
    pub async fn interrupt_active(&self) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        self.stop_tool.send_replace(());
        self.stop_product.send_replace(());
        if let Some(row) = tx
            .query_opt("DELETE FROM tool_pending RETURNING request_id,record", &[])
            .await?
        {
            let mut record: serde_json::Value = row.get(1);
            record["error"] = json!("worker_interrupted");
            super::tools::save(&tx, row.get(0), &record, "tool.interrupted").await?;
        }
        let rows = tx
            .query(
                "SELECT id,state FROM run WHERE state IN ('running','cancelling')
             OR (state='queued' AND profile_id NOT IN ('mock','mock-metered')) FOR UPDATE",
                &[],
            )
            .await?;
        for row in rows {
            finish(
                &tx,
                row.get(0),
                row.get(1),
                if row.get::<_, &str>(1) == "queued" {
                    "failed"
                } else {
                    "interrupted"
                },
                Some("interrupted"),
            )
            .await?;
        }
        tx.commit().await
    }
}

impl RunStore for Store {
    type Error = Error;
    async fn notified(&self) {
        self.wake.notified().await
    }

    async fn dispatch_remote(&self, job: Job) -> Result<(), Error> {
        self.remote(job).await
    }

    async fn interrupt(&self, id: &str) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row = tx
            .query_one("SELECT state FROM run WHERE id=$1 FOR UPDATE", &[&id])
            .await?;
        let state: &str = row.get(0);
        if matches!(state, "running" | "cancelling") {
            finish(&tx, id, state, "interrupted", Some("worker_interrupted")).await?;
        }
        tx.commit().await?;
        self.changed.send_replace(());
        self.wake.notify_one();
        Ok(())
    }

    async fn claim(&self) -> Result<Option<Job>, Error> {
        if !self.paused() && super::workflow::advance(self).await? {
            self.changed.send_replace(());
            self.wake.notify_one();
        }
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if self.product_slot.try_lock().is_err() {
            return Ok(None);
        }
        if !self.paused() && super::research::discover(&tx).await? {
            self.wake.notify_one();
        }
        let inspected = !self.paused() && super::management::due(&tx).await?;
        let changed = super::planning::advance(&tx, self.mismatch).await? || inspected;
        let limits = budget::Limits::get(&tx).await?;
        if limits.gate(self.pressure()).is_some() {
            tx.commit().await?;
            if changed {
                self.changed.send_replace(());
            }
            return Ok(None);
        }
        let blocked = self.mismatch || budget::overrun(&tx).await?;
        let row = tx.query_opt(
            "SELECT r.id,r.prompt,r.max_output_tokens,
             NOT EXISTS(SELECT FROM blocked_collab_run b WHERE b.run_id=r.id)
             AND dev_allowed(r.id) AND governance_allowed(r.id) AND p.archived_at IS NULL AND m.disabled_at IS NULL AND u.status='held'
             AND EXISTS(SELECT FROM live_session s WHERE s.id=r.session_id AND s.project_id=r.project_id
               AND route_allowed(s.id,s.profile_id,r.profile_id,(SELECT revision FROM routing_decision WHERE run_id=r.id))) AS valid,
             r.project_id,r.session_id,r.profile_id,r.input_snapshot,u.reserved,m.kind,m.limits_json,
             (SELECT policy->'agent' FROM run_context WHERE run_id=r.id)
             FROM run r JOIN event e ON e.run_id=r.id AND e.kind='run.queued'
             JOIN project p ON p.id=r.project_id JOIN company c ON c.id=p.company_id
             JOIN resource_limits l ON l.company_id=c.id JOIN profile m ON m.id=r.profile_id
             JOIN usage u ON u.run_id=r.id
             JOIN session owner ON owner.id=r.session_id
             LEFT JOIN work_attempt a ON a.run_id=r.id
             LEFT JOIN operations_current op ON op.project_id=r.project_id AND (a.run_id IS NOT NULL OR EXISTS(SELECT FROM dev_job j WHERE j.run_id=r.id))
             WHERE r.state='queued' AND (a.run_id IS NULL OR plan_hold(r.session_id) IS NULL)
             AND NOT EXISTS(SELECT FROM employee_attempt w WHERE w.run_id=r.id AND plan_hold(r.session_id) IS NOT NULL)
             AND NOT EXISTS(SELECT FROM held_run h WHERE h.run_id=r.id)
             AND (EXISTS(SELECT FROM ws_deployment d WHERE d.project_id=r.project_id AND d.roadmap IS NOT NULL)
                  OR (NOT EXISTS(SELECT FROM ws_edit w WHERE w.run_id=r.id)
                      AND NOT EXISTS(SELECT FROM dev_job j WHERE j.run_id=r.id)))
             AND c.paused=0 AND op.suspended IS NOT TRUE AND (NOT $1 OR r.profile_id='mock')
             AND NOT EXISTS(SELECT 1 FROM tool_pending)
             AND (SELECT count(*) FROM run WHERE state IN ('running','cancelling')) < l.max_active
             AND NOT EXISTS(SELECT FROM run live JOIN session other ON other.id=live.session_id
                  LEFT JOIN work_attempt other_node ON other_node.run_id=live.id
                  WHERE live.state IN ('running','cancelling') AND
                  (a.run_id IS NULL OR other_node.run_id IS NULL OR live.project_id=r.project_id
                   OR owner.agent_id=other.agent_id))
             ORDER BY r.created_at-(coalesce(op.priority,1)-1)*interval '5 minutes',e.seq LIMIT 1 FOR UPDATE OF r",&[&blocked]).await?;
        let Some(row) = row else {
            tx.commit().await?;
            if changed {
                self.changed.send_replace(());
            }
            drop(client);
            if !self.development_idle().await? {
                self.research_idle().await?;
            }
            return Ok(None);
        };
        let job = Job {
            remote: row.get::<_, &str>(9) != "mock",
            id: row.get(0),
            prompt: row.get(1),
            limit: row.get::<_, i64>(2) as usize,
        };
        let profile: &str = row.get(6);
        let mut reason = "context_limit";
        let input = if let Some(input) = row.get::<_, Option<String>>(7) {
            match context::validate(&tx, &job.id, &input).await {
                Ok(()) => Some(input),
                Err(Failure::Rejected(code)) => {
                    reason = code;
                    None
                }
                Err(Failure::Database) => {
                    reason = "storage_error";
                    None
                }
            }
        } else if profile == "mock" {
            // Keep the original free mock's deferred validation and queue semantics.
            let policy = arch_runtime::context::Policy::default();
            match context::build(
                &tx,
                row.get(4),
                row.get(5),
                &job.prompt,
                job.limit,
                None,
                &policy,
            )
            .await
            {
                Ok(plan) => {
                    context::save(&tx, &job.id, &policy, &plan.manifest, None).await?;
                    Some(plan.text)
                }
                Err(Failure::Rejected(code)) => {
                    reason = code;
                    None
                }
                Err(Failure::Database) => {
                    reason = "storage_error";
                    None
                }
            }
        } else {
            None
        };
        let error = if !row.get::<_, bool>(3) {
            "unavailable"
        } else if let Some(input) = input {
            let price = if job.remote {
                serde_json::from_value::<arch_runtime::profile::Limits>(row.get(10))
                    .ok()
                    .and_then(|limits| match row.get::<_, Option<serde_json::Value>>(11) {
                        Some(v) => serde_json::from_value::<arch_runtime::agent::Plan>(v)
                            .ok()?
                            .reservation(&limits, job.limit as i64)
                            .ok(),
                        None => limits.reserve(job.limit as i64),
                    })
            } else {
                budget::price(profile, input.chars().count() as i64, job.limit as i64)
            };
            if price != Some(row.get(8)) {
                finish(&tx, &job.id, "queued", "failed", Some("price_unknown")).await?;
                tx.commit().await?;
                self.changed.send_replace(());
                self.wake.notify_one();
                return Ok(None);
            }
            tx.query_one(
                "UPDATE run SET state='running',dispatch_at=now(),input_snapshot=$2
                 WHERE id=$1 AND state='queued' RETURNING id",
                &[&job.id, &input],
            )
            .await?;
            event(&tx, &job.id, "running", json!({"profile_id":profile})).await?;
            tx.commit().await?;
            self.changed.send_replace(());
            if limits.max > 1 {
                self.wake.notify_one();
            }
            return Ok(Some(job));
        } else {
            reason
        };
        finish(&tx, &job.id, "queued", "failed", Some(error)).await?;
        tx.commit().await?;
        self.changed.send_replace(());
        self.wake.notify_one();
        Ok(None)
    }

    async fn advance(&self, id: &str, update: Update) -> Result<bool, Error> {
        loop {
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            let row = tx
                .query_one(
                    "SELECT state,octet_length(output) FROM run WHERE id=$1 FOR UPDATE",
                    &[&id],
                )
                .await?;
            if row.get::<_, &str>(0) == "running"
                && budget::Limits::get(&tx)
                    .await?
                    .gate(self.pressure())
                    .is_some()
            {
                tx.commit().await?;
                drop(client);
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(500),
                    self.wake.notified(),
                )
                .await;
                continue;
            }
            let mut keep_running = false;
            match (row.get::<_, &str>(0), update) {
                ("cancelling", _) => finish(&tx, id, "cancelling", "cancelled", None).await?,
                ("running", Update::Delta(text)) => {
                    let offset = row.get::<_, i32>(1) as usize;
                    let delta = json!({"offset":offset,"end_offset":offset+text.len()});
                    tx.query_one(
                        "UPDATE run SET output=output||$2,checkpoint_json=$3
                     WHERE id=$1 AND state='running' RETURNING id",
                        &[&id, &text, &delta],
                    )
                    .await?;
                    event(&tx, id, "delta", delta).await?;
                    keep_running = true;
                }
                ("running", Update::Completed) => {
                    finish(&tx, id, "running", "completed", None).await?
                }
                ("running", Update::OutputLimit) => {
                    finish(&tx, id, "running", "failed", Some("output_limit")).await?
                }
                _ => return Ok(false),
            }
            tx.commit().await?;
            self.changed.send_replace(());
            return Ok(keep_running);
        }
    }
}
