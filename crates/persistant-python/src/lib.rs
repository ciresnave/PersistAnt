// SPDX-License-Identifier: MIT OR Apache-2.0
//! The native half of the Python binding (`docs/DESIGN-BINDINGS.md`): the registry's key-value,
//! whole-value blob and relational (`rel.rs`) surfaces and nothing else, as blocking calls. It calls the Rust code; refusal and the capability
//! matrix are the registry's own. An error crosses as a JSON object with a `kind`, which
//! `persistant/__init__.py` turns into a `PersistAntError`; a panic is caught and crosses the same way.

mod rel;

use futures_util::FutureExt;
use persistant::blob::{BlobBackend, BlobError, BlobSink, Entry};
use persistant::capability::choose::Durability;
use persistant::capability::provider::{DurabilityShortfall, ProviderNeeds, Unmet};
use persistant::capability::{CapabilityId, Lookup};
use persistant::kv::{KvBackend, KvError};
use persistant::registry::{self, AnyKv, Endpoint, OpenError};
use persistant::relational::ConnectionSecret;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use serde_json::{Value, json};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;

pyo3::create_exception!(_persistant, NativeError, PyException);

fn fail(error: Value) -> PyErr {
    NativeError::new_err(error.to_string())
}

fn invalid(message: impl Into<String>) -> PyErr {
    fail(json!({"kind": "invalidArgument", "message": message.into()}))
}

/// Runs `work` to the end with the interpreter released, so other Python threads go on.
fn block<T: Send>(py: Python<'_>, work: impl Future<Output = PyResult<T>> + Send) -> PyResult<T> {
    static RUNTIME: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
    py.detach(|| {
        let runtime = RUNTIME.get_or_init(Runtime::new).as_ref().map_err(|e| {
            fail(json!({"kind": "open", "message": format!("no async runtime: {e}")}))
        })?;
        runtime
            .block_on(AssertUnwindSafe(work).catch_unwind())
            .unwrap_or_else(|_| {
                Err(fail(
                    json!({"kind": "panicked", "message": "the call panicked"}),
                ))
            })
    })
}

fn kv_error(e: KvError) -> PyErr {
    let message = e.to_string();
    fail(match e {
        KvError::Backend(_) => json!({"kind": "backend", "message": message}),
        KvError::Unsupported(_) => json!({"kind": "unsupported", "message": message}),
        KvError::Corrupt(_) => json!({"kind": "corrupt", "message": message}),
        KvError::TimedOut(after) => {
            json!({"kind": "timedOut", "message": message, "after_ms": after.as_millis() as u64})
        }
        _ => json!({"kind": "unknown", "message": message}),
    })
}

fn blob_error(e: BlobError) -> PyErr {
    let message = e.to_string();
    let kind = match e {
        BlobError::Backend(_) | BlobError::Io { .. } => "backend",
        BlobError::Unsupported(_) => "unsupported",
        BlobError::Changed(_) => "changed",
        _ => "unknown",
    };
    fail(json!({"kind": kind, "message": message}))
}

fn unmet(u: &Unmet) -> Value {
    u.providers
        .iter()
        .map(|p| {
            let missing: Vec<Value> = p
                .missing
                .iter()
                .map(|(id, l)| {
                    let state = if matches!(l, Lookup::Off(_)) {
                        "off"
                    } else {
                        "unverified"
                    };
                    json!({"id": id.as_str(), "state": state})
                })
                .collect();
            let durability = p.durability.map(|d| match d {
                DurabilityShortfall::Below(class) => class.as_str(),
                DurabilityShortfall::Unknown => "unknown",
            });
            json!({"provider": p.provider, "missing": missing, "durability": durability})
        })
        .collect()
}

fn open_error(e: OpenError) -> PyErr {
    let message = e.to_string();
    let (kind, mut fields) = match e {
        OpenError::UnknownBackend { id, known } => {
            ("unknownBackend", json!({"id": id, "known": known}))
        }
        OpenError::WrongEndpoint { id, got, .. } => {
            ("wrongEndpoint", json!({"id": id, "got": got}))
        }
        OpenError::Unmet(u) => ("unmet", json!({"providers": unmet(&u)})),
        OpenError::BoundRequired { id } => ("boundRequired", json!({"id": id})),
        OpenError::ServerMismatch { id, found } => {
            ("serverMismatch", json!({"id": id, "found": found}))
        }
        OpenError::Open(_) => ("open", json!({})),
        // The other variants belong to options this binding does not offer.
        _ => ("unknown", json!({})),
    };
    fields["kind"] = kind.into();
    fields["message"] = message.into();
    fail(fields)
}

/// An open key-value store.
#[pyclass(frozen)]
struct Kv {
    inner: AnyKv,
}

#[pymethods]
impl Kv {
    fn get<'py>(&self, py: Python<'py>, key: &str) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let value = block(py, async { self.inner.get(key).await.map_err(kv_error) })?;
        Ok(value.map(|v| PyBytes::new(py, &v)))
    }

    #[pyo3(signature = (key, value, ttl_ms=None))]
    fn put(&self, py: Python<'_>, key: &str, value: Vec<u8>, ttl_ms: Option<i64>) -> PyResult<()> {
        let ttl = ttl_ms
            .map(|ms| u64::try_from(ms).map_err(|_| invalid("ttl_ms is negative")))
            .transpose()?
            .map(Duration::from_millis);
        block(py, async {
            self.inner.put(key, value, ttl).await.map_err(kv_error)
        })
    }

    fn delete(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        block(py, async { self.inner.delete(key).await.map_err(kv_error) })
    }
}

/// `open_named` for the key-value kind. `needs` and `durability` have no default: the caller states
/// them. At most one of `path`, `url` and `url_env` is given.
#[pyfunction]
fn open_kv(
    py: Python<'_>,
    backend: String,
    needs: Vec<String>,
    durability: &str,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> PyResult<Kv> {
    let handle = open(py, backend, needs, durability, path, url, url_env)?;
    Ok(Kv {
        inner: handle.into_kv(),
    })
}

fn open(
    py: Python<'_>,
    backend: String,
    needs: Vec<String>,
    durability: &str,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> PyResult<registry::Handle> {
    let ids = needs
        .into_iter()
        .map(|s| CapabilityId::new(s).map_err(|e| invalid(format!("capability id: {e}"))))
        .collect::<PyResult<Vec<_>>>()?;
    let durability = match durability {
        "volatile" => Durability::Volatile,
        "process" => Durability::Process,
        "machine" => Durability::Machine,
        _ => return Err(invalid("durability is `volatile`, `process` or `machine`")),
    };
    let endpoint = match (path, url, url_env) {
        (None, None, None) => Endpoint::None,
        (Some(p), None, None) => Endpoint::path(p),
        (None, Some(u), None) => Endpoint::Secret(ConnectionSecret::literal(u)),
        (None, None, Some(name)) => Endpoint::url_env(name),
        _ => return Err(invalid("give one of `path`, `url` and `url_env`")),
    };
    let needs = ProviderNeeds::new(ids, durability);
    block(py, async move {
        registry::open_named(&backend, &endpoint, &needs)
            .await
            .map_err(open_error)
    })
}

/// An open blob store.
#[pyclass(frozen)]
struct Blob {
    handle: registry::Handle,
}

impl Blob {
    fn store(&self) -> PyResult<&registry::AnyBlob> {
        self.handle
            .blob()
            .ok_or_else(|| invalid("`needs` names no `blob.*` capability"))
    }
}

enum WriterState {
    Open(Box<dyn BlobSink>),
    /// A call is running on the sink; a second one is refused, not queued.
    Busy,
    Done,
}

/// A streamed write in progress. Only `finish` publishes; `abort`, an exception leaving the `with`
/// block, or dropping the writer leave the key as it was.
#[pyclass(frozen)]
struct BlobWriter {
    state: Mutex<WriterState>,
}

impl BlobWriter {
    /// Takes the sink out for one call, leaving `Busy`.
    fn take(&self) -> PyResult<Box<dyn BlobSink>> {
        let mut state = self.state.lock().expect("writer state");
        match std::mem::replace(&mut *state, WriterState::Busy) {
            WriterState::Open(sink) => Ok(sink),
            WriterState::Busy => Err(invalid("another call on this writer is still running")),
            WriterState::Done => {
                *state = WriterState::Done;
                Err(invalid("this writer is already finished or aborted"))
            }
        }
    }

    fn put_back(&self, sink: Box<dyn BlobSink>) {
        *self.state.lock().expect("writer state") = WriterState::Open(sink);
    }

    fn done(&self) {
        *self.state.lock().expect("writer state") = WriterState::Done;
    }

    fn is_done(&self) -> bool {
        matches!(*self.state.lock().expect("writer state"), WriterState::Done)
    }
}

#[pymethods]
impl BlobWriter {
    fn write(&self, py: Python<'_>, chunk: Vec<u8>) -> PyResult<()> {
        let mut sink = self.take()?;
        let (sink, result) = block(py, async move {
            let r = sink.write(&chunk).await;
            Ok((sink, r))
        })
        .inspect_err(|_| self.done())?; // a panic loses the sink: the writer is finished
        match result {
            Ok(()) => {
                self.put_back(sink);
                Ok(())
            }
            Err(e) => {
                // The sink is kept: a failed chunk is the caller's to retry or to abort.
                self.put_back(sink);
                Err(blob_error(e))
            }
        }
    }

    fn finish(&self, py: Python<'_>) -> PyResult<()> {
        let sink = self.take()?;
        self.done();
        block(py, async { sink.finish().await.map_err(blob_error) })
    }

    fn abort(&self, py: Python<'_>) -> PyResult<()> {
        let sink = self.take()?;
        self.done();
        block(py, async { sink.abort().await.map_err(blob_error) })
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    /// Leaving normally finishes; leaving by an exception aborts, and the exception goes on.
    #[pyo3(signature = (exc_type = None, _exc = None, _tb = None))]
    fn __exit__(
        &self,
        py: Python<'_>,
        exc_type: Option<Bound<'_, PyAny>>,
        _exc: Option<Bound<'_, PyAny>>,
        _tb: Option<Bound<'_, PyAny>>,
    ) -> PyResult<bool> {
        if self.is_done() {
            return Ok(false);
        }
        if exc_type.is_none() {
            self.finish(py)?;
        } else {
            self.abort(py)?;
        }
        Ok(false)
    }
}

fn entry(e: &Entry) -> Value {
    json!({"key": e.key, "len": e.len, "tag": e.tag})
}

#[pymethods]
impl Blob {
    fn read<'py>(&self, py: Python<'py>, key: &str) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let store = self.store()?;
        let value = block(py, async { store.read(key).await.map_err(blob_error) })?;
        Ok(value.map(|v| PyBytes::new(py, &v)))
    }

    /// The bytes `[offset, offset + len)` of `key`, or `None` if it is absent.
    fn read_range<'py>(
        &self,
        py: Python<'py>,
        key: &str,
        offset: u64,
        len: u64,
    ) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let store = self.store()?;
        let value = block(py, async {
            store.read_range(key, offset, len).await.map_err(blob_error)
        })?;
        Ok(value.map(|v| PyBytes::new(py, &v)))
    }

    /// Begin a streamed write of `key` (`blob.write_stream`; `atomic` asks for `blob.write_stream.atomic`).
    #[pyo3(signature = (key, atomic = false))]
    fn write_stream(&self, py: Python<'_>, key: &str, atomic: bool) -> PyResult<BlobWriter> {
        let store = self.store()?;
        let sink = block(py, async {
            if atomic {
                store.write_stream_atomic(key).await
            } else {
                store.write_stream(key).await
            }
            .map_err(blob_error)
        })?;
        Ok(BlobWriter {
            state: Mutex::new(WriterState::Open(sink)),
        })
    }

    /// As `read_range`, but only if the stored value still has `tag` (from `stat`); otherwise the error
    /// kind is `changed`.
    fn read_range_if<'py>(
        &self,
        py: Python<'py>,
        key: &str,
        offset: u64,
        len: u64,
        tag: &str,
    ) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let store = self.store()?;
        let value = block(py, async {
            store
                .read_range_if(key, offset, len, tag)
                .await
                .map_err(blob_error)
        })?;
        Ok(value.map(|v| PyBytes::new(py, &v)))
    }

    fn write(&self, py: Python<'_>, key: &str, value: Vec<u8>) -> PyResult<()> {
        let store = self.store()?;
        block(py, async {
            store.write(key, value).await.map_err(blob_error)
        })
    }

    fn delete(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        let store = self.store()?;
        block(py, async { store.delete(key).await.map_err(blob_error) })
    }

    fn create_exclusive(&self, py: Python<'_>, key: &str, value: Vec<u8>) -> PyResult<bool> {
        let store = self.store()?;
        block(py, async {
            store.create_exclusive(key, value).await.map_err(blob_error)
        })
    }

    fn replace_atomic(&self, py: Python<'_>, key: &str, value: Vec<u8>) -> PyResult<()> {
        let store = self.store()?;
        block(py, async {
            store.replace_atomic(key, value).await.map_err(blob_error)
        })
    }

    fn append(&self, py: Python<'_>, key: &str, value: Vec<u8>) -> PyResult<()> {
        let store = self.store()?;
        block(py, async {
            store.append(key, value).await.map_err(blob_error)
        })
    }

    /// The entry as JSON text, or `None` if the key is absent.
    fn stat(&self, py: Python<'_>, key: &str) -> PyResult<Option<String>> {
        let store = self.store()?;
        let found = block(py, async { store.stat(key).await.map_err(blob_error) })?;
        Ok(found.map(|e| entry(&e).to_string()))
    }

    /// One page as JSON text: `entries`, and `next` (`null` when the listing is complete).
    #[pyo3(signature = (prefix, after, limit))]
    fn list(
        &self,
        py: Python<'_>,
        prefix: &str,
        after: Option<&str>,
        limit: u32,
    ) -> PyResult<String> {
        let store = self.store()?;
        let page = block(py, async {
            store
                .list(prefix, after, limit as usize)
                .await
                .map_err(blob_error)
        })?;
        let entries: Vec<Value> = page.entries.iter().map(entry).collect();
        Ok(json!({"entries": entries, "next": page.next}).to_string())
    }
}

/// `open_named` for the blob kind. As for [`open_kv`], and `needs` must name a `blob.*` id.
#[pyfunction]
fn open_blob(
    py: Python<'_>,
    backend: String,
    needs: Vec<String>,
    durability: &str,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> PyResult<Blob> {
    let blob = Blob {
        handle: open(py, backend, needs, durability, path, url, url_env)?,
    };
    blob.store()?;
    Ok(blob)
}

#[pymodule]
fn _persistant(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("NativeError", m.py().get_type::<NativeError>())?;
    m.add_class::<Kv>()?;
    m.add_class::<Blob>()?;
    m.add_class::<BlobWriter>()?;
    m.add_class::<rel::Rel>()?;
    m.add_class::<rel::Tx>()?;
    m.add_function(wrap_pyfunction!(rel::open_rel, m)?)?;
    m.add_function(wrap_pyfunction!(open_kv, m)?)?;
    m.add_function(wrap_pyfunction!(open_blob, m)?)
}
