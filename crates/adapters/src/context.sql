-- Frozen selection evidence. Source text stays in its original run.
CREATE TABLE IF NOT EXISTS run_context (
    run_id text PRIMARY KEY REFERENCES run(id),
    policy jsonb NOT NULL,
    manifest jsonb NOT NULL,
    approval text,
    CHECK (jsonb_typeof(policy)='object' AND jsonb_typeof(manifest)='object'),
    CHECK (octet_length(manifest::text)<=65536)
);
GRANT SELECT, INSERT ON run_context TO arch_app;
CREATE INDEX IF NOT EXISTS completed_context ON run(project_id,session_id,created_at DESC,id DESC)
    WHERE state='completed';
