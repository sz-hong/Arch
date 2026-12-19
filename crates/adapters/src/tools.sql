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
        'expires_at',g.expires_at,'revoked_at',g.revoked_at);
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
