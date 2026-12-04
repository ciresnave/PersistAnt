// SPDX-License-Identifier: MIT OR Apache-2.0
//! The probe behind the SQLite `storage.no_plaintext_at_rest` rows, shared by `matrix_sqlite` and
//! `tests/sqlite_plaintext_at_rest.rs`. Only the raw bytes are searched: a layer that split,
//! compressed or encoded a value would not be seen, and neither would the page file or swap.

use persistant_core::{CapabilityId, Config, Controls, Reason, Row, Verdict};
use persistant_relational::{Isolation, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::SqliteBackend;
use std::collections::BTreeSet;
use std::path::Path;

pub const CANARY: &[u8] = b"CANARY-4d19b7e0-not-a-secret";

#[derive(Debug, Clone, Copy)]
pub enum Profile {
    Plain,
    Durable,
    Secure,
}

/// Which kinds of file (`db`, `-journal`, `-wal`, `-shm`) were read, held the canary, or could not
/// be read. An unreadable file is never counted as clean.
#[derive(Debug, Default)]
pub struct Found {
    pub seen: BTreeSet<String>,
    pub holding: BTreeSet<String>,
    pub unreadable: BTreeSet<String>,
}

/// Read every file in `dir`, which holds one database named `kv.sqlite` and its side files.
pub fn scan(dir: &Path) -> Found {
    let mut found = Found::default();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = match name.strip_prefix("kv.sqlite") {
            Some("") => "db".to_string(),
            Some(suffix) => suffix.to_string(),
            None => name,
        };
        match std::fs::read(entry.path()) {
            Ok(bytes) => {
                if bytes.windows(CANARY.len()).any(|w| w == CANARY) {
                    found.holding.insert(kind.clone());
                }
                found.seen.insert(kind);
            }
            Err(_) => {
                found.unreadable.insert(kind);
            }
        }
    }
    found
}

/// Put the canary in the database file, again in the log (WAL), and scan while a transaction that
/// overwrites it is open (so the rollback journal holds the old page).
pub async fn trial(profile: Profile) -> Found {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("kv.sqlite");
    let db = match profile {
        Profile::Plain => SqliteBackend::open(&path).await,
        Profile::Durable => SqliteBackend::open_durable(&path).await,
        Profile::Secure => SqliteBackend::open_secure(&path).await,
    }
    .expect("open");
    let canary = [Value::Bytes(CANARY.to_vec())];
    let insert = "INSERT INTO probe (v) VALUES (?)";
    db.execute("CREATE TABLE probe (v BLOB)", &[])
        .await
        .expect("create");
    db.execute(insert, &canary).await.expect("insert");
    // Moves the WAL into the database file; does nothing under a rollback journal.
    db.query("PRAGMA wal_checkpoint(TRUNCATE)", &[])
        .await
        .expect("checkpoint");
    db.execute(insert, &canary).await.expect("insert again");
    let mut tx = db.begin(Isolation::Serializable).await.expect("begin");
    tx.execute("UPDATE probe SET v = x'00'", &[])
        .await
        .expect("update");
    let found = scan(dir.path());
    tx.rollback().await.expect("rollback");
    found
}

/// Whether the scanner finds the canary in a plain file and not in a masked one.
fn scanner_holds() -> bool {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("kv.sqlite"), CANARY).expect("write plain");
    let masked: Vec<u8> = CANARY.iter().map(|b| b ^ 0x5a).collect();
    std::fs::write(dir.path().join("kv.sqlite-wal"), masked).expect("write masked");
    let got = scan(dir.path());
    got.seen.len() == 2 && got.holding.len() == 1 && got.holding.contains("db")
}

/// One matrix row. `Exact` only when every file was read, none held the canary and the scanner's
/// controls held; found raw is `Missing` (a plaintext store, not a bug). `-shm` is left out of the
/// note: whether it can be read while the database is open differs by operating system.
pub async fn row(
    profile: Profile,
    backend: &str,
    version: &str,
    config: Config,
    env: &Config,
) -> Row {
    let held = scanner_holds();
    let controls = Controls {
        positive_passed: held,
        known_bad_failed: held,
    };
    let found = trial(profile).await;
    let clean = found.holding.is_empty() && found.unreadable.is_empty() && !found.seen.is_empty();
    let verdict = if clean {
        Verdict::Exact
    } else {
        Verdict::Missing
    };
    let id = CapabilityId::new("storage.no_plaintext_at_rest").expect("valid id");
    let metadata = env
        .clone()
        .with("test", "plaintext_probe::storage.no_plaintext_at_rest")
        .with("controls", if held { "held" } else { "failed" });
    let holding: Vec<&str> = found.holding.iter().map(String::as_str).collect();
    match verdict.into_row(
        id.clone(),
        backend,
        version,
        config.clone(),
        metadata.clone(),
        controls,
    ) {
        Ok(mut row) => {
            if !holding.is_empty() {
                row.note = format!("canary found raw in: {}", holding.join(", "));
            }
            row
        }
        Err(_) => Row {
            subject_kind: "capability".to_string(),
            subject: id,
            backend: backend.to_string(),
            version: version.to_string(),
            config,
            enabled: false,
            reason: Some(Reason::Untested),
            metadata,
            note: format!("controls did not hold: {controls:?}"),
            extra: Default::default(),
        },
    }
}
