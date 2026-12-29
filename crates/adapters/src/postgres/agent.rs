//! One approved remote run. Every outbound turn has a durable intent. Only
//! verified, canonical numeric data can be appended to the reviewed prefix.
use super::{Failure, Store, budget, runs::event, sha256, tools};
use crate::{
    gateway::{
        Evidence,
        functions::{self, Decision},
    },
    vault,
};
use arch_runtime::{
    agent::Plan,
    context::{self, REMOTE_MARGIN, SNAPSHOT_BYTES},
    profile::Limits,
    scheduler::Job,
    tools::{Capability, Output},
};
use reqwest::Url;
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};
use tokio_postgres::{Error, Transaction};

pub(super) struct Execution<'a> {
    pub job: &'a Job,
    pub project: &'a str,
    pub session: &'a str,
    pub model: &'a str,
    pub snapshot: &'a str,
    pub account: String,
    pub url: Url,
    pub plan: Plan,
    pub limits: Limits,
}

enum Stop {
    Db(Error),
    Halt(&'static str),
}
impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Db(e)
    }
}
impl From<&'static str> for Stop {
    fn from(e: &'static str) -> Self {
        Self::Halt(e)
    }
}

#[derive(Default)]
struct Progress {
    calls: HashSet<String>,
    arguments: HashSet<String>,
    tokens: i64,
    spent: i64,
    last: Option<Evidence>,
}

impl Execution<'_> {
    async fn live(&self, tx: &Transaction<'_>) -> Result<bool, Error> {
        let active = tx
            .query_one(
                "SELECT r.state='running' AND p.disabled_at IS NULL AND u.status='held'
             FROM run r JOIN profile p ON r.profile_id=p.id JOIN usage u ON r.id=u.run_id
             WHERE r.id=$1 FOR UPDATE OF r",
                &[&self.job.id],
            )
            .await?
            .get::<_, bool>(0);
        Ok(active)
    }

    async fn grant(&self, tx: &Transaction<'_>) -> Result<String, &'static str> {
        tools::quote_grant(tx, self.project, self.session, &self.plan.grant_id)
            .await
            .map_err(|e| match e {
                Failure::Rejected(code) => code,
                Failure::Database => "storage_error",
            })
    }

    fn check_body(
        &self,
        messages: &Value,
        body: &str,
        window: usize,
        key: &str,
    ) -> Result<(), Stop> {
        if messages.to_string().len() + self.job.limit * 4 > SNAPSHOT_BYTES
            || body.len() + REMOTE_MARGIN + self.job.limit > window
        {
            return Err("context_limit".into());
        }
        if messages.as_array().is_none_or(|items| {
            items.iter().any(|m| {
                m["content"]
                    .as_str()
                    .is_some_and(|s| s.contains(key) || context::sensitive(s))
            })
        }) || body.contains(key)
        {
            return Err("sensitive_input".into());
        }
        Ok(())
    }
}

impl Store {
    pub(super) async fn agent(&self, run: Execution<'_>) -> Result<(), Error> {
        let mut progress = Progress::default();
        let timeout = Duration::from_secs(run.plan.timeout_seconds.into());
        let error = match tokio::time::timeout(timeout, self.turns(&run, &mut progress)).await {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(Stop::Halt(code))) => Some(code),
            Ok(Err(Stop::Db(e))) => return Err(e),
            Err(_) => Some("deadline_exceeded"),
        };
        // The ledger distinguishes no dispatch, fully observed requests, and
        // an uncertain last request, including timeout during a network wait.
        self.end_remote(&run.job.id, error, progress.last, true)
            .await
    }

    async fn turns(&self, run: &Execution<'_>, progress: &mut Progress) -> Result<(), Stop> {
        let rid = &run.job.id;
        let mut messages: Value =
            serde_json::from_str(run.snapshot).map_err(|_| "integrity_error")?;
        let window = self
            .client
            .lock()
            .await
            .query_one(
                "SELECT (manifest->>'window_tokens')::integer FROM run_context WHERE run_id=$1",
                &[rid],
            )
            .await?
            .get::<_, i32>(0) as usize;
        for step in 1..=run.plan.max_steps {
            let key = self
                .guarded(rid, vault::load(run.account.clone()))
                .await??;
            let body = functions::payload(run.model, &messages, run.job.limit);
            let encoded = body.to_string();
            run.check_body(&messages, &encoded, window, &key)?;
            let hash = sha256(encoded.as_bytes());
            drop(encoded);
            if !self.before_send(rid, run.snapshot, &run.account).await? {
                return Err("approval_required".into());
            }
            let operation = self.record_call(run, step, &hash).await?;
            let response = self
                .guarded(rid, functions::request(run.url.clone(), &key, &body))
                .await??;
            let (input, output) = (response.input, response.output);
            let cost = run.limits.price(input, output).ok_or("usage_unknown")?;
            progress.tokens += input + output;
            progress.spent += cost;
            progress.last = Some(Evidence {
                model: response.model.clone(),
                usage: None,
                limited: false,
            });
            let mut client = self.client.lock().await;
            let tx = client.transaction().await?;
            let active = run.live(&tx).await?;
            let grant = run.grant(&tx).await;
            let mut decision = json!({"reported_model":response.model});
            let refused =
                active && grant.is_ok() && matches!(response.decision, Err("tool_denied"));
            let proposal = matches!(
                response.decision,
                Ok(Decision::Quote { .. }) | Err("invalid_tool_call" | "tool_denied")
            );
            let action = (|| -> Result<Option<String>, &'static str> {
                if !active {
                    return Err("cancelled");
                }
                let agent = grant?;
                if input + output > window as i64
                    || output > run.job.limit as i64
                    || progress.tokens > run.plan.max_total_tokens
                {
                    return Err("token_limit");
                }
                if progress.spent > run.plan.max_cost_usd_micro {
                    return Err("budget_exceeded");
                }
                match response.decision? {
                    Decision::Answer(text) => {
                        decision["kind"] = json!("answer");
                        decision["output_sha256"] = json!(sha256(text.as_bytes()));
                        Ok(Some(text))
                    }
                    Decision::Quote { id, args } => {
                        let arguments = serde_json::to_string(&args).unwrap();
                        if !progress.calls.insert(id.clone())
                            || !progress.arguments.insert(arguments.clone())
                        {
                            return Err("loop_detected");
                        }
                        run.plan.check_next(
                            &run.limits,
                            run.job.limit as i64,
                            step,
                            progress.tokens,
                            progress.spent,
                        )?;
                        let Ok(Output::Price(price)) = args.execute(Capability::Quote, None) else {
                            return Err("invalid_tool_call");
                        };
                        let result = json!({"quoted_usd_micro":price}).to_string();
                        if result.contains(key.as_str()) || arguments.contains(key.as_str()) {
                            return Err("sensitive_input");
                        }
                        let history = messages.as_array_mut().ok_or("integrity_error")?;
                        history.push(json!({"role":"assistant","content":null,"tool_calls":[{"id":id,
                            "type":"function","function":{"name":functions::NAME,"arguments":arguments}}]}));
                        history.push(json!({"role":"tool","tool_call_id":id,"content":result}));
                        decision["kind"] = json!("tool");
                        decision["agent_id"] = json!(agent);
                        decision["capability"] = json!(Capability::Quote);
                        decision["args"] = json!(args);
                        decision["quoted_usd_micro"] = json!(price);
                        Ok(None)
                    }
                }
            })();
            if let Err(code) = &action {
                decision["kind"] = json!("stopped");
                decision["error"] = json!(code);
            }
            tx.execute("INSERT INTO agent_observation(run_id,step,input_tokens,output_tokens,cost_usd_micro,decision)
                VALUES ($1,$2,$3,$4,$5,$6)",&[rid,&i32::from(step),&input,&output,&cost,&decision]).await?;
            event(&tx,rid,"model_observed",json!({"operation_id":operation,"step":step,
                "input_tokens":input,"output_tokens":output,"cost_usd_micro":cost,"decision":decision["kind"],
                "error":decision["error"]})).await?;
            if proposal {
                let eligible = refused && matches!(action, Err("tool_denied"));
                let kind = if action.is_ok() {
                    "tool_completed"
                } else {
                    "tool_denied"
                };
                event(
                    &tx,
                    rid,
                    kind,
                    json!({"run_id":rid,"step":step,"operation_id":operation,
                    "project_id":run.project,"session_id":run.session,"grant_id":run.plan.grant_id,
                    "capability":decision["capability"],"agent_id":decision["agent_id"],"cost_usd_micro":0,
                    "eligible":eligible,"quoted_usd_micro":decision["quoted_usd_micro"],"error":decision["error"]}),
                )
                .await?;
                if eligible {
                    super::oversight::automatic(&tx, rid).await?;
                }
            }
            if let Ok(Some(text)) = &action {
                tx.execute(
                    "UPDATE run SET output=$2 WHERE id=$1 AND state='running'",
                    &[rid, text],
                )
                .await?;
                event(
                    &tx,
                    rid,
                    "delta",
                    json!({"offset":0,"end_offset":text.len()}),
                )
                .await?;
            }
            // The last observation, output, billing and terminal events must
            // commit together. A crash before commit leaves an unmatched
            // dispatch for reconciliation, never a partially published answer.
            let terminal = !matches!(action, Ok(None));
            if terminal {
                Self::settle_remote(&tx, rid, action.err(), progress.last.as_ref(), false).await?;
            }
            tx.commit().await?;
            drop(client);
            self.changed.send_replace(());
            if terminal {
                return Ok(());
            }
        }
        Err("step_limit".into())
    }

    async fn record_call(&self, run: &Execution<'_>, step: u8, hash: &str) -> Result<String, Stop> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if !run.live(&tx).await? {
            return Err("cancelled".into());
        }
        run.grant(&tx).await?;
        if budget::Limits::get(&tx)
            .await?
            .gate(self.pressure())
            .is_some()
        {
            return Err("busy".into());
        }
        let operation:String=tx.query_one(
            "INSERT INTO agent_call(run_id,step,request_sha256) VALUES($1,$2,$3) RETURNING operation_id",
            &[&run.job.id,&i32::from(step),&hash]).await?.get(0);
        event(
            &tx,
            &run.job.id,
            "model_requested",
            json!({"step":step,"operation_id":operation,
            "request_sha256":hash}),
        )
        .await?;
        tx.commit().await?;
        self.changed.send_replace(());
        Ok(operation)
    }
}
