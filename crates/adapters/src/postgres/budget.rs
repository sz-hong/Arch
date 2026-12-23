use super::{Failure, Store, context, metrics};
use Failure::Rejected;
use arch_runtime::{MAX_MONEY, quote, resources::Pressure};
use serde_json::{Value, json};
use tokio_postgres::{Error, Transaction};

pub(super) const METERED: &str = "mock-metered";

pub(super) fn price(profile: &str, input: i64, output: i64) -> Option<i64> {
    match profile {
        "mock" => Some(0),
        METERED => quote(input, output, 250_000, 1_000_000),
        _ => None,
    }
}

pub(super) struct Estimate {
    pub manifest: Value,
    pub text: String,
    pub cost: i64,
    pub approval: Option<String>,
    pub tokens: Option<usize>,
    pub messages: usize,
}
pub(super) async fn estimate(
    tx: &Transaction<'_>,
    project: &str,
    session: &str,
    profile: &str,
    prompt: &str,
    limit: u32,
    policy: &arch_runtime::context::Policy,
) -> Result<Estimate, Failure> {
    if prompt.trim().is_empty() || prompt.len() > 65536 || !(1..=65536).contains(&limit) {
        return Err(Rejected("invalid_request"));
    }
    let accessible = tx.query_opt(
        "SELECT m.kind,m.limits_json,m.endpoint,m.model FROM live_session s JOIN project p ON s.project_id=p.id JOIN profile m ON m.id=$3
         WHERE p.id=$1 AND s.id=$2 AND p.archived_at IS NULL AND route_allowed(s.id,s.profile_id,m.id,$4) AND m.disabled_at IS NULL",
        &[&project, &session, &profile,&policy.route_revision],
    ).await?;
    let row = accessible.ok_or(Rejected("not_found"))?;
    let remote = row.get::<_, &str>(0) != "mock";
    if row.get::<_, &str>(0) == "responses" && policy.agent.is_some() {
        return Err(Rejected("unsupported_capability"));
    }
    let limits = if remote {
        let limits: arch_runtime::profile::Limits =
            serde_json::from_value(row.get(1)).map_err(|_| Rejected("price_unknown"))?;
        if i64::from(limit) > limits.max_output_tokens {
            return Err(Rejected("context_limit"));
        }
        Some(limits)
    } else {
        None
    };
    let provider = limits
        .as_ref()
        .map(|l| (row.get::<_, &str>(3), l.context_tokens as usize));
    let formatted;
    let prompt = if let Some(id) = policy.release_id {
        let row=tx.query_opt("SELECT instruction FROM experiment_head h JOIN experiment b ON b.id=h.branch_id WHERE h.session_id=$1 AND h.profile_id=$2 AND b.id=$3",&[&session,&profile,&id]).await?.ok_or(Rejected("experiment_stale"))?;
        formatted = arch_runtime::experiment::prompt(row.get(0), prompt);
        if formatted.len() > 65536 {
            return Err(Rejected("context_limit"));
        }
        &formatted
    } else {
        prompt
    };
    let context::Plan {
        text,
        messages,
        mut manifest,
    } = context::build(
        tx,
        project,
        session,
        prompt,
        limit as usize,
        provider,
        policy,
    )
    .await?;
    if let Some(id) = policy.release_id {
        manifest["release_id"] = json!(id);
    }
    let (cost, approval, tokens) = if let Some(limits) = limits {
        let cost = if let Some(plan) = &policy.agent {
            let total = plan.reservation(&limits, limit.into()).map_err(Rejected)?;
            let agent = super::tools::quote_grant(tx, project, session, &plan.grant_id).await?;
            manifest["agent"] = json!({"policy":plan,"agent_id":agent,
                "tool":crate::gateway::functions::tool(),"result_fields":["quoted_usd_micro"],
                "contract_hash":super::tools::contract(arch_runtime::tools::Capability::Quote)});
            total
        } else {
            limits
                .reserve(limit.into())
                .ok_or(Rejected("price_unknown"))?
        };
        let binding = json!([
            project,
            session,
            profile,
            row.get::<_, &str>(2),
            row.get::<_, &str>(3),
            limits,
            policy,
            manifest,
            text,
            limit,
            cost,
            super::runs::period(tx).await?
        ]);
        (
            cost,
            Some(super::sha256(binding.to_string().as_bytes())),
            None,
        )
    } else {
        let input = text.chars().count();
        (
            price(profile, input as i64, limit.into()).ok_or(Rejected("price_unknown"))?,
            None,
            Some(input),
        )
    };
    Ok(Estimate {
        manifest,
        text,
        cost,
        approval,
        tokens,
        messages,
    })
}

pub(super) async fn overrun(tx: &Transaction<'_>) -> Result<bool, Error> {
    Ok(tx
        .query_one(
            "SELECT coalesce((SELECT kind='usage.overrun' FROM event
        WHERE kind IN ('usage.overrun','limits.changed') ORDER BY seq DESC LIMIT 1),false)",
            &[],
        )
        .await?
        .get(0))
}

pub(super) async fn resolve(
    tx: &Transaction<'_>,
    rid: &str,
    actual: i64,
    evidence: &str,
) -> Result<Value, Failure> {
    if !(0..=MAX_MONEY).contains(&actual) || evidence.trim().is_empty() || evidence.len() > 256 {
        return Err(Rejected("invalid_request"));
    }
    let row = tx
        .query_opt(
            "SELECT reserved,profile_id,
             (SELECT coalesce(sum(cost_usd_micro),0) <= $2::bigint FROM agent_observation WHERE run_id=run.id)
             FROM usage JOIN run ON id=run_id
         WHERE run_id=$1 AND status='pending' FOR UPDATE OF run",
            &[&rid,&actual],
        )
        .await?
        .ok_or(Rejected("not_found"))?;
    let profile: &str = row.get(1);
    if (profile == "mock" && actual != 0) || !row.get::<_, bool>(2) {
        return Err(Rejected("invalid_request"));
    }
    if !tx
        .query_one(
            "SELECT settle_cost($1,'pending','settled',$2)",
            &[&rid, &actual],
        )
        .await?
        .get::<_, bool>(0)
    {
        return Err(Rejected("invalid_request"));
    }
    let over = actual > row.get::<_, i64>(0);
    let data = json!({"actual_usd_micro":actual,"evidence_ref":evidence,"overrun":over});
    if over {
        tx.query_one(
            "SELECT append_event('usage.overrun',$1)",
            &[&json!({"run_id":rid})],
        )
        .await?;
    }
    tx.query_one(
        "SELECT append_run_event($1,'usage.resolved',$2)",
        &[&rid, &data],
    )
    .await?;
    let usage: Value = tx
        .query_one(
            "SELECT to_jsonb(u)-'run_id' FROM usage u WHERE run_id=$1",
            &[&rid],
        )
        .await?
        .get(0);
    Ok(json!({"run_id":rid,"usage":usage,"overrun":over}))
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub max: i32,
    pub cpu: Option<i32>,
    pub ram: Option<i32>,
    pub gpu: Option<i32>,
}
impl Limits {
    pub async fn get(tx: &Transaction<'_>) -> Result<Self, Error> {
        let row = tx
            .query_one(
                "SELECT max_active,cpu_percent,ram_mib,gpu_percent
             FROM resource_limits WHERE company_id=1",
                &[],
            )
            .await?;
        Ok(Self {
            max: row.get(0),
            cpu: row.get(1),
            ram: row.get(2),
            gpu: row.get(3),
        })
    }
    pub fn gate(self, p: Pressure) -> Option<&'static str> {
        p.gate(self.max, self.cpu, self.ram, self.gpu)
    }
    fn describe(self, p: Pressure) -> Value {
        let enforcement = |known: bool| if known { "scheduler" } else { "unavailable" };
        json!({"limits":{"max_active":self.max,"cpu_percent":self.cpu,"ram_mib":self.ram,"gpu_percent":self.gpu},
            "enforcement":{"max_active":"scheduler","cpu_percent":enforcement(p.sample.cpu_percent.is_some()),
            "ram_mib":enforcement(p.sample.ram_mib.is_some()),"gpu_percent":enforcement(p.sample.gpu_percent.is_some())}})
    }
    pub async fn set(
        self,
        tx: &Transaction<'_>,
        period: &str,
        amount: u64,
        p: Pressure,
    ) -> Result<Value, Failure> {
        if self.max > 2
            || amount > MAX_MONEY as u64
            || [self.cpu, self.gpu]
                .into_iter()
                .flatten()
                .any(|n| !(0..=100).contains(&n))
            || self.ram.is_some_and(|n| n <= 0)
            || period != super::runs::period(tx).await?
        {
            return Err(Rejected("invalid_request"));
        }
        if !tx
            .query_one("SELECT set_ceiling($1,$2)", &[&period, &(amount as i64)])
            .await?
            .get::<_, bool>(0)
        {
            return Err(Rejected("budget_exceeded"));
        }
        tx.execute(
            "UPDATE resource_limits SET max_active=$1,cpu_percent=$2,ram_mib=$3,gpu_percent=$4
             WHERE company_id=1",
            &[&self.max, &self.cpu, &self.ram, &self.gpu],
        )
        .await?;
        let mut result = self.describe(p);
        result["period"] = json!(period);
        result["limit_usd_micro"] = json!(amount);
        Ok(result)
    }
}
impl Store {
    pub(super) fn pressure(&self) -> Pressure {
        metrics::current(&self.metrics)
    }
    pub(super) async fn status(&self, tx: &Transaction<'_>) -> Result<Value, Failure> {
        let period = super::runs::period(tx).await?;
        let limits = Limits::get(tx).await?;
        let p = self.pressure();
        let mut result = limits.describe(p);
        let row = tx.query_one(
            "SELECT paused=1,monthly_budget(),
             (SELECT count(*) FROM run WHERE state IN ('running','cancelling')) + (SELECT count(*) FROM tool_pending),
             (SELECT count(*) FROM run WHERE state='queued'),
             (SELECT count(*) FROM usage WHERE status='pending'),
             to_char(to_timestamp($1::bigint/1000.0) AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')
             FROM company WHERE id=1",
            &[&p.sample.sampled_ms],
        ).await?;
        let paused: bool = row.get(0);
        let active = row.get::<_, i64>(2) + i64::from(self.product_slot.try_lock().is_err());
        let queue: i64 = row.get(3);
        let over = overrun(tx).await?;
        let reason = if paused {
            Some("paused")
        } else {
            limits
                .gate(p)
                .or_else(|| (active >= i64::from(limits.max) && queue > 0).then_some("busy"))
        };
        result["paused"] = json!(paused);
        result["period"] = json!(period);
        result["max_active"] = json!(limits.max);
        result["metrics"] = json!(p.sample);
        result["metrics"]["sampled_at"] = json!(row.get::<_, Option<String>>(5));
        result["budget"] = row.get(1);
        result["oversight_open"] = json!(
            tx.query_one("SELECT count(*) FROM oversight_open", &[])
                .await?
                .get::<_, i64>(0)
        );
        result["active_count"] = json!(active);
        result["queue_depth"] = json!(queue);
        result["pending_count"] = json!(row.get::<_, i64>(4));
        result["pending"] = if row.get::<_, i64>(4) == 0 {
            json!([])
        } else {
            let rows = tx.query(
              "SELECT jsonb_build_object('run_id',r.id,'project',left(p.name,80),'period',r.period,
               'profile_id',r.profile_id,'reserved',u.reserved)
               FROM usage u JOIN run r ON r.id=u.run_id JOIN project p ON p.id=r.project_id
               WHERE u.status='pending' ORDER BY r.created_at,r.id LIMIT 20",
                &[],
            ).await?;
            Value::Array(rows.into_iter().map(|r| r.get(0)).collect())
        };
        result["queue_reason"] = json!(reason.or_else(|| {
            (queue > 0 && (self.mismatch || over)).then_some("reconciliation_required")
        }));
        result["ledger_mismatch"] = json!(self.mismatch);
        result["overrun"] = json!(over);
        Ok(result)
    }
}
