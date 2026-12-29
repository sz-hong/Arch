-- A Stage 18 runtime must not dispatch plan work without checking its lifecycle.
UPDATE schema_migration SET version=3 WHERE version=2;
CREATE TABLE IF NOT EXISTS work_plan (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL REFERENCES project(id),
    goal text NOT NULL CHECK(octet_length(goal) BETWEEN 1 AND 1024),
    template text NOT NULL,
    revision integer NOT NULL DEFAULT 1,
    reworks integer NOT NULL DEFAULT 0 CHECK(reworks BETWEEN 0 AND 2),
    state text NOT NULL DEFAULT 'active' CHECK(state IN ('active','review','accepted','cancelled')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(project_id,id)
);
CREATE INDEX IF NOT EXISTS project_plans ON work_plan(project_id,created_at DESC,id);
CREATE INDEX IF NOT EXISTS active_plans ON work_plan(created_at) WHERE state='active';
CREATE TABLE IF NOT EXISTS work_node (
    plan_id text NOT NULL,
    project_id text NOT NULL,
    key text NOT NULL,
    position integer NOT NULL,
    title text NOT NULL,
    brief text NOT NULL,
    needs text[] NOT NULL,
    session_id text NOT NULL REFERENCES assignment(session_id),
    lead_id text REFERENCES employee(agent_id),
    state text NOT NULL DEFAULT 'waiting' CHECK(state IN
        ('waiting','approval','submitted','review','verified','blocked','cancelled')),
    reason text,
    feedback text,
    attempt integer NOT NULL DEFAULT 0,
    digest text,
    PRIMARY KEY(plan_id,key),
    UNIQUE(plan_id,position),
    FOREIGN KEY(project_id,plan_id) REFERENCES work_plan(project_id,id),
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
CREATE INDEX IF NOT EXISTS node_queue ON work_node(state,plan_id);
CREATE INDEX IF NOT EXISTS assigned_work ON work_node(session_id);
CREATE TABLE IF NOT EXISTS work_attempt (
    plan_id text NOT NULL,
    key text NOT NULL,
    attempt integer NOT NULL CHECK(attempt BETWEEN 1 AND 3),
    run_id text NOT NULL UNIQUE REFERENCES run(id),
    PRIMARY KEY(plan_id,key,attempt),
    FOREIGN KEY(plan_id,key) REFERENCES work_node(plan_id,key)
);
GRANT SELECT,INSERT ON work_plan,work_node,work_attempt TO arch_app;
GRANT UPDATE(revision,reworks,state) ON work_plan TO arch_app;
GRANT UPDATE(session_id,lead_id,state,reason,feedback,attempt,digest) ON work_node TO arch_app;

CREATE OR REPLACE FUNCTION plan_event(kind text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO event(kind,actor,payload_json,at)
    SELECT $1,'core',$2,now() WHERE $1 IN ('org.changed','plan.delegated','plan.progress','plan.review');
$$;
REVOKE ALL ON FUNCTION plan_event(text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION plan_event(text,jsonb) TO arch_app;

-- Bounded by the organization depth and department count. No employee
-- data or permissions flow from one department to another through this view.
CREATE OR REPLACE VIEW plan_lineage AS
    WITH RECURSIVE chain(department_id,ancestor_id) AS (
        SELECT id,id FROM department
        UNION
        SELECT c.department_id,d.parent_id FROM chain c JOIN department d ON d.id=c.ancestor_id
        WHERE d.parent_id IS NOT NULL
    )
    SELECT department_id,ancestor_id FROM chain;
GRANT SELECT ON plan_lineage TO arch_app;

-- A plan is delegated through the GM and project supervisors. Keep this
-- separate from live_session: direct Owner conversations remain independent.
CREATE OR REPLACE FUNCTION plan_hold(sid text) RETURNS text LANGUAGE sql STABLE AS $$
    WITH chain AS (
        SELECT a.project_id,l.ancestor_id AS department_id
        FROM assignment a JOIN plan_lineage l USING(department_id) WHERE a.session_id=sid
    )
    SELECT CASE
        WHEN EXISTS(SELECT FROM suspended_agent f JOIN agent g ON g.id=f.agent_id WHERE g.role='gm')
            THEN 'gm_suspended'
        WHEN EXISTS(SELECT FROM suspended_agent f JOIN employee e ON e.agent_id=f.agent_id
            JOIN chain c ON c.department_id=e.department_id
            JOIN assignment x ON x.agent_id=e.agent_id AND x.project_id=c.project_id
                AND x.department_id=c.department_id AND x.ended_at IS NULL
            WHERE e.is_lead AND e.archived_at IS NULL)
            THEN 'lead_suspended'
        END
$$;
REVOKE ALL ON FUNCTION plan_hold(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION plan_hold(text) TO arch_app;
