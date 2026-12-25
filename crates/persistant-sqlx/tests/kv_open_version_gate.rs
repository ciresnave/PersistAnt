// SPDX-License-Identifier: MIT OR Apache-2.0
//! `KvOnRelational::open` on SQLite refuses a library older than 3.42 (the clock it stores expiry
//! against is `unixepoch('now', 'subsec')`, which older versions lack: every expiry would be
//! wrong, silently). A real SQLite is wrapped so that only its reported version changes.
#![cfg(feature = "sqlite")]

use persistant_kv::{KvError, KvOnRelational};
use persistant_relational::{Dialect, Isolation, RelError, RelationalBackend, Row, Value};
use persistant_sqlx::SqliteBackend;

struct Forged {
    inner: SqliteBackend,
    version: String,
}

impl RelationalBackend for Forged {
    type Tx<'a> = <SqliteBackend as RelationalBackend>::Tx<'a>;

    fn backend(&self) -> &str {
        self.inner.backend()
    }
    fn version(&self) -> &str {
        &self.version
    }
    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }
    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        self.inner.execute(sql, params).await
    }
    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        self.inner.query(sql, params).await
    }
    async fn begin(&self, isolation: Isolation) -> Result<Self::Tx<'_>, RelError> {
        self.inner.begin(isolation).await
    }
}

async fn open_as(version: &str) -> Result<(), KvError> {
    let dir = std::env::temp_dir().join(format!(
        "persistant-vgate-{}-{}",
        std::process::id(),
        version.replace(['.', ' '], "_")
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let inner = SqliteBackend::open(dir.join("v.db")).await.expect("open");
    let db = Forged {
        inner,
        version: version.to_string(),
    };
    let r = KvOnRelational::open(db).await.map(|_| ());
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[tokio::test]
async fn a_sqlite_older_than_3_42_is_refused_and_a_newer_one_is_not() {
    for old in ["3.41.9", "3.0.0", "2.99.99", "3", "", "not a version"] {
        match open_as(old).await {
            Err(KvError::Unsupported(m)) => {
                assert!(m.contains("3.42"), "{old:?}: {m}");
                assert!(m.contains(old) || old.is_empty(), "{old:?}: {m}");
            }
            other => panic!("{old:?} must be refused, got {other:?}"),
        }
    }
    for fine in ["3.42.0", "3.42", "3.50", "3.51.2", "4.0.0", "10.1"] {
        open_as(fine)
            .await
            .unwrap_or_else(|e| panic!("{fine:?} must be accepted: {e}"));
    }
}
