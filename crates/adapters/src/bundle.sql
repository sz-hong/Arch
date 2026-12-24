-- An approved build may integrate multiple employee branches in one commit.
CREATE TABLE IF NOT EXISTS ws_inclusion (
    run_id text PRIMARY KEY REFERENCES ws_edit(run_id),
    project_id text NOT NULL,
    oid text NOT NULL,
    FOREIGN KEY(project_id,oid) REFERENCES ws_version(project_id,oid)
);
CREATE OR REPLACE VIEW ws_merged AS
    SELECT source_run AS run_id,oid FROM ws_version WHERE kind='integrate' AND source_run IS NOT NULL
    UNION ALL SELECT run_id,oid FROM ws_inclusion;
GRANT SELECT, INSERT ON ws_inclusion TO arch_app;
GRANT SELECT ON ws_merged TO arch_app;
DO $$
BEGIN
    IF (SELECT version FROM schema_migration) = 19 THEN
        ALTER TABLE product_check DROP CONSTRAINT product_check_recipe_check;
        ALTER TABLE product_check ADD CONSTRAINT product_check_recipe_check
            CHECK (recipe IN ('login','todo','project'));
        UPDATE schema_migration SET version=20 WHERE version=19;
    END IF;
END $$;
