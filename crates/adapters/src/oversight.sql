-- A pre-v7 scheduler cannot enforce holds, suspensions or withdrawal of access.
UPDATE schema_migration SET version=7 WHERE version=6;

-- Employee appeals have no Owner request. Record the case reference separately
-- from the conversation stream, in the transaction that creates the case.
CREATE OR REPLACE FUNCTION oversight_appeal() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
BEGIN
    INSERT INTO event(kind,actor,payload_json,at)
        VALUES('appeal.filed','oversight',jsonb_build_object('case_id',NEW.id),now());
    RETURN NEW;
END;
$$;
REVOKE ALL ON FUNCTION oversight_appeal() FROM PUBLIC;
CREATE OR REPLACE TRIGGER oversight_appeal AFTER INSERT ON oversight_case
    FOR EACH ROW WHEN (NEW.source_run IS NOT NULL) EXECUTE FUNCTION oversight_appeal();

-- Only the latest opted-in policy and denials AFTER enable/restore may contribute.
CREATE OR REPLACE FUNCTION oversight_event(data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,payload_json,at)
        VALUES('oversight.automatic','oversight',jsonb_build_object('result',$1),now());
$$;
REVOKE ALL ON FUNCTION oversight_event(jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION oversight_event(jsonb) TO arch_app;

CREATE OR REPLACE FUNCTION oversight_risk(k text, d jsonb) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT CASE
        WHEN k='team.reviewed' AND d->>'action' IN ('owner','blocked') THEN 'delivery'
        WHEN k='governance.alert' THEN 'anomaly'
        WHEN k='management.moved' THEN 'delegation'
        WHEN k='management.checked' AND d->>'action'='inspection_failed' THEN 'anomaly'
        WHEN k='oversight.protected' THEN 'interference'
        WHEN k='oversight.automatic' THEN 'emergency'
        WHEN k IN ('usage.overrun','budget.rejected') THEN 'cost'
        WHEN k IN ('run.failed','run.interrupted','run.cancelled','run.completed')
            AND d->>'usage_status'='pending' THEN 'pending'
        WHEN k='run.tool_denied' AND d->>'eligible'='true' THEN 'authority'
        WHEN k IN ('run.tool_denied','tool.denied','skill.denied','tool.interrupted') THEN 'access'
        WHEN k='run.failed' AND d->>'error_code' IN ('loop_detected','token_limit','budget_exceeded','integrity_error') THEN 'anomaly'
        WHEN k='official.synced' AND d#>>'{result,alert}'='true' THEN 'research'
        WHEN k='research.checked' AND d->>'passed'='false' THEN 'research'
        WHEN k='training.assessed' AND d->>'passed'='false' THEN 'training'
        WHEN k='build.cloud_recorded' AND d#>>'{result,changed}'='true' AND d#>>'{result,alert}' IN ('over','warning') THEN 'cost'
        WHEN k='build.cloud_recorded' AND d#>>'{result,status}'='failed' THEN 'build'
        WHEN k='build.infra_finished' AND d#>>'{result,phase}' IN ('failed','interrupted','unknown') THEN 'build'
        WHEN k='build.failed' THEN 'build'
        WHEN k='build.checked' AND d#>>'{result,passed}'='false' THEN 'build'
        WHEN k='plan.progress' AND d->>'state'='blocked' THEN 'blocked'
        WHEN k='appeal.filed' THEN 'appeal'
    END
$$;
CREATE INDEX IF NOT EXISTS oversight_flags ON event(seq DESC) WHERE oversight_risk(kind,payload_json) IS NOT NULL;
CREATE INDEX IF NOT EXISTS oversight_timeline ON event(seq DESC) WHERE kind<>'run.delta';
CREATE INDEX IF NOT EXISTS oversight_denials ON event(seq DESC) WHERE kind='run.tool_denied';

CREATE OR REPLACE VIEW oversight_review AS
    SELECT DISTINCT ON (evidence) evidence,kind,revision FROM oversight_action
    WHERE kind IN ('request','respond','close') ORDER BY evidence,revision DESC;
CREATE OR REPLACE VIEW oversight_open AS
    SELECT e.seq FROM event e WHERE oversight_risk(e.kind,e.payload_json) IS NOT NULL
        AND NOT EXISTS(SELECT FROM oversight_review v WHERE v.evidence=e.seq AND v.kind='close')
    UNION
    SELECT evidence FROM oversight_review WHERE kind IN ('request','respond');

-- Never serialize a raw payload. In particular, failed tool calls can carry
-- caller-supplied scope strings. Resolve identifiers against persisted records.
CREATE OR REPLACE VIEW oversight_feed AS
SELECT e.seq,e.at,e.kind,e.actor,oversight_risk(e.kind,e.payload_json) AS risk,
    v.kind AS review, p.id AS project_id, p.name AS project,
    a.id AS agent_id,a.role,emp.name AS employee,dept.name AS department,dept.id AS department_id,
    s.id AS session_id,r.id AS run_id,r.state,m.id AS profile_id,m.model,u.reserved,u.actual,u.status AS usage,
    CASE WHEN e.kind IN ('org.changed','plan.delegated','plan.created','run.routed','build.launched','build.cloud_meeting') THEN
        (SELECT id FROM agent WHERE role='gm') END AS gm_id,
    coalesce(d->>'plan_id',wa.plan_id) AS plan_id,coalesce(d->>'key',wa.key) AS node,
    coalesce(d->>'room_id',ct.room_id) AS room_id,
    d->>'oid' AS oid,d->>'report_id' AS report_id,d->>'operation_id' AS operation_id,
    d->>'grant_id' AS grant_id,d->>'capability' AS capability,
    coalesce(d->>'error_code',d->>'error',r.error_code) AS error,
    coalesce(d->>'action',d->>'decision',d->>'outcome',d->>'kind',d->>'state') AS decision,
    d->>'policy' AS policy,d->>'sha256' AS sha256,d->>'passed' AS passed,
    d->>'step' AS step,d->>'revision' AS revision,d->>'evidence' AS evidence,
    d->>'cost_usd_micro' AS step_cost,d->>'model_source' AS model_source,
    c.id AS case_id,CASE WHEN e.kind IN ('plan.progress','team.reviewed','build.failed') THEN d->>'reason' END AS node_reason,
    CASE WHEN e.kind IN ('plan.progress','team.reviewed') THEN d->>'digest' END AS digest,d->>'study_id' AS study_id
FROM event e
CROSS JOIN LATERAL (SELECT coalesce(e.payload_json->'result',e.payload_json) AS d) data
LEFT JOIN oversight_case c ON c.id=d->>'case_id'
LEFT JOIN run r ON r.id=coalesce(e.run_id,d->>'run_id',c.source_run)
LEFT JOIN session s ON s.id=coalesce(r.session_id,d->>'session_id')
    AND (r.id IS NOT NULL OR d->>'project_id' IS NULL OR d->>'project_id'=s.project_id)
LEFT JOIN project p ON p.id=coalesce(r.project_id,s.project_id,d->>'project_id',c.project_id)
LEFT JOIN agent a ON a.id=coalesce(s.agent_id,d->>'agent_id')
LEFT JOIN employee emp ON emp.agent_id=a.id
LEFT JOIN assignment x ON x.session_id=s.id
LEFT JOIN department dept ON dept.id=coalesce(x.department_id,d->>'department_id')
LEFT JOIN profile m ON m.id=coalesce(r.profile_id,d->>'profile_id',x.profile_id)
LEFT JOIN usage u ON u.run_id=r.id
LEFT JOIN work_attempt wa ON wa.run_id=r.id
LEFT JOIN collab_turn ct ON ct.run_id=r.id
LEFT JOIN oversight_review v ON v.evidence=e.seq
WHERE e.kind<>'run.delta';
GRANT SELECT ON oversight_feed,oversight_review,oversight_open TO arch_app;
