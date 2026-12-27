CREATE TABLE IF NOT EXISTS infra_log (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL,
    deployment_oid text NOT NULL,
    resource text NOT NULL,
    mode text NOT NULL CHECK(mode IN ('simulate','live')),
    state jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(project_id,deployment_oid) REFERENCES ws_deployment(project_id,oid)
);
CREATE INDEX IF NOT EXISTS infra_resource ON infra_log(project_id,resource,mode,revision DESC);
CREATE INDEX IF NOT EXISTS infra_history ON infra_log(project_id,revision DESC);
GRANT SELECT,INSERT ON infra_log TO arch_app;
-- A provider may have accepted an interrupted request. Never resubmit it on startup.
WITH last AS (
    SELECT DISTINCT ON(project_id,resource,mode) * FROM infra_log
    ORDER BY project_id,resource,mode,revision DESC
), recovered AS (
    INSERT INTO infra_log(project_id,deployment_oid,resource,mode,state)
    SELECT project_id,deployment_oid,resource,mode,
      state || '{"pending":false,"phase":"interrupted","error":"infra_interrupted"}'
    FROM last WHERE state->>'pending'='true' RETURNING state,revision
)
SELECT append_event('build.infra_finished',jsonb_build_object('result',state || jsonb_build_object('revision',revision))) FROM recovered;
UPDATE schema_migration SET version=27 WHERE version=26;
