-- Never let an older scheduler pick up a pre-authorized run.
UPDATE schema_migration SET version=17 WHERE version=16;

CREATE TABLE IF NOT EXISTS governance_policy (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES project(id),
    department_id text NOT NULL REFERENCES department(id),
    session_id text NOT NULL REFERENCES assignment(session_id),
    period text NOT NULL,
    cap bigint CHECK(cap BETWEEN 0 AND 9007199254740991),
    auto_limit bigint NOT NULL CHECK(auto_limit>=0 AND auto_limit<=coalesce(cap,0)),
    route_revision bigint REFERENCES routing_policy(revision),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id),
    CHECK((auto_limit=0)=(route_revision IS NULL))
);
CREATE INDEX IF NOT EXISTS governance_latest ON governance_policy(project_id,department_id,revision DESC);
CREATE TABLE IF NOT EXISTS governance_clearance (
    plan_id text NOT NULL,
    key text NOT NULL CHECK(key IN ('market','research')),
    revision bigint NOT NULL REFERENCES governance_policy(revision),
    preview_hash text NOT NULL,
    PRIMARY KEY(plan_id,key),
    FOREIGN KEY(plan_id,key) REFERENCES work_node(plan_id,key)
);
CREATE TABLE IF NOT EXISTS governance_dispatch (
    run_id text PRIMARY KEY REFERENCES run(id),
    revision bigint NOT NULL REFERENCES governance_policy(revision),
    approval text NOT NULL
);
GRANT SELECT,INSERT ON governance_policy,governance_clearance,governance_dispatch TO arch_app;

CREATE OR REPLACE VIEW governance_current AS
SELECT DISTINCT ON (project_id,department_id) * FROM governance_policy
ORDER BY project_id,department_id,revision DESC;

-- Charge every plan attempt to its original assignment, including closed plans.
CREATE OR REPLACE VIEW governance_cost AS
SELECT a.project_id,l.ancestor_id AS department_id,coalesce(sum(u.actual),0) AS spent,
    coalesce(sum(u.reserved) FILTER(WHERE u.status IN ('held','pending')),0) AS held
FROM plan_charge w JOIN run r ON w.run_id=r.id JOIN usage u USING(run_id)
JOIN assignment a ON a.session_id=r.session_id JOIN plan_lineage l ON l.department_id=a.department_id
GROUP BY a.project_id,l.ancestor_id;

-- Each configured cap applies to its entire subtree in this project only.
-- NULL means there is no department cap. Keep negative balances for preflight.
CREATE OR REPLACE FUNCTION department_remaining(sid text) RETURNS numeric LANGUAGE sql STABLE AS $$
    SELECT min(g.cap-coalesce(c.spent,0)-coalesce(c.held,0))
    FROM assignment a JOIN plan_lineage l USING(department_id)
    JOIN governance_current g ON g.project_id=a.project_id AND g.department_id=l.ancestor_id
    LEFT JOIN governance_cost c ON c.project_id=g.project_id AND c.department_id=g.department_id
    WHERE a.session_id=sid AND g.cap IS NOT NULL
$$;
REVOKE ALL ON FUNCTION department_remaining(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION department_remaining(text) TO arch_app;

CREATE OR REPLACE VIEW governance_active AS
SELECT g.* FROM governance_current g JOIN live_session s ON s.id=g.session_id
    AND s.department_id=g.department_id AND s.project_id=g.project_id
JOIN routing_current z ON z.session_id=s.id AND z.revision=g.route_revision AND z.mode<>'fixed'
JOIN operations_current o ON o.project_id=g.project_id AND o.cap IS NOT NULL
WHERE g.auto_limit>0 AND g.period=to_char(now() AT TIME ZONE 'UTC','YYYY-MM');

-- Independent veto. No client-supplied assessment enters this view.
CREATE OR REPLACE VIEW governance_ready AS
SELECT c.plan_id,c.key,g.revision,g.route_revision,g.auto_limit,g.session_id,g.period
FROM governance_clearance c JOIN governance_active g USING(revision)
JOIN work_node n USING(plan_id,key) JOIN work_plan p ON p.id=n.plan_id
WHERE n.project_id=g.project_id AND n.session_id=g.session_id AND cardinality(n.needs)=0
    AND p.state='active' AND p.reworks=0 AND n.feedback IS NULL
    AND NOT EXISTS(SELECT FROM suspended_agent f JOIN agent a ON a.id=f.agent_id WHERE a.role='gm')
    AND NOT EXISTS(SELECT FROM run r JOIN usage u ON u.run_id=r.id
        WHERE r.project_id=g.project_id AND u.status='pending')
    AND NOT EXISTS(SELECT FROM oversight_open o JOIN oversight_feed e USING(seq)
        WHERE e.project_id=g.project_id AND e.risk IN ('cost','anomaly','authority','interference','emergency'));
GRANT SELECT ON governance_current,governance_cost,governance_active,governance_ready TO arch_app;

CREATE OR REPLACE FUNCTION dev_allowed(rid text) RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT NOT EXISTS(SELECT FROM dev_job WHERE run_id=rid)
      OR EXISTS(SELECT FROM dev_job j JOIN dev_batch b ON b.id=j.batch_id
         JOIN dev_valid v ON v.id=b.id JOIN operations_current o ON o.project_id=b.project_id
         WHERE j.run_id=rid AND b.state='running' AND NOT o.suspended
         AND NOT EXISTS(SELECT FROM run r JOIN usage u ON u.run_id=r.id
            WHERE r.project_id=b.project_id AND u.status='pending'));
$$;
GRANT EXECUTE ON FUNCTION dev_allowed(text) TO arch_app;

CREATE OR REPLACE FUNCTION governance_allowed(rid text) RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT NOT EXISTS(SELECT FROM plan_charge w JOIN run billed ON billed.id=w.run_id
        WHERE w.run_id=rid AND department_remaining(billed.session_id)<0)
        AND (NOT EXISTS(SELECT FROM governance_dispatch WHERE run_id=rid)
        OR EXISTS(SELECT FROM governance_dispatch d JOIN work_attempt w USING(run_id)
            JOIN governance_ready g USING(plan_id,key,revision)
            JOIN routing_decision z ON z.run_id=d.run_id AND z.revision=g.route_revision
            JOIN run r ON r.id=d.run_id JOIN usage u ON u.run_id=r.id
            JOIN governance_policy p ON p.revision=d.revision
            JOIN governance_cost dc ON dc.project_id=p.project_id AND dc.department_id=p.department_id
            JOIN operations_cost pc ON pc.project_id=p.project_id
            WHERE d.run_id=rid AND dc.spent+dc.held<=p.cap AND pc.spent+pc.held<=pc.cap AND NOT pc.suspended
              AND w.attempt=1 AND g.session_id=r.session_id AND g.period=r.period
              AND u.reserved<=g.auto_limit))
$$;
GRANT EXECUTE ON FUNCTION governance_allowed(text) TO arch_app;

CREATE OR REPLACE FUNCTION governance_check(pid text,node text,rid text,outcome text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,run_id,payload_json,at)
    SELECT 'governance.checked','oversight',rid,jsonb_build_object('project_id',p.project_id,
        'plan_id',pid,'key',node,'revision',p.revision,'session_id',p.session_id,'action',outcome),now()
    FROM governance_clearance c JOIN governance_policy p USING(revision)
    WHERE c.plan_id=pid AND c.key=node;
$$;
REVOKE ALL ON FUNCTION governance_check(text,text,text,text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION governance_check(text,text,text,text) TO arch_app;

-- A missing bill, unexpected reported model change, or high departmental
-- utilization warrants review before any more delegated expenditure.
CREATE OR REPLACE FUNCTION governance_monitor() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
DECLARE alert text;
BEGIN
    IF NOT EXISTS(SELECT FROM governance_dispatch WHERE run_id=NEW.run_id) THEN RETURN NEW; END IF;
    SELECT CASE
        WHEN NEW.payload_json->>'usage_status'<>'settled' OR NEW.payload_json->>'overrun'='true' THEN 'billing_review'
        WHEN NEW.payload_json->>'reported_model' IS NULL THEN 'model_unknown'
        WHEN NEW.payload_json->>'reported_model'<>(SELECT e.payload_json->>'reported_model'
            FROM event e JOIN run prior ON prior.id=e.run_id
            WHERE e.kind='run.provider' AND e.seq<NEW.seq AND prior.project_id=r.project_id
                AND prior.profile_id=r.profile_id AND e.payload_json->>'reported_model' IS NOT NULL
            ORDER BY e.seq DESC LIMIT 1) THEN 'model_changed'
        WHEN (c.spent+c.held)*5>=p.cap*4 THEN 'department_warning'
        END INTO alert
    FROM run r JOIN governance_dispatch d ON d.run_id=r.id JOIN governance_policy p USING(revision)
    JOIN governance_cost c ON c.project_id=p.project_id AND c.department_id=p.department_id WHERE r.id=NEW.run_id;
    IF alert IS NOT NULL THEN
        INSERT INTO event(kind,actor,run_id,payload_json,at) VALUES('governance.alert','oversight',
            NEW.run_id,jsonb_build_object('action',alert),now());
    END IF;
    RETURN NEW;
END;
$$;
REVOKE ALL ON FUNCTION governance_monitor() FROM PUBLIC;
CREATE OR REPLACE TRIGGER governance_monitor AFTER INSERT ON event FOR EACH ROW
    WHEN (NEW.kind='run.provider') EXECUTE FUNCTION governance_monitor();
