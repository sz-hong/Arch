use arch_adapters::Store;
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::{Semaphore, mpsc};

static SUBSCRIPTIONS: Semaphore = Semaphore::const_new(8);

pub async fn subscribe(
    store: Arc<Store>,
    project: String,
    rid: String,
    after: u64,
) -> Result<arch_ipc::Response, &'static str> {
    let permit = SUBSCRIPTIONS.try_acquire().map_err(|_| "busy")?;
    let state = store
        .execute(
            "",
            arch_runtime::Operation::Get {
                project_id: project.clone(),
                run_id: rid.clone(),
            },
        )
        .await?;
    let last = state["last_seq"].as_u64().ok_or("storage_error")?;
    if after > last {
        return Err("cursor_expired");
    }
    let terminal = matches!(
        state["state"].as_str(),
        Some("completed" | "failed" | "cancelled" | "interrupted")
    );
    let done = terminal && after == last;
    let (tx, rx) = mpsc::channel(8);
    if !done {
        tokio::spawn(async move {
            let _permit = permit;
            let mut changes = store.changes();
            let mut cursor = after as i64;
            loop {
                if tx.is_closed() {
                    return;
                }
                let Ok(events) = store.events(&project, &rid, cursor).await else {
                    return;
                };
                if events.is_empty() {
                    tokio::select! {
                        _=tx.closed()=>return,
                        _=changes.changed()=>{},
                        _=tokio::time::sleep(Duration::from_secs(2))=>{},
                    }
                }
                for event in events {
                    let Some(seq) = event["seq"].as_i64() else {
                        return;
                    };
                    cursor = seq;
                    let end = matches!(
                        event["event"].as_str(),
                        Some(
                            "run.completed"
                                | "run.failed"
                                | "run.cancelled"
                                | "run.interrupted"
                                | "usage.resolved"
                        )
                    ) && seq >= last as i64;
                    if tx.send(event).await.is_err() || end {
                        return;
                    }
                }
            }
        });
    }
    // A connection owns at most one subscription.
    Ok((
        json!({"subscription_id":"1","caught_up":done,"through_seq":last}),
        Some(rx),
    ))
}
