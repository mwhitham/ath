-- Athletic Standard upgrade to software version 3.2.0 (migration step 10).
-- This file is the executable migration. The ath program embeds it unchanged.
--
-- See build-history/v3.2.0/spec.md section 7 and decision D336. No table or
-- column changes. The step stores athleticstandard_version 3.2.0 and
-- sql_schema_version 10.

UPDATE database_metadata
SET sql_schema_version = 10,
    athleticstandard_version = '3.2.0'
WHERE singleton_id = 1;
