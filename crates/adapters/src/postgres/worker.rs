use super::{
    Store, budget,
    runs::{event, finish},
};
use arch_runtime::scheduler::{Job, RunStore, Update};
use serde_json::json;
use tokio_postgres::{Error, Transaction};

pub(super) async fn snapshot(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    prompt: &str,
    limit: usize,
    remote: bool,
) -> Result<Option<String>, Error> {
    let system = if remote {
        "You are Arch, the general manager. Reply in the user’s language."
    } else {
        "Arch GM (mock)"
    };
    let mut messages = vec![
        json!({"role":"system","content":system}),
        json!({"role":"user","content":prompt}),
    ];
    let mut size = serde_json::to_string(&messages).unwrap().len() + limit * 4;
    if size > 262144 {
        return Ok(None);
    }
    let history = tx.query(
        "SELECT h.prompt,h.output FROM run h
         WHERE h.project_id=$1 AND h.session_id=$2 AND h.state='completed' ORDER BY h.created_at DESC,h.id DESC LIMIT 16",
        &[&project,&session],
    ).await?;
    for row in history {
        let pair = [
            json!({"role":"user","content":row.get::<_,&str>(0)}),
            json!({"role":"assistant","content":row.get::<_,&str>(1)}),
        ];
        size += serde_json::to_string(&pair).unwrap().len();
        if size > 262144 {
            break;
        }
        messages.splice(1..1, pair);
    }
    Ok(Some(serde_json::to_string(&messages).unwrap()))
}

impl Store {
    pub async fn interrupt_active(&self) -> Result<(), Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        self.stop_tool.send_replace(());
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

    async fn claim(&self) -> Result<Option<Job>, Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if budget::Limits::get(&tx)
            .await?
            .gate(self.pressure())
            .is_some()
        {
            return Ok(None);
        }
        let blocked = self.mismatch || budget::overrun(&tx).await?;
        let row = tx.query_opt(
            "SELECT r.id,r.prompt,r.max_output_tokens,
             p.archived_at IS NULL AND m.disabled_at IS NULL AND u.status='held' AS valid,
             r.project_id,r.session_id,r.profile_id,r.input_snapshot,u.reserved,m.kind,m.limits_json
             FROM run r JOIN event e ON e.run_id=r.id AND e.kind='run.queued'
             JOIN project p ON p.id=r.project_id JOIN company c ON c.id=p.company_id
             JOIN resource_limits l ON l.company_id=c.id JOIN profile m ON m.id=r.profile_id
             JOIN usage u ON u.run_id=r.id
             WHERE r.state='queued' AND c.paused=0 AND l.max_active=1 AND (NOT $1 OR r.profile_id='mock')
             AND NOT EXISTS(SELECT 1 FROM tool_pending)
             AND NOT EXISTS(SELECT 1 FROM run WHERE state IN ('running','cancelling'))
             ORDER BY e.seq LIMIT 1 FOR UPDATE OF r",&[&blocked]).await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let job = Job {
            remote: row.get::<_, &str>(9) == "chat_completions",
            id: row.get(0),
            prompt: row.get(1),
            limit: row.get::<_, i64>(2) as usize,
        };
        let profile: &str = row.get(6);
        let input = if profile != "mock" {
            row.get::<_, Option<String>>(7)
        } else {
            snapshot(&tx, row.get(4), row.get(5), &job.prompt, job.limit, false).await?
        };
        let error = if !row.get::<_, bool>(3) {
            "unavailable"
        } else if let Some(input) = input {
            let price = if job.remote {
                serde_json::from_value::<arch_runtime::profile::Limits>(row.get(10))
                    .ok()
                    .and_then(|limits| limits.reserve(job.limit as i64))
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
            return Ok(Some(job));
        } else {
            "context_limit"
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
