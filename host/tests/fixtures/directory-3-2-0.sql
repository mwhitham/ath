-- A host directory as 3.2.0 wrote it, at directory step 2: the 3.1.0 fixture
-- after the 3.2.0 host converted it, and one access log row. Every value is
-- invented. The 3.3.0 host adds step 3 on open.
CREATE TABLE host_settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
INSERT INTO host_settings VALUES('directory_step','2');
CREATE TABLE principals (
  principal_id TEXT PRIMARY KEY,
  issuer TEXT NOT NULL,
  subject TEXT NOT NULL,
  display_name TEXT,
  coach_id TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL,
  UNIQUE (issuer, subject)
) STRICT;
INSERT INTO principals VALUES('p_owner','https://sign-in.test','athlete-1','Athlete','00000000-0000-4000-8000-000000000001','2026-10-01T00:00:00.000Z');
INSERT INTO principals VALUES('p_coach','https://sign-in.test','coach-1','Coach','00000000-0000-4000-8000-000000000002','2026-10-01T00:00:00.000Z');
CREATE TABLE athletes (
  resource_id TEXT PRIMARY KEY,
  owner_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  display_name TEXT,
  state TEXT NOT NULL CHECK (state IN ('active', 'frozen', 'retired', 'staged')),
  created_at TEXT NOT NULL
) STRICT;
INSERT INTO athletes VALUES('ath_0123456789abcdef0123456789abcdef','p_owner','Invented athlete','active','2026-10-01T00:00:00.000Z');
CREATE TABLE invitations (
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
, access TEXT, ends_at TEXT) STRICT;
CREATE TABLE grants (
  grant_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  coach_principal_id TEXT NOT NULL REFERENCES principals (principal_id),
  client_id TEXT NOT NULL,
  permissions TEXT NOT NULL,
  coach_label TEXT,
  created_at TEXT NOT NULL,
  revoked_at TEXT
, recipient_kind TEXT NOT NULL DEFAULT 'person', access TEXT, ends_at TEXT, providers TEXT, single_athlete INTEGER NOT NULL DEFAULT 0, created_by TEXT) STRICT;
INSERT INTO grants VALUES('grant_1','ath_0123456789abcdef0123456789abcdef','p_coach','coach-app','["read_workout_summaries","read_workout_details","read_gps_routes","add_coach_notes"]','Coach','2026-10-02T00:00:00.000Z',NULL,'person','[{"category":"completed_workouts","detail":"summary","operations":["read"]},{"category":"workout_streams","detail":"detail","operations":["read"]},{"category":"location","detail":"detail","operations":["read"]},{"category":"coaching_notes","detail":"summary","operations":["add"]}]',NULL,NULL,0,NULL);
CREATE TABLE app_connections (
  resource_id TEXT NOT NULL REFERENCES athletes (resource_id),
  client_id TEXT NOT NULL,
  connected_at TEXT NOT NULL,
  last_used_at TEXT NOT NULL,
  disconnected_at TEXT, main INTEGER NOT NULL DEFAULT 0, access TEXT, requested TEXT, requested_at TEXT, approved_at TEXT,
  PRIMARY KEY (resource_id, client_id)
) STRICT;
INSERT INTO app_connections VALUES('ath_0123456789abcdef0123456789abcdef','athlete-app','2026-10-01T00:00:00.000Z','2026-10-01T00:00:00.000Z',NULL,1,NULL,NULL,NULL,'2026-10-01T00:00:00.000Z');
INSERT INTO app_connections VALUES('ath_0123456789abcdef0123456789abcdef','training-app','2026-10-03T00:00:00.000Z','2026-10-03T00:00:00.000Z',NULL,1,NULL,NULL,NULL,'2026-10-03T00:00:00.000Z');
CREATE TABLE host_requests (
  principal_id TEXT NOT NULL,
  client_id TEXT NOT NULL,
  request_id TEXT NOT NULL,
  operation TEXT NOT NULL,
  request_digest TEXT NOT NULL,
  result_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (principal_id, client_id, request_id)
) STRICT;
CREATE TABLE erasure_intents (
  intent_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  reason_code TEXT NOT NULL,
  requested_at TEXT NOT NULL,
  completed_at TEXT
) STRICT;
CREATE TABLE transfers (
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
CREATE TABLE service_records (
  resource_id TEXT NOT NULL,
  record_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  added_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, record_id)
) STRICT;
CREATE TABLE access_log (
  resource_id TEXT NOT NULL,
  recipient_kind TEXT NOT NULL,
  recipient_id TEXT NOT NULL,
  client_id TEXT NOT NULL,
  category TEXT NOT NULL,
  day TEXT NOT NULL,
  reads INTEGER NOT NULL,
  last_read_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, recipient_kind, recipient_id, client_id, category, day)
) STRICT;
CREATE TABLE guardians (
  resource_id TEXT NOT NULL,
  guardian_principal_id TEXT NOT NULL,
  control_passes_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  ended_at TEXT,
  PRIMARY KEY (resource_id, guardian_principal_id)
) STRICT;
CREATE TABLE guardian_invitations (
  code_hash TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  control_passes_on TEXT NOT NULL,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  used_by TEXT,
  used_at TEXT
) STRICT;
CREATE TABLE notices (
  notice_id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  actor TEXT NOT NULL,
  record_id TEXT,
  revision INTEGER,
  detail TEXT NOT NULL,
  created_at TEXT NOT NULL
) STRICT;
CREATE TABLE access_reviews (
  resource_id TEXT PRIMARY KEY,
  reviewed_at TEXT NOT NULL
) STRICT;
CREATE TABLE connection_status (
  resource_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  provider TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('working', 'needs_reconnecting', 'failing')),
  reason TEXT,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (resource_id, grant_id, provider)
) STRICT;
CREATE INDEX athletes_owner_idx ON athletes (owner_principal_id);
CREATE INDEX grants_coach_idx ON grants (coach_principal_id, client_id);
CREATE INDEX grants_resource_idx ON grants (resource_id);
CREATE INDEX erasure_intents_resource_idx ON erasure_intents (resource_id);
CREATE INDEX notices_resource_idx ON notices (resource_id, created_at);
INSERT INTO access_log VALUES('ath_0123456789abcdef0123456789abcdef','person','p_coach','coach-app','completed_workouts','2026-10-04',3,'2026-10-04T08:00:00.000Z');
