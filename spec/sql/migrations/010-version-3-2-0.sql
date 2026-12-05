-- Athletic Standard upgrade to software version 3.2.0 (migration step 10).
-- This file is the executable migration. The ath program embeds it unchanged.
--
-- See build-history/v3.2.0/spec.md section 7 and decisions D337 and D350. No
-- table or column changes. The step stores athleticstandard_version 3.2.0 and
-- sql_schema_version 10. In the same transaction, the ath program then moves
-- the route of each current, not deleted workout into position recordings
-- and saves a new workout revision without the route. That move needs the
-- program's block encoding, so it is not SQL. A runner that runs only this
-- file leaves routes inside their workouts, where they stay valid.

UPDATE database_metadata
SET sql_schema_version = 10,
    athleticstandard_version = '3.2.0'
WHERE singleton_id = 1;
