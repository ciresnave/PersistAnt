// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`KvTransaction`]: key-value operations bound to one relational transaction, as a trait, so
//! kind-generic code can call them and the wrappers can sit in front of them
//! (`docs/DESIGN-KV-IN-RELATIONAL-TX.md`, work order 3).

use crate::{BatchOp, KeyPage, KvError, KvOnRelational, ValuePage};
use persistant_relational::{RelError, RelationalBackend};
use std::fmt;
use std::future::Future;
use std::time::Duration;

/// Why an operation inside a transaction failed. It holds the error as it was, so nothing is lost:
/// a deadlock or serialisation victim is still [`RelError::Deadlock`] or
/// [`RelError::Serialization`].
#[derive(Debug)]
pub enum KvTxError {
    /// The relational transaction reported it.
    Rel(RelError),
    /// The key-value layer reported it (a record it could not decode, or a wrapper's own refusal).
    Kv(KvError),
}

impl KvTxError {
    /// The server aborted the transaction and says to run the whole of it again.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            KvTxError::Rel(RelError::Deadlock | RelError::Serialization)
        )
    }
}

impl fmt::Display for KvTxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KvTxError::Rel(e) => write!(f, "kv in transaction: {e}"),
            KvTxError::Kv(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for KvTxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KvTxError::Rel(e) => Some(e),
            KvTxError::Kv(e) => Some(e),
        }
    }
}

impl From<RelError> for KvTxError {
    fn from(e: RelError) -> Self {
        KvTxError::Rel(e)
    }
}

impl From<KvError> for KvTxError {
    fn from(e: KvError) -> Self {
        KvTxError::Kv(e)
    }
}

/// The key-value operations of one open transaction (`kv.in_relational_transaction`). Each method
/// means what the [`crate::KvBackend`] method of the same name means, except that it runs in the
/// transaction: it sees the transaction's own writes, and its effect lands only if the caller
/// commits. Nothing here commits, rolls back or retries; see [`KvOnRelational::get_in`].
///
/// ```no_run
/// # use persistant_kv::{KvOnRelational, KvTransaction, KvTxError};
/// # use persistant_relational::{Isolation, RelationalBackend, RelationalTx};
/// async fn issue<T: KvTransaction>(kv: &mut T) -> Result<bool, KvTxError> {
///     kv.put_if_absent("token/abc", b"user-1".to_vec(), None).await
/// }
///
/// # async fn f<R: RelationalBackend + 'static>(store: KvOnRelational<R>) -> Result<(), Box<dyn std::error::Error>> {
/// let mut tx = store.backend_handle().begin(Isolation::ReadCommitted).await?;
/// issue(&mut store.within(&mut tx)).await?;
/// tx.commit().await?;
/// # Ok(())
/// # }
/// ```
pub trait KvTransaction: Send {
    /// The backend's name, as [`crate::KvBackend::backend`].
    fn backend(&self) -> &str;

    /// [`crate::KvBackend::get`].
    fn get(&mut self, key: &str)
    -> impl Future<Output = Result<Option<Vec<u8>>, KvTxError>> + Send;

    /// [`crate::KvBackend::put`].
    fn put(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> impl Future<Output = Result<(), KvTxError>> + Send;

    /// [`crate::KvBackend::delete`].
    fn delete(&mut self, key: &str) -> impl Future<Output = Result<(), KvTxError>> + Send;

    /// [`crate::KvBackend::put_if_absent`].
    fn put_if_absent(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> impl Future<Output = Result<bool, KvTxError>> + Send;

    /// [`crate::KvBackend::compare_and_swap`].
    fn compare_and_swap(
        &mut self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> impl Future<Output = Result<bool, KvTxError>> + Send;

    /// [`crate::KvBackend::compare_and_delete`].
    fn compare_and_delete(
        &mut self,
        key: &str,
        expected: &[u8],
    ) -> impl Future<Output = Result<bool, KvTxError>> + Send;

    /// [`crate::KvBackend::batch`], under a savepoint; see [`KvOnRelational::batch_in`].
    fn batch(&mut self, ops: &[BatchOp]) -> impl Future<Output = Result<bool, KvTxError>> + Send;

    /// [`crate::KvBackend::ordered_scan`].
    fn ordered_scan(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = Result<KeyPage, KvTxError>> + Send;

    /// [`crate::KvBackend::ordered_scan_values`].
    fn ordered_scan_values(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = Result<ValuePage, KvTxError>> + Send;
}

/// A [`KvOnRelational`] store bound to one of its transactions; made by
/// [`KvOnRelational::within`].
pub struct KvTx<'s, 'c, R: RelationalBackend + 'c> {
    store: &'s KvOnRelational<R>,
    tx: &'s mut R::Tx<'c>,
}

impl<R: RelationalBackend> fmt::Debug for KvTx<'_, '_, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KvTx").finish_non_exhaustive()
    }
}

impl<R: RelationalBackend + 'static> KvOnRelational<R> {
    /// This store's operations inside `tx`, a transaction begun on
    /// [`backend_handle`](Self::backend_handle). The same caveat as [`get_in`](Self::get_in):
    /// nothing can check that `tx` came from this database.
    pub fn within<'s, 'c>(&'s self, tx: &'s mut R::Tx<'c>) -> KvTx<'s, 'c, R> {
        KvTx { store: self, tx }
    }
}

impl<R: RelationalBackend + 'static> KvTransaction for KvTx<'_, '_, R> {
    fn backend(&self) -> &str {
        crate::KvBackend::backend(self.store)
    }

    async fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, KvTxError> {
        Ok(self.store.get_in(self.tx, key).await?)
    }

    async fn put(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<(), KvTxError> {
        Ok(self.store.put_in(self.tx, key, value, ttl).await?)
    }

    async fn delete(&mut self, key: &str) -> Result<(), KvTxError> {
        Ok(self.store.delete_in(self.tx, key).await?)
    }

    async fn put_if_absent(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        Ok(self
            .store
            .put_if_absent_in(self.tx, key, value, ttl)
            .await?)
    }

    async fn compare_and_swap(
        &mut self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        Ok(self
            .store
            .compare_and_swap_in(self.tx, key, expected, new, ttl)
            .await?)
    }

    async fn compare_and_delete(&mut self, key: &str, expected: &[u8]) -> Result<bool, KvTxError> {
        Ok(self
            .store
            .compare_and_delete_in(self.tx, key, expected)
            .await?)
    }

    async fn batch(&mut self, ops: &[BatchOp]) -> Result<bool, KvTxError> {
        Ok(self.store.batch_in(self.tx, ops).await?)
    }

    async fn ordered_scan(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvTxError> {
        Ok(self
            .store
            .ordered_scan_in(self.tx, prefix, after, limit)
            .await?)
    }

    async fn ordered_scan_values(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvTxError> {
        Ok(self
            .store
            .ordered_scan_values_in(self.tx, prefix, after, limit)
            .await?)
    }
}

/// What a wrapper does around one call inside a transaction. Not exported: only this crate's
/// wrappers implement it.
pub trait Around: Sync {
    /// Run `call`, the operation `op` of capability `capability` on `backend`.
    fn around<T: Send>(
        &self,
        backend: &str,
        op: &'static str,
        capability: &'static str,
        call: impl Future<Output = Result<T, KvTxError>> + Send,
    ) -> impl Future<Output = Result<T, KvTxError>> + Send;
}

/// A [`KvTransaction`] seen through a wrapper; made by the wrapper's `wrap_tx`
/// ([`crate::Faulty::wrap_tx`], [`crate::stats::Instrumented::wrap_tx`], `Traced::wrap_tx`).
#[derive(Debug)]
pub struct WrappedTx<'w, W, T> {
    wrapper: &'w W,
    inner: T,
}

impl<'w, W, T> WrappedTx<'w, W, T> {
    pub(crate) fn new(wrapper: &'w W, inner: T) -> Self {
        WrappedTx { wrapper, inner }
    }
}

impl<W: Around, T: KvTransaction> KvTransaction for WrappedTx<'_, W, T> {
    fn backend(&self) -> &str {
        self.inner.backend()
    }

    async fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, KvTxError> {
        let backend = self.inner.backend().to_string();
        self.wrapper
            .around(&backend, "get", "kv.get", self.inner.get(key))
            .await
    }

    async fn put(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<(), KvTxError> {
        let backend = self.inner.backend().to_string();
        self.wrapper
            .around(&backend, "put", "kv.put", self.inner.put(key, value, ttl))
            .await
    }

    async fn delete(&mut self, key: &str) -> Result<(), KvTxError> {
        let backend = self.inner.backend().to_string();
        self.wrapper
            .around(&backend, "delete", "kv.delete", self.inner.delete(key))
            .await
    }

    async fn put_if_absent(
        &mut self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.put_if_absent(key, value, ttl);
        self.wrapper
            .around(&backend, "put_if_absent", "kv.put_if_absent", call)
            .await
    }

    async fn compare_and_swap(
        &mut self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.compare_and_swap(key, expected, new, ttl);
        self.wrapper
            .around(&backend, "compare_and_swap", "kv.compare_and_swap", call)
            .await
    }

    async fn compare_and_delete(&mut self, key: &str, expected: &[u8]) -> Result<bool, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.compare_and_delete(key, expected);
        self.wrapper
            .around(
                &backend,
                "compare_and_delete",
                "kv.compare_and_delete",
                call,
            )
            .await
    }

    async fn batch(&mut self, ops: &[BatchOp]) -> Result<bool, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.batch(ops);
        self.wrapper
            .around(&backend, "batch", "kv.batch_atomic", call)
            .await
    }

    async fn ordered_scan(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.ordered_scan(prefix, after, limit);
        self.wrapper
            .around(&backend, "ordered_scan", "kv.ordered_scan", call)
            .await
    }

    async fn ordered_scan_values(
        &mut self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvTxError> {
        let backend = self.inner.backend().to_string();
        let call = self.inner.ordered_scan_values(prefix, after, limit);
        self.wrapper
            .around(&backend, "ordered_scan_values", "kv.ordered_scan", call)
            .await
    }
}

#[cfg(test)]
mod mutation_survivor_tests {
    use super::*;
    use std::error::Error;
    use std::sync::Mutex;

    /// A transaction that answers by key, so a wrapper that returns a constant is caught, and that
    /// records every call it receives.
    struct FakeTx {
        calls: Vec<String>,
    }

    impl KvTransaction for FakeTx {
        fn backend(&self) -> &str {
            "fake"
        }
        async fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, KvTxError> {
            self.calls.push(format!("get {key}"));
            Ok(Some(key.as_bytes().to_vec()))
        }
        async fn put(
            &mut self,
            key: &str,
            _: Vec<u8>,
            _: Option<Duration>,
        ) -> Result<(), KvTxError> {
            self.calls.push(format!("put {key}"));
            Ok(())
        }
        async fn delete(&mut self, key: &str) -> Result<(), KvTxError> {
            self.calls.push(format!("delete {key}"));
            Ok(())
        }
        async fn put_if_absent(
            &mut self,
            key: &str,
            _: Vec<u8>,
            _: Option<Duration>,
        ) -> Result<bool, KvTxError> {
            Ok(key == "yes")
        }
        async fn compare_and_swap(
            &mut self,
            key: &str,
            _: &[u8],
            _: Vec<u8>,
            _: Option<Duration>,
        ) -> Result<bool, KvTxError> {
            Ok(key == "yes")
        }
        async fn compare_and_delete(&mut self, key: &str, _: &[u8]) -> Result<bool, KvTxError> {
            Ok(key == "yes")
        }
        async fn batch(&mut self, ops: &[BatchOp]) -> Result<bool, KvTxError> {
            Ok(ops.len() == 1)
        }
        async fn ordered_scan(
            &mut self,
            prefix: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<KeyPage, KvTxError> {
            Ok(KeyPage::new(vec![prefix.to_string()], None))
        }
        async fn ordered_scan_values(
            &mut self,
            prefix: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<ValuePage, KvTxError> {
            Ok(ValuePage::new(
                vec![(prefix.to_string(), b"v".to_vec())],
                None,
            ))
        }
    }

    /// Records what each wrapped call was and lets it through.
    struct Recorder(Mutex<Vec<(String, &'static str, &'static str)>>);

    impl Around for Recorder {
        async fn around<T: Send>(
            &self,
            backend: &str,
            op: &'static str,
            capability: &'static str,
            call: impl Future<Output = Result<T, KvTxError>> + Send,
        ) -> Result<T, KvTxError> {
            self.0
                .lock()
                .unwrap()
                .push((backend.to_string(), op, capability));
            call.await
        }
    }

    #[tokio::test]
    async fn a_wrapped_transaction_passes_every_call_and_answer_through_and_names_each_call() {
        let rec = Recorder(Mutex::new(Vec::new()));
        let mut tx = WrappedTx::new(&rec, FakeTx { calls: Vec::new() });
        assert_eq!(tx.backend(), "fake");
        assert_eq!(tx.get("g").await.unwrap(), Some(b"g".to_vec()));
        tx.put("p", b"v".to_vec(), None).await.unwrap();
        tx.delete("d").await.unwrap();
        assert!(tx.put_if_absent("yes", b"v".to_vec(), None).await.unwrap());
        assert!(!tx.put_if_absent("no", b"v".to_vec(), None).await.unwrap());
        assert!(
            tx.compare_and_swap("yes", b"a", b"b".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(
            !tx.compare_and_swap("no", b"a", b"b".to_vec(), None)
                .await
                .unwrap()
        );
        assert!(tx.compare_and_delete("yes", b"a").await.unwrap());
        assert!(!tx.compare_and_delete("no", b"a").await.unwrap());
        let one = [BatchOp::delete("a")];
        let two = [BatchOp::delete("a"), BatchOp::delete("b")];
        assert!(tx.batch(&one).await.unwrap());
        assert!(!tx.batch(&two).await.unwrap());
        assert_eq!(tx.ordered_scan("s/", None, 5).await.unwrap().keys, ["s/"]);
        assert_eq!(
            tx.ordered_scan_values("s/", None, 5).await.unwrap().entries,
            [("s/".to_string(), b"v".to_vec())]
        );
        assert_eq!(tx.inner.calls, ["get g", "put p", "delete d"]);
        let seen = rec.0.lock().unwrap();
        let ops: Vec<(&str, &str)> = seen.iter().map(|(_, o, c)| (*o, *c)).collect();
        assert_eq!(
            ops,
            [
                ("get", "kv.get"),
                ("put", "kv.put"),
                ("delete", "kv.delete"),
                ("put_if_absent", "kv.put_if_absent"),
                ("put_if_absent", "kv.put_if_absent"),
                ("compare_and_swap", "kv.compare_and_swap"),
                ("compare_and_swap", "kv.compare_and_swap"),
                ("compare_and_delete", "kv.compare_and_delete"),
                ("compare_and_delete", "kv.compare_and_delete"),
                ("batch", "kv.batch_atomic"),
                ("batch", "kv.batch_atomic"),
                ("ordered_scan", "kv.ordered_scan"),
                ("ordered_scan_values", "kv.ordered_scan"),
            ]
        );
        assert!(seen.iter().all(|(b, _, _)| b == "fake"));
    }

    #[test]
    fn the_error_says_what_failed_and_keeps_its_source() {
        let kv = KvTxError::Kv(KvError::Unsupported("cas".to_string()));
        assert!(kv.to_string().contains("cas"), "{kv}");
        assert!(kv.source().is_some());
        let rel = KvTxError::Rel(RelError::Deadlock);
        assert!(rel.to_string().starts_with("kv in transaction: "), "{rel}");
        assert!(rel.source().is_some());
        assert!(rel.is_retryable());
        assert!(!kv.is_retryable());
    }
}
