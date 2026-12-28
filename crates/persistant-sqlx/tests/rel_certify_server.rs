// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant_relational::conformance::certify` against a real PostgreSQL and a real MySQL/MariaDB:
//! one row per leaf, each decided by running the leaf, its known-bad controls and its unconstrained
//! control. The leaves SQLite refuses (row locks, JSON, arrays, advisory locks, ...) run here.
//! Written for the mutation run of `persistant-relational`. Needs `PERSISTANT_TEST_DATABASE_URL` /
//! `PERSISTANT_TEST_MYSQL_URL`; without them a test prints a note and passes unless
//! `PERSISTANT_REQUIRE_DATABASE=1` / `PERSISTANT_REQUIRE_MYSQL=1`.

use persistant_core::Config;
use persistant_relational::RelationalBackend;
use persistant_relational::conformance::{Leaf, certify};

async fn rows<R: RelationalBackend>(db: &R) -> Vec<(&'static str, bool, String)> {
    certify(db, &Config::new(), &Config::new())
        .await
        .into_iter()
        .map(|c| (c.leaf.id(), c.row.enabled, c.row.note.clone()))
        .collect()
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn every_leaf_is_decided_on_postgres() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
        return;
    };
    let db = persistant_sqlx::PgBackend::connect(&url).await.unwrap();
    let rows = rows(&db).await;
    assert_eq!(rows.len(), Leaf::ALL.len());
    for (id, on, note) in rows {
        assert!(on, "PostgreSQL 17, {id}: {note}");
    }
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn every_leaf_is_decided_on_mysql() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return;
    };
    let db = persistant_sqlx::MysqlBackend::connect(&url).await.unwrap();
    let rows = rows(&db).await;
    assert_eq!(rows.len(), Leaf::ALL.len());
    // MariaDB 11.4 lacks these six; every other leaf runs and passes.
    const OFF: [&str; 6] = [
        "rel.advisory_lock",
        "rel.unique_index.partial",
        "rel.unique_index.expression",
        "rel.session_setting",
        "rel.array",
        "rel.error.constraint_name",
    ];
    if std::env::var("PERSISTANT_TEST_MYSQL_FLAVOR").as_deref() == Ok("mariadb") {
        for (id, on, note) in rows {
            assert_eq!(on, !OFF.contains(&id), "MariaDB 11.4, {id}: {note}");
        }
    }
}
