// SPDX-License-Identifier: MIT OR Apache-2.0
//! `require_dialect` against the version string a real server reports.
#![cfg(feature = "sqlite")]

use persistant_relational::{Dialect, RelError, require_dialect};

#[tokio::test]
async fn the_bundled_sqlite_meets_its_own_dialect_and_no_other() {
    let path = std::env::temp_dir().join(format!("persistant-require-{}.db", std::process::id()));
    let db = persistant_sqlx::SqliteBackend::open(&path)
        .await
        .expect("open");
    assert_eq!(require_dialect(&db, &Dialect::Sqlite, &[3, 35]), Ok(()));
    for (dialect, min) in [(Dialect::Sqlite, &[4][..]), (Dialect::Postgres, &[][..])] {
        assert!(matches!(
            require_dialect(&db, &dialect, min),
            Err(RelError::Unsupported(_))
        ));
    }
    drop(db);
    let _ = std::fs::remove_file(&path);
}
