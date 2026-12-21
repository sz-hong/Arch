-- Older Core versions would include code exchange runs in normal conversation.
UPDATE schema_migration SET version=5 WHERE version=4;
CREATE TABLE IF NOT EXISTS ws_repo(
    project_id text PRIMARY KEY REFERENCES project(id),
    directory text NOT NULL UNIQUE DEFAULT gen_random_uuid()::text
);
CREATE TABLE IF NOT EXISTS ws_version(
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES ws_repo(project_id),
    oid text NOT NULL CHECK(oid ~ '^[0-9a-f]{40}$'),
    branch text NOT NULL UNIQUE,
    path text NOT NULL,
    kind text NOT NULL CHECK(kind IN ('save','agent','integrate')),
    source_run text REFERENCES run(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(project_id,oid),
    UNIQUE(source_run,kind)
);
CREATE INDEX IF NOT EXISTS ws_head ON ws_version(project_id,seq DESC) WHERE kind<>'agent';
CREATE TABLE IF NOT EXISTS ws_edit(
    run_id text PRIMARY KEY REFERENCES run(id),
    project_id text NOT NULL,
    base_oid text NOT NULL,
    path text NOT NULL,
    start_byte integer NOT NULL,
    end_byte integer NOT NULL CHECK(end_byte>start_byte),
    FOREIGN KEY(project_id,base_oid) REFERENCES ws_version(project_id,oid)
);
CREATE INDEX IF NOT EXISTS ws_tasks ON ws_edit(project_id);
CREATE TABLE IF NOT EXISTS ws_rejected(
    run_id text PRIMARY KEY REFERENCES ws_edit(run_id),
    created_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT,INSERT ON ws_repo,ws_version,ws_edit,ws_rejected TO arch_app;
