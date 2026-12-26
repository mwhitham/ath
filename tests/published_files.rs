//! Published files keep their exact bytes.
//!
//! A released JSON Schema or SQL migration is part of the public format.
//! Readers, direct-SQL writers, and older programs depend on its exact text,
//! and a database records which migration steps ran. This test pins the
//! SHA-256 of each published file. A change to one must be deliberate: record
//! the decision in the current version's notes and update the hash here in the
//! same change. Never update a hash only to make this test pass.
//!
//! The current version's generated schema files (`schema/<version>/` and
//! `schema/athleticstandard.schema.json`) are checked by `tests/generated.rs`.
//! The host API description of the current version
//! (`schema/<version>/host-api.json`) is generated too, and
//! `host/tests/generated.rs` checks it (D271, D324). The copies released with
//! 2.1.3, `schema/host-api/1/openapi.json`, and with 3.0.0,
//! `schema/3.0.0/host-api.json`, are pinned below.
//! The current SQL migration step is still part of this build. When a version
//! is released, or the build moves past it, its files join the list below.
//! 3.1.0 joined when the build moved to 3.2.0 (D337), and 3.2.0 when it moved
//! to 3.3.0 (D370). The 3.2.0 host API description is pinned as 3.2.1 ships it.

use std::path::{Path, PathBuf};

use athleticstandard::model::package::ATHLETIC_STANDARD_VERSION;
use athleticstandard::store::SQL_SCHEMA_VERSION;
use sha2::{Digest, Sha256};

/// Every published historical file and the SHA-256 of its committed bytes.
const PUBLISHED: &[(&str, &str)] = &[
    ("spec/sql/migrations/001-initial.sql", "fd94cff50848bb5906c12a1b8f5272977f1679dffaa2157f100d223361e1248f"),
    (
        "spec/sql/migrations/002-provider-encoding-repair.sql",
        "9f0580bd213da1ace26371c9c1c68c062e50ccab983b5c82b25019fdc2668b73",
    ),
    ("spec/sql/migrations/003-version-2.sql", "78f4c910f1f0fd80d0da0395ece2ab9681cbe351490d7af52752d95240041d80"),
    ("spec/sql/migrations/004-version-2-1.sql", "c31baa4d881d4a995912de209f902e90f4be695b5cb18e306364dc0331fa690c"),
    ("spec/sql/migrations/005-version-2-1-1.sql", "e393d69ba46a2f79cc40a34014e1fdf7da0cd8350a5d2dd151d88fe814ca2dbb"),
    ("spec/sql/migrations/006-version-2-1-2.sql", "b9e6be1fc880929aae2a585d0cd7b9b5185f48299981a4c07997df36131b7422"),
    ("spec/sql/migrations/007-version-2-1-3.sql", "384822e53105cc8eb6a5c7a27d00a107e6b50cec775db34f6467aaa63fc99397"),
    ("spec/sql/migrations/008-version-3-0-0.sql", "ec3cf1801657a964572e76ce5873063e9dcc12317273285c67af5053280b8eb9"),
    ("spec/sql/migrations/009-version-3-1-0.sql", "a7595492a02c02e29d01681a477f3c9f129bc6195ac2f350805fcdb877f6274c"),
    ("spec/sql/migrations/010-version-3-2-0.sql", "ff14a38ce613b12ccbc4e1109bfbef955d2fb90fb4d8694a079976d645bf5233"),
    ("schema/0.4.3/athleticstandard.schema.json", "9b8675c8bf69fe3bc4b9d9957bab617a10dbd665af67c17ea098415b94901c32"),
    ("schema/1.0.0/athleticstandard.schema.json", "68ebd0c8a0f6b1659d7d3df78cfcc9d9851937d38351ca182d72432d678af56e"),
    ("schema/1.0.0/export-manifest.schema.json", "22be5db19afec81fd4a2a68f1925974833ff474c245a31310f88eaa67666d236"),
    ("schema/1.0.0/measurement-series.schema.json", "b993fd4e494e576414fdfd64946588313df003be0c4e3bcc245a74e77292a502"),
    ("schema/2.0.0/athleticstandard.schema.json", "01fc267ca94fcc4c29f5676427f519da360ca3410cd75eba8dd424ac00963dc9"),
    ("schema/2.0.0/export-manifest.schema.json", "58fde42834791ead49da7a8fc1d9e46b26d2d9fea063b9f56a55b2ac31334021"),
    ("schema/2.0.0/measurement-series.schema.json", "467d8e184107024578842312477a47f7884f64dfbeb787ec9aeb5fbc381f70b8"),
    ("schema/2.1.0/athleticstandard.schema.json", "e41920ff8bed634eb5bd53031c85e7081075562e1222420add9b77a57402620b"),
    ("schema/2.1.0/export-manifest.schema.json", "2973fca078c455b6b6f600bec43e2ca09aad9d25c7ad43573b5e2fc377e89cb6"),
    ("schema/2.1.0/measurement-series.schema.json", "9668097a71b8ca4ae7431565a531ae25966f43e3ef5a924f62a977e96bf4e1b7"),
    ("schema/2.1.1/athleticstandard.schema.json", "7ea68b4a96caa64c55a08639fd8fb6f24e956c74382601fa7ef06c81202ecf5b"),
    ("schema/2.1.1/export-manifest.schema.json", "3c8c9435f6786be3b35fe69d9565e0ca296b0ef924347f3c898cac65ef8b97ac"),
    ("schema/2.1.1/measurement-series.schema.json", "69814a8d043c544077d262cd66e6b4e7536b704f5a93c232980da1646460914a"),
    ("schema/2.1.2/athleticstandard.schema.json", "6a5ba8b96a2f8146c173233f1ba76783b66de3c0d2d8649e31189025ae76116c"),
    ("schema/2.1.2/export-manifest.schema.json", "815eb3bfb1467306709095043f664cbe3c69b0cdf873aa14707ec4064d0260aa"),
    ("schema/2.1.2/measurement-series.schema.json", "d166428a39e7dbc81cd21a18be928c170f373808a4c449655d4a440d2566526f"),
    ("schema/2.1.3/athleticstandard.schema.json", "39a0a2b9613e70f08d52f324afbb7a2156d9ed9cabf8b3e0738b54bca0b12156"),
    ("schema/2.1.3/export-manifest.schema.json", "22f5028fc22529930b7ef7ceb34acf0eccdfd68fe25ac894c9a72a2f6372cb29"),
    ("schema/2.1.3/measurement-series.schema.json", "62973d5f4112f42db6674c14642c3e02c86c4cdc349703b6d75205da6889c9e1"),
    ("schema/3.0.0/athleticstandard.schema.json", "310688b5c7a85cde487bced47ff9dac980eb1dc975871bd109ae88c22317e844"),
    ("schema/3.0.0/export-manifest.schema.json", "a732de9d421d618454c4c99deac5f6dd4cf0a0f712f04d62c80350c9644a1a97"),
    ("schema/3.0.0/measurement-series.schema.json", "b1d8e12d5d2580f8e4821723954b3d277130abe5842c2cb022433d3e5ca77ecd"),
    ("schema/3.0.0/host-api.json", "bed9d8c28fd8d60e5b14ee54b3defc8dedbb2baf44eb19210897f8859b89b8a0"),
    ("schema/3.1.0/athleticstandard.schema.json", "cd673e4b59163a6903575dbad5c571fc1f06cb2ed17f64c5a7307637a6969e4d"),
    ("schema/3.1.0/export-manifest.schema.json", "9f9077e996c168c6dbdf1f749bf49555ed7cbb1d6891cdf4258e0c5a12cdf59d"),
    ("schema/3.1.0/measurement-series.schema.json", "e0e9f8a5f8b21a8b28da5478db2aab2c6c3b5cafd49fe43b892006b801044a14"),
    ("schema/3.1.0/host-api.json", "bed9d8c28fd8d60e5b14ee54b3defc8dedbb2baf44eb19210897f8859b89b8a0"),
    ("schema/3.2.0/athleticstandard.schema.json", "e92a52c248477172a2cb203cfd6ea7322d0d3e86d4a6b9da033549d0b5623ab7"),
    ("schema/3.2.0/export-manifest.schema.json", "530822e0c0b9d2c47d32d6eec782706e9ba9309ac9aba8563128914fb33191e5"),
    ("schema/3.2.0/measurement-series.schema.json", "ff0b59d3b53a9cc148989888fa8e2b1de76cbdc6401d12dbc7e3e58cc9284b1e"),
    ("schema/3.2.0/host-api.json", "abb1e6e2fc3d59f359e036eb9ac670e958e5f6e5636c68805e0da1142e9a479a"),
    ("schema/host-api/1/openapi.json", "15c96d65d3a23b28bc9a02a02259f521f01d9e2a6b80d826b8a1ab1a0fe1053a"),
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The `.json` and `.sql` files under a folder, as repository paths with `/`.
fn published_kind_files(folder: &str, out: &mut Vec<String>) {
    let mut entries: Vec<_> =
        std::fs::read_dir(repository().join(folder)).unwrap().map(|entry| entry.unwrap()).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{folder}/{name}");
        if entry.file_type().unwrap().is_dir() {
            published_kind_files(&path, out);
        } else if Path::new(&name).extension().is_some_and(|extension| extension == "json" || extension == "sql") {
            out.push(path);
        }
    }
}

#[test]
fn published_files_keep_their_bytes() {
    let mut changed = Vec::new();
    for (path, expected) in PUBLISHED {
        let bytes = std::fs::read(repository().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        let actual = sha256_hex(&bytes);
        if actual != *expected {
            changed.push(format!("{path}: pinned {expected}, now {actual}"));
        }
    }
    assert!(
        changed.is_empty(),
        "published files changed. A published file changes only by a recorded decision:\n{}",
        changed.join("\n")
    );
}

#[test]
fn every_historical_schema_and_migration_is_pinned() {
    let generated_folder = format!("schema/{ATHLETIC_STANDARD_VERSION}/");
    let current_step = format!("spec/sql/migrations/{SQL_SCHEMA_VERSION:03}-");
    let mut files = Vec::new();
    published_kind_files("schema", &mut files);
    published_kind_files("spec/sql/migrations", &mut files);
    let unpinned: Vec<&String> = files
        .iter()
        .filter(|path| !PUBLISHED.iter().any(|(pinned, _)| pinned == path))
        .filter(|path| !path.starts_with(&generated_folder) && *path != "schema/athleticstandard.schema.json")
        .filter(|path| !path.starts_with(&current_step))
        .collect();
    assert!(unpinned.is_empty(), "add these published files to PUBLISHED: {unpinned:?}");
}
