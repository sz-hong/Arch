-- Immutable delegation. Scope, agent, expiry and revocation follow the underlying grant.
CREATE TABLE IF NOT EXISTS mcp_binding (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    grant_id text NOT NULL REFERENCES tool_grant(id),
    channel jsonb NOT NULL CHECK (channel->>'transport' IN ('client_stdio','client_http','server_stdio')),
    interface_hash text NOT NULL CHECK (interface_hash ~ '^[0-9a-f]{64}$'),
    revoked_at timestamptz
);
CREATE INDEX IF NOT EXISTS mcp_grant ON mcp_binding(grant_id) WHERE revoked_at IS NULL;
GRANT SELECT, INSERT, UPDATE(revoked_at) ON mcp_binding TO arch_app;
CREATE OR REPLACE TRIGGER irreversible_revocation BEFORE UPDATE OF revoked_at ON mcp_binding
    FOR EACH ROW EXECUTE FUNCTION keep_revocation();

CREATE OR REPLACE VIEW active_mcp AS
    SELECT m.id, g.project_id, g.session_id, g.contract_hash, g.version, m.interface_hash,
           tool_info(g) || jsonb_build_object('mcp_id',m.id,'channel',m.channel,
               'interface_sha256',m.interface_hash) AS info
    FROM mcp_binding m JOIN tool_grant g ON g.id=m.grant_id
    JOIN session s ON s.id=g.session_id AND s.project_id=g.project_id AND s.agent_id=g.agent_id
    JOIN project p ON p.id=g.project_id JOIN company c ON c.id=p.company_id
    JOIN agent a ON a.id=g.agent_id AND a.company_id=c.id
    WHERE m.revoked_at IS NULL AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp()
      AND g.capability='cost.quote' AND p.archived_at IS NULL AND a.role='gm' AND c.paused=0;
GRANT SELECT ON active_mcp TO arch_app;
