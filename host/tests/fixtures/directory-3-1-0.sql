-- A host directory as 3.1.0 wrote it: one athlete, a coach grant with four of
-- the seven 3.0.0 permissions, and two apps. Every value is invented. The
-- 3.2.0 host converts it on open (D339, D343).
CREATE TABLE IF NOT EXISTS host_settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS principals (
  principal_id TEXT PRIMARY KEY,
  issuer TEXT NOT NULL,
  subject TEXT NOT NULL,
  display_name TEXT,
  coach_id TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL,
  UNIQUE (issuer, subject)
) STRICT;
CREATE TABLE IF NOT EXISTS athletes (
  resource_id TEXT PRIMARY KEY,
  owner_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  display_name TEXT,
  state TEXT NOT NULL CHECK (state IN ('active', 'frozen', 'retired', 'staged')),
  created_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS athletes_owner_idx ON athletes (owner_principal_id);
CREATE TABLE IF NOT EXISTS invitations (
  code_hash TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('athlete', 'grant')),
  resource_id TEXT REFERENCES athletes (resource_id),
  permissions TEXT,
  client_id TEXT,
  coach_label TEXT,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  used_by TEXT,
  used_at TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS grants (
  grant_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  coach_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  permissions TEXT NOT NULL,
  coach_label TEXT,
  created_at TEXT NOT NULL,
  revoked_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS grants_coach_idx ON grants (coach_principal_id, client_id);
CREATE INDEX IF NOT EXISTS grants_resource_idx ON grants (resource_id);
CREATE TABLE IF NOT EXISTS app_connections (
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  client_id TEXT NOT NULL,
  connected_at TEXT NOT NULL,
  last_used_at TEXT NOT NULL,
  disconnected_at TEXT,
  PRIMARY KEY (resource_id, client_id)
) STRICT;
CREATE TABLE IF NOT EXISTS host_requests (
  principal_id TEXT NOT NULL,
  client_id TEXT NOT NULL,
  request_id TEXT NOT NULL,
  operation TEXT NOT NULL,
  request_digest TEXT NOT NULL,
  result_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (principal_id, client_id, request_id)
) STRICT;
CREATE TABLE IF NOT EXISTS erasure_intents (
  intent_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  reason_code TEXT NOT NULL,
  requested_at TEXT NOT NULL,
  completed_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS erasure_intents_resource_idx ON erasure_intents (resource_id);
CREATE TABLE IF NOT EXISTS transfers (
  transfer_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('outgoing', 'incoming')),
  destination TEXT,
  manifest_digest TEXT,
  activation_hash TEXT,
  state TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
) STRICT;
INSERT INTO principals (principal_id, issuer, subject, display_name, coach_id, created_at) VALUES
  ('p_owner', 'https://sign-in.test', 'athlete-1', 'Athlete', '00000000-0000-4000-8000-000000000001', '2026-10-01T00:00:00.000Z'),
  ('p_coach', 'https://sign-in.test', 'coach-1', 'Coach', '00000000-0000-4000-8000-000000000002', '2026-10-01T00:00:00.000Z');
INSERT INTO athletes (resource_id, owner_principal_id, display_name, state, created_at) VALUES
  ('ath_0123456789abcdef0123456789abcdef', 'p_owner', 'Invented athlete', 'active', '2026-10-01T00:00:00.000Z');
INSERT INTO grants (grant_id, resource_id, coach_principal_id, client_id, permissions, coach_label, created_at, revoked_at) VALUES
  ('grant_1', 'ath_0123456789abcdef0123456789abcdef', 'p_coach', 'coach-app',
   '["read_workout_summaries","read_workout_details","read_gps_routes","add_coach_notes"]', 'Coach', '2026-10-02T00:00:00.000Z', NULL);
INSERT INTO app_connections (resource_id, client_id, connected_at, last_used_at, disconnected_at) VALUES
  ('ath_0123456789abcdef0123456789abcdef', 'athlete-app', '2026-10-01T00:00:00.000Z', '2026-10-01T00:00:00.000Z', NULL),
  ('ath_0123456789abcdef0123456789abcdef', 'training-app', '2026-10-03T00:00:00.000Z', '2026-10-03T00:00:00.000Z', NULL);
