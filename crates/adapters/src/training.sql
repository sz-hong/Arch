-- A course is pinned to an adoption, never to the latest version by name.
UPDATE schema_migration SET version=9 WHERE version=8;
CREATE TABLE IF NOT EXISTS training_note (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    revision bigint NOT NULL REFERENCES rd_history(revision),
    department_id text NOT NULL REFERENCES department(id),
    course bigint REFERENCES training_note(seq),
    session_id text REFERENCES assignment(session_id),
    action text NOT NULL CHECK(action IN ('publish','withdraw','passed','failed','retry','grant','revoke')),
    details jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK ((session_id IS NULL) = (action IN ('publish','withdraw'))),
    CHECK ((course IS NULL) = (action='publish'))
);
CREATE INDEX IF NOT EXISTS training_departments ON training_note(revision,department_id,seq DESC)
    WHERE session_id IS NULL;
CREATE INDEX IF NOT EXISTS training_members ON training_note(course,session_id,seq DESC);
CREATE TABLE IF NOT EXISTS training_use (
    request_id text PRIMARY KEY REFERENCES receipt(request_id),
    grant_seq bigint NOT NULL REFERENCES training_note(seq),
    elapsed_ms bigint NOT NULL CHECK(elapsed_ms>=0)
);
CREATE INDEX IF NOT EXISTS training_grants ON training_use(grant_seq);
GRANT SELECT,INSERT ON training_note,training_use TO arch_app;

CREATE OR REPLACE VIEW training_latest AS
    SELECT DISTINCT ON (revision,department_id) revision,department_id,seq,action
    FROM training_note WHERE session_id IS NULL ORDER BY revision,department_id,seq DESC;

-- Only a fresh, independent assignment can reproduce a lesson. A new
-- department member enters the queue without copying any private context.
CREATE OR REPLACE VIEW training_roster AS
SELECT c.id AS study_id,c.revision,c.project_id,c.family,c.report->>'sha256' AS digest,
    p.department_id,p.seq AS course,l.id AS session_id,l.agent_id,e.name,l.title,
    coalesce(n.action,'queued') AS state,coalesce(n.seq,0) AS progress,
    q.id IS NOT NULL AS qa_available,c.report->>'qa_session' AS qa_session,c.report->>'qa' AS qa
FROM training_latest p JOIN rd_current c ON c.revision=p.revision
JOIN live_session l ON l.project_id=c.project_id AND l.department_id=p.department_id
JOIN employee e ON e.agent_id=l.agent_id
JOIN session author ON author.id=c.report->>'author_session'
JOIN session reviewer ON reviewer.id=c.report->>'qa_session'
LEFT JOIN live_session q ON q.id=reviewer.id
LEFT JOIN LATERAL (SELECT action,seq FROM training_note WHERE course=p.seq AND session_id=l.id
    ORDER BY seq DESC LIMIT 1) n ON true
WHERE p.action='publish' AND c.state='adopt' AND c.available
    AND l.agent_id NOT IN (c.agent_id,author.agent_id,reviewer.agent_id);
GRANT SELECT ON training_latest,training_roster TO arch_app;

-- Keep a revocation receipt even when a departure makes the roster row disappear.
-- A new course or restored assignment must not resurrect an earlier grant.
CREATE OR REPLACE FUNCTION training_stop() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
DECLARE
    member text;
    subject text;
    source text;
    study text;
    publication bigint;
    why text;
BEGIN
    IF TG_TABLE_NAME='assignment' THEN
        member:=NEW.session_id;
        source:=member;
        why:='派任結束';
    ELSIF TG_TABLE_NAME='oversight_action' THEN
        subject:=NEW.agent_id;
        why:='監察凍結';
    ELSIF TG_TABLE_NAME='rd_history' THEN
        study:=NEW.study_id;
        why:='來源停用';
    ELSE
        publication:=NEW.course;
        why:='部門撤回';
    END IF;
    WITH stopped AS (
        INSERT INTO training_note(revision,department_id,course,session_id,action,details)
        SELECT n.revision,n.department_id,n.course,n.session_id,'revoke',
               jsonb_build_object('reason',why,'previous',n.seq)
        FROM training_note n JOIN assignment a ON a.session_id=n.session_id
        JOIN rd_history h ON h.revision=n.revision JOIN rd_study t ON t.id=h.study_id
        WHERE n.action IN ('grant','passed')
        AND (n.session_id=member OR a.agent_id=subject OR t.session_id=source OR t.id=study OR n.course=publication)
        AND NOT EXISTS(SELECT FROM training_note x WHERE x.course=n.course AND x.session_id=n.session_id AND x.seq>n.seq)
        RETURNING *
    )
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT 'training.revoked','core',jsonb_build_object('study_id',h.study_id,'project_id',a.project_id,
       'revision',n.revision,'session_id',n.session_id,'action','revoke','progress',n.seq,'course',n.course),now()
    FROM stopped n JOIN assignment a USING(session_id) JOIN rd_history h USING(revision);
    RETURN NEW;
END;
$$;
REVOKE ALL ON FUNCTION training_stop() FROM PUBLIC;
CREATE OR REPLACE TRIGGER training_leave AFTER UPDATE OF ended_at ON assignment
    FOR EACH ROW WHEN (OLD.ended_at IS NULL AND NEW.ended_at IS NOT NULL) EXECUTE FUNCTION training_stop();
CREATE OR REPLACE TRIGGER training_freeze AFTER INSERT ON oversight_action
    FOR EACH ROW WHEN (NEW.kind='freeze') EXECUTE FUNCTION training_stop();
CREATE OR REPLACE TRIGGER training_retire AFTER INSERT ON rd_history
    FOR EACH ROW WHEN (NEW.action='retire') EXECUTE FUNCTION training_stop();
CREATE OR REPLACE TRIGGER training_withdraw AFTER INSERT ON training_note
    FOR EACH ROW WHEN (NEW.action='withdraw') EXECUTE FUNCTION training_stop();
