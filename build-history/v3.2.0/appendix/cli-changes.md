# Command-line changes in 3.2.0

This file lists every deliberate difference between the 3.1.0 command line and
3.2.0. Anything not listed here keeps its 3.1.0 words, output, and exit status.
The 3.0.0 changes are in [the 3.0.0 list](../../v3.0.0/appendix/cli-changes.md).

## 1. `ath export --share` writes a shared copy (D361)

`ath export <folder> --share <access file>` writes `shared-copy.json` in a new
folder: the current records an access description allows, each filtered by the
core filter that hosts use (D339). The access file is a JSON access description:
`recipient_kind`, `permissions` (each with `category`, `detail`, `operations`, and
an optional window and end date), and an optional `ends_at`. A permission that
breaks a rule, such as a private category without an end date, is refused and
nothing is written. Without `--share`, `ath export` writes a complete package as
before. Tests: `tests/access_share.rs`, `tests/cli_inventory.rs`, and
`tests/cli_executable.rs`.

## 2. `ath import` refuses a shared copy (D361)

`ath import` refuses a folder or file that is a shared copy, with a message that
says why. A shared copy holds only what one person may see, so it is never
imported as a record. Test: `tests/access_share.rs`.
