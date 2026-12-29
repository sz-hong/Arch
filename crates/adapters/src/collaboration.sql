-- Older schedulers do not check room deadlines and audience revocation.
UPDATE schema_migration SET version=4 WHERE version=3;
CREATE TABLE IF NOT EXISTS collab_room (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL REFERENCES project(id),
    kind text NOT NULL CHECK(kind IN ('meeting','direct','request')),
    agenda text NOT NULL,
    guest_brief text,
    fingerprint text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    deadline timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS collab_project ON collab_room(project_id,created_at DESC,id DESC);
CREATE INDEX IF NOT EXISTS collab_duplicate ON collab_room(fingerprint);
CREATE TABLE IF NOT EXISTS collab_member (
    room_id text NOT NULL REFERENCES collab_room(id),
    position integer NOT NULL CHECK(position BETWEEN 1 AND 8),
    session_id text NOT NULL REFERENCES assignment(session_id),
    PRIMARY KEY(room_id,session_id),
    UNIQUE(room_id,position)
);
CREATE TABLE IF NOT EXISTS collab_turn (
    room_id text NOT NULL,
    session_id text NOT NULL,
    run_id text NOT NULL UNIQUE REFERENCES run(id),
    PRIMARY KEY(room_id,session_id),
    FOREIGN KEY(room_id,session_id) REFERENCES collab_member(room_id,session_id)
);
CREATE TABLE IF NOT EXISTS collab_decision (
    room_id text PRIMARY KEY REFERENCES collab_room(id),
    outcome text NOT NULL CHECK(outcome IN ('adopt','revise','defer','cancel')),
    reason text NOT NULL,
    evidence jsonb NOT NULL,
    assignee text,
    task text,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(room_id,assignee) REFERENCES collab_member(room_id,session_id)
);
CREATE TABLE IF NOT EXISTS collab_completion (
    room_id text PRIMARY KEY REFERENCES collab_decision(room_id),
    result text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
-- Separate from the operational room list, including the case title.
CREATE TABLE IF NOT EXISTS oversight_case (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL REFERENCES project(id),
    office text NOT NULL REFERENCES agent(id),
    source_run text UNIQUE REFERENCES collab_turn(run_id),
    report text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS oversight_project ON oversight_case(project_id,created_at DESC,id DESC);
CREATE TABLE IF NOT EXISTS oversight_ruling (
    case_id text PRIMARY KEY REFERENCES oversight_case(id),
    reason text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT,INSERT ON collab_room,collab_member,collab_turn,collab_decision,collab_completion,
    oversight_case,oversight_ruling TO arch_app;

-- Check again when claiming a queued job and just before a network request.
CREATE OR REPLACE VIEW blocked_collab_run AS
 SELECT t.run_id FROM collab_turn t JOIN collab_room c ON c.id=t.room_id
 WHERE c.deadline<=clock_timestamp() OR EXISTS(SELECT FROM collab_decision WHERE room_id=c.id)
 OR NOT EXISTS(SELECT FROM project WHERE id=c.project_id AND archived_at IS NULL)
 OR EXISTS(SELECT FROM collab_member m WHERE m.room_id=c.id
           AND NOT EXISTS(SELECT FROM live_session s WHERE s.id=m.session_id));
GRANT SELECT ON blocked_collab_run TO arch_app;

-- At most one focused follow-up per independent round.
CREATE TABLE IF NOT EXISTS collab_follow_up (
    original text PRIMARY KEY REFERENCES collab_room(id),
    follow_up text UNIQUE NOT NULL REFERENCES collab_room(id),
    CHECK(original<>follow_up)
);
GRANT SELECT, INSERT ON collab_follow_up TO arch_app;
