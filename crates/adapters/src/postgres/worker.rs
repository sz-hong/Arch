use super::{
    Store,
    runs::{event, finish},
};
use arch_runtime::scheduler::{Job, RunStore, Update};
use serde_json::json;
use tokio_postgres::{Error, Transaction};

async fn snapshot(tx: &Transaction<'_>, job: &Job) -> Result<Option<String>, Error> {
    let mut messages = vec![
        json!({"role":"system","content":"Arch GM (mock)"}),
        json!({"role":"user","content":job.prompt}),
    ];
    let mut size = serde_json::to_string(&messages).unwrap().len() + job.limit * 4;
    if size > 262144 {
        return Ok(None);
    }
    let history = tx.query(
        "SELECT h.prompt,h.output FROM run h JOIN run r ON h.project_id=r.project_id AND h.session_id=r.session_id
         WHERE r.id=$1 AND h.state='completed' ORDER BY h.created_at DESC,h.id DESC LIMIT 16",
        &[&job.id],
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
        let rows = tx
            .query(
                "SELECT id,state FROM run WHERE profile_id='mock'
             AND state IN ('running','cancelling') FOR UPDATE",
                &[],
            )
            .await?;
        for row in rows {
            finish(
                &tx,
                row.get(0),
                row.get(1),
                "interrupted",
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

    async fn claim(&self) -> Result<Option<Job>, Error> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row = tx.query_opt(
            "SELECT r.id,r.prompt,r.max_output_tokens,
             p.archived_at IS NULL AND m.kind='mock' AND m.disabled_at IS NULL AND u.status='held' AND u.reserved=0 AS valid
             FROM run r JOIN event e ON e.run_id=r.id AND e.kind='run.queued'
             JOIN project p ON p.id=r.project_id JOIN company c ON c.id=p.company_id
             JOIN resource_limits l ON l.company_id=c.id JOIN profile m ON m.id=r.profile_id
             JOIN usage u ON u.run_id=r.id
             WHERE r.state='queued' AND r.profile_id='mock' AND c.paused=0 AND l.max_active=1
             AND NOT EXISTS(SELECT 1 FROM run WHERE state IN ('running','cancelling'))
             ORDER BY e.seq LIMIT 1 FOR UPDATE OF r",&[]).await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let job = Job {
            id: row.get(0),
            prompt: row.get(1),
            limit: row.get::<_, i64>(2) as usize,
        };
        let error = if !row.get::<_, bool>(3) {
            "unavailable"
        } else if let Some(input) = snapshot(&tx, &job).await? {
            tx.query_one(
                "UPDATE run SET state='running',dispatch_at=now(),input_snapshot=$2
                 WHERE id=$1 AND state='queued' RETURNING id",
                &[&job.id, &input],
            )
            .await?;
            event(&tx, &job.id, "running", json!({"profile_id":"mock"})).await?;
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
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let row = tx
            .query_one(
                "SELECT state,octet_length(output) FROM run WHERE id=$1 FOR UPDATE",
                &[&id],
            )
            .await?;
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
            ("running", Update::Completed) => finish(&tx, id, "running", "completed", None).await?,
            ("running", Update::OutputLimit) => {
                finish(&tx, id, "running", "failed", Some("output_limit")).await?
            }
            _ => return Ok(false),
        }
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(keep_running)
    }
}
