// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Instrumented` and `Traced` pass every call through to the backend they wrap, and say so in
//! their counts; `Workload` ids are unique data-file names (kills the mutants `cargo mutants` found
//! in `stats.rs`, `traced.rs` and `speed.rs`).

use persistant_blob::speed::Workload;
use persistant_blob::stats::Instrumented;
use persistant_blob::{BlobBackend, BlobError, MemoryBlob};

#[tokio::test]
async fn instrumented_names_counts_and_forwards_what_it_wraps() {
    let inner = MemoryBlob::new().with_ceiling(8);
    let w = Instrumented::new(&inner);
    assert_eq!(w.backend(), inner.backend());
    assert_eq!(w.version(), inner.version());
    assert!(!w.backend().is_empty() && !w.version().is_empty());

    w.write("a", b"1".to_vec()).await.unwrap();
    w.write("b", b"22".to_vec()).await.unwrap();
    let too_big = w.write("c", vec![0; 9]).await;
    assert!(too_big.is_err(), "over the ceiling");
    // The memory backend cannot overwrite in place: the wrapper must pass that answer on, not
    // report success.
    let refused = w.delete_erased("a").await;
    assert!(
        matches!(refused, Err(BlobError::Unsupported(_))),
        "{refused:?}"
    );
    assert_eq!(
        inner.read("a").await.unwrap(),
        Some(b"1".to_vec()),
        "nothing was erased"
    );

    let counts = w.counts();
    let write = counts["write"];
    assert_eq!((write.calls, write.ok, write.errors()), (3, 2, 1));
    assert_eq!(write.unsupported, 1, "a ceiling refusal is Unsupported");
    assert_eq!(write.backend, 0);
    let erased = counts["delete_erased"];
    assert_eq!((erased.calls, erased.ok, erased.unsupported), (1, 0, 1));
}

#[cfg(feature = "tracing")]
#[tokio::test]
async fn traced_forwards_the_answers_of_the_backend_it_wraps() {
    use persistant_blob::Traced;
    let inner = MemoryBlob::new().with_ceiling(8);
    let (backend, version) = (inner.backend().to_string(), inner.version().to_string());
    let t = Traced::new(inner);
    assert_eq!(t.backend(), backend);
    assert_eq!(t.version(), version);
    assert_eq!(t.max_value_size(), Some(8));

    assert!(
        t.create_exclusive("k", b"1".to_vec()).await.unwrap(),
        "first create wins"
    );
    assert!(
        !t.create_exclusive("k", b"2".to_vec()).await.unwrap(),
        "second loses"
    );
    t.replace_atomic("k", b"3".to_vec()).await.unwrap();
    assert_eq!(
        t.read("k").await.unwrap(),
        Some(b"3".to_vec()),
        "replace was forwarded"
    );
    t.delete("k").await.unwrap();
    assert_eq!(t.read("k").await.unwrap(), None, "delete was forwarded");
    t.write("e", b"x".to_vec()).await.unwrap();
    let refused = t.delete_erased("e").await;
    assert!(
        matches!(refused, Err(BlobError::Unsupported(_))),
        "{refused:?}"
    );
    assert_eq!(
        t.read("e").await.unwrap(),
        Some(b"x".to_vec()),
        "nothing was erased"
    );
}

#[test]
fn workload_ids_are_distinct_blob_names() {
    let ids: Vec<&str> = Workload::ALL.iter().map(|w| w.id()).collect();
    assert_eq!(ids.len(), 7);
    for id in &ids {
        assert!(id.starts_with("speed.blob."), "{id}");
        assert!(id.len() > "speed.blob.".len(), "{id}");
    }
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 7, "{ids:?}");
}
