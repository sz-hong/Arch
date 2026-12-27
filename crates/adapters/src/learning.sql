-- Evidence is immutable. Later corrections affect the live view, never the
-- recorded decision. A plan is scoped to one assignment and one configuration.
CREATE TABLE IF NOT EXISTS learning_log (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id text NOT NULL REFERENCES session(id),
    config text NOT NULL,
    action text NOT NULL CHECK(action IN ('start','complete','cancel','share')),
    cutoff bigint NOT NULL,
    evidence jsonb NOT NULL,
    note text NOT NULL CHECK(octet_length(note) BETWEEN 1 AND 512),
    source_id text REFERENCES memory_source(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK((action='share')=(source_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS learning_member ON learning_log(session_id,revision DESC);
CREATE TABLE IF NOT EXISTS learning_review (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_seq bigint NOT NULL REFERENCES event(seq),
    verdict text NOT NULL CHECK(verdict IN ('pass','return','unknown')),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS learning_reviews ON learning_review(event_seq,revision DESC);
GRANT SELECT,INSERT ON learning_log,learning_review TO arch_app;

-- Only verified local receipts with a matching Skill version. No prompts,
-- skill bodies, arguments, tool results or credential material.
CREATE OR REPLACE VIEW learning_use AS
SELECT e.seq,e.at,b.project_id,b.session_id,k.skill_id,k.name,k.version,
    e.payload_json->>'capability' AS capability,coalesce(r.revision,0) AS revision,r.verdict,r.reason
FROM event e JOIN skill_binding b ON b.binding_id=e.payload_json->>'skill_binding_id'
    AND b.project_id=e.payload_json->>'project_id' AND b.session_id=e.payload_json->>'session_id'
JOIN skill_version k ON k.skill_id=b.skill_id AND k.skill_id=e.payload_json->>'skill_id'
    AND k.sha256=e.payload_json->>'skill_sha256'
LEFT JOIN LATERAL (SELECT revision,verdict,reason FROM learning_review WHERE event_seq=e.seq
    ORDER BY revision DESC LIMIT 1) r ON true
WHERE e.kind='tool.completed';
GRANT SELECT ON learning_use TO arch_app;
UPDATE schema_migration SET version=13 WHERE version=12;
