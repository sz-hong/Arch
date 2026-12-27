-- Paid comparisons are separate from automatic, offline R&D. A retry with new
-- QA evidence creates a new version. Replaying a request never forks twice.
CREATE TABLE IF NOT EXISTS rd_comparison (
    branch_id bigint PRIMARY KEY REFERENCES experiment(id),
    study_id text NOT NULL REFERENCES rd_study(id),
    proof bigint NOT NULL REFERENCES rd_history(revision),
    mode text NOT NULL CHECK(mode IN ('prompt','skill','model','workflow')),
    qa_session text NOT NULL REFERENCES assignment(session_id),
    alternate_profile text REFERENCES profile(id),
    UNIQUE(study_id,proof,mode),
    CHECK ((mode='model')=(alternate_profile IS NOT NULL))
);
GRANT SELECT,INSERT ON rd_comparison TO arch_app;
DO $$
BEGIN
    IF (SELECT version FROM schema_migration)=11 THEN
        ALTER TABLE experiment_log DROP CONSTRAINT experiment_log_action_check;
        ALTER TABLE experiment_log ADD CONSTRAINT experiment_log_action_check
            CHECK (action IN ('create','trial','submit','deploy','reject','rollback','endorse'));
        UPDATE schema_migration SET version=12 WHERE version=11;
    END IF;
END;
$$;

-- Do not substitute a different QA member or another researcher's profile.
CREATE OR REPLACE VIEW rd_authority AS
SELECT c.*,proof.revision AS proof_id,rd.session_id AS author,qa.session_id AS reviewer,
    src.kind,src.limits_json,alt.id AS alternate,alt.model AS alternate_model,
    alt.limits_json AS alternate_limits,coalesce(head.revision,0) AS generation,
    head.branch_id AS parent_id,base.instruction AS baseline,
    (c.available AND src.disabled_at IS NULL AND c.state IN ('verified','adopt')
      AND rd.session_id IS NOT NULL AND qa.session_id IS NOT NULL
      AND coalesce(c.report#>>'{holdout,passed}'='true',false)) AS ready
FROM rd_current c JOIN profile src ON src.id=c.profile_id
LEFT JOIN LATERAL (SELECT revision FROM rd_history WHERE study_id=c.id AND action='verified'
    ORDER BY revision DESC LIMIT 1) proof ON true
LEFT JOIN rd_team rd ON rd.session_id=c.report->>'author_session' AND rd.project_id=c.project_id
    AND rd.template='research' AND rd.agent_id<>c.agent_id
LEFT JOIN rd_team qa ON qa.session_id=c.report->>'qa_session' AND qa.project_id=c.project_id
    AND qa.template='qa' AND qa.agent_id<>c.agent_id AND qa.agent_id<>rd.agent_id
LEFT JOIN assignment a ON a.session_id=rd.session_id
LEFT JOIN profile alt ON alt.id=a.profile_id AND alt.kind='chat_completions' AND alt.disabled_at IS NULL
    AND alt.model<>src.model
LEFT JOIN experiment_head head ON head.session_id=c.session_id AND head.profile_id=c.profile_id
LEFT JOIN experiment base ON base.id=head.branch_id;

CREATE OR REPLACE VIEW rd_comparison_state AS
SELECT x.*,h.details->>'qa' AS qa,c.family,h.details->'holdout' AS holdout,
    alt.model AS alternate_model,alt.endpoint AS alternate_endpoint,
    c.ready AND c.proof_id=x.proof AND c.reviewer=x.qa_session AND c.author=b.research_session
      AND c.session_id=r.session_id AND c.profile_id=r.profile_id
      AND (x.mode<>'model' OR x.alternate_profile IS NOT DISTINCT FROM c.alternate) AS valid
FROM rd_comparison x JOIN rd_authority c ON c.id=x.study_id
JOIN rd_history h ON h.revision=x.proof AND h.study_id=x.study_id
JOIN experiment b ON b.id=x.branch_id JOIN run r ON r.id=b.source_run
LEFT JOIN profile alt ON alt.id=x.alternate_profile;

-- Each remote arm bills the actual execution session. Oversight also covers
-- the owner of the source work and the independent reviewer.
CREATE OR REPLACE VIEW experiment_participant AS
SELECT b.id AS branch_id, s.id AS session_id,s.agent_id
FROM experiment b JOIN run r ON r.id=b.source_run
LEFT JOIN rd_comparison x ON x.branch_id=b.id
JOIN session s ON s.id IN (b.research_session,r.session_id,x.qa_session);
GRANT SELECT ON rd_authority,rd_comparison_state,experiment_participant TO arch_app;
