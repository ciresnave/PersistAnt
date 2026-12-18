// SPDX-License-Identifier: MIT OR Apache-2.0
//! The registry for synchronous callers (feature `registry`): `providers` is already a plain function,
//! so it is re-exported unchanged, and [`open_named`] returns a [`KvHandle`] whose methods block
//! instead of returning futures.
//!
//! It is built on the same worker as [`super::Store`]: the handle owns one thread running a private
//! single-threaded runtime, a call sends its work there and waits for the reply, and nothing is
//! driven on the calling thread. So a call is safe from plain code, from many threads at once and
//! from inside someone else's runtime (it blocks that task's thread, as any blocking call does:
//! use the async [`crate::registry`] there). One worker serves every call of one handle: the
//! calls run concurrently on it, as tasks, not one after another.
//!
//! Keep **one** handle for the life of the program, the way you would keep one pool. Opening per
//! call starts a thread and a runtime each time (about 11 ms on the older `Store` facade, measured
//! by agentlife).
//!
//! A failure of the worker itself (it is gone, a task panicked) is reported as
//! [`KvError::Backend`] with the reason; an operation's own errors are returned as they are.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use crate::blob::{BlobBackend, BlobError, Entry, KeyLayout, Page};
use crate::capability::provider::ProviderNeeds;
use crate::kv::{BatchOp, KeyPage, KvBackend, KvError, ValuePage};
use crate::registry::{Endpoint, Handle, OpenError, OpenOptions};
use crate::relational::{
    Dialect, Isolation, RelError, RelationalBackend, RelationalTx, Row, Value,
};

pub use crate::registry::{Listing, providers, providers_ranked};

use super::{Worker, on_worker};

/// An opened backend for synchronous code. Methods are those of [`KvBackend`], blocking.
pub struct KvHandle {
    inner: Option<Arc<Handle>>,
    worker: Worker,
}

impl std::fmt::Debug for KvHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("blocking::registry::KvHandle")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

/// As [`crate::registry::open_named`], blocking.
pub fn open_named(
    id: &str,
    endpoint: &Endpoint,
    needs: &ProviderNeeds,
) -> Result<KvHandle, OpenError> {
    open_named_with(id, endpoint, needs, &OpenOptions::new())
}

/// As [`crate::registry::open_named_with`], blocking.
pub fn open_named_with(
    id: &str,
    endpoint: &Endpoint,
    needs: &ProviderNeeds,
    options: &OpenOptions,
) -> Result<KvHandle, OpenError> {
    if on_worker() {
        return Err(OpenError::Open(
            "a blocking call from a persistant worker thread".to_string(),
        ));
    }
    let worker = Worker::start().map_err(|e| OpenError::Open(e.to_string()))?;
    let (id, endpoint, needs, options) = (
        id.to_string(),
        endpoint.clone(),
        needs.clone(),
        options.clone(),
    );
    // The open's own error is kept; only a failure of the worker is turned into text.
    let opened = worker
        .run(async move {
            Ok(
                crate::registry::open_named_with(&id, &endpoint, &needs, &options)
                    .await
                    .map(Arc::new),
            )
        })
        .map_err(|e| OpenError::Open(e.to_string()))??;
    Ok(KvHandle {
        inner: Some(opened),
        worker,
    })
}

impl KvHandle {
    fn handle(&self) -> &Arc<Handle> {
        self.inner.as_ref().expect("present until dropped")
    }

    /// See [`Handle::version_notes`]: `unverified patch of verified <version>` lines, if any.
    pub fn version_notes(&self) -> &[String] {
        self.handle().version_notes()
    }

    /// The id of the backend that was opened (the string stored in configuration).
    pub fn id(&self) -> &'static str {
        self.handle().id()
    }

    /// The backend's name and version as the matrix has them.
    pub fn backend(&self) -> (String, String) {
        let kv = self.handle().kv();
        (kv.backend().to_string(), kv.version().to_string())
    }

    /// Run `f` on the worker against the shared handle and wait for its result.
    fn call<T, F, Fut>(&self, f: F) -> Result<T, KvError>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Handle>) -> Fut,
        Fut: std::future::Future<Output = Result<T, KvError>> + Send + 'static,
    {
        let fut = f(self.handle().clone());
        self.worker
            .run(async move { Ok(fut.await) })
            .map_err(|e| KvError::Backend(e.to_string()))?
    }

    /// Run `fut` on the worker and wait; a failure of the worker itself becomes the error type's
    /// `Backend` text through `worker_failed`.
    fn call_as<T, E, Fut>(&self, fut: Fut, worker_failed: fn(String) -> E) -> Result<T, E>
    where
        T: Send + 'static,
        E: Send + 'static,
        Fut: Future<Output = Result<T, E>> + Send + 'static,
    {
        self.worker
            .run(async move { Ok(fut.await) })
            .map_err(|e| worker_failed(e.to_string()))?
    }

    /// The blob store, blocking: `Some` exactly when the needs named a `blob.*` capability. It
    /// borrows this handle, so the worker is shared and one handle serves every kind.
    pub fn blob(&self) -> Option<BlobHandle<'_>> {
        self.handle().blob().map(|_| BlobHandle { owner: self })
    }

    /// The relational database, blocking: `Some` exactly when the needs named a `rel.*`
    /// capability.
    pub fn rel(&self) -> Option<RelHandle<'_>> {
        self.handle().rel().map(|_| RelHandle { owner: self })
    }

    /// The text index on this handle, blocking (feature `text-index`): see
    /// [`crate::kv::text::TextIndex`]. It needs `kv.batch` and `kv.ordered_scan_values`; a backend
    /// without them answers `Unsupported` from the first call. `remove_many_erased` also needs
    /// `kv.delete_erased` inside a batch (`sqlite-secure`).
    #[cfg(feature = "text-index")]
    pub fn text(&self) -> TextHandle<'_> {
        TextHandle { owner: self }
    }

    /// See [`KvBackend::get`].
    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().get(&key).await })
    }

    /// See [`KvBackend::put`].
    pub fn put(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().put(&key, value, ttl).await })
    }

    /// See [`crate::put_record`]: the typed record in the `Store` envelope, written with the
    /// handle's own worker (no thread or runtime of its own). Needs no compare-and-swap, so it works
    /// on `fs`, `fs-durable` and memory as on the rest. It moves the typing, not the data.
    pub fn put_record<R: crate::Record>(
        &self,
        key: &str,
        ttl: Option<Duration>,
        record: &R,
    ) -> Result<(), crate::RecordError> {
        let bytes = crate::store::encode_record(record).map_err(crate::RecordError::Record)?;
        let key = key.to_string();
        let h = self.handle().clone();
        self.call_as(
            async move {
                h.kv()
                    .put(&key, bytes, ttl)
                    .await
                    .map_err(crate::RecordError::Kv)
            },
            |e| crate::RecordError::Kv(KvError::Backend(e)),
        )
    }

    /// See [`crate::get_record`]: the record at `key`, `None` if absent or expired; an older schema
    /// is upgraded, a newer one, another kind or damaged bytes are refused.
    pub fn get_record<R: crate::Record + Send + 'static>(
        &self,
        key: &str,
    ) -> Result<Option<R>, crate::RecordError> {
        let key = key.to_string();
        let h = self.handle().clone();
        self.call_as(
            async move { crate::get_record::<_, R>(h.kv(), &key).await },
            |e| crate::RecordError::Kv(KvError::Backend(e)),
        )
    }

    /// See [`KvBackend::delete`].
    pub fn delete(&self, key: &str) -> Result<(), KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().delete(&key).await })
    }

    /// See [`KvBackend::delete_erased`]: the value's stored bytes are overwritten before the key is
    /// removed, where the backend can (`fs`, SQLite, including a WAL database); `Unsupported` where it
    /// cannot (memory, PostgreSQL, MySQL, MariaDB).
    pub fn delete_erased(&self, key: &str) -> Result<(), KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().delete_erased(&key).await })
    }

    /// See [`KvBackend::put_if_absent`].
    pub fn put_if_absent(
        &self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().put_if_absent(&key, value, ttl).await })
    }

    /// See [`KvBackend::prefix_list`].
    pub fn prefix_list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        let (prefix, after) = (prefix.to_string(), after.map(str::to_string));
        self.call(|h| async move { h.kv().prefix_list(&prefix, after.as_deref(), limit).await })
    }

    /// See [`KvBackend::ordered_scan`].
    pub fn ordered_scan(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        let (prefix, after) = (prefix.to_string(), after.map(str::to_string));
        self.call(|h| async move { h.kv().ordered_scan(&prefix, after.as_deref(), limit).await })
    }

    /// See [`KvBackend::ordered_scan_values`].
    pub fn ordered_scan_values(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvError> {
        let (prefix, after) = (prefix.to_string(), after.map(str::to_string));
        self.call(|h| async move {
            h.kv()
                .ordered_scan_values(&prefix, after.as_deref(), limit)
                .await
        })
    }

    /// See [`KvBackend::compare_and_swap`].
    pub fn compare_and_swap(
        &self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        let (key, expected) = (key.to_string(), expected.to_vec());
        self.call(|h| async move { h.kv().compare_and_swap(&key, &expected, new, ttl).await })
    }

    /// See [`KvBackend::compare_and_delete`].
    pub fn compare_and_delete(&self, key: &str, expected: &[u8]) -> Result<bool, KvError> {
        let (key, expected) = (key.to_string(), expected.to_vec());
        self.call(|h| async move { h.kv().compare_and_delete(&key, &expected).await })
    }

    /// See [`KvBackend::take`].
    pub fn take(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().take(&key).await })
    }

    /// See [`KvBackend::count`].
    pub fn count(&self, prefix: &str) -> Result<u64, KvError> {
        let prefix = prefix.to_string();
        self.call(|h| async move { h.kv().count(&prefix).await })
    }

    /// See [`KvBackend::ttl_remaining`].
    pub fn ttl_remaining(&self, key: &str) -> Result<Option<Duration>, KvError> {
        let key = key.to_string();
        self.call(|h| async move { h.kv().ttl_remaining(&key).await })
    }

    /// See [`KvBackend::purge_expired`].
    pub fn purge_expired(&self) -> Result<u64, KvError> {
        self.call(|h| async move { h.kv().purge_expired().await })
    }

    /// See [`KvBackend::batch`].
    pub fn batch(&self, ops: &[BatchOp]) -> Result<bool, KvError> {
        let ops = ops.to_vec();
        self.call(|h| async move { h.kv().batch(&ops).await })
    }
}

/// The text index of an opened [`KvHandle`], blocking. Methods are those of
/// [`crate::kv::text::TextIndex`].
#[cfg(feature = "text-index")]
#[derive(Debug)]
pub struct TextHandle<'a> {
    owner: &'a KvHandle,
}

#[cfg(feature = "text-index")]
impl TextHandle<'_> {
    /// See [`TextIndex::put`](crate::kv::text::TextIndex::put).
    pub fn put(&self, index: &str, doc_id: &str, terms: &[(String, u32)]) -> Result<(), KvError> {
        let (index, doc_id, terms) = (index.to_string(), doc_id.to_string(), terms.to_vec());
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .put(&index, &doc_id, &terms)
                .await
        })
    }

    /// See [`TextIndex::remove_many`](crate::kv::text::TextIndex::remove_many).
    pub fn remove_many(&self, index: &str, doc_ids: &[&str]) -> Result<usize, KvError> {
        let (index, ids) = (index.to_string(), own(doc_ids));
        self.owner.call(|h| async move {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            crate::kv::text::TextIndex::new(h.kv())
                .remove_many(&index, &ids)
                .await
        })
    }

    /// See [`TextIndex::remove_many_erased`](crate::kv::text::TextIndex::remove_many_erased).
    pub fn remove_many_erased(&self, index: &str, doc_ids: &[&str]) -> Result<usize, KvError> {
        let (index, ids) = (index.to_string(), own(doc_ids));
        self.owner.call(|h| async move {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            crate::kv::text::TextIndex::new(h.kv())
                .remove_many_erased(&index, &ids)
                .await
        })
    }

    /// See [`TextIndex::remove_prefix_erased`](crate::kv::text::TextIndex::remove_prefix_erased):
    /// one erased batch per round of 100 documents, so a crash or error between rounds leaves a
    /// partial removal (earlier rounds gone, never a half-removed document); run it again.
    pub fn remove_prefix_erased(&self, index: &str, id_prefix: &str) -> Result<usize, KvError> {
        let (index, prefix) = (index.to_string(), id_prefix.to_string());
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .remove_prefix_erased(&index, &prefix)
                .await
        })
    }

    /// See [`TextIndex::postings`](crate::kv::text::TextIndex::postings).
    pub fn postings(
        &self,
        index: &str,
        term: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<crate::kv::text::PostingPage, KvError> {
        let (index, term, after) = (
            index.to_string(),
            term.to_string(),
            after.map(str::to_string),
        );
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .postings(&index, &term, after.as_deref(), limit)
                .await
        })
    }

    /// See [`TextIndex::doc_len`](crate::kv::text::TextIndex::doc_len).
    pub fn doc_len(&self, index: &str, doc_id: &str) -> Result<Option<u32>, KvError> {
        let (index, doc_id) = (index.to_string(), doc_id.to_string());
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .doc_len(&index, &doc_id)
                .await
        })
    }

    /// See [`TextIndex::stats`](crate::kv::text::TextIndex::stats).
    pub fn stats(&self, index: &str) -> Result<crate::kv::text::Stats, KvError> {
        let index = index.to_string();
        self.owner
            .call(|h| async move { crate::kv::text::TextIndex::new(h.kv()).stats(&index).await })
    }

    /// See [`TextIndex::docs`](crate::kv::text::TextIndex::docs).
    pub fn docs(
        &self,
        index: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<crate::kv::text::DocPage, KvError> {
        let (index, after) = (index.to_string(), after.map(str::to_string));
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .docs(&index, after.as_deref(), limit)
                .await
        })
    }

    /// See [`TextIndex::docs_with_prefix`](crate::kv::text::TextIndex::docs_with_prefix).
    pub fn docs_with_prefix(
        &self,
        index: &str,
        id_prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<crate::kv::text::DocPage, KvError> {
        let (index, prefix, after) = (
            index.to_string(),
            id_prefix.to_string(),
            after.map(str::to_string),
        );
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .docs_with_prefix(&index, &prefix, after.as_deref(), limit)
                .await
        })
    }

    /// See [`TextIndex::search`](crate::kv::text::TextIndex::search).
    pub fn search(
        &self,
        index: &str,
        terms: &[String],
        mode: crate::kv::text::Match,
        limit: usize,
    ) -> Result<Vec<crate::kv::text::Hit>, KvError> {
        let (index, terms) = (index.to_string(), terms.to_vec());
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .search(&index, &terms, mode, limit)
                .await
        })
    }

    /// See [`TextIndex::postings_with_prefix`](crate::kv::text::TextIndex::postings_with_prefix).
    pub fn postings_with_prefix(
        &self,
        index: &str,
        term_prefix: &str,
        after: Option<(&str, &str)>,
        limit: usize,
    ) -> Result<crate::kv::text::PrefixPage, KvError> {
        let (index, term_prefix) = (index.to_string(), term_prefix.to_string());
        let after = after.map(|(t, d)| (t.to_string(), d.to_string()));
        self.owner.call(|h| async move {
            let after = after.as_ref().map(|(t, d)| (t.as_str(), d.as_str()));
            crate::kv::text::TextIndex::new(h.kv())
                .postings_with_prefix(&index, &term_prefix, after, limit)
                .await
        })
    }

    /// See [`TextIndex::search_patterns`](crate::kv::text::TextIndex::search_patterns).
    pub fn search_patterns(
        &self,
        index: &str,
        patterns: &[crate::kv::text::Pattern],
        mode: crate::kv::text::Match,
        limit: usize,
    ) -> Result<Vec<crate::kv::text::Hit>, KvError> {
        let (index, patterns) = (index.to_string(), patterns.to_vec());
        self.owner.call(|h| async move {
            crate::kv::text::TextIndex::new(h.kv())
                .search_patterns(&index, &patterns, mode, limit)
                .await
        })
    }
}

#[cfg(feature = "text-index")]
fn own(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

impl Drop for KvHandle {
    fn drop(&mut self) {
        // The backend is dropped on the thread whose runtime it was opened in (a pool closes its
        // connections there), then the worker stops.
        if let Some(inner) = self.inner.take()
            && !on_worker()
        {
            let _ = self.worker.run(async move {
                drop(inner);
                Ok(())
            });
        }
    }
}

/// The blob store of an opened [`KvHandle`], blocking. Methods are those of [`BlobBackend`]. The
/// keys `kv`, `kvx` and anything under `kv/` or `kvx/` are reserved, as on the async handle
/// ([`crate::registry::AnyBlob`]).
#[derive(Debug, Clone, Copy)]
pub struct BlobHandle<'a> {
    owner: &'a KvHandle,
}

impl BlobHandle<'_> {
    fn run<T, Fut>(&self, f: impl FnOnce(Arc<Handle>) -> Fut) -> Result<T, BlobError>
    where
        T: Send + 'static,
        Fut: Future<Output = Result<T, BlobError>> + Send + 'static,
    {
        let fut = f(self.owner.handle().clone());
        self.owner.call_as(fut, BlobError::Backend)
    }

    fn blob(&self) -> &crate::registry::AnyBlob {
        self.owner
            .handle()
            .blob()
            .expect("a blob handle has a blob")
    }

    /// The backend's name and version as the matrix has them.
    pub fn backend(&self) -> (String, String) {
        (
            self.blob().backend().to_string(),
            self.blob().version().to_string(),
        )
    }

    /// See [`BlobBackend::key_layout`].
    pub fn key_layout(&self) -> KeyLayout {
        self.blob().key_layout()
    }

    /// See [`BlobBackend::read`].
    pub fn read(&self, key: &str) -> Result<Option<Vec<u8>>, BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").read(&key).await })
    }

    /// See [`BlobBackend::write`].
    pub fn write(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").write(&key, bytes).await })
    }

    /// See [`BlobBackend::delete`].
    pub fn delete(&self, key: &str) -> Result<(), BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").delete(&key).await })
    }

    /// See [`BlobBackend::delete_erased`]: the file's bytes are overwritten before it is unlinked
    /// (`fs`); `Unsupported` on the memory service.
    pub fn delete_erased(&self, key: &str) -> Result<(), BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").delete_erased(&key).await })
    }

    /// See [`BlobBackend::stat`].
    pub fn stat(&self, key: &str) -> Result<Option<Entry>, BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").stat(&key).await })
    }

    /// See [`BlobBackend::list`].
    pub fn list(&self, prefix: &str, after: Option<&str>, limit: usize) -> Result<Page, BlobError> {
        let (prefix, after) = (prefix.to_string(), after.map(str::to_string));
        self.run(|h| async move {
            h.blob()
                .expect("present")
                .list(&prefix, after.as_deref(), limit)
                .await
        })
    }

    /// See [`BlobBackend::create_exclusive`].
    pub fn create_exclusive(&self, key: &str, bytes: Vec<u8>) -> Result<bool, BlobError> {
        let key = key.to_string();
        self.run(|h| async move {
            h.blob()
                .expect("present")
                .create_exclusive(&key, bytes)
                .await
        })
    }

    /// See [`BlobBackend::replace_atomic`].
    pub fn replace_atomic(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").replace_atomic(&key, bytes).await })
    }

    /// See [`BlobBackend::append`].
    pub fn append(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        let key = key.to_string();
        self.run(|h| async move { h.blob().expect("present").append(&key, bytes).await })
    }

    /// See [`BlobBackend::read_range`].
    pub fn read_range(
        &self,
        key: &str,
        offset: u64,
        len: u64,
    ) -> Result<Option<Vec<u8>>, BlobError> {
        let key = key.to_string();
        self.run(|h| async move {
            h.blob()
                .expect("present")
                .read_range(&key, offset, len)
                .await
        })
    }

    /// See [`BlobBackend::read_range_if`].
    pub fn read_range_if(
        &self,
        key: &str,
        offset: u64,
        len: u64,
        tag: &str,
    ) -> Result<Option<Vec<u8>>, BlobError> {
        let (key, tag) = (key.to_string(), tag.to_string());
        self.run(|h| async move {
            h.blob()
                .expect("present")
                .read_range_if(&key, offset, len, &tag)
                .await
        })
    }

    /// See [`BlobBackend::write_stream`]. The returned writer runs each call on this handle's
    /// worker, so a long write never holds the calling thread's runtime.
    pub fn write_stream(&self, key: &str) -> Result<BlobWriter<'_>, BlobError> {
        let key = key.to_string();
        let sink =
            self.run(|h| async move { h.blob().expect("present").write_stream(&key).await })?;
        Ok(BlobWriter::new(self.owner, sink))
    }

    /// See [`BlobBackend::write_stream_atomic`].
    pub fn write_stream_atomic(&self, key: &str) -> Result<BlobWriter<'_>, BlobError> {
        let key = key.to_string();
        let sink = self
            .run(|h| async move { h.blob().expect("present").write_stream_atomic(&key).await })?;
        Ok(BlobWriter::new(self.owner, sink))
    }
}

/// A streamed write in progress, blocking: the counterpart of [`crate::blob::BlobSink`]. Add
/// chunks with [`write`](Self::write), then [`finish`](Self::finish) to publish or
/// [`abort`](Self::abort) to leave the key as it was. Dropping it without either abandons the
/// write (the backend's own cleanup applies, as for the async sink).
pub struct BlobWriter<'a> {
    owner: &'a KvHandle,
    sink: Option<Box<dyn crate::blob::BlobSink>>,
}

impl std::fmt::Debug for BlobWriter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("blocking::registry::BlobWriter")
            .field("open", &self.sink.is_some())
            .finish_non_exhaustive()
    }
}

impl<'a> BlobWriter<'a> {
    fn new(owner: &'a KvHandle, sink: Box<dyn crate::blob::BlobSink>) -> Self {
        Self {
            owner,
            sink: Some(sink),
        }
    }

    fn lost() -> BlobError {
        BlobError::Backend("the stream was lost after an earlier failure of the worker".to_string())
    }

    /// Add `chunk` to the end of the value being written.
    pub fn write(&mut self, chunk: &[u8]) -> Result<(), BlobError> {
        let mut sink = self.sink.take().ok_or_else(Self::lost)?;
        let chunk = chunk.to_vec();
        let (sink, result) = self.owner.call_as(
            async move {
                let r = sink.write(&chunk).await;
                Ok((sink, r))
            },
            BlobError::Backend,
        )?;
        self.sink = Some(sink);
        result
    }

    /// Publish the value at the key.
    pub fn finish(mut self) -> Result<(), BlobError> {
        let sink = self.sink.take().ok_or_else(Self::lost)?;
        self.owner.call_as(sink.finish(), BlobError::Backend)
    }

    /// Discard what was written; the key is as it was before the stream began.
    pub fn abort(mut self) -> Result<(), BlobError> {
        let sink = self.sink.take().ok_or_else(Self::lost)?;
        self.owner.call_as(sink.abort(), BlobError::Backend)
    }
}

/// The relational database of an opened [`KvHandle`], blocking. Statements are written in the
/// dialect it reports.
///
/// A transaction whose later statements depend on the rows of earlier ones cannot be held open
/// across blocking calls (it borrows the connection on the worker); [`RelHandle::transaction`] runs
/// a list of statements in one transaction instead. Logic that needs more is the async handle's
/// `begin`.
#[derive(Debug, Clone, Copy)]
pub struct RelHandle<'a> {
    owner: &'a KvHandle,
}

impl RelHandle<'_> {
    fn run<T, Fut>(&self, f: impl FnOnce(Arc<Handle>) -> Fut) -> Result<T, RelError>
    where
        T: Send + 'static,
        Fut: Future<Output = Result<T, RelError>> + Send + 'static,
    {
        let fut = f(self.owner.handle().clone());
        self.owner.call_as(fut, RelError::Backend)
    }

    fn rel(&self) -> &crate::registry::AnyRel {
        self.owner.handle().rel().expect("a rel handle has a rel")
    }

    /// The backend's name and version as the matrix has them.
    pub fn backend(&self) -> (String, String) {
        (
            self.rel().backend().to_string(),
            self.rel().version().to_string(),
        )
    }

    /// The dialect statements must be written in.
    pub fn dialect(&self) -> Dialect {
        self.rel().dialect()
    }

    /// The per-call bound the handle was opened with, if any.
    pub fn call_bound(&self) -> Option<Duration> {
        self.rel().call_bound()
    }

    /// See [`RelationalBackend::execute`].
    pub fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        let (sql, params) = (sql.to_string(), params.to_vec());
        self.run(|h| async move { h.rel().expect("present").execute(&sql, &params).await })
    }

    /// See [`RelationalBackend::execute_erased`]: on SQLite the statement runs with `secure_delete`
    /// on and the write-ahead log is truncated after it; `Unsupported` on PostgreSQL, MySQL and
    /// MariaDB.
    pub fn execute_erased(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        let (sql, params) = (sql.to_string(), params.to_vec());
        self.run(|h| async move {
            h.rel()
                .expect("present")
                .execute_erased(&sql, &params)
                .await
        })
    }

    /// See [`RelationalBackend::query`].
    pub fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        let (sql, params) = (sql.to_string(), params.to_vec());
        self.run(|h| async move { h.rel().expect("present").query(&sql, &params).await })
    }

    /// Run `statements` in order in one transaction at (at least) `isolation` and commit. The
    /// result is the rows affected by each. If any statement fails the transaction is rolled back,
    /// nothing is kept, and that statement's error is returned.
    pub fn transaction(
        &self,
        isolation: Isolation,
        statements: &[(&str, &[Value])],
    ) -> Result<Vec<u64>, RelError> {
        let statements: Vec<(String, Vec<Value>)> = statements
            .iter()
            .map(|(sql, params)| (sql.to_string(), params.to_vec()))
            .collect();
        self.run(|h| async move {
            let mut tx = h.rel().expect("present").begin(isolation).await?;
            let mut affected = Vec::with_capacity(statements.len());
            for (sql, params) in &statements {
                match tx.execute(sql, params).await {
                    Ok(n) => affected.push(n),
                    Err(e) => {
                        let _ = tx.rollback().await;
                        return Err(e);
                    }
                }
            }
            tx.commit().await?;
            Ok(affected)
        })
    }
}
