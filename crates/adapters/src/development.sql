-- The Owner approves one goal-derived set of fixed file replacements at a pinned head.
CREATE TABLE IF NOT EXISTS dev_batch (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text UNIQUE NOT NULL DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL,
    plan_id text NOT NULL,
    revision integer NOT NULL,
    head text NOT NULL,
    qa_session text NOT NULL,
    state text NOT NULL CHECK(state IN ('running','failed','integrated','cancelled')),
    reason text,
    final_oid text,
    FOREIGN KEY(project_id,plan_id) REFERENCES work_plan(project_id,id),
    FOREIGN KEY(project_id,qa_session) REFERENCES session(project_id,id),
    FOREIGN KEY(project_id,final_oid) REFERENCES ws_version(project_id,oid)
);
CREATE UNIQUE INDEX IF NOT EXISTS dev_active ON dev_batch(project_id) WHERE state IN ('running','failed');
CREATE INDEX IF NOT EXISTS dev_history ON dev_batch(plan_id,seq DESC);
CREATE TABLE IF NOT EXISTS dev_job (
    batch_id text NOT NULL REFERENCES dev_batch(id),
    recipe text NOT NULL CHECK(recipe IN ('login','todo')),
    attempt integer NOT NULL CHECK(attempt BETWEEN 1 AND 2),
    run_id text NOT NULL UNIQUE REFERENCES run(id),
    approval text NOT NULL,
    proposal text,
    report jsonb,
    PRIMARY KEY(batch_id,recipe,attempt)
);
GRANT SELECT, INSERT ON dev_batch,dev_job TO arch_app;
GRANT UPDATE(state,revision,reason,final_oid) ON dev_batch TO arch_app;
GRANT UPDATE(proposal,report) ON dev_job TO arch_app;

CREATE OR REPLACE VIEW dev_latest AS
    SELECT DISTINCT ON (batch_id,recipe) * FROM dev_job ORDER BY batch_id,recipe,attempt DESC;
CREATE OR REPLACE VIEW code_run AS
    SELECT run_id FROM ws_edit UNION ALL SELECT run_id FROM dev_job;
CREATE OR REPLACE VIEW plan_charge AS
    SELECT plan_id,run_id FROM work_attempt UNION ALL
    SELECT b.plan_id,j.run_id FROM dev_job j JOIN dev_batch b ON b.id=j.batch_id;
GRANT SELECT ON dev_latest,code_run,plan_charge TO arch_app;

-- Revalidate the whole group before dispatch and again after sandbox execution.
CREATE OR REPLACE VIEW dev_valid AS
SELECT b.id FROM dev_batch b
JOIN work_plan p ON p.id=b.plan_id AND p.state='review' AND p.revision=b.revision
JOIN live_session qa ON qa.id=b.qa_session AND qa.project_id=b.project_id
JOIN department d ON d.id=qa.department_id AND d.template='qa'
WHERE b.state IN ('running','failed')
    AND b.head=coalesce((SELECT oid FROM ws_version v WHERE v.project_id=b.project_id
        AND v.kind<>'agent' ORDER BY seq DESC LIMIT 1),'')
    AND NOT EXISTS(SELECT FROM suspended_agent f JOIN agent g ON g.id=f.agent_id WHERE g.role='gm')
    AND NOT EXISTS(SELECT FROM dev_job j JOIN run r ON r.id=j.run_id
        WHERE j.batch_id=b.id AND NOT EXISTS(
          SELECT FROM live_session s JOIN department eng ON eng.id=s.department_id AND eng.template='engineering'
          JOIN profile m ON m.id=s.profile_id AND m.disabled_at IS NULL
          WHERE s.id=r.session_id AND s.project_id=b.project_id AND s.profile_id=r.profile_id
          AND s.agent_id<>qa.agent_id));
GRANT SELECT ON dev_valid TO arch_app;

CREATE OR REPLACE FUNCTION dev_event(bid text, action text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT 'build.'||$2,'core', $3 || jsonb_build_object('project_id',project_id,'plan_id',plan_id,
       'batch_id',id,'revision',revision,'qa_session',qa_session),now()
    FROM dev_batch WHERE id=bid AND $2 IN ('tested','repair','integrated','failed','checked');
$$;
REVOKE ALL ON FUNCTION dev_event(text,text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION dev_event(text,text,jsonb) TO arch_app;
