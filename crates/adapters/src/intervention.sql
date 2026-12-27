CREATE TABLE IF NOT EXISTS oversight_action (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    office text NOT NULL REFERENCES agent(id),
    actor text NOT NULL CHECK(actor IN ('owner','oversight')),
    kind text NOT NULL CHECK(kind IN ('request','respond','close','hold','release','stop',
                                     'freeze','restore','enable','disable')),
    evidence bigint REFERENCES event(seq),
    agent_id text REFERENCES agent(id),
    run_id text REFERENCES run(id),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    effects jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
GRANT SELECT,INSERT ON oversight_action TO arch_app;
CREATE INDEX IF NOT EXISTS oversight_subject ON oversight_action(agent_id,revision DESC);
CREATE INDEX IF NOT EXISTS oversight_task ON oversight_action(run_id,revision DESC);
CREATE INDEX IF NOT EXISTS oversight_follow ON oversight_action(evidence,revision DESC);
CREATE OR REPLACE VIEW suspended_agent AS
    SELECT agent_id,revision FROM (SELECT DISTINCT ON (agent_id) agent_id,kind,revision
        FROM oversight_action WHERE kind IN ('freeze','restore') ORDER BY agent_id,revision DESC) a
    WHERE kind='freeze';
CREATE OR REPLACE VIEW held_run AS
    SELECT run_id FROM (SELECT DISTINCT ON (run_id) run_id,kind FROM oversight_action
        WHERE kind IN ('hold','release','stop') ORDER BY run_id,revision DESC) a WHERE kind='hold';
GRANT SELECT ON suspended_agent,held_run TO arch_app;
