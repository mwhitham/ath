-- Athletic Standard upgrade to software version 3.0.0 (migration step 8).
-- This file is the executable migration. The ath program embeds it unchanged.
--
-- See build-history/v3.0.0/spec.md section 5 and decisions D290 and D292.
--
-- Run this step with foreign keys switched off. PRAGMA foreign_keys cannot
-- change inside a transaction, so the runner sets it to OFF before BEGIN,
-- runs this file, checks that PRAGMA foreign_key_check returns no rows, and
-- commits. It then sets foreign keys back to ON. The first statement below
-- stops the step when foreign keys are on and the database holds records,
-- because dropping the old records table would then delete every row that
-- refers to it. A new, empty database may run this step with foreign keys
-- on, because no row refers to the old table.
--
-- The step rebuilds the records table once. The rebuilt table names its
-- record type through a foreign key to a new lookup table, record_types,
-- instead of a CHECK constraint (D292). A later release adds a record type by
-- inserting a row into record_types, so it no longer needs a table rebuild.
-- Every record row is copied unchanged. No revision, typed row, deletion, or
-- erasure marker changes. The new record types of 3.0.0 are rows of
-- record_types from the start. The index and the four triggers on records are
-- created again with their published definitions.
--
-- Two stable views and two triggers on record_revisions read records. SQLite
-- 3.45, which libSQL servers use, refuses to rename a table while a view or
-- trigger names a table that is missing. So the step drops those four
-- objects before it drops the old table, and creates them again, with their
-- published definitions, after the rebuilt table takes the name records. The
-- step uses no temporary table and no connection setting other than foreign
-- keys, because a libSQL server refuses both.

CREATE TABLE step_8_guard (
  allowed INTEGER NOT NULL,
  CONSTRAINT step_8_needs_foreign_keys_off_while_records_exist CHECK (allowed = 1)
);
INSERT INTO step_8_guard (allowed)
SELECT NOT (
  (SELECT foreign_keys FROM pragma_foreign_keys) = 1
  AND EXISTS (SELECT 1 FROM records)
);
DROP TABLE step_8_guard;

CREATE TABLE record_types (
  record_type TEXT PRIMARY KEY
) STRICT, WITHOUT ROWID;

INSERT INTO record_types (record_type) VALUES
  ('athlete_profile'),
  ('source'),
  ('source_device'),
  ('point_measurement'),
  ('measurement_sample'),
  ('sleep_session'),
  ('workout_session'),
  ('benchmark_result'),
  ('provider_summary'),
  ('provider_score'),
  ('athlete_report'),
  ('nutrition_entry'),
  ('attachment'),
  ('benchmark_definition'),
  ('prediction'),
  ('prediction_result_link'),
  ('prediction_grade'),
  ('prediction_error_analysis'),
  ('training_plan'),
  ('planned_session'),
  ('coaching_note'),
  ('saved_training_review'),
  ('goal'),
  ('nutrition_model_interpretation'),
  ('intensity_reference'),
  ('event'),
  ('approval'),
  ('calculation_result'),
  ('device_recording');

CREATE TABLE records_step_8 (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL REFERENCES record_types (record_type),
  current_revision INTEGER NOT NULL CHECK (current_revision >= 1),
  created_at TEXT NOT NULL,
  is_deleted INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0, 1)),
  UNIQUE (record_id, record_type),
  FOREIGN KEY (record_id, current_revision)
    REFERENCES record_revisions (record_id, revision)
    DEFERRABLE INITIALLY DEFERRED
) STRICT;

INSERT INTO records_step_8 (record_id, record_type, current_revision, created_at, is_deleted)
SELECT record_id, record_type, current_revision, created_at, is_deleted
FROM records
ORDER BY record_id;

DROP VIEW sql_v1_current_records;
DROP VIEW sql_v1_active_records;
DROP TRIGGER record_revisions_record_type_matches_parent_insert;
DROP TRIGGER record_revisions_record_type_matches_parent_update;

DROP TABLE records;

ALTER TABLE records_step_8 RENAME TO records;

CREATE VIEW sql_v1_current_records AS
SELECT
  records.record_id,
  records.record_type,
  records.current_revision,
  records.created_at,
  records.is_deleted,
  record_revisions.became_known_at,
  record_revisions.became_known_at_basis,
  record_revisions.changed_by_json,
  record_revisions.previous_revision,
  record_revisions.record_json,
  record_revisions.extensions_json
FROM records
JOIN record_revisions
  ON record_revisions.record_id = records.record_id
 AND record_revisions.revision = records.current_revision;

CREATE VIEW sql_v1_active_records AS
SELECT
  records.record_id,
  records.record_type,
  records.current_revision,
  records.created_at,
  record_revisions.became_known_at,
  record_revisions.became_known_at_basis,
  record_revisions.changed_by_json,
  record_revisions.previous_revision,
  record_revisions.record_json,
  record_revisions.extensions_json
FROM records
JOIN record_revisions
  ON record_revisions.record_id = records.record_id
 AND record_revisions.revision = records.current_revision
WHERE records.is_deleted = 0;

CREATE TRIGGER record_revisions_record_type_matches_parent_insert
BEFORE INSERT ON record_revisions
FOR EACH ROW
WHEN (
  SELECT record_type FROM records WHERE record_id = NEW.record_id
) IS NOT NULL
  AND (
    SELECT record_type FROM records WHERE record_id = NEW.record_id
  ) <> NEW.record_type
BEGIN
  SELECT RAISE(ABORT, 'record_revisions.record_type must match records.record_type');
END;

CREATE TRIGGER record_revisions_record_type_matches_parent_update
BEFORE UPDATE OF record_type ON record_revisions
FOR EACH ROW
WHEN (
  SELECT record_type FROM records WHERE record_id = NEW.record_id
) IS NOT NULL
  AND (
    SELECT record_type FROM records WHERE record_id = NEW.record_id
  ) <> NEW.record_type
BEGIN
  SELECT RAISE(ABORT, 'record_revisions.record_type must match records.record_type');
END;

CREATE INDEX records_record_type_idx
  ON records (record_type, record_id);

CREATE TRIGGER records_current_revision_must_exist
BEFORE UPDATE OF current_revision ON records
FOR EACH ROW
WHEN (
  SELECT revision
  FROM record_revisions
  WHERE record_id = NEW.record_id AND revision = NEW.current_revision
) IS NULL
BEGIN
  SELECT RAISE(ABORT, 'records.current_revision must reference an existing revision');
END;

CREATE TRIGGER records_deleted_flag_must_match_deletion_row
BEFORE UPDATE OF is_deleted ON records
FOR EACH ROW
WHEN (
  NEW.is_deleted = 1 AND (
    SELECT record_id FROM record_deletions WHERE record_id = NEW.record_id
  ) IS NULL
) OR (
  NEW.is_deleted = 0 AND (
    SELECT record_id FROM record_deletions WHERE record_id = NEW.record_id
  ) IS NOT NULL
)
BEGIN
  SELECT RAISE(ABORT, 'records.is_deleted must match record_deletions');
END;

CREATE TRIGGER record_erasure_blocks_current_record_insert
BEFORE INSERT ON records
FOR EACH ROW
WHEN (
  SELECT record_id FROM record_erasure_markers WHERE record_id = NEW.record_id
) IS NOT NULL
BEGIN
  SELECT RAISE(ABORT, 'erased records cannot have a current records row');
END;

CREATE TRIGGER record_erasure_blocks_current_record_update
BEFORE UPDATE ON records
FOR EACH ROW
WHEN (
  SELECT record_id FROM record_erasure_markers WHERE record_id = NEW.record_id
) IS NOT NULL
BEGIN
  SELECT RAISE(ABORT, 'erased records cannot have a current records row');
END;

-- The typed tables of the 3.0.0 record types (spec section 4). Each has the
-- columns a reader filters on, the authorship columns every authored type
-- has, and the complete data in data_json, as earlier typed tables do.

-- intensity_references (D294, D318, D319). for_conditions is 1 when the value
-- has environment or after, so it applies only when a plan or app names it.
-- The index serves the lookup of the value in effect on a date.
CREATE TABLE intensity_references (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'intensity_reference'
    CHECK (record_type = 'intensity_reference'),
  quantity TEXT NOT NULL,
  value REAL NOT NULL CHECK (value > 0),
  unit TEXT NOT NULL,
  sport TEXT,
  machine TEXT,
  movement TEXT,
  effective_date TEXT NOT NULL,
  basis TEXT NOT NULL,
  method TEXT NOT NULL,
  for_conditions INTEGER NOT NULL CHECK (for_conditions IN (0, 1)),
  authored_at TEXT NOT NULL,
  author_type TEXT NOT NULL,
  content_version INTEGER NOT NULL,
  status TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE
) STRICT;

CREATE INDEX intensity_references_in_effect_idx
  ON intensity_references (quantity, sport, machine, movement, effective_date);

-- events (D299). Segments are child rows in order.
CREATE TABLE events (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'event' CHECK (record_type = 'event'),
  title TEXT NOT NULL,
  completion_status TEXT NOT NULL,
  start_date TEXT NOT NULL,
  end_date TEXT,
  start_at TEXT,
  priority TEXT,
  event_type TEXT,
  authored_at TEXT NOT NULL,
  author_type TEXT NOT NULL,
  content_version INTEGER NOT NULL,
  status TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE
) STRICT;

CREATE INDEX events_start_date_idx ON events (start_date, record_id);

CREATE TABLE event_segments (
  event_id TEXT NOT NULL,
  segment_order INTEGER NOT NULL CHECK (segment_order >= 0),
  segment_json TEXT NOT NULL CHECK (json_valid(segment_json)),
  PRIMARY KEY (event_id, segment_order),
  FOREIGN KEY (event_id) REFERENCES events (record_id) ON DELETE CASCADE
) STRICT;

-- approvals (D293). The approved versions are record_links rows with the role
-- approval_subject.
CREATE TABLE approvals (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'approval' CHECK (record_type = 'approval'),
  authored_at TEXT NOT NULL,
  author_type TEXT NOT NULL,
  content_version INTEGER NOT NULL,
  status TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE
) STRICT;

-- calculation_results (D308). Each produced value is a child row, so a reader
-- can find a value by name without reading data_json.
CREATE TABLE calculation_results (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'calculation_result'
    CHECK (record_type = 'calculation_result'),
  calculation TEXT NOT NULL,
  method TEXT NOT NULL,
  period_start TEXT,
  period_end TEXT,
  authored_at TEXT NOT NULL,
  author_type TEXT NOT NULL,
  content_version INTEGER NOT NULL,
  status TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE
) STRICT;

CREATE INDEX calculation_results_method_idx
  ON calculation_results (calculation, method, record_id);

CREATE TABLE calculation_result_values (
  calculation_result_id TEXT NOT NULL,
  value_order INTEGER NOT NULL CHECK (value_order >= 0),
  name TEXT NOT NULL,
  value REAL NOT NULL,
  unit TEXT NOT NULL,
  PRIMARY KEY (calculation_result_id, value_order),
  FOREIGN KEY (calculation_result_id)
    REFERENCES calculation_results (record_id)
    ON DELETE CASCADE
) STRICT;

-- device_recordings (D305): one device's recording of one quantity. start_ms and
-- end_ms are start_at and end_at in milliseconds since 1970, for range queries.
-- The readings are in device_recording_blocks, never in data_json.
CREATE TABLE device_recordings (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'device_recording'
    CHECK (record_type = 'device_recording'),
  source_id TEXT NOT NULL,
  workout_session_id TEXT,
  source_device_id TEXT,
  quantity TEXT NOT NULL,
  unit TEXT NOT NULL,
  reading_kind TEXT NOT NULL,
  start_at TEXT NOT NULL,
  end_at TEXT NOT NULL,
  start_ms INTEGER NOT NULL,
  end_ms INTEGER NOT NULL,
  window_ms INTEGER NOT NULL CHECK (window_ms >= 1 AND window_ms <= 3600000),
  reading_count INTEGER NOT NULL CHECK (reading_count >= 0),
  provider_record_id TEXT,
  received_at TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE,
  FOREIGN KEY (source_id) REFERENCES sources (record_id),
  FOREIGN KEY (workout_session_id) REFERENCES workout_sessions (record_id),
  FOREIGN KEY (source_device_id) REFERENCES source_devices (record_id),
  CHECK (end_ms >= start_ms)
) STRICT;

CREATE INDEX device_recordings_time_idx
  ON device_recordings (quantity, start_ms, end_ms);
CREATE INDEX device_recordings_workout_idx
  ON device_recordings (workout_session_id)
  WHERE workout_session_id IS NOT NULL;

-- device_recording_blocks holds every version of every block. A block covers
-- one window of the recording (window_index), or one part of a crowded window
-- (part). valid_from_revision is the recording revision that wrote it, and
-- valid_to_revision the revision that replaced or removed it; it is null for a
-- block of the current revision. A revision's blocks are those with
-- valid_from_revision <= revision and valid_to_revision null or greater.
-- first_ms and last_ms are the instants of the block's first and last reading
-- in milliseconds since 1970. readings_json holds offsets from the recording's
-- start_at, values, and, for interval readings, durations. sha256 is the
-- SHA-256 of readings_json.
--
-- A block spans at most one window, and a window is at most 3,600,000 ms long.
-- So the current blocks that hold a reading in [t0, t1] are found with:
--
--   SELECT recording_id, readings_json FROM device_recording_blocks
--   WHERE quantity = ?quantity AND valid_to_revision IS NULL
--     AND first_ms BETWEEN ?t0 - 3600000 AND ?t1 AND last_ms >= ?t0
--
-- which seeks device_recording_blocks_current_idx and reads only those blocks.
CREATE TABLE device_recording_blocks (
  recording_id TEXT NOT NULL,
  window_index INTEGER NOT NULL CHECK (window_index >= 0),
  part INTEGER NOT NULL CHECK (part >= 0),
  valid_from_revision INTEGER NOT NULL CHECK (valid_from_revision >= 1),
  valid_to_revision INTEGER CHECK (valid_to_revision IS NULL OR valid_to_revision > valid_from_revision),
  quantity TEXT NOT NULL,
  first_ms INTEGER NOT NULL,
  last_ms INTEGER NOT NULL,
  reading_count INTEGER NOT NULL CHECK (reading_count >= 1),
  sha256 TEXT NOT NULL,
  readings_json TEXT NOT NULL CHECK (json_valid(readings_json)),
  PRIMARY KEY (recording_id, window_index, part, valid_from_revision),
  FOREIGN KEY (recording_id) REFERENCES device_recordings (record_id) ON DELETE CASCADE,
  FOREIGN KEY (recording_id, valid_from_revision) REFERENCES record_revisions (record_id, revision),
  CHECK (last_ms >= first_ms)
) STRICT;

CREATE INDEX device_recording_blocks_current_idx
  ON device_recording_blocks (quantity, first_ms)
  WHERE valid_to_revision IS NULL;

-- The current readings of every recording, one row per reading, for a reader
-- that filters by recording or time. A time filter alone expands every block,
-- so a range read should use the block query above first.
CREATE VIEW sql_v8_current_recording_readings AS
SELECT
  blocks.recording_id,
  blocks.quantity,
  blocks.window_index,
  blocks.part,
  CAST(offsets.key AS INTEGER) AS reading_order,
  recordings.start_ms + offsets.value AS recorded_ms,
  offsets.value AS offset_ms,
  json_extract(blocks.readings_json, '$.values[' || offsets.key || ']') AS value,
  json_extract(blocks.readings_json, '$.durations_ms[' || offsets.key || ']') AS duration_ms,
  recordings.unit,
  recordings.source_id
FROM device_recording_blocks AS blocks
JOIN device_recordings AS recordings ON recordings.record_id = blocks.recording_id
JOIN json_each(blocks.readings_json, '$.offsets_ms') AS offsets
WHERE blocks.valid_to_revision IS NULL;

-- record_links holds the references a 3.0.0 record makes to other records from
-- inside its data: the versions an approval names (approval_subject), an
-- event's results (event_result), a target pinned to one threshold
-- (target_reference), and the threshold an after value counts work from
-- (after_threshold). linked_revision is null when the reference names a
-- record and not one revision. Erasure follows these links, as it follows
-- every stored reference (D107).
CREATE TABLE record_links (
  owner_record_id TEXT NOT NULL,
  link_order INTEGER NOT NULL CHECK (link_order >= 0),
  link_role TEXT NOT NULL,
  linked_record_id TEXT NOT NULL,
  linked_revision INTEGER CHECK (linked_revision IS NULL OR linked_revision >= 1),
  PRIMARY KEY (owner_record_id, link_order),
  FOREIGN KEY (owner_record_id) REFERENCES records (record_id) ON DELETE CASCADE,
  FOREIGN KEY (linked_record_id) REFERENCES records (record_id),
  FOREIGN KEY (linked_record_id, linked_revision)
    REFERENCES record_revisions (record_id, revision)
) STRICT;

CREATE INDEX record_links_linked_idx ON record_links (linked_record_id, link_role);

-- Nullable link columns on earlier typed tables (spec section 5). No existing
-- row changes: every new column starts null.
ALTER TABLE goals ADD COLUMN event_id TEXT REFERENCES events (record_id);
ALTER TABLE training_plans ADD COLUMN event_id TEXT REFERENCES events (record_id);
ALTER TABLE athlete_reports ADD COLUMN first_report_id TEXT REFERENCES athlete_reports (record_id);
ALTER TABLE workout_sessions ADD COLUMN sport TEXT;
ALTER TABLE workout_sessions ADD COLUMN machine TEXT;
-- The fingerprint of the file a workout came from (D307), so an import finds a
-- renamed copy of a file it already read.
ALTER TABLE workout_sessions ADD COLUMN original_file_sha256 TEXT;
ALTER TABLE planned_sessions ADD COLUMN sport TEXT;
ALTER TABLE planned_sessions ADD COLUMN machine TEXT;

CREATE INDEX workout_sessions_original_file_idx
  ON workout_sessions (original_file_sha256)
  WHERE original_file_sha256 IS NOT NULL;
CREATE INDEX goals_event_idx ON goals (event_id) WHERE event_id IS NOT NULL;
CREATE INDEX training_plans_event_idx ON training_plans (event_id) WHERE event_id IS NOT NULL;
CREATE INDEX athlete_reports_first_report_idx
  ON athlete_reports (first_report_id)
  WHERE first_report_id IS NOT NULL;

UPDATE database_metadata
SET sql_schema_version = 8,
    athleticstandard_version = '3.0.0'
WHERE singleton_id = 1;
