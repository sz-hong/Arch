//! One GM execution slot. Only committed claims may instantiate a stream.
use super::MockStream;
use std::time::Duration;
use tokio::time::{sleep, timeout};

pub struct Job {
    pub remote: bool,
    pub id: String,
    pub prompt: String,
    pub limit: usize,
}

pub enum Update {
    Delta(String),
    Completed,
    OutputLimit,
}

pub trait RunStore {
    type Error;
    fn dispatch_remote(&self, job: Job) -> impl Future<Output = Result<(), Self::Error>>;
    fn claim(&self) -> impl Future<Output = Result<Option<Job>, Self::Error>>;
    /// False means that the run is no longer accepting output.
    fn advance(&self, id: &str, update: Update) -> impl Future<Output = Result<bool, Self::Error>>;
    fn notified(&self) -> impl Future<Output = ()>;
}

pub async fn schedule<S: RunStore>(store: &S) -> Result<(), S::Error> {
    loop {
        let Some(job) = store.claim().await? else {
            // Durable queue is authoritative even when the notification is lost.
            let _ = timeout(Duration::from_secs(2), store.notified()).await;
            continue;
        };
        if job.remote {
            store.dispatch_remote(job).await?;
            continue;
        }
        let mut mock = MockStream::new(&job.prompt, job.limit);
        loop {
            sleep(Duration::from_millis(85)).await;
            let update = match mock.next() {
                Some(text) => Update::Delta(text),
                None if mock.limited() => Update::OutputLimit,
                None => Update::Completed,
            };
            if !store.advance(&job.id, update).await? {
                break;
            }
        }
    }
}
