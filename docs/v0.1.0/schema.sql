-- v0.1.0 單機草案。識別碼由 Core 產生，時間採 UTC，費用以微美元計。
BEGIN;
CREATE TABLE company (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  name TEXT NOT NULL,
  paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0,1)),
  company_uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid()
);
CREATE TABLE agent (
  id TEXT PRIMARY KEY NOT NULL,
  company_id INTEGER NOT NULL REFERENCES company(id),
  role TEXT NOT NULL CHECK (role = 'gm'),
  UNIQUE(company_id, role)
);
CREATE TABLE project (
  id TEXT PRIMARY KEY NOT NULL,
  company_id INTEGER NOT NULL REFERENCES company(id),
  name TEXT NOT NULL CHECK(length(trim(name)) > 0),
  archived_at TIMESTAMPTZ
);
CREATE TABLE session (
  id TEXT PRIMARY KEY NOT NULL,
  project_id TEXT NOT NULL REFERENCES project(id),
  agent_id TEXT NOT NULL REFERENCES agent(id),
  created_at TIMESTAMPTZ NOT NULL,
  UNIQUE(project_id,id)
);
CREATE TABLE profile (
  id TEXT PRIMARY KEY NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('mock','chat_completions')),
  endpoint TEXT,
  model TEXT NOT NULL,
  secret_ref TEXT,
  limits_json JSONB NOT NULL,
  disabled_at TIMESTAMPTZ,
  CHECK ((kind='mock' AND endpoint IS NULL AND secret_ref IS NULL) OR
         (kind='chat_completions' AND endpoint IS NOT NULL AND secret_ref IS NOT NULL))
);
CREATE TABLE budget (
  period TEXT PRIMARY KEY NOT NULL,
  limit_usd_micro BIGINT NOT NULL CHECK(limit_usd_micro >= 0),
  spent BIGINT NOT NULL DEFAULT 0 CHECK(spent >= 0),
  held BIGINT NOT NULL DEFAULT 0 CHECK(held >= 0)
);
CREATE TABLE run (
  id TEXT PRIMARY KEY NOT NULL,
  request_id TEXT NOT NULL UNIQUE,
  request_hash TEXT NOT NULL,
  project_id TEXT NOT NULL,
  session_id TEXT NOT NULL,
  profile_id TEXT NOT NULL REFERENCES profile(id),
  period TEXT NOT NULL REFERENCES budget(period),
  state TEXT NOT NULL CHECK(state IN
    ('queued','running','cancelling','completed','failed','cancelled','interrupted')),
  max_output_tokens BIGINT NOT NULL CHECK(max_output_tokens > 0),
  prompt TEXT NOT NULL,
  input_snapshot TEXT,
  output TEXT NOT NULL DEFAULT '',
  dispatch_at TIMESTAMPTZ,
  checkpoint_json JSONB,
  error_code TEXT,
  created_at TIMESTAMPTZ NOT NULL,
  ended_at TIMESTAMPTZ,
  FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
CREATE UNIQUE INDEX one_active_per_session ON run(session_id)
  WHERE state IN ('queued','running','cancelling');
CREATE INDEX history ON run(project_id,session_id,created_at,id);
CREATE TABLE usage (
  run_id TEXT PRIMARY KEY NOT NULL REFERENCES run(id),
  reserved BIGINT NOT NULL CHECK(reserved >= 0),
  actual BIGINT CHECK(actual >= 0),
  input_tokens BIGINT CHECK(input_tokens >= 0),
  output_tokens BIGINT CHECK(output_tokens >= 0),
  status TEXT NOT NULL CHECK(status IN ('held','pending','settled','released')),
  CHECK ((status='settled' AND actual IS NOT NULL) OR
         (status<>'settled' AND actual IS NULL))
);
-- The counter row stays locked until commit, including during concurrent appends.
CREATE TABLE event_counter (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  last_seq BIGINT NOT NULL CHECK (last_seq >= 0)
);
INSERT INTO event_counter VALUES (1, 0);
CREATE FUNCTION next_event_seq() RETURNS BIGINT LANGUAGE sql AS $$
  UPDATE event_counter SET last_seq = last_seq + 1 WHERE id = 1 RETURNING last_seq;
$$;
CREATE TABLE event (
  seq BIGINT PRIMARY KEY DEFAULT next_event_seq(),
  run_id TEXT REFERENCES run(id),
  kind TEXT NOT NULL,
  actor TEXT NOT NULL,
  payload_json JSONB NOT NULL,
  at TIMESTAMPTZ NOT NULL
);
CREATE INDEX replay ON event(run_id,seq);
CREATE FUNCTION reject_event_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'immutable event' USING ERRCODE = '23514';
END;
$$;
CREATE TRIGGER keep_event BEFORE UPDATE OR DELETE OR TRUNCATE ON event
  FOR EACH STATEMENT EXECUTE FUNCTION reject_event_change();
CREATE TABLE receipt (
  request_id TEXT PRIMARY KEY NOT NULL,
  request_hash TEXT NOT NULL,
  result_json JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL
);
CREATE TABLE resource_limits (
  company_id INTEGER PRIMARY KEY REFERENCES company(id),
  max_active INTEGER NOT NULL CHECK(max_active IN (0,1)),
  cpu_percent INTEGER CHECK(cpu_percent BETWEEN 0 AND 100),
  ram_mib INTEGER CHECK(ram_mib > 0),
  gpu_percent INTEGER CHECK(gpu_percent BETWEEN 0 AND 100)
);
CREATE TABLE schema_migration (version INTEGER PRIMARY KEY);
INSERT INTO schema_migration VALUES (1);
COMMIT;
