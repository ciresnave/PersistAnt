// SPDX-License-Identifier: MIT OR Apache-2.0
//! ROADMAP row 47: batch locking on PostgreSQL (`bench/pg-store-lock-design.md`).
//!
//! The pair that makes removal of the global lock SAFE and USEFUL: same-key and overlapping-key workers
//! lose no update and never deadlock (safe), and a batch on other keys is not held up by a held lock (useful).
//! The benchmark in `bench/pg-store-lock-variant.txt` (in the next PR) priced the lock with workers on DIFFERENT keys; it
//! could not show safety, these tests are what do.
//!
//! Needs `PERSISTANT_TEST_DATABASE_URL`; without it they print a note and pass unless
//! `PERSISTANT_REQUIRE_DATABASE=1` (as `kv_on_postgres.rs`).

use persistant_sqlx::PgBackend;

include!("common/batch_stripes.rs");

async fn store() -> Option<persistant_kv::KvOnRelational<PgBackend>> {
    match std::env::var("PERSISTANT_TEST_DATABASE_URL") {
        Ok(url) => {
            let db = PgBackend::connect(&url).await.expect("connect");
            Some(persistant_kv::KvOnRelational::open(db).await.expect("open"))
        }
        Err(_) => {
            assert!(
                std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
                "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
            );
            eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
            None
        }
    }
}

/// Known answers, so two processes (and two versions) agree which stripe guards a key.
#[test]
fn stripe_is_a_fixed_hash_in_range() {
    assert_eq!(
        batch_stripe(""),
        1 + (0xcbf2_9ce4_8422_2325_u64 % 256) as i64
    );
    for k in ["a", "tok:tok-1", "tokacc:access-000001", "ünï"] {
        let s = batch_stripe(k);
        assert!((1..=256).contains(&s), "{k} -> {s}");
        assert_eq!(s, batch_stripe(k));
    }
    // FNV-1a 64 of "a" is af63dc4c8601ec8c.
    assert_eq!(
        batch_stripe("a"),
        1 + (0xaf63_dc4c_8601_ec8c_u64 % 256) as i64
    );
}
