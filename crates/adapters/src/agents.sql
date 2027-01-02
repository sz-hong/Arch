-- Work handed to an external agent. The employee decides its role, and the role decides its tools.
UPDATE schema_migration SET version=33 WHERE version=32;
CREATE TABLE IF NOT EXISTS local_job(
    workspace_id text PRIMARY KEY REFERENCES local_workspace(id),
    session_id text NOT NULL REFERENCES assignment(session_id),
    goal text NOT NULL,
    acceptance text NOT NULL,
    needs text[] NOT NULL,
    reworks integer NOT NULL CHECK(reworks BETWEEN 0 AND 5),
    attempt integer NOT NULL DEFAULT 1,
    state text NOT NULL DEFAULT 'assigned' CHECK(state IN ('assigned','working','waiting','submitted')),
    -- Names one attempt. Cleared on submission and never reused.
    access_id text UNIQUE DEFAULT gen_random_uuid()::text,
    seen bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK((state='submitted')=(access_id IS NULL))
);
CREATE TABLE IF NOT EXISTS local_note(
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    workspace_id text NOT NULL REFERENCES local_job(workspace_id),
    attempt integer NOT NULL,
    kind text NOT NULL CHECK(kind IN ('progress','question','finding','submission','message','return')),
    body jsonb NOT NULL,
    memory_id text REFERENCES memory_source(id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS local_notes ON local_note(workspace_id,id);
CREATE TABLE IF NOT EXISTS role_skill(
    role text NOT NULL,
    name text NOT NULL,
    skill_id text NOT NULL REFERENCES skill_version(skill_id),
    PRIMARY KEY(role,name)
);
GRANT SELECT,INSERT ON local_job,local_note TO arch_app;
GRANT UPDATE(attempt,state,access_id,seen) ON local_job TO arch_app;
GRANT UPDATE(memory_id) ON local_note TO arch_app;
GRANT SELECT,INSERT,UPDATE,DELETE ON role_skill TO arch_app;
