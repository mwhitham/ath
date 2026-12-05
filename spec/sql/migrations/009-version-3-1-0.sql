-- Athletic Standard upgrade to software version 3.1.0 (migration step 9).
-- This file is the executable migration. The ath program embeds it unchanged.
--
-- See build-history/v3.1.0/spec.md section 2 and decision D334. No table,
-- column, or row changes. The step stores athleticstandard_version 3.1.0 and
-- sql_schema_version 9, as step 4 did for 2.1.0.

UPDATE database_metadata
SET sql_schema_version = 9,
    athleticstandard_version = '3.1.0'
WHERE singleton_id = 1;
