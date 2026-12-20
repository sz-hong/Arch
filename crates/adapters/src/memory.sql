-- Each publication is one bounded, owner-reviewed passage. Version and
-- relation targets are immutable. Revoking a replacement never revives its predecessor.
CREATE TABLE IF NOT EXISTS memory_source (
    id text PRIMARY KEY DEFAULT gen_random_uuid()::text,
    project_id text NOT NULL,
    session_id text NOT NULL,
    visibility text NOT NULL CHECK(visibility IN ('session','project','company')),
    body text NOT NULL CHECK(octet_length(body) BETWEEN 1 AND 1024),
    sha256 text NOT NULL CHECK(sha256=encode(sha256(convert_to(body,'UTF8')),'hex')),
    keywords tsvector NOT NULL,
    run_id text REFERENCES run(id),
    supersedes text UNIQUE REFERENCES memory_source(id),
    version integer NOT NULL CHECK(version>0),
    published_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    revoked_at timestamptz,
    FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id),
    CHECK (visibility='session' OR run_id IS NULL),
    CHECK ((version=1)=(supersedes IS NULL))
);
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='memory_source'::regclass AND conname='memory_visibility_v2') THEN
        ALTER TABLE memory_source DROP CONSTRAINT memory_source_visibility_check,
            ADD CONSTRAINT memory_visibility_v2 CHECK(visibility IN ('session','project','company','department'));
    END IF;
END;
$$;
CREATE INDEX IF NOT EXISTS memory_words ON memory_source USING gin(keywords);
CREATE INDEX IF NOT EXISTS memory_scope ON memory_source(project_id,session_id) WHERE revoked_at IS NULL;
CREATE TABLE IF NOT EXISTS memory_edge (
    source_id text NOT NULL REFERENCES memory_source(id),
    target_id text NOT NULL REFERENCES memory_source(id),
    relation text NOT NULL CHECK(relation IN ('supports','contradicts','related')),
    PRIMARY KEY(source_id,target_id),
    CHECK(source_id<>target_id)
);
CREATE INDEX IF NOT EXISTS memory_reverse ON memory_edge(target_id,source_id);
GRANT SELECT,INSERT ON memory_source,memory_edge TO arch_app;
GRANT UPDATE(revoked_at) ON memory_source TO arch_app;
CREATE OR REPLACE TRIGGER memory_revoke BEFORE UPDATE OF revoked_at ON memory_source
    FOR EACH ROW EXECUTE FUNCTION keep_revocation();

-- Shared visibility predicate for text, vector, graph, history and context reads.
-- Calling session, authoring session and both projects must still be valid.
CREATE OR REPLACE FUNCTION memory_visible(p text,s text,history boolean DEFAULT false)
RETURNS SETOF memory_source LANGUAGE sql STABLE AS $$
    SELECT m.* FROM memory_source m
    JOIN session origin ON (origin.project_id,origin.id)=(m.project_id,m.session_id)
    JOIN project src ON src.id=origin.project_id AND src.archived_at IS NULL
    JOIN project dst ON dst.company_id=src.company_id AND dst.id=p AND dst.archived_at IS NULL
    JOIN live_session reader ON reader.project_id=p AND reader.id=s
    LEFT JOIN assignment author ON author.session_id=origin.id
    WHERE ((reader.agent_id=origin.agent_id AND reader.department_id IS NULL AND
          (m.visibility='company' OR (m.project_id=p AND (m.visibility='project' OR m.session_id=s))))
       OR (m.project_id=p AND reader.department_id IS NOT NULL AND
           ((m.visibility='session' AND m.session_id=s) OR
            (m.visibility='department' AND reader.department_id=author.department_id))))
      AND m.revoked_at IS NULL
      AND (history OR NOT EXISTS(SELECT FROM memory_source n WHERE n.supersedes=m.id))
$$;
REVOKE ALL ON FUNCTION memory_visible(text,text,boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION memory_visible(text,text,boolean) TO arch_app;
