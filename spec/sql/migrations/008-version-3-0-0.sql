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
-- erasure marker changes. The index and the four triggers on records are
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
  ('nutrition_model_interpretation');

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

UPDATE database_metadata
SET sql_schema_version = 8,
    athleticstandard_version = '3.0.0'
WHERE singleton_id = 1;
