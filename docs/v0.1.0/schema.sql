-- v0.1.0 單機草案。識別碼由 Core 產生，時間採 UTC，費用以微美元計。
PRAGMA foreign_keys = ON;
BEGIN;
CREATE TABLE company (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  name TEXT NOT NULL,
  paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0,1))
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
  archived_at TEXT
);
CREATE TABLE session (
  id TEXT PRIMARY KEY NOT NULL,
  project_id TEXT NOT NULL REFERENCES project(id),
  agent_id TEXT NOT NULL REFERENCES agent(id),
  created_at TEXT NOT NULL,
  UNIQUE(project_id,id)
);
CREATE TABLE profile (
  id TEXT PRIMARY KEY NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('mock','chat_completions')),
  endpoint TEXT,
  model TEXT NOT NULL,
  secret_ref TEXT,
  limits_json TEXT NOT NULL,
  disabled_at TEXT,
  CHECK ((kind='mock' AND endpoint IS NULL AND secret_ref IS NULL) OR
         (kind='chat_completions' AND endpoint IS NOT NULL AND secret_ref IS NOT NULL))
);
CREATE TABLE budget (
  period TEXT PRIMARY KEY NOT NULL,
  limit_usd_micro INTEGER NOT NULL CHECK(limit_usd_micro >= 0),
  spent INTEGER NOT NULL DEFAULT 0 CHECK(spent >= 0),
  held INTEGER NOT NULL DEFAULT 0 CHECK(held >= 0)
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
  max_output_tokens INTEGER NOT NULL CHECK(max_output_tokens > 0),
  prompt TEXT NOT NULL,
  input_snapshot TEXT,
  output TEXT NOT NULL DEFAULT '',
  dispatch_at TEXT,
  checkpoint_json TEXT,
  error_code TEXT,
  created_at TEXT NOT NULL,
  ended_at TEXT,
  FOREIGN KEY(project_id,session_id) REFERENCES session(project_id,id)
);
CREATE UNIQUE INDEX one_active_per_session ON run(session_id)
  WHERE state IN ('queued','running','cancelling');
CREATE INDEX history ON run(project_id,session_id,created_at,id);
CREATE TABLE usage (
  run_id TEXT PRIMARY KEY NOT NULL REFERENCES run(id),
  reserved INTEGER NOT NULL CHECK(reserved >= 0),
  actual INTEGER CHECK(actual >= 0),
  input_tokens INTEGER CHECK(input_tokens >= 0),
  output_tokens INTEGER CHECK(output_tokens >= 0),
  status TEXT NOT NULL CHECK(status IN ('held','pending','settled','released')),
  CHECK ((status='settled' AND actual IS NOT NULL) OR
         (status<>'settled' AND actual IS NULL))
);
CREATE TABLE event (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT REFERENCES run(id),
  kind TEXT NOT NULL,
  actor TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  at TEXT NOT NULL
);
CREATE INDEX replay ON event(run_id,seq);
CREATE TRIGGER keep_event_update BEFORE UPDATE ON event
BEGIN SELECT RAISE(ABORT,'immutable event'); END;
CREATE TRIGGER keep_event_delete BEFORE DELETE ON event
BEGIN SELECT RAISE(ABORT,'immutable event'); END;
CREATE TABLE receipt (
  request_id TEXT PRIMARY KEY NOT NULL,
  request_hash TEXT NOT NULL,
  result_json TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE TABLE resource_limits (
  company_id INTEGER PRIMARY KEY REFERENCES company(id),
  max_active INTEGER NOT NULL CHECK(max_active IN (0,1)),
  cpu_percent INTEGER CHECK(cpu_percent BETWEEN 0 AND 100),
  ram_mib INTEGER CHECK(ram_mib > 0),
  gpu_percent INTEGER CHECK(gpu_percent BETWEEN 0 AND 100)
);
PRAGMA user_version = 1;
COMMIT;
