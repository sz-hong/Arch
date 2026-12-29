//! Two cooperative lanes. The store admits work under the configured ceiling. Only committed claims may instantiate a stream.
use super::MockStream;
use futures_util::{FutureExt, StreamExt, stream::FuturesUnordered};
use std::{panic::AssertUnwindSafe, time::Duration};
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
    /// Settle only this invocation, never retry an uncertain outbound request.
    fn interrupt(&self, id: &str) -> impl Future<Output = Result<(), Self::Error>>;
    fn notified(&self) -> impl Future<Output = ()>;
}

// Persistent ownership is held by the database. The supervisor owns only
// live futures, so dropping it on shutdown cannot detach any model streams.
const CAPACITY: usize = 2;

pub async fn schedule<S: RunStore>(store: &S) -> Result<(), S::Error> {
    let mut active = FuturesUnordered::new();
    loop {
        if active.len() == CAPACITY {
            if let Some(result) = active.next().await {
                result?;
            }
            continue;
        }

        // Never cancel a claim when a sibling finishes. A claim may already
        // have committed, and losing its result would strand a running job.
        let claim = store.claim();
        tokio::pin!(claim);
        let mut rescan = false;
        let job = loop {
            tokio::select! {
                result = &mut claim => break result?,
                Some(result) = active.next(), if !active.is_empty() => {
                    result?;
                    rescan = true;
                }
            }
        };
        if let Some(job) = job {
            active.push(supervise(store, job));
        } else if !rescan {
            tokio::select! {
                Some(result) = active.next(), if !active.is_empty() => result?,
                _ = timeout(Duration::from_secs(2), store.notified()) => {}
            }
        }
    }
}

async fn supervise<S: RunStore>(store: &S, job: Job) -> Result<(), S::Error> {
    let id = job.id.clone();
    // Drop the unwound future (including any transaction guard) before
    // locking the store to reconcile. Ordinary storage errors remain fatal.
    let outcome = AssertUnwindSafe(execute(store, job)).catch_unwind().await;
    match outcome {
        Ok(result) => result,
        Err(_) => store.interrupt(&id).await,
    }
}

async fn execute<S: RunStore>(store: &S, job: Job) -> Result<(), S::Error> {
    if job.remote {
        return store.dispatch_remote(job).await;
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
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use tokio::sync::Notify;

    #[derive(Default)]
    struct Fixture {
        claims: Cell<usize>,
        delayed_claim: bool,
        live: Cell<usize>,
        failed: RefCell<Vec<String>>,
        started: Notify,
        recovered: Notify,
        done: Notify,
    }
    struct Guard<'a>(&'a Cell<usize>);
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }

    impl RunStore for Fixture {
        type Error = &'static str;
        async fn claim(&self) -> Result<Option<Job>, Self::Error> {
            let count = self.claims.get();
            let ids: &[&str] = if self.delayed_claim {
                &["slow", "storage"]
            } else {
                &["slow", "panic", "next", "storage"]
            };
            let Some(id) = ids.get(count) else {
                return Ok(None);
            };
            self.claims.set(count + 1);
            if self.delayed_claim && count == 1 {
                self.started.notified().await;
                self.done.notify_one();
                self.recovered.notified().await;
                tokio::task::yield_now().await;
            }
            Ok(Some(Job {
                id: id.to_string(),
                remote: true,
                prompt: String::new(),
                limit: 0,
            }))
        }
        async fn dispatch_remote(&self, job: Job) -> Result<(), Self::Error> {
            self.live.set(self.live.get() + 1);
            let _guard = Guard(&self.live);
            match job.id.as_str() {
                "slow" => {
                    self.started.notify_one();
                    self.done.notified().await;
                    if self.delayed_claim {
                        self.recovered.notify_one();
                    }
                }
                "panic" => {
                    self.started.notified().await;
                    panic!("simulated worker crash")
                }
                "next" => {
                    self.recovered.notified().await;
                    self.done.notify_one();
                }
                _ => return Err("storage"),
            }
            Ok(())
        }
        async fn interrupt(&self, id: &str) -> Result<(), Self::Error> {
            assert_eq!(self.live.get(), 1);
            self.failed.borrow_mut().push(id.to_owned());
            self.recovered.notify_one();
            Ok(())
        }
        async fn advance(&self, _: &str, _: Update) -> Result<bool, Self::Error> {
            unreachable!()
        }
        async fn notified(&self) {
            std::future::pending().await
        }
    }

    #[tokio::test]
    async fn worker_panic_is_scoped_but_storage_failure_stops_and_drains() {
        let fixture = Fixture::default();
        let result = timeout(Duration::from_secs(2), schedule(&fixture))
            .await
            .unwrap();
        assert_eq!(result, Err("storage"));
        assert_eq!(fixture.failed.into_inner(), ["panic"]);
        assert_eq!(fixture.claims.get(), 4);
        assert_eq!(fixture.live.get(), 0);
    }

    #[tokio::test]
    async fn sibling_completion_keeps_in_flight_claim_alive() {
        let fixture = Fixture {
            delayed_claim: true,
            ..Default::default()
        };
        let result = timeout(Duration::from_secs(2), schedule(&fixture))
            .await
            .unwrap();
        assert_eq!(result, Err("storage"));
        assert_eq!(fixture.claims.get(), 2);
        assert_eq!(fixture.live.get(), 0);
    }
}
