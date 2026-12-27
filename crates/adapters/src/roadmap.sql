-- Never infer the Owner's priorities for a previously configured deployment.
ALTER TABLE ws_deployment ADD COLUMN IF NOT EXISTS roadmap jsonb;
UPDATE schema_migration SET version=30 WHERE version=29;
