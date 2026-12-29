-- Additive, project-local workflow revisions. Historical snapshots are immutable to arch_app.
CREATE TABLE IF NOT EXISTS employee_workflow (
    project_id text NOT NULL REFERENCES project(id),
    revision bigint NOT NULL CHECK (revision>0),
    state jsonb NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(project_id, revision)
);
GRANT SELECT,INSERT ON employee_workflow TO arch_app;

CREATE TABLE IF NOT EXISTS employee_attempt (
    run_id text PRIMARY KEY REFERENCES run(id),
    task text NOT NULL,
    stage integer NOT NULL,
    department text NOT NULL
);
GRANT SELECT,INSERT ON employee_attempt TO arch_app;
