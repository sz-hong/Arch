CREATE TABLE IF NOT EXISTS official_log(
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES project(id),
    source_key text NOT NULL,
    state jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS official_history ON official_log(project_id,source_key,revision DESC);
CREATE TABLE IF NOT EXISTS official_grant(
    project_id text NOT NULL,
    source_key text NOT NULL,
    department_id text NOT NULL REFERENCES department(id),
    session_id text NOT NULL,
    digest text NOT NULL,
    source_id text NOT NULL REFERENCES memory_source(id),
    evidence_id text NOT NULL UNIQUE REFERENCES memory_source(id),
    skill_id text UNIQUE REFERENCES skill_version(skill_id),
    binding_id text UNIQUE REFERENCES skill_binding(binding_id),
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    PRIMARY KEY (source_id),
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
CREATE UNIQUE INDEX IF NOT EXISTS official_active ON official_grant(project_id,source_key,department_id)
 WHERE revoked_at IS NULL;
GRANT SELECT,INSERT ON official_log,official_grant TO arch_app;
GRANT UPDATE(revoked_at) ON official_grant TO arch_app;
CREATE OR REPLACE TRIGGER official_withdraw BEFORE UPDATE OF revoked_at ON official_grant
    FOR EACH ROW EXECUTE FUNCTION keep_revocation();

-- Never restart a network request without an Owner action.
WITH last AS (
 SELECT DISTINCT ON(project_id,source_key) * FROM official_log ORDER BY project_id,source_key,revision DESC
), recovered AS (
 INSERT INTO official_log(project_id,source_key,state)
 SELECT project_id,source_key,state || '{"pending":false,"error":"interrupted","alert":true}'
 FROM last WHERE state->>'pending'='true' RETURNING state,revision
)
SELECT append_event('official.synced',jsonb_build_object('result',state || jsonb_build_object('revision',revision))) FROM recovered;
UPDATE schema_migration SET version=28 WHERE version=27;
