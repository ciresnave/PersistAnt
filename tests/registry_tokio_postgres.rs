// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `tokio-postgres` registry id against a real PostgreSQL.
//!
//! The tests that connect need `PERSISTANT_TEST_DATABASE_URL`. Without it they print a note and
//! pass, **unless** `PERSISTANT_REQUIRE_DATABASE=1` (as the CI job that provides a server has it).

use persistant::capability::CapabilityId;
use persistant::capability::choose::Durability;
use persistant::capability::provider::ProviderNeeds;
use persistant::kv::KvBackend;
use persistant::registry::{self, AnyRel, Endpoint, OpenError, OpenOptions};
use persistant::relational::{Isolation, RelationalBackend, RelationalTx, Value};
use std::time::Duration;

const ID: &str = "tokio-postgres";
const VAR: &str = "PERSISTANT_TEST_DATABASE_URL";

fn needs(ids: &[&str], min: Durability) -> ProviderNeeds {
    ProviderNeeds::new(
        ids.iter().map(|s| CapabilityId::new(*s).unwrap()).collect(),
        min,
    )
}

fn server() -> bool {
    let present = std::env::var(VAR).is_ok();
    if !present {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but {VAR} is missing"
        );
        eprintln!("skipped: {VAR} is missing");
    }
    present
}

#[test]
fn it_is_listed_with_postgres_durability_and_without_bulk_copy() {
    let listed = |ids: &[&str]| -> Vec<&'static str> {
        registry::providers(&needs(ids, Durability::Machine))
            .map(|l| l.iter().map(|l| l.id).collect())
            .unwrap_or_default()
    };
    assert!(listed(&["kv.get", "kv.put", "rel.transaction"]).contains(&ID));
    // Control: the sqlx id has bulk copy, when this build has it.
    #[cfg(feature = "registry-postgres")]
    assert!(listed(&["rel.bulk_copy"]).contains(&"postgres"));
    assert!(!listed(&["rel.bulk_copy"]).contains(&ID));
}

#[tokio::test]
async fn it_opens_from_a_secret_url_and_runs_kv_and_sql() {
    if !server() {
        return;
    }
    let n = needs(
        &[
            "kv.get",
            "kv.put",
            "kv.delete",
            "kv.in_relational_transaction",
            "rel.transaction",
        ],
        Durability::Machine,
    );
    let h = registry::open_named(ID, &Endpoint::url_env(VAR), &n)
        .await
        .unwrap();
    assert_eq!(h.id(), ID);
    assert!(matches!(h.rel(), Some(AnyRel::TokioPostgres(_))));
    let key = format!("registry-tokio/{}", std::process::id());
    h.kv().put(&key, b"v".to_vec(), None).await.unwrap();
    assert_eq!(h.kv().get(&key).await.unwrap(), Some(b"v".to_vec()));
    let rows = h
        .rel()
        .unwrap()
        .query("SELECT $1::bigint + 1", &[Value::Int(41)])
        .await
        .unwrap();
    assert_eq!(rows[0].int(0), Some(42));
    let mut tx = h.transaction(Isolation::ReadCommitted).await.unwrap();
    tx.execute("SELECT 1", &[]).await.unwrap();
    tx.rollback().await.unwrap();
    h.kv().delete(&key).await.unwrap();
}

#[tokio::test]
async fn it_opens_with_a_call_bound() {
    if !server() {
        return;
    }
    let n = needs(&["kv.get", "kv.bounded_call"], Durability::Volatile);
    let options = OpenOptions::new().call_bound(Duration::from_secs(2));
    let h = registry::open_named_with(ID, &Endpoint::url_env(VAR), &n, &options)
        .await
        .unwrap();
    assert_eq!(h.kv().call_bound(), Some(Duration::from_secs(2)));
}

#[tokio::test]
async fn its_options_are_refused_on_another_id() {
    let options = OpenOptions::new()
        .with_tokio_postgres(persistant::tokio_postgres_driver::ConnectOptions::default());
    let e = registry::open_named_with(
        "memory",
        &Endpoint::None,
        &needs(&["kv.get"], Durability::Volatile),
        &options,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            e,
            OpenError::TokioPostgresOptionsUnsupported { id: "memory" }
        ),
        "{e:?}"
    );
}
