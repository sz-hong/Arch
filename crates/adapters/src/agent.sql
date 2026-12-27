-- A gap between an intent and its observation means the amount is unknown.
CREATE TABLE IF NOT EXISTS agent_call (
    run_id text NOT NULL REFERENCES run(id),
    step integer NOT NULL CHECK (step BETWEEN 1 AND 6),
    operation_id text UNIQUE NOT NULL DEFAULT gen_random_uuid()::text,
    request_sha256 text NOT NULL,
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(run_id,step)
);
CREATE TABLE IF NOT EXISTS agent_observation (
    run_id text NOT NULL,
    step integer NOT NULL,
    input_tokens bigint NOT NULL CHECK(input_tokens>=0),
    output_tokens bigint NOT NULL CHECK(output_tokens>=0),
    cost_usd_micro bigint NOT NULL CHECK(cost_usd_micro>=0),
    decision jsonb NOT NULL,
    observed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(run_id,step),
    FOREIGN KEY(run_id,step) REFERENCES agent_call(run_id,step)
);
GRANT SELECT,INSERT ON agent_call,agent_observation TO arch_app;

CREATE INDEX IF NOT EXISTS agent_tool_history
    ON event ((payload_json->>'project_id'),(payload_json->>'session_id'),seq DESC)
    WHERE kind IN ('run.tool_completed','run.tool_denied');

CREATE OR REPLACE VIEW agent_history AS
    SELECT c.run_id,c.step,jsonb_build_object(
        'step',c.step,'operation_id',c.operation_id,'started_at',c.started_at,
        'request_sha256',c.request_sha256,'observed_at',o.observed_at,
        'input_tokens',o.input_tokens,'output_tokens',o.output_tokens,
        'cost_usd_micro',o.cost_usd_micro,'decision',o.decision
    ) AS info
    FROM agent_call c LEFT JOIN agent_observation o USING(run_id,step);
GRANT SELECT ON agent_history TO arch_app;
