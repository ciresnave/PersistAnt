// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Handle::transaction`: the program's own rows and its keys commit or roll back together, through
//! the registry, plain and bounded.
#![cfg(feature = "registry-sqlite")]

use persistant::capability::CapabilityId;
use persistant::capability::choose::Durability;
use persistant::capability::provider::ProviderNeeds;
use persistant::kv::{KvBackend, KvTransaction};
use persistant::registry::{self, Endpoint, OpenError, OpenOptions};
use persistant::relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use std::path::PathBuf;
use std::time::Duration;

const ID: &str = "kv.in_relational_transaction";

fn needs(extra: &[&str]) -> ProviderNeeds {
    let mut v = vec!["kv.get", "kv.put"];
    v.extend(extra);
    ProviderNeeds::new(
        v.into_iter()
            .map(|s| CapabilityId::new(s).unwrap())
            .collect(),
        Durability::Volatile,
    )
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("persistant-regtx-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn a_row_and_a_key_commit_or_roll_back_together() {
    for name in ["sqlite", "sqlite-full"] {
        for bounded in [false, true] {
            let d = dir(&format!("{name}-{bounded}"));
            let (extra, options): (&[&str], _) = if bounded {
                (
                    &[ID, "rel.transaction", "kv.bounded_call"],
                    OpenOptions::new().call_bound(Duration::from_secs(5)),
                )
            } else {
                (&[ID, "rel.transaction"], OpenOptions::new())
            };
            let h = registry::open_named_with(
                name,
                &Endpoint::Path(d.join("db")),
                &needs(extra),
                &options,
            )
            .await
            .unwrap();
            let rel = h.rel().unwrap();
            rel.execute("CREATE TABLE users (id INTEGER PRIMARY KEY)", &[])
                .await
                .unwrap();
            for (id, commit) in [(1, false), (2, true)] {
                let mut tx = h.transaction(Isolation::ReadCommitted).await.unwrap();
                tx.execute("INSERT INTO users VALUES (?1)", &[Value::Int(id)])
                    .await
                    .unwrap();
                tx.put("session", vec![7], None).await.unwrap();
                assert_eq!(tx.get("session").await.unwrap(), Some(vec![7]));
                assert_eq!(h.kv().get("session").await.unwrap(), None, "from outside");
                if commit {
                    tx.commit().await.unwrap();
                } else {
                    tx.rollback().await.unwrap();
                }
                let rows = rel.query("SELECT id FROM users", &[]).await.unwrap();
                assert_eq!(rows.len(), usize::from(commit), "{name} {bounded}");
                assert_eq!(
                    h.kv().get("session").await.unwrap().is_some(),
                    commit,
                    "{name} {bounded}"
                );
            }
            drop(h);
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[tokio::test]
async fn a_handle_that_did_not_ask_has_no_transaction() {
    let d = dir("unasked");
    let h = registry::open_named("sqlite", &Endpoint::Path(d.join("db")), &needs(&[]))
        .await
        .unwrap();
    let got = h.transaction(Isolation::ReadCommitted).await;
    assert!(matches!(got, Err(RelError::Unsupported(_))), "{got:?}");
    drop(got);
    drop(h);
    let _ = std::fs::remove_dir_all(d);
}

#[tokio::test]
async fn a_provider_that_is_not_sql_is_refused_at_open() {
    let got = registry::open_named("memory", &Endpoint::None, &needs(&[ID])).await;
    assert!(matches!(got, Err(OpenError::Unmet(_))), "{got:?}");
}
