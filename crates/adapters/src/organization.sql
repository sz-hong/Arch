-- Extend existing companies without replacing the GM or touching existing sessions.
DO $$
BEGIN
    IF (SELECT version FROM schema_migration)=1 THEN
        ALTER TABLE agent DROP CONSTRAINT agent_role_check, DROP CONSTRAINT agent_company_id_role_key,
            ADD CHECK(role IN ('gm','employee','oversight'));
        CREATE UNIQUE INDEX company_offices ON agent(company_id,role) WHERE role<>'employee';
        INSERT INTO agent VALUES(gen_random_uuid()::text,1,'oversight');
        -- Older programs must refuse to open employee sessions without ACLs.
        UPDATE schema_migration SET version=2 WHERE version=1;
    ELSIF to_regclass('public.department') IS NULL THEN
        RAISE EXCEPTION 'missing organization schema';
    END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS department (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    parent_id text REFERENCES department(id),
    template text NOT NULL,
    version integer NOT NULL DEFAULT 1 CHECK(version=1),
    name text NOT NULL UNIQUE,
    depth integer NOT NULL CHECK(depth BETWEEN 1 AND 6)
);
CREATE TABLE IF NOT EXISTS employee (
    agent_id text PRIMARY KEY REFERENCES agent(id),
    name text NOT NULL,
    department_id text NOT NULL REFERENCES department(id),
    title text NOT NULL,
    is_lead boolean NOT NULL,
    archived_at timestamptz
);
CREATE UNIQUE INDEX IF NOT EXISTS one_lead ON employee(department_id) WHERE is_lead AND archived_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS staff_names ON employee(name) WHERE archived_at IS NULL;
-- The session ID is the non-reusable grant version. Retain the historical
-- department and job even when the employee moves to a different team.
CREATE TABLE IF NOT EXISTS assignment (
    session_id text PRIMARY KEY,
    agent_id text NOT NULL REFERENCES employee(agent_id),
    project_id text NOT NULL,
    department_id text NOT NULL REFERENCES department(id),
    title text NOT NULL,
    profile_id text NOT NULL REFERENCES profile(id),
    ended_at timestamptz,
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
CREATE UNIQUE INDEX IF NOT EXISTS active_assignment ON assignment(agent_id,project_id)
    WHERE ended_at IS NULL;
GRANT INSERT ON agent TO arch_app;
GRANT SELECT,INSERT ON department,employee,assignment TO arch_app;
GRANT UPDATE(department_id,title,is_lead,archived_at) ON employee TO arch_app;
GRANT UPDATE(ended_at) ON assignment TO arch_app;
CREATE INDEX IF NOT EXISTS org_changes ON event(seq) WHERE kind IN ('org.changed','project.archived');

CREATE OR REPLACE VIEW live_session AS
    SELECT s.*, x.department_id, x.profile_id, x.title
    FROM session s JOIN project p ON p.id=s.project_id AND p.archived_at IS NULL
    JOIN agent a ON a.id=s.agent_id AND a.company_id=p.company_id
    LEFT JOIN assignment x ON x.session_id=s.id AND x.agent_id=a.id AND x.project_id=p.id
    LEFT JOIN employee e ON e.agent_id=x.agent_id AND e.department_id=x.department_id
    WHERE NOT EXISTS(SELECT FROM suspended_agent f WHERE f.agent_id=a.id)
      AND (a.role='gm' OR (a.role='employee' AND e.agent_id IS NOT NULL
        AND e.archived_at IS NULL AND x.ended_at IS NULL));
GRANT SELECT ON live_session TO arch_app;
