-- Preserve existing profile IDs, vault bindings, tariff snapshots and receipts.
DO $$
BEGIN
  IF (SELECT version FROM schema_migration)=15 THEN
    ALTER TABLE profile DROP CONSTRAINT profile_kind_check, DROP CONSTRAINT profile_check,
      ADD CONSTRAINT profile_kind_check CHECK(kind IN ('mock','chat_completions','responses')),
      ADD CONSTRAINT profile_check CHECK(
        (kind='mock' AND endpoint IS NULL AND secret_ref IS NULL) OR
        (kind IN ('chat_completions','responses') AND endpoint IS NOT NULL AND secret_ref IS NOT NULL));
    UPDATE schema_migration SET version=16 WHERE version=15;
  END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS routing_policy (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id text NOT NULL REFERENCES assignment(session_id),
    mode text NOT NULL CHECK(mode IN ('fixed','locked','economy','quality')),
    candidates jsonb NOT NULL CHECK(jsonb_array_length(candidates)<=6),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS routing_latest ON routing_policy(session_id,revision DESC);
CREATE TABLE IF NOT EXISTS routing_decision (
    run_id text PRIMARY KEY REFERENCES run(id),
    revision bigint NOT NULL REFERENCES routing_policy(revision),
    evidence jsonb NOT NULL
);
CREATE OR REPLACE VIEW routing_current AS
SELECT DISTINCT ON (session_id) * FROM routing_policy ORDER BY session_id,revision DESC;

CREATE OR REPLACE VIEW routing_pool AS
SELECT p.session_id,p.revision,p.mode,c->>'profile_id' AS profile_id,
    (c->>'tier')::int AS tier,ord
FROM routing_current p CROSS JOIN LATERAL jsonb_array_elements(p.candidates)
    WITH ORDINALITY AS candidates(c,ord) WHERE mode<>'fixed';

CREATE INDEX IF NOT EXISTS routing_failures ON run(project_id,profile_id,ended_at DESC)
    WHERE state='failed';
CREATE OR REPLACE VIEW routing_health AS
SELECT project_id,profile_id,max(ended_at + CASE WHEN error_code IN
  ('auth_failed','credential_missing','vault_unavailable') THEN interval '5 minutes'
  ELSE interval '60 seconds' END) AS retry_at
FROM run WHERE state='failed' AND ended_at > now()-interval '5 minutes'
  AND error_code IN ('auth_failed','credential_missing','vault_unavailable','rate_limited',
    'provider_unavailable','invalid_stream','connection_failed','timeout')
GROUP BY project_id,profile_id;

CREATE OR REPLACE FUNCTION route_allowed(sid text,base text,requested text,rev bigint)
RETURNS boolean LANGUAGE sql STABLE AS $$
SELECT CASE WHEN rev IS NULL THEN base IS NULL OR base=requested
    ELSE EXISTS(SELECT FROM routing_pool z JOIN session s ON s.id=z.session_id
        WHERE z.session_id=sid AND z.profile_id=requested AND z.revision=rev
        AND NOT EXISTS(SELECT FROM suspended_agent f JOIN agent g ON g.id=f.agent_id WHERE g.role='gm')
        AND NOT EXISTS(SELECT FROM routing_health h WHERE h.project_id=s.project_id
            AND h.profile_id=requested AND h.retry_at>now())
        AND NOT EXISTS(SELECT FROM run r JOIN usage u ON u.run_id=r.id WHERE r.project_id=s.project_id
            AND r.profile_id=requested AND u.status='pending')) END
$$;
GRANT SELECT,INSERT ON routing_policy,routing_decision TO arch_app;
GRANT SELECT ON routing_current,routing_pool,routing_health TO arch_app;
GRANT EXECUTE ON FUNCTION route_allowed(text,text,text,bigint) TO arch_app;
