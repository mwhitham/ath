-- Athletic Standard upgrade to software version 3.3.0 (migration step 11).
-- This file is the executable migration. The ath program embeds it unchanged.
--
-- See build-history/v3.3.0/spec.md section 4 and decisions D370 and D372. The
-- step adds the nutrition_target record type as a row of record_types, as
-- step 8 made possible (D292), and creates its typed table. No existing table,
-- column, or row changes. The new athlete profile fields (D371) live in
-- data_json. The step stores athleticstandard_version 3.3.0 and
-- sql_schema_version 11.

INSERT INTO record_types (record_type) VALUES ('nutrition_target');

-- nutrition_targets (D372). One daily amount of one nutrient, set by the
-- athlete or a coach, in effect from effective_date. The index serves the
-- lookup of the target in effect on a date.
CREATE TABLE nutrition_targets (
  record_id TEXT PRIMARY KEY,
  record_type TEXT NOT NULL DEFAULT 'nutrition_target'
    CHECK (record_type = 'nutrition_target'),
  nutrient_name TEXT NOT NULL,
  amount REAL NOT NULL CHECK (amount > 0),
  unit TEXT NOT NULL,
  effective_date TEXT NOT NULL,
  authored_at TEXT NOT NULL,
  author_type TEXT NOT NULL,
  content_version INTEGER NOT NULL,
  status TEXT NOT NULL,
  data_json TEXT NOT NULL CHECK (json_valid(data_json)),
  FOREIGN KEY (record_id, record_type)
    REFERENCES records (record_id, record_type)
    ON DELETE CASCADE
) STRICT;

CREATE INDEX nutrition_targets_in_effect_idx
  ON nutrition_targets (nutrient_name, effective_date);

UPDATE database_metadata
SET sql_schema_version = 11,
    athleticstandard_version = '3.3.0'
WHERE singleton_id = 1;
