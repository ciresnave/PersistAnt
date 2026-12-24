// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stage 2 of backend benchmarking: **precision and per-operation statistics**. No timing (that is
//! stage 3) and no ranking.
//!
//! [`measure`] runs each leaf's test `runs` times, one attempt each (no retry: [`certify`] retries
//! the real-time leaves so a stalled machine cannot turn a correct backend off; a precision figure
//! must not hide the stall), and reports how often it passed, how often the backend broke the
//! contract and how often it errored, with the first failure's text. [`Instrumented`] counts, per
//! operation, the calls and the errors by kind that the backend produced while a test ran on it.
//!
//! A leaf that passed `runs` of `runs` is **exact**; anything less is a fraction with a count, never
//! rounded to a pass. The contract (stage 1) still decides eligibility: a backend with a failing run
//! is excluded however high its fraction.
//!
//! [`certify`]: crate::conformance::certify

use crate::conformance::{Failure, Leaf, run_leaf_once};
use crate::kv_tx::Around;
use crate::{BatchOp, KeyPage, KvBackend, KvError, KvTransaction, KvTxError, ValuePage, WrappedTx};
use persistant_relational::RelError;
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

/// What one operation did while a test ran: calls, successes and errors by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpCount {
    /// Times it was called.
    pub calls: u64,
    /// Times it returned `Ok`.
    pub ok: u64,
    /// `KvError::Backend` results.
    pub backend: u64,
    /// `KvError::Unsupported` results.
    pub unsupported: u64,
    /// `KvError::Corrupt` results.
    pub corrupt: u64,
    /// `KvError::TimedOut` results.
    pub timed_out: u64,
}

impl OpCount {
    /// Every error, whatever its kind.
    pub fn errors(&self) -> u64 {
        self.backend + self.unsupported + self.corrupt + self.timed_out
    }
}

/// A [`KvBackend`] that counts what the wrapped backend does, per operation. It changes nothing.
#[derive(Debug)]
pub struct Instrumented<'a, K> {
    inner: &'a K,
    counts: Mutex<BTreeMap<&'static str, OpCount>>,
}

impl<'a, K: KvBackend> Instrumented<'a, K> {
    /// Wrap `inner`.
    pub fn new(inner: &'a K) -> Self {
        Instrumented {
            inner,
            counts: Mutex::new(BTreeMap::new()),
        }
    }

    /// The counts so far, by operation name (`get`, `put`, `batch`, ...).
    pub fn counts(&self) -> BTreeMap<&'static str, OpCount> {
        self.counts.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// `tx` counted into the same counts as the operations outside a transaction, under the same
    /// operation names. A [`KvTxError::Rel`] counts as `unsupported`, `timed_out` or otherwise
    /// `backend`.
    pub fn wrap_tx<T: KvTransaction>(&self, tx: T) -> WrappedTx<'_, Self, T> {
        WrappedTx::new(self, tx)
    }

    fn note<T>(&self, op: &'static str, r: Result<T, KvError>) -> Result<T, KvError> {
        if let Ok(mut c) = self.counts.lock() {
            let e = c.entry(op).or_default();
            e.calls += 1;
            match &r {
                Ok(_) => e.ok += 1,
                Err(KvError::Backend(_)) => e.backend += 1,
                Err(KvError::Unsupported(_)) => e.unsupported += 1,
                Err(KvError::Corrupt(_)) => e.corrupt += 1,
                Err(KvError::TimedOut(_)) => e.timed_out += 1,
            }
        }
        r
    }
}

impl<K: KvBackend> Around for Instrumented<'_, K> {
    async fn around<T: Send>(
        &self,
        _backend: &str,
        op: &'static str,
        _capability: &'static str,
        call: impl Future<Output = Result<T, KvTxError>> + Send,
    ) -> Result<T, KvTxError> {
        let r = call.await;
        if let Ok(mut c) = self.counts.lock() {
            let e = c.entry(op).or_default();
            e.calls += 1;
            match &r {
                Ok(_) => e.ok += 1,
                Err(KvTxError::Kv(KvError::Unsupported(_)))
                | Err(KvTxError::Rel(RelError::Unsupported(_))) => e.unsupported += 1,
                Err(KvTxError::Kv(KvError::Corrupt(_))) => e.corrupt += 1,
                Err(KvTxError::Kv(KvError::TimedOut(_)))
                | Err(KvTxError::Rel(RelError::Timeout { .. })) => e.timed_out += 1,
                Err(_) => e.backend += 1,
            }
        }
        r
    }
}

impl<K: KvBackend> KvBackend for Instrumented<'_, K> {
    fn backend(&self) -> &str {
        self.inner.backend()
    }

    fn version(&self) -> &str {
        self.inner.version()
    }

    fn call_bound(&self) -> Option<Duration> {
        self.inner.call_bound()
    }

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        self.note("get", self.inner.get(key).await)
    }

    async fn put(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), KvError> {
        self.note("put", self.inner.put(key, value, ttl).await)
    }

    async fn delete(&self, key: &str) -> Result<(), KvError> {
        self.note("delete", self.inner.delete(key).await)
    }

    async fn delete_erased(&self, key: &str) -> Result<(), KvError> {
        self.note("delete_erased", self.inner.delete_erased(key).await)
    }

    async fn put_if_absent(
        &self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        self.note(
            "put_if_absent",
            self.inner.put_if_absent(key, value, ttl).await,
        )
    }

    async fn prefix_list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        self.note(
            "prefix_list",
            self.inner.prefix_list(prefix, after, limit).await,
        )
    }

    async fn ordered_scan(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        self.note(
            "ordered_scan",
            self.inner.ordered_scan(prefix, after, limit).await,
        )
    }

    async fn compare_and_swap(
        &self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        self.note(
            "compare_and_swap",
            self.inner.compare_and_swap(key, expected, new, ttl).await,
        )
    }

    async fn compare_and_delete(&self, key: &str, expected: &[u8]) -> Result<bool, KvError> {
        self.note(
            "compare_and_delete",
            self.inner.compare_and_delete(key, expected).await,
        )
    }

    async fn count(&self, prefix: &str) -> Result<u64, KvError> {
        self.note("count", self.inner.count(prefix).await)
    }

    async fn take(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        self.note("take", self.inner.take(key).await)
    }

    async fn ttl_remaining(&self, key: &str) -> Result<Option<Duration>, KvError> {
        self.note("ttl_remaining", self.inner.ttl_remaining(key).await)
    }

    async fn purge_expired(&self) -> Result<u64, KvError> {
        self.note("purge_expired", self.inner.purge_expired().await)
    }

    async fn batch(&self, ops: &[BatchOp]) -> Result<bool, KvError> {
        self.note("batch", self.inner.batch(ops).await)
    }

    async fn ordered_scan_values(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvError> {
        self.note(
            "ordered_scan_values",
            self.inner.ordered_scan_values(prefix, after, limit).await,
        )
    }
}

/// The result of running one leaf's test `runs` times on a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafStats {
    /// The leaf.
    pub leaf: Leaf,
    /// Times the test ran.
    pub runs: u32,
    /// Runs that passed.
    pub passed: u32,
    /// Runs where the backend returned something the contract forbids.
    pub wrong: u32,
    /// Runs where the backend errored (including `Unsupported`) before the test could decide.
    pub errored: u32,
    /// The first failing run's text, if any.
    pub first_failure: Option<String>,
    /// What each operation did across all the runs.
    pub ops: BTreeMap<&'static str, OpCount>,
}

impl LeafStats {
    /// `true` only if every run passed. One failure in a thousand is not exact.
    pub fn is_exact(&self) -> bool {
        self.runs > 0 && self.passed == self.runs
    }

    /// Passed runs over runs, `0.0` for no runs. A figure for reading; use
    /// [`is_exact`](Self::is_exact) to decide.
    pub fn precision(&self) -> f64 {
        if self.runs == 0 {
            0.0
        } else {
            f64::from(self.passed) / f64::from(self.runs)
        }
    }
}

/// Run each leaf's test `runs` times on `target` (one attempt per run) and count.
pub async fn measure<K: KvBackend>(target: &K, leaves: &[Leaf], runs: u32) -> Vec<LeafStats> {
    let mut out = Vec::with_capacity(leaves.len());
    for leaf in leaves.iter().copied() {
        let counted = Instrumented::new(target);
        let (mut passed, mut wrong, mut errored) = (0, 0, 0);
        let mut first_failure = None;
        for _ in 0..runs {
            match run_leaf_once(leaf, &counted).await {
                Ok(()) => passed += 1,
                Err(Failure::Wrong(m)) => {
                    wrong += 1;
                    first_failure.get_or_insert(m);
                }
                Err(Failure::Backend(e)) => {
                    errored += 1;
                    first_failure.get_or_insert(e.to_string());
                }
            }
        }
        out.push(LeafStats {
            leaf,
            runs,
            passed,
            wrong,
            errored,
            first_failure,
            ops: counted.counts(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Defect, KvOnBlob, MemoryKv};
    use persistant_blob::MemoryBlob;

    #[tokio::test]
    async fn a_correct_backend_is_exact_on_every_run_and_the_counts_add_up() {
        let s = measure(&MemoryKv::new(), &[Leaf::Get, Leaf::PutIfAbsent], 3).await;
        for l in &s {
            assert!(l.is_exact(), "{:?}", l);
            assert_eq!(l.precision(), 1.0);
            assert_eq!((l.wrong, l.errored), (0, 0));
        }
        let pia = &s[1].ops["put_if_absent"];
        assert_eq!(pia.calls, pia.ok + pia.errors());
        assert!(pia.calls >= 3, "the test calls it on every run");
    }

    #[tokio::test]
    async fn a_defect_is_counted_as_wrong_not_rounded_to_a_pass() {
        let kv = MemoryKv::with_defect(Defect::DeleteIsIgnored);
        let s = measure(&kv, &[Leaf::Delete], 4).await;
        assert_eq!((s[0].passed, s[0].wrong, s[0].errored), (0, 4, 0));
        assert!(!s[0].is_exact());
        assert!(s[0].first_failure.is_some());
    }

    #[tokio::test]
    async fn an_unsupported_operation_is_counted_as_an_error_by_kind() {
        let kv = KvOnBlob::new(MemoryBlob::new());
        let s = measure(&kv, &[Leaf::BatchRollback], 2).await;
        assert_eq!((s[0].passed, s[0].errored), (0, 2));
        let batch = &s[0].ops["batch"];
        assert!(batch.unsupported >= 2, "{batch:?}");
        assert_eq!((batch.backend, batch.corrupt), (0, 0));
    }

    #[tokio::test]
    async fn zero_runs_is_not_exact() {
        let s = measure(&MemoryKv::new(), &[Leaf::Get], 0).await;
        assert!(!s[0].is_exact());
        assert_eq!(s[0].precision(), 0.0);
    }
}

/// Test support for the wrapper backends (`Instrumented`, `Faulty`, `Traced`): every operation, with
/// answers that a constant could not give, run on an empty wrapper around an empty `MemoryKv`.
#[cfg(test)]
pub(crate) mod passthrough {
    use crate::{BatchOp, KvBackend, KvError};
    use std::time::Duration;

    pub(crate) async fn check<K: KvBackend>(kv: &K, name: &str, version: &str) {
        assert_eq!(kv.backend(), name);
        assert!(!kv.backend().is_empty());
        assert_eq!(kv.version(), version);
        kv.put("a", b"1".to_vec(), None).await.unwrap();
        kv.put("b", b"2".to_vec(), Some(Duration::from_secs(60)))
            .await
            .unwrap();
        assert!(!kv.put_if_absent("a", b"x".to_vec(), None).await.unwrap());
        assert!(kv.put_if_absent("p", b"y".to_vec(), None).await.unwrap());
        assert!(
            kv.compare_and_swap("a", b"1", b"9".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(
            !kv.compare_and_swap("a", b"1", b"8".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(!kv.compare_and_delete("a", b"1").await.unwrap());
        assert!(kv.compare_and_delete("a", b"9").await.unwrap());
        assert_eq!(kv.get("a").await.unwrap(), None);
        assert_eq!(kv.count("").await.unwrap(), 2);
        kv.put("c", b"3".to_vec(), None).await.unwrap();
        assert_eq!(kv.count("").await.unwrap(), 3);
        assert_eq!(kv.take("c").await.unwrap(), Some(b"3".to_vec()));
        assert_eq!(kv.take("c").await.unwrap(), None);
        kv.delete("p").await.unwrap();
        assert_eq!(kv.get("p").await.unwrap(), None);
        assert_eq!(kv.ttl_remaining("c").await.unwrap(), None);
        let left = kv.ttl_remaining("b").await.unwrap().expect("has a ttl");
        assert!(left > Duration::from_secs(30) && left <= Duration::from_secs(60));
        assert_eq!(kv.purge_expired().await.unwrap(), 0);
        kv.put("e", b"5".to_vec(), Some(Duration::from_millis(20)))
            .await
            .unwrap();
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(kv.purge_expired().await.unwrap(), 1);
        assert!(
            kv.batch(&[
                BatchOp::require("n", None),
                BatchOp::put("n", b"6".to_vec())
            ])
            .await
            .unwrap()
        );
        assert!(
            !kv.batch(&[
                BatchOp::require("n", None),
                BatchOp::put("n", b"7".to_vec())
            ])
            .await
            .unwrap()
        );
        assert_eq!(kv.get("n").await.unwrap(), Some(b"6".to_vec()));
        assert!(matches!(
            kv.delete_erased("b").await,
            Err(KvError::Unsupported(_))
        ));
        assert_eq!(kv.get("b").await.unwrap(), Some(b"2".to_vec()));
    }
}

#[cfg(test)]
mod mutation_survivor_tests {
    use super::*;
    use crate::{KvTxError, MemoryKv};

    #[test]
    fn errors_adds_all_four_kinds() {
        let c = OpCount {
            calls: 100,
            ok: 50,
            backend: 1,
            unsupported: 2,
            corrupt: 4,
            timed_out: 8,
        };
        assert_eq!(c.errors(), 15);
        assert_eq!(OpCount::default().errors(), 0);
    }

    #[test]
    fn note_counts_each_kind_of_result_in_its_own_column() {
        let kv = MemoryKv::new();
        let ix = Instrumented::new(&kv);
        let _ = ix.note("op", Ok::<u8, KvError>(1));
        let _ = ix.note("op", Err::<u8, _>(KvError::Backend("b".into())));
        let _ = ix.note("op", Err::<u8, _>(KvError::Unsupported("u".into())));
        let _ = ix.note("op", Err::<u8, _>(KvError::Corrupt("c".into())));
        let _ = ix.note(
            "op",
            Err::<u8, _>(KvError::TimedOut(Duration::from_secs(1))),
        );
        let _ = ix.note(
            "op",
            Err::<u8, _>(KvError::TimedOut(Duration::from_secs(1))),
        );
        let c = ix.counts()["op"];
        assert_eq!(
            (
                c.calls,
                c.ok,
                c.backend,
                c.unsupported,
                c.corrupt,
                c.timed_out
            ),
            (6, 1, 1, 1, 1, 2)
        );
        assert_eq!(c.calls, c.ok + c.errors());
    }

    #[tokio::test]
    async fn a_transaction_wrapper_counts_each_kind_into_the_same_columns() {
        let kv = MemoryKv::new();
        let ix = Instrumented::new(&kv);
        let rel = |e| Err::<(), _>(KvTxError::Rel(e));
        let _ = ix
            .around("b", "get", "cap", async { Ok::<(), KvTxError>(()) })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                Err::<(), _>(KvTxError::Kv(KvError::Unsupported("u".into())))
            })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                rel(RelError::Unsupported("u".into()))
            })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                Err::<(), _>(KvTxError::Kv(KvError::Corrupt("c".into())))
            })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                Err::<(), _>(KvTxError::Kv(KvError::TimedOut(Duration::from_secs(1))))
            })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                rel(RelError::Timeout {
                    after: Duration::from_secs(1),
                })
            })
            .await;
        let _ = ix
            .around("b", "get", "cap", async {
                Err::<(), _>(KvTxError::Kv(KvError::Backend("b".into())))
            })
            .await;
        let c = ix.counts()["get"];
        assert_eq!(
            (
                c.calls,
                c.ok,
                c.backend,
                c.unsupported,
                c.corrupt,
                c.timed_out
            ),
            (7, 1, 1, 2, 1, 2)
        );
    }

    #[tokio::test]
    async fn every_operation_passes_through_and_is_counted_under_its_own_name() {
        let kv = MemoryKv::new();
        let ix = Instrumented::new(&kv);
        assert_eq!(ix.backend(), kv.backend());
        assert!(!ix.backend().is_empty());
        assert_eq!(ix.version(), kv.version());
        assert_eq!(ix.call_bound(), kv.call_bound());
        assert_eq!(
            Instrumented::new(&MemoryKv::bounded()).call_bound(),
            Some(Duration::from_millis(50))
        );
        ix.put("a", b"1".to_vec(), None).await.unwrap();
        ix.put("b", b"2".to_vec(), Some(Duration::from_secs(60)))
            .await
            .unwrap();
        // The answers are the wrapped backend's own, not constants.
        assert!(
            ix.compare_and_swap("a", b"1", b"9".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(
            !ix.compare_and_swap("a", b"1", b"8".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(!ix.compare_and_delete("a", b"1").await.unwrap());
        assert!(ix.compare_and_delete("a", b"9").await.unwrap());
        assert_eq!(ix.count("").await.unwrap(), 1);
        ix.put("c", b"3".to_vec(), None).await.unwrap();
        assert_eq!(ix.count("").await.unwrap(), 2);
        assert_eq!(ix.take("c").await.unwrap(), Some(b"3".to_vec()));
        assert_eq!(ix.take("c").await.unwrap(), None);
        assert_eq!(ix.ttl_remaining("a").await.unwrap(), None);
        let left = ix.ttl_remaining("b").await.unwrap().expect("has a ttl");
        assert!(left > Duration::from_secs(30) && left <= Duration::from_secs(60));
        assert_eq!(ix.purge_expired().await.unwrap(), 0);
        assert!(matches!(
            ix.delete_erased("b").await,
            Err(KvError::Unsupported(_))
        ));
        let counts = ix.counts();
        for (op, calls) in [
            ("put", 3),
            ("compare_and_swap", 2),
            ("compare_and_delete", 2),
            ("count", 2),
            ("take", 2),
            ("ttl_remaining", 2),
            ("purge_expired", 1),
            ("delete_erased", 1),
        ] {
            assert_eq!(counts[op].calls, calls, "{op}");
        }
        assert_eq!(counts["delete_erased"].unsupported, 1);
        assert_eq!(counts["take"].ok, 2);
    }
}
