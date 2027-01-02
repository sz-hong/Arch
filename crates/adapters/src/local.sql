-- Owner folders are read-only to Arch. Workspaces are separate clones owned by Core.
UPDATE schema_migration SET version=32 WHERE version=31;
CREATE TABLE IF NOT EXISTS local_repo(
    project_id text PRIMARY KEY REFERENCES project(id),
    path text NOT NULL UNIQUE,
    created boolean NOT NULL,
    linked_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS local_workspace(
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL REFERENCES project(id),
    title text NOT NULL,
    source_branch text NOT NULL,
    branch text NOT NULL,
    base_oid text,
    state text NOT NULL DEFAULT 'preparing'
      CHECK(state IN ('preparing','open','closing','closed','failed')),
    error text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS local_workspaces ON local_workspace(project_id,created_at DESC);
GRANT SELECT,INSERT,DELETE ON local_repo TO arch_app;
GRANT SELECT,INSERT,UPDATE ON local_workspace TO arch_app;
