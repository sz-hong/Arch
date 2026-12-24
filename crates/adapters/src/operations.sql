-- Existing installations keep their configured limit. A second slot is
-- opt-in and may only run a different project's plan for a different agent.
DO $$
BEGIN
    IF (SELECT version FROM schema_migration)=13 THEN
        ALTER TABLE resource_limits DROP CONSTRAINT resource_limits_max_active_check,
            ADD CONSTRAINT resource_limits_max_active_check CHECK(max_active BETWEEN 0 AND 2);
        UPDATE schema_migration SET version=14 WHERE version=13;
    END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS operations_policy (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES project(id),
    priority integer NOT NULL CHECK(priority BETWEEN 0 AND 2),
    suspended boolean NOT NULL,
    cap bigint CHECK(cap BETWEEN 0 AND 9007199254740991),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS operations_history ON operations_policy(project_id,revision DESC);
CREATE TABLE IF NOT EXISTS operations_transfer (
    plan_id text NOT NULL,
    key text NOT NULL,
    revision integer NOT NULL,
    previous_session text NOT NULL REFERENCES assignment(session_id),
    next_session text NOT NULL REFERENCES assignment(session_id),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    evidence jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(plan_id,revision),
    FOREIGN KEY(plan_id,key) REFERENCES work_node(plan_id,key)
);
GRANT SELECT,INSERT ON operations_policy,operations_transfer TO arch_app;
CREATE OR REPLACE VIEW operations_current AS
SELECT p.id AS project_id,p.name,coalesce(h.revision,0) AS revision,coalesce(h.priority,1) AS priority,
    coalesce(h.suspended,false) AS suspended,h.cap
FROM project p LEFT JOIN LATERAL (SELECT * FROM operations_policy WHERE project_id=p.id
    ORDER BY revision DESC LIMIT 1) h ON true WHERE p.archived_at IS NULL;

-- Include closed plans and all attempts. Never release a pending charge by
-- cancelling the plan. The company ledger still enforces its own monthly cap.
CREATE OR REPLACE VIEW operations_cost AS
SELECT p.*,bill.spent,bill.held,bill.pending
FROM operations_current p CROSS JOIN LATERAL (
    SELECT coalesce(sum(u.actual),0) AS spent,
           coalesce(sum(u.reserved) FILTER(WHERE u.status IN ('held','pending')),0) AS held,
           count(*) FILTER(WHERE u.status='pending') AS pending
    FROM work_plan w JOIN work_attempt a ON a.plan_id=w.id JOIN usage u USING(run_id)
    WHERE w.project_id=p.project_id
) bill;

-- Cross-project load is only a number. Evidence of ability remains scoped
-- to the candidate's own live assignment, role and assigned model.
CREATE OR REPLACE VIEW operations_staff AS
SELECT s.id,s.agent_id,s.project_id,s.department_id,s.profile_id,e.name,m.model,m.kind,
    jobs.load,jobs.busy,proof.decided,proof.passed,
    CASE WHEN proof.decided>=3 THEN (proof.passed+1.0)/(proof.decided+2) ELSE 0.5 END AS confidence
FROM live_session s JOIN employee e ON e.agent_id=s.agent_id AND NOT e.is_lead
JOIN department d ON d.id=s.department_id
JOIN profile m ON m.id=s.profile_id AND m.disabled_at IS NULL
CROSS JOIN LATERAL (
    SELECT count(*) AS load,coalesce(bool_or(n.state='submitted'),false) OR EXISTS(
        SELECT FROM run r JOIN session z ON z.id=r.session_id
        WHERE z.agent_id=s.agent_id AND r.state IN ('queued','running','cancelling')) AS busy
    FROM session z JOIN work_node n ON n.session_id=z.id JOIN work_plan p ON p.id=n.plan_id
    WHERE z.agent_id=s.agent_id AND p.state='active' AND n.state IN ('waiting','approval','submitted','blocked')
) jobs
CROSS JOIN LATERAL (
    SELECT count(*) AS decided,count(*) FILTER(WHERE accepted) AS passed FROM (
        SELECT coalesce(v.verdict='pass',n.state='verified' AND n.attempt=a.attempt) AS accepted
        FROM run r JOIN work_attempt a ON a.run_id=r.id JOIN work_node n USING(plan_id,key)
        JOIN usage u ON u.run_id=r.id
        LEFT JOIN LATERAL (SELECT verdict,causes FROM performance_review WHERE run_id=r.id ORDER BY revision DESC LIMIT 1) v ON true
        WHERE r.session_id=s.id AND r.profile_id=s.profile_id AND m.kind<>'mock'
          AND a.key=d.template AND a.attempt=1 AND r.state='completed' AND u.status='settled'
          AND (v.verdict IS NOT NULL OR NOT EXISTS(SELECT FROM team_verdict t WHERE t.run_id=r.id AND t.outcome='pass'))
          AND (v.verdict='pass' OR (v.verdict='return' AND v.causes <@ ARRAY['agent','knowledge','model','skill'])
            OR (v.verdict IS NULL AND n.state='verified' AND n.attempt=a.attempt))
        ORDER BY r.created_at DESC,r.id LIMIT 10
    ) reviewed
) proof;
GRANT SELECT ON operations_current,operations_cost,operations_staff TO arch_app;

-- Only an unsubmitted node or an already terminal failure can move. Never
-- substitute a simulation for paid work, transfer a grant or bypass a freeze.
CREATE OR REPLACE VIEW operations_candidate AS
SELECT n.plan_id,n.key,b.id AS session_id,b.name,b.model,b.profile_id,b.load,b.passed,b.decided
FROM work_node n JOIN work_plan p ON p.id=n.plan_id AND p.state='active'
JOIN live_session old ON old.id=n.session_id
JOIN department d ON d.id=old.department_id AND d.template=n.key
JOIN LATERAL (
    SELECT * FROM operations_staff s WHERE s.project_id=n.project_id AND s.department_id=old.department_id
      AND s.agent_id<>old.agent_id AND NOT s.busy
      AND ((old.profile_id IN ('mock','mock-metered') AND old.profile_id=s.profile_id)
        OR (old.profile_id NOT IN ('mock','mock-metered') AND s.kind IN ('chat_completions','responses')))
    ORDER BY s.load,s.confidence DESC,s.id LIMIT 1
) b ON true
WHERE n.state IN ('waiting','approval','blocked') AND n.attempt<3
  AND (n.state<>'blocked' OR n.attempt=0 OR p.reworks<2)
  AND NOT EXISTS(SELECT FROM work_attempt a JOIN usage u USING(run_id)
     WHERE a.plan_id=n.plan_id AND a.key=n.key AND u.status IN ('pending','held'))
  AND NOT EXISTS(SELECT FROM suspended_agent f JOIN agent g ON g.id=f.agent_id WHERE g.role='gm');
GRANT SELECT ON operations_candidate TO arch_app;
