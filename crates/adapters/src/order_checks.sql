-- Local QA can only create session-local fixtures. It never connects to a store.
DO $$
BEGIN
    IF (SELECT version FROM schema_migration) = 30 THEN
        CREATE ROLE arch_order_test NOLOGIN;
        GRANT TEMPORARY ON DATABASE postgres TO arch_order_test;
        ALTER TABLE work_plan DROP CONSTRAINT work_plan_deliverable_check;
        ALTER TABLE work_plan ADD CONSTRAINT work_plan_deliverable_check
          CHECK (deliverable IN ('report','software','site','orders','legacy'));
        ALTER TABLE product_check DROP CONSTRAINT product_check_recipe_check;
        ALTER TABLE product_check ADD CONSTRAINT product_check_recipe_check
          CHECK (recipe IN ('login','todo','project','orders'));
        UPDATE schema_migration SET version=31 WHERE version=30;
    END IF;
END $$;
