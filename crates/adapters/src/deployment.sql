-- Published Git decisions are append-only. Existing source commits predate this gate.
CREATE TABLE IF NOT EXISTS ws_deployment(
  project_id text NOT NULL REFERENCES ws_repo(project_id),
  revision integer NOT NULL CHECK(revision>0),
  oid text NOT NULL CHECK(oid ~ '^[0-9a-f]{40}$'),
  branch text UNIQUE NOT NULL,
  source_head text NOT NULL,
  targets jsonb NOT NULL,
  confirmed_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY(project_id,revision),
  UNIQUE(project_id,oid)
);
GRANT SELECT,INSERT ON ws_deployment TO arch_app;
ALTER TABLE ws_version ADD COLUMN IF NOT EXISTS deployment_oid text;
CREATE OR REPLACE FUNCTION bind_deployment() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  SELECT oid INTO STRICT NEW.deployment_oid FROM ws_deployment
    WHERE project_id=NEW.project_id ORDER BY revision DESC LIMIT 1;
  RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER ws_version_deployment BEFORE INSERT ON ws_version
  FOR EACH ROW EXECUTE FUNCTION bind_deployment();
