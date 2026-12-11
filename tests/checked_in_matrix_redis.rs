// SPDX-License-Identifier: MIT OR Apache-2.0
//! `matrix/redis-redis.tsv` and `matrix/redis-valkey.tsv` are the CI `redis` job's artifacts, unedited.
//! Every key-value leaf is on except `kv.bounded_call`, which has no call bound to record.
#![cfg(feature = "core")]

use persistant::capability::{Config, Lookup, Matrix, Reason};

#[test]
fn the_recorded_redis_and_valkey_rows_are_read_by_the_gate() {
    for (backend, text) in [
        ("redis", include_str!("../matrix/redis-redis.tsv")),
        ("valkey", include_str!("../matrix/redis-valkey.tsv")),
    ] {
        let m = Matrix::parse(text).expect("the checked-in matrix parses");
        assert_eq!(m.rows().len(), 25, "{backend}");
        for r in m.rows() {
            assert_eq!(r.backend, backend);
            if r.subject.as_str() == "kv.bounded_call" {
                assert!(!r.enabled, "{backend}: {}", r.note);
                assert_eq!(r.reason, Some(Reason::Missing));
                assert_eq!(r.config.get("call_bound"), Some("unset"));
            } else {
                assert!(r.enabled, "{backend} {}: {}", r.subject, r.note);
            }
            assert!(r.metadata.get("test").is_some());
        }
        let first = &m.rows()[0];
        let actual = Config::new();
        assert_eq!(
            m.lookup(&first.subject, &first.backend, &first.version, &actual),
            Lookup::On
        );
        assert_eq!(
            m.lookup(&first.subject, &first.backend, "0.0-not-certified", &actual),
            Lookup::NoRow
        );
    }
}
