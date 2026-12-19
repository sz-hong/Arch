-- Additive local capability storage. No changes to v1 run state or billing.
CREATE TABLE IF NOT EXISTS tool_grant (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL,
    session_id text NOT NULL,
    agent_id text NOT NULL REFERENCES agent(id),
    capability text NOT NULL CHECK (capability IN ('workspace.read','cost.quote')),
    version text NOT NULL,
    contract_hash text NOT NULL,
    snapshot text CHECK (octet_length(snapshot) <= 32768),
    snapshot_hash text,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    CHECK ((capability='workspace.read') = (snapshot IS NOT NULL)),
    CHECK ((snapshot IS NULL) = (snapshot_hash IS NULL)),
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
-- Apply once to both new databases and Stage 08 grants, in Core's startup transaction.
DO $$
BEGIN
    IF NOT EXISTS(SELECT 1 FROM pg_attribute WHERE attrelid='tool_grant'::regclass
                  AND attname='relative_path' AND NOT attisdropped) THEN
        ALTER TABLE tool_grant
            DROP CONSTRAINT tool_grant_capability_check,
            ADD COLUMN relative_path text,
            ADD COLUMN file_sha256 text,
            ADD CHECK (capability IN ('workspace.read','cost.quote','workspace.file.read')),
            ADD CHECK ((capability='workspace.file.read') = (relative_path IS NOT NULL)),
            ADD CHECK ((relative_path IS NULL) = (file_sha256 IS NULL)),
            ADD CHECK (octet_length(relative_path) BETWEEN 1 AND 1024 AND file_sha256 ~ '^[0-9a-f]{64}$');
    END IF;
END;
$$;

-- One execution slot. Only a verified successful read may populate the replay cache.
CREATE TABLE IF NOT EXISTS tool_pending (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    request_id text UNIQUE NOT NULL,
    record jsonb NOT NULL,
    cancelled boolean NOT NULL DEFAULT false
);
CREATE TABLE IF NOT EXISTS tool_file_result (
    grant_id text PRIMARY KEY REFERENCES tool_grant(id),
    content text NOT NULL CHECK(octet_length(content)<=32768)
);
GRANT SELECT, INSERT, DELETE, UPDATE(cancelled) ON tool_pending TO arch_app;
GRANT SELECT, INSERT ON tool_file_result TO arch_app;

CREATE INDEX IF NOT EXISTS tool_grant_scope ON tool_grant(project_id,session_id,id)
    WHERE revoked_at IS NULL;
CREATE INDEX IF NOT EXISTS tool_history ON event
    ((payload_json->>'project_id'), (payload_json->>'session_id'), seq DESC)
    WHERE kind LIKE 'tool.%';
GRANT SELECT, INSERT ON tool_grant TO arch_app;
GRANT UPDATE(revoked_at) ON tool_grant TO arch_app;

-- Only this projection may be persisted in events and receipts or listed by clients.
CREATE OR REPLACE FUNCTION tool_info(g tool_grant) RETURNS jsonb
LANGUAGE sql STABLE AS $$
    SELECT jsonb_build_object(
        'grant_id',g.id,'project_id',g.project_id,'session_id',g.session_id,
        'agent_id',g.agent_id,'version',g.version,'capability',g.capability,
        'contract_hash',g.contract_hash,'snapshot_hash',g.snapshot_hash,
        'expires_at',g.expires_at,'revoked_at',g.revoked_at)
        || CASE WHEN g.file_sha256 IS NULL THEN '{}'::jsonb
                ELSE jsonb_build_object('file_sha256',g.file_sha256,
                    'path_hash',encode(sha256(convert_to(g.relative_path,'UTF8')),'hex')) END;
$$;
REVOKE ALL ON FUNCTION tool_info(tool_grant) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION tool_info(tool_grant) TO arch_app;

CREATE OR REPLACE FUNCTION keep_revocation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.revoked_at IS NOT NULL OR NEW.revoked_at IS NULL THEN
        RAISE EXCEPTION 'tool revocation is final' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER irreversible_revocation BEFORE UPDATE OF revoked_at ON tool_grant
    FOR EACH ROW EXECUTE FUNCTION keep_revocation();
