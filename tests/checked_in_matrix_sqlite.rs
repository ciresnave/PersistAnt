// SPDX-License-Identifier: MIT OR Apache-2.0
//! The checked-in `matrix/sqlx-sqlite.tsv` parses and records every certified leaf on, except the row-lock, isolation, plaintext-at-rest and erasure leaves SQLite lacks.
#![cfg(feature = "core")]

use persistant::capability::{Config, Lookup, Matrix};

#[test]
fn the_recorded_sqlite_rows_are_all_on_and_read_by_the_gate() {
    let m = Matrix::parse(include_str!("../matrix/sqlx-sqlite.tsv"))
        .expect("the checked-in matrix parses");
    // Rows are recorded for the bundled SQLite version of this release only (0.30.0 dropped the older
    // ones: a lockfile that still resolves 3.51.3 gets no row, so the provider is unmet until the consumer
    // updates; `an_older_bundled_sqlite_gets_no_row` below pins that).
    // Each also records `kv.in_relational_transaction` and `rel.skip_locked` (off) on `sqlite` and
    // `sqlite-full`, `storage.no_plaintext_at_rest` (off) on both and on the secure profile, and
    // `rel.trigger` (on) on both, and `rel.error.not_null` (on) and `rel.error.unavailable` (off: no
    // server connection to kill) on both.
    const VERSIONS: [(&str, usize); 1] = [("3.54.1", 126)];
    for (v, per_os) in VERSIONS {
        let n = m.rows().iter().filter(|r| r.version.ends_with(v)).count();
        assert_eq!(n, 3 * per_os, "rows recorded for SQLite {v}");
    }
    assert_eq!(
        m.rows().len(),
        3 * 126,
        "no other SQLite version is recorded"
    );
    // Each operating system recorded its own share of every version: a file whose rows were all
    // attributed to one OS would pass the totals above.
    for (v, per_os) in VERSIONS {
        for os in ["linux", "windows", "macos"] {
            let n = m
                .rows()
                .iter()
                .filter(|r| r.version.ends_with(v) && r.metadata.get("os") == Some(os))
                .count();
            assert_eq!(n, per_os, "rows recorded for SQLite {v} on {os}");
        }
    }
    // Composition of 3.54.1's 378 rows (before the leaves named above): per SQLite version, three operating systems (linux, windows, macos) each recording: twenty-four kv/lock leaves on each of sqlite and sqlite-full (plus kv.bounded_call set on each), and nineteen relational leaves (thirteen contract, six migration) on each of them are certified, and storage.secure_delete once on the opt-in secure profile, and text.index once on each of them, and kv.delete_erased and text.index.erased once on each of them (off, wrong: stale in-page fragments of earlier writes stay) and once on the opt-in secure profile (on)
    for r in m.rows() {
        // kv.bounded_call is recorded per call bound: off with none configured (`call_bound=unset`),
        // on when the backend was certified through `Bounded` (`call_bound=set`).
        let bound_row = r.subject.as_str() == "kv.bounded_call";
        if bound_row {
            assert_eq!(
                r.enabled,
                r.config.get("call_bound") == Some("set"),
                "{}",
                r.note
            );
            continue;
        }
        // `kv.delete_erased` and `text.index.erased` are recorded off (wrong) on the plain and the
        // durable profile, where stale in-page fragments of earlier writes survive the erase, and on
        // the secure profile, where `secure_delete` is on for every connection.
        if matches!(r.subject.as_str(), "kv.delete_erased" | "text.index.erased") {
            assert_eq!(
                r.enabled,
                r.config.get("secure_delete") == Some("on"),
                "{} on {} {:?}: {}",
                r.subject,
                r.backend,
                r.config,
                r.note
            );
            continue;
        }
        // SQLite has no row locks and holds the write lock from `begin`: those leaves are recorded off.
        // Its files hold plaintext, so `storage.no_plaintext_at_rest` is recorded off too.
        assert_eq!(
            r.enabled,
            !matches!(
                r.subject.as_str(),
                "rel.row_lock"
                    | "rel.skip_locked"
                    | "storage.no_plaintext_at_rest"
                    | "rel.advisory_lock"
                    | "rel.error.deadlock"
                    | "rel.isolation.repeatable_read"
                    | "rel.isolation.serializable"
                    | "rel.array"
                    | "rel.catalog"
                    | "rel.error.constraint_name"
                    | "rel.error.unavailable"
                    | "rel.json"
                    | "rel.session_setting"
            ),
            "{}: {}",
            r.subject,
            r.note
        );
        // kv rows are keyed by the adapter (plain and the durable `open_durable` profile), relational
        // rows by the server itself.
        if r.subject.as_str().starts_with("rel.") {
            assert!(
                ["sqlite", "sqlite-full"].contains(&r.backend.as_str()),
                "{}",
                r.backend
            );
        } else {
            assert!(
                ["kv-on-relational:sqlite", "kv-on-relational:sqlite-full"]
                    .contains(&r.backend.as_str()),
                "{}",
                r.backend
            );
        }
        assert_eq!(r.config.get("dialect"), Some("sqlite"));
        assert!(r.metadata.get("test").is_some());
    }
    let first = &m.rows()[0];
    let actual = Config::new().with("dialect", "sqlite");
    assert_eq!(
        m.lookup(&first.subject, &first.backend, &first.version, &actual),
        Lookup::On
    );
    assert_eq!(
        m.lookup(&first.subject, &first.backend, "0.0-not-certified", &actual),
        Lookup::NoRow
    );
}

/// The promise that older bundled SQLite versions stay in the file is gone (0.30.0, Breaking): a lock that
/// resolves 3.51.3 finds no row, which the registry reports as unmet, never as a silent answer from another
/// version's evidence. The control: the recorded version is `On` for the same leaf and backend.
#[test]
fn an_older_bundled_sqlite_gets_no_row() {
    let m = Matrix::parse(include_str!("../matrix/sqlx-sqlite.tsv")).unwrap();
    let first = &m.rows()[0];
    let actual = Config::new().with("dialect", "sqlite");
    let (major_minor, _) = first.version.split_once('+').unwrap();
    let older = format!("{major_minor}+3.51.3");
    assert_eq!(
        m.lookup(&first.subject, &first.backend, &first.version, &actual),
        Lookup::On,
        "control"
    );
    assert_eq!(
        m.lookup(&first.subject, &first.backend, &older, &actual),
        Lookup::NoRow
    );
}
