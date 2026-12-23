-- Reconcile runtime privileges for both existing and new v1 companies.
GRANT SELECT ON run, usage, event, resource_limits TO arch_app;
GRANT SELECT (id,kind,disabled_at) ON profile TO arch_app;
GRANT INSERT ON run, usage TO arch_app;
GRANT UPDATE (state,output,input_snapshot,checkpoint_json,dispatch_at,ended_at,error_code) ON run TO arch_app;
GRANT UPDATE (paused) ON company TO arch_app;
GRANT UPDATE (max_active) ON resource_limits TO arch_app;
CREATE OR REPLACE FUNCTION append_run_event(rid text, kind text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO event(run_id,kind,actor,payload_json,at)
    VALUES ($1,$2,CASE WHEN $2='usage.resolved' THEN 'owner' ELSE 'core' END,$3,now());
$$;
REVOKE ALL ON FUNCTION append_run_event(text,text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION append_run_event(text,text,jsonb) TO arch_app;
INSERT INTO profile(id,kind,model,limits_json) VALUES
 ('mock-metered','mock','mock-metered-v1','{"input_micro_per_million":250000,"output_micro_per_million":1000000,"price_version":"v1"}')
 ON CONFLICT DO NOTHING;
GRANT UPDATE(cpu_percent,ram_mib,gpu_percent) ON resource_limits TO arch_app;
REVOKE UPDATE(status,actual,input_tokens,output_tokens) ON usage FROM arch_app;

CREATE INDEX IF NOT EXISTS budget_decisions ON event(seq)
  WHERE kind IN ('usage.overrun','limits.changed');
CREATE INDEX IF NOT EXISTS pending_usage ON usage(run_id) WHERE status='pending';

CREATE OR REPLACE FUNCTION mock_period() RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO budget(period,limit_usd_micro)
    VALUES(to_char(now() AT TIME ZONE 'UTC','YYYY-MM'),0) ON CONFLICT DO NOTHING;
  SELECT to_char(now() AT TIME ZONE 'UTC','YYYY-MM');
$$;

CREATE OR REPLACE FUNCTION monthly_budget() RETURNS jsonb
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  SELECT to_jsonb(b) || jsonb_build_object('available',greatest(0,limit_usd_micro-spent-held))
  FROM budget b WHERE period=to_char(now() AT TIME ZONE 'UTC','YYYY-MM');
$$;

CREATE OR REPLACE FUNCTION set_ceiling(month_id text, amount bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
  UPDATE budget SET limit_usd_micro=amount WHERE period=month_id
    AND month_id=to_char(now() AT TIME ZONE 'UTC','YYYY-MM')
    AND amount BETWEEN spent+held AND 9007199254740991;
  RETURN FOUND;
END;
$$;

CREATE OR REPLACE FUNCTION reserve_cost(month_id text, amount bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
  UPDATE budget SET held=held+amount WHERE period=month_id
    AND amount BETWEEN 0 AND limit_usd_micro-spent-held;
  RETURN FOUND;
END;
$$;

-- Atomically settle or release the original month's reservation once.
CREATE OR REPLACE FUNCTION settle_cost(rid text, prior text, target text, charge bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
  month_id text;
  amount bigint;
BEGIN
  IF prior IS NULL OR target IS NULL OR (target='settled')<>(charge IS NOT NULL)
      OR NOT ((prior='held' AND target IN ('released','pending','settled')) OR
          (prior='pending' AND target='settled')) THEN RETURN false; END IF;
  SELECT r.period,u.reserved INTO month_id,amount FROM run r JOIN usage u ON u.run_id=r.id
    WHERE r.id=rid AND u.status=prior FOR UPDATE OF u;
  IF NOT FOUND THEN RETURN false; END IF;
  IF target<>'pending' THEN
    UPDATE budget SET held=held-amount,spent=spent+coalesce(charge,0)
      WHERE period=month_id AND held>=amount AND coalesce(charge,0) BETWEEN 0 AND 9007199254740991-spent-(held-amount);
    IF NOT FOUND THEN RETURN false; END IF;
  END IF;
  UPDATE usage SET status=target,actual=charge,
    input_tokens=CASE WHEN target='settled' AND prior='held' THEN length(r.input_snapshot) END,
    output_tokens=CASE WHEN target='settled' AND prior='held' THEN length(r.output) END
    FROM run r WHERE run_id=r.id AND run_id=rid;
  RETURN true;
END;
$$;

REVOKE ALL ON FUNCTION mock_period(), monthly_budget(), set_ceiling(text,bigint),
  reserve_cost(text,bigint), settle_cost(text,text,text,bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION mock_period(), monthly_budget(), set_ceiling(text,bigint),
  reserve_cost(text,bigint), settle_cost(text,text,text,bigint) TO arch_app;

GRANT SELECT (model,endpoint,limits_json,secret_ref) ON profile TO arch_app;
GRANT INSERT (id,kind,model,endpoint,secret_ref,limits_json), UPDATE(disabled_at) ON profile TO arch_app;

CREATE OR REPLACE FUNCTION settle_provider(rid text, charge bigint, inputs bigint, outputs bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
  IF inputs IS NULL OR outputs IS NULL OR inputs<0 OR outputs<0
     OR NOT EXISTS (SELECT 1 FROM run r JOIN profile p ON r.profile_id=p.id
                    WHERE r.id=rid AND p.kind IN ('chat_completions','responses')) THEN RETURN false; END IF;
  IF NOT settle_cost(rid,'held','settled',charge) THEN RETURN false; END IF;
  UPDATE usage SET input_tokens=inputs,output_tokens=outputs WHERE run_id=rid;
  RETURN true;
END;
$$;
REVOKE ALL ON FUNCTION settle_provider(text,bigint,bigint,bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION settle_provider(text,bigint,bigint,bigint) TO arch_app;
