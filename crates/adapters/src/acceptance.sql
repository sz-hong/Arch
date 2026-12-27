-- Older clients could accept a software plan with no product evidence.
ALTER TABLE work_plan ADD COLUMN IF NOT EXISTS deliverable text
  CHECK (deliverable IN ('report','software','site','legacy'));
ALTER TABLE work_plan ADD COLUMN IF NOT EXISTS site_title text;
UPDATE work_plan SET deliverable=CASE
    WHEN state IN ('accepted','cancelled') THEN 'legacy'
    WHEN template='product.v1' THEN 'software' ELSE 'report' END
  WHERE deliverable IS NULL;
ALTER TABLE work_plan ALTER COLUMN deliverable SET NOT NULL;

-- Never infer the test environment of an old report from the source commit.
ALTER TABLE product_check ADD COLUMN IF NOT EXISTS deployment_oid text;
CREATE OR REPLACE TRIGGER product_check_deployment BEFORE INSERT ON product_check
    FOR EACH ROW EXECUTE FUNCTION bind_deployment();

CREATE TABLE IF NOT EXISTS delivery_acceptance(
    plan_id text PRIMARY KEY,
    project_id text NOT NULL,
    oid text NOT NULL,
    deployment_oid text NOT NULL,
    approval text NOT NULL CHECK(approval ~ '^[a-f0-9]{64}$'),
    evidence jsonb NOT NULL,
    accepted_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(project_id,plan_id) REFERENCES work_plan(project_id,id),
    FOREIGN KEY(project_id,oid) REFERENCES ws_version(project_id,oid),
    FOREIGN KEY(project_id,deployment_oid) REFERENCES ws_deployment(project_id,oid)
);
CREATE INDEX IF NOT EXISTS delivery_versions ON delivery_acceptance(project_id,deployment_oid,oid);
CREATE INDEX IF NOT EXISTS delivery_releases ON release_log(project_id,(state#>>'{artifact,request,plan_id}'),revision DESC);
GRANT SELECT,INSERT ON delivery_acceptance TO arch_app;
UPDATE schema_migration SET version=29 WHERE version=28;
