// SPDX-License-Identifier: MIT OR Apache-2.0
//! `kv.in_relational_transaction` over a real SQLite file.
#![cfg(feature = "sqlite")]

use persistant_core::Config;
use persistant_kv::stats::Instrumented;
use persistant_kv::{
    Faulty, KvBackend, KvError, KvOnRelational, KvTransaction, KvTxError, MemoryKv, tx_conformance,
};
use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::SqliteBackend;

async fn open(tag: &str) -> (KvOnRelational<SqliteBackend>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("persistant-intx-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    let db = SqliteBackend::open(dir.join("kv.sqlite"))
        .await
        .expect("open");
    (KvOnRelational::open(db).await.expect("open kv"), dir)
}

#[tokio::test]
async fn the_leaf_is_on() {
    let (kv, dir) = open("leaf").await;
    let row = tx_conformance::certify(&kv, &Config::new(), &Config::new()).await;
    assert!(row.enabled, "{:?} {}", row.reason, row.note);
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}

/// The leaf starts by deleting the keys it creates, so a value left there by an earlier run must not
/// matter (mutation survivor tx_conformance.rs:179, `outside_delete` doing nothing).
#[tokio::test]
async fn the_leaf_clears_keys_an_earlier_run_left_behind() {
    let (kv, dir) = open("stale").await;
    for name in ["new", "claimed"] {
        kv.put(
            &format!("persistant-conformance/kv.in_relational_transaction/{name}"),
            b"stale".to_vec(),
            None,
        )
        .await
        .expect("seed a stale key");
    }
    let row = tx_conformance::certify(&kv, &Config::new(), &Config::new()).await;
    assert!(row.enabled, "{:?} {}", row.reason, row.note);
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}

/// The need the capability is for: the program's own row and a key commit, or not, together.
#[tokio::test]
async fn a_key_and_the_programs_own_row_commit_or_roll_back_together() {
    let (kv, dir) = open("row").await;
    let db = kv.backend_handle();
    db.execute("CREATE TABLE tokens (id INTEGER PRIMARY KEY)", &[])
        .await
        .expect("create");
    for (id, commit) in [(1, false), (2, true)] {
        let mut tx = db.begin(Isolation::ReadCommitted).await.expect("begin");
        tx.execute("INSERT INTO tokens VALUES (?1)", &[Value::Int(id)])
            .await
            .expect("insert");
        kv.put_in(&mut tx, "token", vec![b'a'], None)
            .await
            .expect("put_in");
        if commit {
            tx.commit().await.expect("commit");
        } else {
            tx.rollback().await.expect("rollback");
        }
        let rows = db.query("SELECT id FROM tokens", &[]).await.expect("query");
        assert_eq!(rows.len(), usize::from(commit));
        assert_eq!(kv.get("token").await.expect("get").is_some(), commit);
    }
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}

/// Code written against the trait runs unchanged behind each wrapper, and the wrapper's faults and
/// counts apply inside the transaction.
#[tokio::test]
async fn the_wrappers_sit_in_front_of_a_transaction() {
    async fn two_puts<T: KvTransaction>(kv: &mut T) -> (Result<(), KvTxError>, bool) {
        kv.put("a", vec![1], None).await.expect("first put");
        let second = kv.put("b", vec![2], None).await;
        (second, kv.get("b").await.expect("get").is_some())
    }

    let (kv, dir) = open("wrap").await;
    let injected = KvError::Backend("injected".to_string());
    for (after_effect, written) in [(false, false), (true, true)] {
        let base = MemoryKv::new();
        let faulty = if after_effect {
            Faulty::new(base).interrupt_nth(Some("put"), 2, injected.clone())
        } else {
            Faulty::new(base).fail_nth(Some("put"), 2, injected.clone())
        };
        let counted_store = MemoryKv::new();
        let counted = Instrumented::new(&counted_store);
        let mut tx = kv
            .backend_handle()
            .begin(Isolation::ReadCommitted)
            .await
            .expect("begin");
        let (second, present) =
            two_puts(&mut counted.wrap_tx(faulty.wrap_tx(kv.within(&mut tx)))).await;
        assert!(
            matches!(&second, Err(KvTxError::Kv(e)) if *e == injected),
            "{second:?}"
        );
        assert_eq!(present, written);
        assert_eq!(faulty.calls("put"), 2);
        let counts = counted.counts();
        assert_eq!(
            (counts["put"].calls, counts["put"].ok, counts["put"].backend),
            (2, 1, 1)
        );
        assert_eq!(counts["get"].ok, 1);
        tx.rollback().await.expect("rollback");
        assert_eq!(kv.get("a").await.expect("get"), None);
    }
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_a_deadlock_or_serialisation_victim_is_retryable() {
    assert!(KvTxError::Rel(RelError::Deadlock).is_retryable());
    assert!(KvTxError::Rel(RelError::Serialization).is_retryable());
    assert!(!KvTxError::Rel(RelError::Unsupported("x".to_string())).is_retryable());
    assert!(!KvTxError::Kv(KvError::Backend("x".to_string())).is_retryable());
}

#[tokio::test]
async fn a_bound_transaction_names_its_backend_and_prints_without_its_contents() {
    let (kv, dir) = open("tx-name").await;
    let db = kv.backend_handle();
    let mut tx = db.begin(Isolation::ReadCommitted).await.expect("begin");
    let bound = kv.within(&mut tx);
    // The name is the store's own (not empty, not a placeholder), and `Debug` shows the type only.
    let name = KvTransaction::backend(&bound).to_string();
    assert!(!name.is_empty());
    assert_eq!(name, KvBackend::backend(&kv));
    assert_eq!(format!("{bound:?}"), "KvTx { .. }");
    tx.rollback().await.expect("rollback");
    drop(kv);
    let _ = std::fs::remove_dir_all(dir);
}
