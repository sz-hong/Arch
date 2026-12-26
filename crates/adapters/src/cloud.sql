ALTER TABLE ws_deployment ADD COLUMN IF NOT EXISTS assessment jsonb;
CREATE TABLE IF NOT EXISTS cloud_review (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL REFERENCES ws_repo(project_id),
    room_id text NOT NULL UNIQUE REFERENCES collab_room(id),
    request jsonb NOT NULL,
    choice integer NOT NULL,
    fingerprint text NOT NULL
);
CREATE INDEX IF NOT EXISTS cloud_meetings ON cloud_review(project_id,seq DESC);
CREATE TABLE IF NOT EXISTS cloud_observation (
    revision bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id text NOT NULL,
    deployment_oid text NOT NULL,
    head text NOT NULL,
    service text NOT NULL CHECK(service IN ('frontend','backend','database','model','mobile')),
    status text NOT NULL CHECK(status IN ('pending','ready','failed')),
    period text NOT NULL,
    spent bigint NOT NULL CHECK(spent>=0),
    recorded_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(project_id,deployment_oid) REFERENCES ws_deployment(project_id,oid)
);
CREATE INDEX IF NOT EXISTS cloud_history ON cloud_observation(project_id,deployment_oid,service,revision DESC);
CREATE INDEX IF NOT EXISTS cloud_month ON cloud_observation(project_id,period,revision DESC);
GRANT SELECT,INSERT ON cloud_review,cloud_observation TO arch_app;
UPDATE schema_migration SET version=26 WHERE version=25;
