-- Only newly created plans with explicit Owner consent participate.
CREATE TABLE IF NOT EXISTS team_plan (
    plan_id text PRIMARY KEY REFERENCES work_plan(id),
    preview_hash text NOT NULL,
    version integer NOT NULL DEFAULT 1 CHECK(version=1)
);
CREATE TABLE IF NOT EXISTS team_verdict (
    run_id text PRIMARY KEY REFERENCES work_attempt(run_id),
    digest text NOT NULL CHECK(length(digest)=64),
    lead_id text REFERENCES employee(agent_id),
    qa_id text REFERENCES employee(agent_id),
    outcome text NOT NULL CHECK(outcome IN ('pass','owner','return','simulation','blocked')),
    reason text NOT NULL,
    detail jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK(lead_id IS NULL OR qa_id IS NULL OR lead_id<>qa_id)
);
CREATE TABLE IF NOT EXISTS team_handoff (
    source_run text NOT NULL REFERENCES work_attempt(run_id),
    target_run text NOT NULL REFERENCES work_attempt(run_id),
    mode text NOT NULL CHECK(mode IN ('summary','owner','digest')),
    PRIMARY KEY(source_run,target_run),
    CHECK(source_run<>target_run)
);
CREATE INDEX IF NOT EXISTS team_incoming ON team_handoff(target_run);
GRANT SELECT,INSERT ON team_plan,team_verdict,team_handoff TO arch_app;
CREATE OR REPLACE FUNCTION team_event(rid text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT 'team.reviewed','core',jsonb_build_object('run_id',rid,'project_id',r.project_id,
        'plan_id',w.plan_id,'key',w.key,'action',v.outcome,'reason',v.reason,'digest',v.digest,
        'lead_id',v.lead_id,'qa_id',v.qa_id,'revision',w.attempt),now()
    FROM team_verdict v JOIN run r ON r.id=v.run_id JOIN work_attempt w USING(run_id)
    WHERE v.run_id=rid;
$$;
REVOKE ALL ON FUNCTION team_event(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION team_event(text) TO arch_app;
