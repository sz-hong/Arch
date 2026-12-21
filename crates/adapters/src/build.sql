-- Older Core versions would accept a plan without checking its linked builds.
UPDATE schema_migration SET version=6 WHERE version=5;
CREATE TABLE IF NOT EXISTS product_check (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL,
    oid text NOT NULL,
    recipe text NOT NULL CHECK (recipe IN ('login','todo')),
    plan_id text,
    reworks integer,
    report jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(project_id,oid) REFERENCES ws_version(project_id,oid),
    FOREIGN KEY(project_id,plan_id) REFERENCES work_plan(project_id,id),
    CHECK ((plan_id IS NULL) = (reworks IS NULL))
);
CREATE INDEX IF NOT EXISTS product_history ON product_check(project_id,recipe,seq DESC);
CREATE INDEX IF NOT EXISTS plan_checks ON product_check(plan_id,recipe,seq DESC);
GRANT SELECT,INSERT ON product_check TO arch_app;
