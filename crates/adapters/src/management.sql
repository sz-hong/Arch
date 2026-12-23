-- Older schedulers cannot enforce the current mandate or record its decisions.
UPDATE schema_migration SET version=15 WHERE version=14;

CREATE TABLE IF NOT EXISTS management_goal (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    goal text NOT NULL CHECK(octet_length(goal) BETWEEN 1 AND 512),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE IF NOT EXISTS management_strategy (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES project(id),
    goal_revision bigint NOT NULL REFERENCES management_goal(revision),
    objective text NOT NULL CHECK(octet_length(objective) BETWEEN 1 AND 512),
    interval_hours integer NOT NULL CHECK(interval_hours IN (0,1,6,24)),
    auto_balance boolean NOT NULL CHECK(NOT auto_balance OR interval_hours>0),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(project_id,revision)
);
CREATE INDEX IF NOT EXISTS management_strategy_latest ON management_strategy(project_id,revision DESC);
CREATE TABLE IF NOT EXISTS management_report (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL,
    strategy bigint NOT NULL,
    scheduled boolean NOT NULL,
    snapshot jsonb NOT NULL,
    review text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(project_id,strategy) REFERENCES management_strategy(project_id,revision)
);
CREATE INDEX IF NOT EXISTS management_reports ON management_report(project_id,id DESC);
CREATE INDEX IF NOT EXISTS management_schedule ON management_report(strategy,id DESC) WHERE scheduled;
CREATE TABLE IF NOT EXISTS management_decision (
    report_id bigint PRIMARY KEY REFERENCES management_report(id),
    actor text NOT NULL CHECK(actor IN ('owner','gm')),
    approved boolean NOT NULL,
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    outcome jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
GRANT SELECT,INSERT ON management_goal,management_strategy,management_report,management_decision TO arch_app;

-- A replacement company goal invalidates all earlier delegations. Manual
-- inspections never advance the background timer.
CREATE OR REPLACE VIEW management_current AS
SELECT s.*,s.goal_revision=(SELECT max(revision) FROM management_goal) AS current_goal,
    CASE WHEN s.interval_hours>0 THEN coalesce(r.created_at+make_interval(hours=>s.interval_hours),s.created_at) END AS due
FROM (SELECT DISTINCT ON (project_id) * FROM management_strategy ORDER BY project_id,revision DESC) s
JOIN operations_current o USING(project_id)
LEFT JOIN LATERAL (SELECT created_at FROM management_report WHERE strategy=s.revision AND scheduled
    ORDER BY id DESC LIMIT 1) r ON true;
GRANT SELECT ON management_current TO arch_app;

-- Emit only resolved identifiers and fixed decision codes, never the goal,
-- private reasons, task outputs or raw proposal body.
CREATE OR REPLACE FUNCTION management_event(rid bigint, moved boolean) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,public,pg_temp AS $$
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT CASE WHEN moved THEN 'management.moved' ELSE 'management.reported' END,
        'gm',jsonb_build_object('project_id',r.project_id,'report_id',r.id,'agent_id',g.id,
            'plan_id',r.snapshot#>>'{proposal,plan_id}','key',r.snapshot#>>'{proposal,node}',
            'action',CASE WHEN moved THEN 'rebalance' ELSE coalesce(r.snapshot#>>'{proposal,action}','observe') END),now()
    FROM management_report r CROSS JOIN agent g WHERE r.id=rid AND g.role='gm';
    INSERT INTO event(kind,actor,payload_json,at)
    SELECT 'management.checked','oversight',jsonb_build_object('project_id',r.project_id,
        'report_id',r.id,'agent_id',a.id,'action',r.review),now()
    FROM management_report r CROSS JOIN agent a WHERE r.id=rid AND a.role='oversight';
$$;
REVOKE ALL ON FUNCTION management_event(bigint,boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION management_event(bigint,boolean) TO arch_app;
