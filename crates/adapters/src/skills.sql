-- The local Owner manages the registry. Session discovery never reads skill_source.
CREATE TABLE IF NOT EXISTS skill_version (
    skill_id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    name text NOT NULL,
    version text NOT NULL,
    description text NOT NULL,
    sha256 text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    body_bytes integer NOT NULL CHECK (body_bytes BETWEEN 1 AND 65536),
    tools text[] NOT NULL CHECK (cardinality(tools)<=3),
    contracts text[] NOT NULL CHECK (cardinality(contracts)=cardinality(tools)),
    installed_at timestamptz NOT NULL DEFAULT now(),
    disabled_at timestamptz,
    UNIQUE(name,version)
);
CREATE TABLE IF NOT EXISTS skill_source (
    skill_id text PRIMARY KEY REFERENCES skill_version(skill_id),
    markdown text NOT NULL CHECK(octet_length(markdown) BETWEEN 1 AND 65536)
);
CREATE TABLE IF NOT EXISTS skill_binding (
    binding_id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    skill_id text NOT NULL REFERENCES skill_version(skill_id),
    project_id text NOT NULL,
    session_id text NOT NULL,
    agent_id text NOT NULL REFERENCES agent(id),
    grant_ids text[] NOT NULL CHECK (cardinality(grant_ids)<=3),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    FOREIGN KEY (project_id,session_id) REFERENCES session(project_id,id)
);
CREATE INDEX IF NOT EXISTS skill_scope ON skill_binding(project_id, session_id, binding_id)
    WHERE revoked_at IS NULL;
CREATE INDEX IF NOT EXISTS skill_events ON event((payload_json->>'skill_id'),seq DESC)
    WHERE kind LIKE 'skill.%' OR kind LIKE 'tool.%';
GRANT SELECT, INSERT ON skill_version, skill_source, skill_binding TO arch_app;
GRANT UPDATE(disabled_at) ON skill_version TO arch_app;
GRANT UPDATE(revoked_at) ON skill_binding TO arch_app;
CREATE OR REPLACE TRIGGER irreversible_unbind BEFORE UPDATE OF revoked_at ON skill_binding
    FOR EACH ROW EXECUTE FUNCTION keep_revocation();
CREATE OR REPLACE FUNCTION keep_skill_disabled() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.disabled_at IS NOT NULL OR NEW.disabled_at IS NULL THEN
        RAISE EXCEPTION 'skill disable is final' USING ERRCODE='23514';
    END IF;
    RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER irreversible_disable BEFORE UPDATE OF disabled_at ON skill_version
    FOR EACH ROW EXECUTE FUNCTION keep_skill_disabled();
