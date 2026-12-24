-- Owner-only analytics. The historical assignment, not today's job title,
-- determines the department responsible for a run.
UPDATE schema_migration SET version=10 WHERE version=9;
CREATE TABLE IF NOT EXISTS performance_review (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    run_id text NOT NULL REFERENCES run(id),
    verdict text NOT NULL CHECK(verdict IN ('pass','return','unknown')),
    causes text[] NOT NULL,
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS performance_reviews ON performance_review(run_id,revision DESC);
CREATE TABLE IF NOT EXISTS performance_referral (
    run_id text PRIMARY KEY REFERENCES run(id),
    research_session text NOT NULL REFERENCES assignment(session_id),
    reason text NOT NULL CHECK(octet_length(reason) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
GRANT SELECT,INSERT ON performance_review,performance_referral TO arch_app;

CREATE OR REPLACE VIEW perf_member AS
SELECT s.project_id,s.id AS session_id,s.agent_id,
    coalesce(e.name,'總經理') AS name,coalesce(a.title,'總經理') AS title,
    coalesce(d.name,'總經理室') AS department,coalesce(d.template,'gm') AS template,
    a.department_id,a.profile_id,s.created_at,a.ended_at,l.id IS NOT NULL AS active
FROM session s JOIN agent g ON g.id=s.agent_id
LEFT JOIN assignment a ON a.session_id=s.id
LEFT JOIN department d ON d.id=a.department_id
LEFT JOIN employee e ON e.agent_id=s.agent_id
LEFT JOIN live_session l ON l.id=s.id
WHERE g.role='gm' OR a.session_id IS NOT NULL;

-- No raw text or credentials in the projection. The manifest and policy are
-- immutable. The provider reply may have a different model than requested.
CREATE OR REPLACE VIEW perf_run AS
SELECT r.project_id,r.session_id,r.id AS run_id,ev.seq,r.created_at,r.state,r.error_code,
       r.profile_id,p.kind='mock' AS simulated,p.model,provider.reported,
       r.dispatch_at IS NOT NULL AS dispatched,
       round(extract(epoch FROM r.ended_at-r.dispatch_at)*1000)::bigint AS elapsed_ms,
       u.actual,u.status AS usage,u.input_tokens,u.output_tokens,
       coalesce(w.plan_id||'/'||w.key,r.id) AS unit,w.attempt,w.plan_id,w.key AS node,
       t.room_id,coalesce(w.key,CASE WHEN t.room_id IS NOT NULL THEN 'collaboration'
          WHEN edit.run_id IS NOT NULL THEN 'code' WHEN c.policy ? 'agent' THEN 'agent'
          ELSE 'direct' END) AS task,
       coalesce(v.revision,0) AS revision,v.verdict,v.causes,v.reason,
       CASE WHEN r.state='completed' AND p.kind<>'mock' AND w.run_id IS NULL
          AND t.run_id IS NULL AND edit.run_id IS NULL THEN
          substring(left(r.output,64) FROM '^\[proposal:(skill|model|context|workflow|memory|prompt)\](?:[[:space:]]|$)') END AS proposal,
       f.research_session,
       coalesce(v.verdict,CASE WHEN r.state='completed' AND w.attempt=n.attempt AND n.state='verified' AND tv.run_id IS NULL
                        AND p.kind<>'mock' THEN 'pass' END) AS outcome,
       CASE WHEN v.verdict IS NOT NULL THEN 'owner'
            WHEN r.state='completed' AND w.attempt=n.attempt AND n.state='verified' AND tv.run_id IS NULL
                        AND p.kind<>'mock' THEN 'plan' END AS verifier,
       sk.name AS skill,sk.version AS skill_version,
       c.manifest->>'system_sha256' AS system_hash,c.manifest->>'input_sha256' AS input_hash,
       c.manifest->'attachments' AS attachments,c.manifest->'window_tokens' AS context_window,
       c.manifest->'kept' AS kept,r.max_output_tokens,
       coalesce((c.policy->>'history_turns')::integer,16) AS history_turns,
       gr.capability AS tool,gr.version AS tool_version,
       CASE WHEN c.run_id IS NOT NULL THEN encode(sha256(convert_to(jsonb_build_array(
          'config-v1',p.id,p.model,provider.reported,p.limits_json,c.manifest->'system_sha256',
          c.policy,c.manifest->'version',c.manifest->'attachments',r.max_output_tokens,
          gr.contract_hash,sk.sha256,w.key,wp.template,room.kind,edit.run_id IS NOT NULL)::text,'UTF8')),'hex') END AS config,
       tools.used AS tool_calls,tools.denied,tools.violations
FROM run r JOIN usage u ON u.run_id=r.id JOIN profile p ON p.id=r.profile_id
JOIN event ev ON ev.run_id=r.id AND ev.kind='run.queued'
LEFT JOIN run_context c ON c.run_id=r.id
LEFT JOIN skill_binding sb ON sb.binding_id=c.policy->>'skill_binding_id' AND sb.session_id=r.session_id
LEFT JOIN skill_version sk ON sk.skill_id=sb.skill_id
LEFT JOIN tool_grant gr ON gr.id=c.policy#>>'{agent,grant_id}' AND gr.session_id=r.session_id
LEFT JOIN team_verdict tv ON tv.run_id=r.id AND tv.outcome='pass'
LEFT JOIN work_attempt w ON w.run_id=r.id LEFT JOIN work_node n USING(plan_id,key)
LEFT JOIN work_plan wp ON wp.id=w.plan_id
LEFT JOIN collab_turn t ON t.run_id=r.id LEFT JOIN collab_room room ON room.id=t.room_id
LEFT JOIN code_run edit ON edit.run_id=r.id
LEFT JOIN performance_referral f ON f.run_id=r.id
LEFT JOIN LATERAL (SELECT revision,verdict,causes,reason FROM performance_review
    WHERE run_id=r.id ORDER BY revision DESC LIMIT 1) v ON true
LEFT JOIN LATERAL (SELECT payload_json->>'reported_model' AS reported FROM event
    WHERE run_id=r.id AND kind='run.provider' ORDER BY seq DESC LIMIT 1) provider ON true
CROSS JOIN LATERAL (SELECT count(*) FILTER(WHERE kind='run.tool_completed') AS used,
    count(*) FILTER(WHERE kind='run.tool_denied') AS denied,
    count(*) FILTER(WHERE kind='run.tool_denied' AND payload_json->>'eligible'='true') AS violations
    FROM event WHERE run_id=r.id AND kind IN ('run.tool_completed','run.tool_denied')) tools
WHERE NOT EXISTS(SELECT FROM experiment_log lab WHERE lab.run_id=r.id);

-- Separate training proof, use and R&D authorship. No model credit for local work.
CREATE OR REPLACE VIEW perf_asset AS
SELECT s.project_id,t.session_id,t.study_id,h.revision,t.seq AS evidence,t.action,
       d.family,t.details->'score' AS score,t.details->>'suite' AS suite,t.created_at,
       (SELECT count(*) FROM training_use u WHERE u.grant_seq=t.seq) AS uses
FROM (SELECT n.*,h.study_id FROM training_note n JOIN rd_history h USING(revision)
      WHERE n.session_id IS NOT NULL) t
JOIN rd_history h ON h.revision=t.revision JOIN rd_study d ON d.id=t.study_id
JOIN session s ON s.id=t.session_id
UNION ALL
SELECT s.project_id,s.id,h.study_id,h.revision,h.revision,
       CASE WHEN h.action='verified' THEN role.kind ELSE h.action END,
       d.family,NULL,h.details->>'suite',h.created_at,
       (SELECT count(*) FROM rd_use u WHERE u.revision=h.revision)
FROM rd_history h JOIN rd_study d ON d.id=h.study_id
CROSS JOIN LATERAL (VALUES ('author',h.details->>'author_session'),
    ('qa',h.details->>'qa_session'),('source',d.session_id)) role(kind,sid)
JOIN session s ON s.id=role.sid
WHERE h.action='verified' OR (role.kind='source' AND h.action IN ('adopt','retire'));

GRANT SELECT ON perf_member,perf_run,perf_asset TO arch_app;

-- One unit for all attempts on the same plan node in this assignment.
-- Costs include failed work. Mock, unknown outcomes and incomplete billing
-- are kept visible instead of filling missing data with successful zeroes.
CREATE OR REPLACE VIEW perf_stats AS
WITH units AS (
    SELECT session_id,simulated,unit,
        count(*) AS attempts,
        count(*) FILTER(WHERE state='completed') AS completed,
        count(*) FILTER(WHERE state='failed') AS failures,
        count(*) FILTER(WHERE dispatched AND state IN ('completed','failed')) AS executed,
        count(*) FILTER(WHERE state IN ('cancelled','interrupted')) AS stopped,
        count(*) FILTER(WHERE attempt>1) AS repeats,
        count(*) FILTER(WHERE usage IN ('pending','held')) AS unsettled,
        count(*) FILTER(WHERE usage='settled' AND (input_tokens IS NULL OR output_tokens IS NULL)) AS unmetered,
        sum(actual) AS spend,sum(input_tokens+output_tokens) AS tokens,
        sum(elapsed_ms) AS duration,count(elapsed_ms) AS timed,
        sum(violations) AS violations,sum(tool_calls) AS tools,sum(denied) AS denied,
        count(*) FILTER(WHERE room_id IS NOT NULL) AS collaboration,
        count(*) FILTER(WHERE task='agent' AND state='completed') AS autonomous,
        count(*) FILTER(WHERE proposal IS NOT NULL) AS proposals,
        count(*) FILTER(WHERE outcome='return') AS returned,
        (array_agg(outcome ORDER BY seq) FILTER(WHERE outcome='pass' OR (outcome='return' AND NOT causes <@ ARRAY['infrastructure','external'])))[1] AS first_result,
        (array_agg(outcome ORDER BY seq DESC))[1] AS latest,
        bool_or(causes && ARRAY['agent','knowledge']) AS personal,
        bool_or(causes && ARRAY['skill','model']) AS skill_gap,
        bool_or('management'=ANY(causes)) AS management,
        bool_or(error_code IN ('output_limit','context_limit','budget_exceeded','token_limit','price_unknown')) AS configuration,
        bool_or(error_code IN ('provider_unavailable','provider_rejected','rate_limited','invalid_stream',
                'connection_failed','timeout','storage_error','sandbox_unavailable')
                OR causes && ARRAY['external','infrastructure']) AS technical
    FROM perf_run GROUP BY session_id,simulated,unit
)
SELECT session_id,simulated,count(*) AS units,sum(attempts) AS attempts,sum(completed) AS completed,
    sum(failures) AS failures,sum(executed) AS executed,sum(stopped) AS stopped,
    sum(repeats) AS repeats,sum(returned) AS returned,sum(unsettled) AS unsettled,sum(unmetered) AS unmetered,
    coalesce(sum(spend),0) AS spend,coalesce(sum(tokens),0) AS tokens,
    round(sum(duration)/nullif(sum(timed),0)) AS avg_ms,
    sum(violations) AS violations,sum(tools) AS tools,sum(denied) AS denied,
    sum(collaboration) AS collaboration,sum(autonomous) AS autonomous,sum(proposals) AS proposals,
    count(first_result) AS decided,count(*) FILTER(WHERE first_result='pass') AS first_pass,
    count(*) FILTER(WHERE latest='pass') AS accepted,
    count(*) FILTER(WHERE latest IS NULL OR latest='unknown') AS unverified,
    count(*) FILTER(WHERE personal) AS personal,count(*) FILTER(WHERE skill_gap) AS skill_gap,
    count(*) FILTER(WHERE management) AS management,count(*) FILTER(WHERE configuration) AS configuration,
    count(*) FILTER(WHERE technical) AS technical,
    count(*) FILTER(WHERE returned>0) AS returned_units,
    CASE WHEN sum(unsettled)=0 THEN round(sum(spend)/nullif(count(*) FILTER(WHERE latest='pass'),0)) END AS unit_cost
FROM units GROUP BY session_id,simulated;
GRANT SELECT ON perf_stats TO arch_app;
