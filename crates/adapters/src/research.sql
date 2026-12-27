-- Statistics are scoped to a non-reusable session and one model profile.
UPDATE schema_migration SET version=8 WHERE version=7;

-- Process only committed, originally settled completions. The partial index
-- excludes streaming text and unconfirmed invoices.
CREATE INDEX IF NOT EXISTS rd_terminal ON event(seq)
    WHERE kind IN ('run.completed','run.failed') AND payload_json->>'usage_status'='settled';
CREATE TABLE IF NOT EXISTS rd_cursor (
    id integer PRIMARY KEY CHECK(id=1),
    last_seq bigint NOT NULL CHECK(last_seq>=0)
);
INSERT INTO rd_cursor VALUES(1,0) ON CONFLICT DO NOTHING;
GRANT SELECT, UPDATE(last_seq) ON rd_cursor TO arch_app;

CREATE TABLE IF NOT EXISTS rd_sample (
    run_id text PRIMARY KEY REFERENCES run(id),
    session_id text NOT NULL REFERENCES session(id),
    profile_id text NOT NULL REFERENCES profile(id),
    family text NOT NULL,
    fingerprint text NOT NULL,
    correct boolean
);
CREATE INDEX IF NOT EXISTS rd_group ON rd_sample(session_id,profile_id,family,fingerprint);

CREATE TABLE IF NOT EXISTS rd_study (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE DEFAULT gen_random_uuid()::text,
    session_id text NOT NULL REFERENCES session(id),
    profile_id text NOT NULL REFERENCES profile(id),
    family text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(session_id,profile_id,family)
);
CREATE TABLE IF NOT EXISTS rd_history (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    study_id text NOT NULL REFERENCES rd_study(id),
    action text NOT NULL CHECK(action IN ('verified','failed','adopt','retire','dismiss','retry')),
    details jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS rd_changes ON rd_history(study_id,revision DESC);
CREATE TABLE IF NOT EXISTS rd_use (
    request_id text PRIMARY KEY REFERENCES receipt(request_id),
    revision bigint NOT NULL REFERENCES rd_history(revision),
    elapsed_ms bigint NOT NULL CHECK(elapsed_ms>=0)
);
CREATE INDEX IF NOT EXISTS rd_uses ON rd_use(revision);
GRANT SELECT,INSERT ON rd_sample,rd_study,rd_history,rd_use TO arch_app;

CREATE OR REPLACE VIEW rd_current AS
SELECT t.*,s.project_id,s.agent_id,coalesce(e.name,'總經理') AS employee,d.name AS department,
       m.model,coalesce(h.revision,0) AS revision,
       coalesce(h.action,CASE WHEN t.family LIKE 'skill-%' THEN 'manual' ELSE 'queued' END) AS state,
       proof.details AS report,live.id IS NOT NULL AS available
FROM rd_study t JOIN session s ON s.id=t.session_id JOIN profile m ON m.id=t.profile_id
LEFT JOIN employee e ON e.agent_id=s.agent_id
LEFT JOIN assignment a ON a.session_id=t.session_id
LEFT JOIN department d ON d.id=a.department_id
LEFT JOIN live_session live ON live.id=t.session_id
LEFT JOIN LATERAL (SELECT revision,action FROM rd_history WHERE study_id=t.id
    ORDER BY revision DESC LIMIT 1) h ON true
LEFT JOIN LATERAL (SELECT details FROM rd_history WHERE study_id=t.id
    AND action IN ('verified','failed') ORDER BY revision DESC LIMIT 1) proof ON true;

-- Research and QA work on synthetic contracts. Neither receives source prompts.
CREATE OR REPLACE VIEW rd_team AS
SELECT l.project_id,l.id AS session_id,l.agent_id,e.name,d.template
FROM live_session l JOIN employee e ON e.agent_id=l.agent_id
JOIN department d ON d.id=l.department_id WHERE d.template IN ('research','qa');

CREATE OR REPLACE VIEW rd_metrics AS
SELECT t.id,stats.* FROM rd_study t CROSS JOIN LATERAL (
    SELECT count(*) AS attempts,count(DISTINCT x.fingerprint) AS samples,
    count(*) FILTER(WHERE r.state='completed') AS completed,
    count(*) FILTER(WHERE x.correct) AS correct,count(x.correct) AS evaluated,
    sum(u.actual)::bigint AS cost,
    sum(u.input_tokens)::bigint AS inputs,
    sum(u.output_tokens)::bigint AS outputs,
    round(avg(extract(epoch FROM r.ended_at-r.dispatch_at)*1000))::bigint AS avg_ms
    FROM rd_sample x JOIN run r ON r.id=x.run_id JOIN usage u ON u.run_id=r.id
    WHERE x.session_id=t.session_id AND x.profile_id=t.profile_id AND x.family=t.family
) stats;
GRANT SELECT ON rd_current,rd_team,rd_metrics TO arch_app;

CREATE OR REPLACE FUNCTION rd_event(k text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT $1,'core',$2,now() WHERE $1 IN ('research.opened','research.checked','research.revoked','training.assessed');
$$;
REVOKE ALL ON FUNCTION rd_event(text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION rd_event(text,jsonb) TO arch_app;

CREATE OR REPLACE VIEW rd_pending AS
SELECT c.*,r.session_id AS author_session,r.name AS author,q.session_id AS qa_session,q.name AS qa
FROM rd_current c
JOIN LATERAL (SELECT * FROM rd_team WHERE project_id=c.project_id AND template='research' AND agent_id<>c.agent_id
    ORDER BY session_id LIMIT 1) r ON true
JOIN LATERAL (SELECT * FROM rd_team WHERE project_id=c.project_id AND template='qa'
    AND agent_id<>r.agent_id AND agent_id<>c.agent_id ORDER BY session_id LIMIT 1) q ON true
WHERE c.state IN ('queued','retry') AND c.available;
GRANT SELECT ON rd_pending TO arch_app;
