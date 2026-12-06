// SPDX-License-Identifier: MIT OR Apache-2.0
//! `storage.no_plaintext_at_rest` for SQLite files (ROADMAP row 25): a canary written through the
//! layer is searched for in the database, the rollback journal, the WAL and the `-shm` file, while a
//! transaction is open so that they exist. SQLite stores what it is given, so it is found; the test
//! pins *where*, so a probe that stops looking at one of the files goes red.
//!
//! Mutation: take the open transaction out of the probe (no `-journal` is read) and this fails.
#![cfg(feature = "sqlite")]

#[path = "../examples/plaintext_probe/mod.rs"]
#[allow(dead_code)] // `row` is the matrix generator's
mod probe;

use probe::{CANARY, Profile, scan, trial};

#[test]
fn the_scanner_finds_a_plain_canary_and_not_a_masked_one() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kv.sqlite"), CANARY).unwrap();
    let masked: Vec<u8> = CANARY.iter().map(|b| b ^ 0x5a).collect();
    std::fs::write(dir.path().join("kv.sqlite-wal"), masked).unwrap();
    let got = scan(dir.path());
    assert_eq!(got.holding.into_iter().collect::<Vec<_>>(), ["db"]);
    assert_eq!(got.seen.into_iter().collect::<Vec<_>>(), ["-wal", "db"]);
    assert!(got.unreadable.is_empty());
}

#[tokio::test]
async fn sqlite_keeps_the_canary_in_the_database_and_in_its_journal_or_wal() {
    for (profile, log) in [
        (Profile::Plain, "-journal"),
        (Profile::Durable, "-wal"),
        (Profile::Secure, "-journal"),
    ] {
        let got = trial(profile).await;
        let holding: Vec<_> = got.holding.iter().map(String::as_str).collect();
        assert_eq!(holding, [log, "db"], "{profile:?}: {got:?}");
        // The `-shm` index holds no values. It may be unreadable while the pool holds it (Windows).
        if matches!(profile, Profile::Durable) {
            assert!(
                got.seen.contains("-shm") || got.unreadable.contains("-shm"),
                "{got:?}"
            );
        }
    }
}
