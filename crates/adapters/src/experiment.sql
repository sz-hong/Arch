-- Run before building the performance views so trials never enter their input.
CREATE TABLE IF NOT EXISTS experiment (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_run text NOT NULL REFERENCES run(id),
    research_session text NOT NULL REFERENCES assignment(session_id),
    base_revision bigint NOT NULL,
    parent_id bigint REFERENCES experiment(id),
    instruction text NOT NULL CHECK (octet_length(instruction) BETWEEN 1 AND 1024),
    cases jsonb NOT NULL CHECK (jsonb_array_length(cases) BETWEEN 2 AND 4),
    budget_usd_micro bigint NOT NULL CHECK (budget_usd_micro>0),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS experiment_source ON experiment(source_run,id DESC);
CREATE TABLE IF NOT EXISTS experiment_log (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    branch_id bigint NOT NULL REFERENCES experiment(id),
    action text NOT NULL CHECK (action IN ('create','trial','submit','deploy','reject','rollback')),
    step integer CHECK(step BETWEEN 0 AND 7),
    run_id text UNIQUE REFERENCES run(id),
    reason text CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(branch_id,step),
    CHECK ((action='trial')=(run_id IS NOT NULL) AND (step IS NULL)=(run_id IS NULL))
);
CREATE INDEX IF NOT EXISTS experiment_log_history ON experiment_log(branch_id,revision DESC);
CREATE INDEX IF NOT EXISTS experiment_releases ON experiment_log(revision DESC) WHERE action IN ('deploy','rollback');
GRANT SELECT,INSERT ON experiment,experiment_log TO arch_app;

-- The release pointer is scoped to one assignment AND one approved profile.
CREATE OR REPLACE VIEW experiment_head AS
SELECT DISTINCT ON (r.session_id,r.profile_id) r.session_id,r.profile_id,l.revision,
    CASE WHEN l.action='deploy' THEN b.id ELSE b.parent_id END AS branch_id
FROM experiment_log l JOIN experiment b ON b.id=l.branch_id JOIN run r ON r.id=b.source_run
WHERE l.action IN ('deploy','rollback')
ORDER BY r.session_id,r.profile_id,l.revision DESC;

CREATE OR REPLACE VIEW experiment_branch AS
SELECT b.*,r.project_id,r.session_id,r.profile_id,p.model,p.endpoint,r.max_output_tokens,
    coalesce(h.revision,0) AS generation, h.branch_id AS current_id,
    prev.instruction AS baseline, l.revision,l.action,
    EXISTS(SELECT FROM live_session target JOIN rd_team rd ON rd.project_id=target.project_id
        WHERE target.id=r.session_id AND target.project_id=r.project_id AND rd.agent_id<>target.agent_id
        AND rd.session_id=b.research_session AND rd.template='research'
        AND (target.profile_id IS NULL OR target.profile_id=r.profile_id) AND p.disabled_at IS NULL) AS eligible
FROM experiment b JOIN run r ON r.id=b.source_run JOIN profile p ON p.id=r.profile_id
LEFT JOIN experiment_head h ON h.session_id=r.session_id AND h.profile_id=r.profile_id
LEFT JOIN experiment prev ON prev.id=b.parent_id
JOIN LATERAL (SELECT revision,action FROM experiment_log WHERE branch_id=b.id ORDER BY revision DESC LIMIT 1) l ON true;
GRANT SELECT ON experiment_head,experiment_branch TO arch_app;

-- Never expose raw responses in the decision feed. Compare trimmed outputs
-- against the precommitted answers. Missing metering is not a zero cost.
CREATE OR REPLACE VIEW experiment_result AS
SELECT l.branch_id,l.step,l.run_id,r.state,r.error_code,u.status,u.reserved,u.actual,
    u.input_tokens,u.output_tokens,provider.reported,
    CASE WHEN r.state='completed' THEN btrim(r.output,E' \t\r\n')=
        btrim(b.cases->(l.step/2)->>'expected',E' \t\r\n') END AS passed,ctx.manifest->>'system_sha256' AS system_hash
FROM experiment_log l JOIN experiment b ON b.id=l.branch_id
JOIN run r ON r.id=l.run_id JOIN usage u ON u.run_id=r.id
LEFT JOIN run_context ctx ON ctx.run_id=r.id
LEFT JOIN LATERAL (SELECT payload_json->>'reported_model' AS reported FROM event
    WHERE run_id=r.id AND kind='run.provider' ORDER BY seq DESC LIMIT 1) provider ON true;
GRANT SELECT ON experiment_result TO arch_app;
CREATE INDEX IF NOT EXISTS deployed_work ON run_context((policy->>'release_id')) WHERE policy ? 'release_id';
