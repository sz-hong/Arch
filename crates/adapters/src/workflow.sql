-- Additive, project-local workflow revisions. Historical snapshots are immutable to arch_app.
CREATE TABLE IF NOT EXISTS employee_workflow (
    project_id text NOT NULL REFERENCES project(id),
    revision bigint NOT NULL CHECK (revision>0),
    state jsonb NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(project_id, revision)
);
GRANT SELECT,INSERT ON employee_workflow TO arch_app;
