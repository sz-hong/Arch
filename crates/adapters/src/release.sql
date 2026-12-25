ALTER TABLE ws_deployment ADD COLUMN IF NOT EXISTS budget jsonb;
-- A Vercel project (including its production aliases) belongs to one Arch environment.
CREATE TABLE IF NOT EXISTS release_target(
  target text PRIMARY KEY,
  project_id text NOT NULL REFERENCES ws_repo(project_id),
  environment text NOT NULL
);
CREATE TABLE IF NOT EXISTS release_log(
  revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  project_id text NOT NULL,
  deployment_oid text NOT NULL,
  state jsonb NOT NULL,
  recorded_at timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY(project_id,deployment_oid) REFERENCES ws_deployment(project_id,oid)
);
CREATE INDEX IF NOT EXISTS release_history ON release_log(project_id,deployment_oid,revision DESC);
GRANT SELECT,INSERT ON release_log,release_target TO arch_app;
-- A write might have reached the provider before shutdown. Never replay it.
WITH last AS (
  SELECT DISTINCT ON(project_id,deployment_oid) * FROM release_log
  ORDER BY project_id,deployment_oid,revision DESC
), recovered AS (
  INSERT INTO release_log(project_id,deployment_oid,state)
  SELECT project_id,deployment_oid,state || '{"pending":false,"phase":"interrupted","error":"release_interrupted"}'
  FROM last WHERE state->>'pending'='true' RETURNING project_id,revision
)
SELECT append_event('build.release_finished',jsonb_build_object('project_id',project_id,'revision',revision,'phase','interrupted')) FROM recovered;
UPDATE schema_migration SET version=25 WHERE version=24;
