-- Reconcile runtime privileges for both existing and new v1 companies.
GRANT SELECT ON run, usage, event, resource_limits TO arch_app;
GRANT SELECT (id,kind,disabled_at) ON profile TO arch_app;
GRANT INSERT ON run, usage TO arch_app;
GRANT UPDATE (state,output,input_snapshot,checkpoint_json,dispatch_at,ended_at,error_code) ON run TO arch_app;
GRANT UPDATE (status,actual,input_tokens,output_tokens) ON usage TO arch_app;
GRANT UPDATE (paused) ON company TO arch_app;
GRANT UPDATE (max_active) ON resource_limits TO arch_app;
CREATE OR REPLACE FUNCTION append_run_event(rid text, kind text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO event(run_id,kind,actor,payload_json,at) VALUES ($1,$2,'core',$3,now());
$$;
REVOKE ALL ON FUNCTION append_run_event(text,text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION append_run_event(text,text,jsonb) TO arch_app;
CREATE OR REPLACE FUNCTION mock_period() RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO budget(period,limit_usd_micro)
    VALUES(to_char(now() AT TIME ZONE 'UTC','YYYY-MM'),0) ON CONFLICT DO NOTHING;
  SELECT period FROM budget WHERE period=to_char(now() AT TIME ZONE 'UTC','YYYY-MM')
    AND limit_usd_micro=0 AND held=0 AND spent=0;
$$;
REVOKE ALL ON FUNCTION mock_period() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION mock_period() TO arch_app;
