INSERT INTO company(id,name,paused) VALUES (1,'Arch',1);
INSERT INTO agent VALUES (gen_random_uuid()::text,1,'gm');
INSERT INTO profile(id,kind,model,limits_json) VALUES ('mock','mock','mock','{}');
INSERT INTO resource_limits(company_id,max_active) VALUES (1,0);

REVOKE ALL ON DATABASE postgres FROM PUBLIC;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT CONNECT ON DATABASE postgres TO arch_app;
GRANT SELECT ON company,agent,project,session,receipt TO arch_app;
GRANT INSERT ON project,session,receipt TO arch_app;
GRANT UPDATE(archived_at) ON project TO arch_app;
ALTER FUNCTION next_event_seq() SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp;
REVOKE ALL ON FUNCTION next_event_seq() FROM PUBLIC;
CREATE FUNCTION append_event(kind text, data jsonb) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp AS $$
  INSERT INTO event(kind,actor,payload_json,at) VALUES ($1,'owner',$2,now());
$$;
REVOKE ALL ON FUNCTION append_event(text,jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION append_event(text,jsonb) TO arch_app;
